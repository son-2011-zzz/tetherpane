package dev.tetherpane.client.core

import org.bouncycastle.crypto.params.Ed25519PrivateKeyParameters
import org.bouncycastle.crypto.params.Ed25519PublicKeyParameters
import org.bouncycastle.crypto.params.X25519PrivateKeyParameters
import org.bouncycastle.crypto.params.X25519PublicKeyParameters
import org.bouncycastle.crypto.signers.Ed25519Signer
import java.security.GeneralSecurityException
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

class E2eeTamperException(message: String, cause: Throwable? = null) :
    GeneralSecurityException(message, cause)

data class KeyPairBytes(
    val privateKey: ByteArray,
    val publicKey: ByteArray,
) {
    val publicKeyBase64: String
        get() = Base64.getEncoder().encodeToString(publicKey)

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is KeyPairBytes) return false
        return privateKey.contentEquals(other.privateKey) && publicKey.contentEquals(other.publicKey)
    }

    override fun hashCode(): Int =
        31 * privateKey.contentHashCode() + publicKey.contentHashCode()
}

data class SessionCipherKey(
    val aesKeyBytes: ByteArray,
) {
    init {
        require(aesKeyBytes.size == E2eeCrypto.AES_KEY_SIZE_BYTES) {
            "AES-256 key must be 32 bytes, got ${aesKeyBytes.size}"
        }
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is SessionCipherKey) return false
        return aesKeyBytes.contentEquals(other.aesKeyBytes)
    }

    override fun hashCode(): Int = aesKeyBytes.contentHashCode()
}

/**
 * End-to-End Encryption & Device Identity engine:
 * - X25519 ephemeral Diffie-Hellman + HKDF-SHA256 -> 256-bit session key
 * - AES-256-GCM frame encryption/decryption (12-byte nonce + ciphertext + 16-byte tag)
 * - Ed25519 device identity generation, signing, verification, and SHA-256 fingerprint
 */
object E2eeCrypto {
    const val AES_KEY_SIZE_BYTES = 32
    const val GCM_NONCE_SIZE_BYTES = 12
    const val GCM_TAG_BITS = 128
    const val GCM_TAG_SIZE_BYTES = GCM_TAG_BITS / 8

    // Protocol v1 HKDF domain separator. The original identifier bytes are fixed on the wire.
    private val HKDF_INFO_DEFAULT = byteArrayOf(0x73, 0x74, 0x61, 0x67, 0x65, 0x64, 0x65, 0x73, 0x6b) +
        "-e2ee-v1-aes256gcm".toByteArray(Charsets.UTF_8)
    private val secureRandom = SecureRandom()

    fun generateX25519KeyPair(random: SecureRandom = secureRandom): KeyPairBytes {
        val priv = X25519PrivateKeyParameters(random)
        val pub = priv.generatePublicKey()
        return KeyPairBytes(
            privateKey = priv.encoded,
            publicKey = pub.encoded,
        )
    }

    fun deriveSessionKey(
        localPrivateKey: ByteArray,
        remotePublicKey: ByteArray,
        salt: ByteArray = ByteArray(32),
        info: ByteArray = HKDF_INFO_DEFAULT,
    ): SessionCipherKey {
        require(localPrivateKey.size == 32) { "X25519 private key must be 32 bytes" }
        require(remotePublicKey.size == 32) { "X25519 public key must be 32 bytes" }

        val privParams = X25519PrivateKeyParameters(localPrivateKey, 0)
        val pubParams = X25519PublicKeyParameters(remotePublicKey, 0)
        val sharedSecret = ByteArray(32)
        privParams.generateSecret(pubParams, sharedSecret, 0)

        require(sharedSecret.any { it != 0.toByte() }) {
            "Rejected low-order X25519 public key (all-zero shared secret)"
        }

        val derivedKey = hkdfSha256(
            ikm = sharedSecret,
            salt = salt,
            info = info,
            length = AES_KEY_SIZE_BYTES,
        )
        sharedSecret.fill(0)
        return SessionCipherKey(derivedKey)
    }

    fun deriveSessionKeyFromBase64(
        localPrivateKey: ByteArray,
        remotePublicKeyB64: String,
        salt: ByteArray = ByteArray(32),
        info: ByteArray = HKDF_INFO_DEFAULT,
    ): SessionCipherKey {
        val remotePub = Base64.getDecoder().decode(remotePublicKeyB64)
        return deriveSessionKey(localPrivateKey, remotePub, salt, info)
    }

    /**
     * Encrypts an inner RD BinaryMediaFrame into an outer frame_type=4 (E2EE_WRAPPED) frame.
     * Payload format: [12-byte nonce][AES-256-GCM ciphertext || 16-byte tag].
     */
    fun encryptFrame(
        sessionKey: SessionCipherKey,
        innerFrame: WireProtocol.BinaryMediaFrame,
        outerSeq: Long = innerFrame.seq,
        outerTsMs: Long = innerFrame.tsMs,
        explicitNonce: ByteArray? = null,
    ): WireProtocol.BinaryMediaFrame {
        val nonce = explicitNonce?.copyOf() ?: ByteArray(GCM_NONCE_SIZE_BYTES).also {
            secureRandom.nextBytes(it)
        }
        require(nonce.size == GCM_NONCE_SIZE_BYTES) {
            "GCM nonce must be $GCM_NONCE_SIZE_BYTES bytes"
        }

        val plaintext = WireProtocol.encodeBinaryFrame(innerFrame)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        val keySpec = SecretKeySpec(sessionKey.aesKeyBytes, "AES")
        val gcmSpec = GCMParameterSpec(GCM_TAG_BITS, nonce)
        cipher.init(Cipher.ENCRYPT_MODE, keySpec, gcmSpec)
        val ciphertextWithTag = cipher.doFinal(plaintext)

        val wrappedPayload = ByteArray(GCM_NONCE_SIZE_BYTES + ciphertextWithTag.size)
        System.arraycopy(nonce, 0, wrappedPayload, 0, GCM_NONCE_SIZE_BYTES)
        System.arraycopy(
            ciphertextWithTag,
            0,
            wrappedPayload,
            GCM_NONCE_SIZE_BYTES,
            ciphertextWithTag.size,
        )

        return WireProtocol.BinaryMediaFrame(
            frameType = WireProtocol.FrameType.E2EE_WRAPPED,
            flags = 0,
            seq = outerSeq,
            tsMs = outerTsMs,
            payload = wrappedPayload,
        )
    }

    /**
     * Decrypts an outer frame_type=4 (E2EE_WRAPPED) frame and parses the inner RD frame.
     * Throws E2eeTamperException if the GCM authentication tag fails or payload is malformed.
     */
    fun decryptFrame(
        sessionKey: SessionCipherKey,
        wrappedFrame: WireProtocol.BinaryMediaFrame,
    ): WireProtocol.BinaryMediaFrame {
        require(wrappedFrame.frameType == WireProtocol.FrameType.E2EE_WRAPPED) {
            "Expected E2EE_WRAPPED frame, got ${wrappedFrame.frameType}"
        }
        val minSize = GCM_NONCE_SIZE_BYTES + GCM_TAG_SIZE_BYTES + WireProtocol.BINARY_HEADER_SIZE
        if (wrappedFrame.payload.size < minSize) {
            throw E2eeTamperException("Wrapped E2EE payload too short: ${wrappedFrame.payload.size} bytes")
        }

        val nonce = wrappedFrame.payload.copyOfRange(0, GCM_NONCE_SIZE_BYTES)
        val ciphertextWithTag = wrappedFrame.payload.copyOfRange(
            GCM_NONCE_SIZE_BYTES,
            wrappedFrame.payload.size,
        )

        val plaintext = try {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            val keySpec = SecretKeySpec(sessionKey.aesKeyBytes, "AES")
            val gcmSpec = GCMParameterSpec(GCM_TAG_BITS, nonce)
            cipher.init(Cipher.DECRYPT_MODE, keySpec, gcmSpec)
            cipher.doFinal(ciphertextWithTag)
        } catch (ex: GeneralSecurityException) {
            throw E2eeTamperException("AES-256-GCM authentication failed (tampered or wrong key)", ex)
        }

        return try {
            WireProtocol.decodeBinaryFrame(plaintext)
        } catch (ex: IllegalArgumentException) {
            throw E2eeTamperException("Decrypted inner RD frame is malformed", ex)
        }
    }

    fun generateEd25519Identity(random: SecureRandom = secureRandom): KeyPairBytes {
        val priv = Ed25519PrivateKeyParameters(random)
        val pub = priv.generatePublicKey()
        return KeyPairBytes(
            privateKey = priv.encoded,
            publicKey = pub.encoded,
        )
    }

    fun signEd25519(privateKey: ByteArray, message: ByteArray): ByteArray {
        require(privateKey.size == 32) { "Ed25519 private key must be 32 bytes" }
        val signer = Ed25519Signer()
        signer.init(true, Ed25519PrivateKeyParameters(privateKey, 0))
        signer.update(message, 0, message.size)
        return signer.generateSignature()
    }

    fun verifyEd25519(publicKey: ByteArray, message: ByteArray, signature: ByteArray): Boolean {
        if (publicKey.size != 32 || signature.size != 64) return false
        val verifier = Ed25519Signer()
        verifier.init(false, Ed25519PublicKeyParameters(publicKey, 0))
        verifier.update(message, 0, message.size)
        return verifier.verifySignature(signature)
    }

    /**
     * Deterministic colon-separated SHA-256 fingerprint (first 16 bytes = 128-bit short display ID)
     * plus full 32-byte SHA-256 hex digest helper for Device Lock binding.
     */
    fun computeFingerprint(publicKey: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(publicKey)
        return digest.joinToString(separator = "") { "%02x".format(it) }
    }

    fun formatShortFingerprint(publicKey: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(publicKey)
        return digest.take(8).joinToString(separator = ":") { "%02X".format(it) }
    }

    private fun hkdfSha256(
        ikm: ByteArray,
        salt: ByteArray,
        info: ByteArray,
        length: Int,
    ): ByteArray {
        val actualSalt = if (salt.isEmpty()) ByteArray(32) else salt
        val prk = hmacSha256(actualSalt, ikm)
        val result = ByteArray(length)
        var t = ByteArray(0)
        var offset = 0
        var counter = 1
        while (offset < length) {
            val input = ByteArray(t.size + info.size + 1)
            System.arraycopy(t, 0, input, 0, t.size)
            System.arraycopy(info, 0, input, t.size, info.size)
            input[input.lastIndex] = counter.toByte()
            t = hmacSha256(prk, input)
            val copyLen = minOf(t.size, length - offset)
            System.arraycopy(t, 0, result, offset, copyLen)
            offset += copyLen
            counter++
        }
        prk.fill(0)
        return result
    }

    private fun hmacSha256(key: ByteArray, data: ByteArray): ByteArray {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(key, "HmacSHA256"))
        return mac.doFinal(data)
    }
}
