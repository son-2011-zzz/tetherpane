package dev.tetherpane.client

import dev.tetherpane.client.core.E2eeCrypto
import dev.tetherpane.client.core.E2eeTamperException
import dev.tetherpane.client.core.WireProtocol
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class E2eeCryptoTest {

    @Test
    fun sessionKeyMatchesHostProtocolV1() {
        fun hex(value: String): ByteArray = value.chunked(2).map { it.toInt(16).toByte() }.toByteArray()

        // RFC 7748 X25519 key pair, with the host's session ID as the HKDF salt.
        val sessionKey = E2eeCrypto.deriveSessionKey(
            localPrivateKey = hex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a"),
            remotePublicKey = hex("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"),
            salt = "sess-wire-parity".toByteArray(Charsets.UTF_8),
        )
        assertArrayEquals(
            hex("82453102a31c2d0f84f8f3697cf6a5f4924b227398c74eb20ee02ac7d577e6a7"),
            sessionKey.aesKeyBytes,
        )
    }

    @Test
    fun x25519KeyAgreement_derivesIdenticalSessionKeyOnBothSides() {
        val clientKeys = E2eeCrypto.generateX25519KeyPair()
        val hostKeys = E2eeCrypto.generateX25519KeyPair()

        assertEquals(32, clientKeys.privateKey.size)
        assertEquals(32, clientKeys.publicKey.size)
        assertEquals(32, hostKeys.privateKey.size)
        assertEquals(32, hostKeys.publicKey.size)

        val clientSessionKey = E2eeCrypto.deriveSessionKeyFromBase64(
            localPrivateKey = clientKeys.privateKey,
            remotePublicKeyB64 = hostKeys.publicKeyBase64,
        )
        val hostSessionKey = E2eeCrypto.deriveSessionKeyFromBase64(
            localPrivateKey = hostKeys.privateKey,
            remotePublicKeyB64 = clientKeys.publicKeyBase64,
        )

        assertEquals(clientSessionKey, hostSessionKey)
        assertEquals(32, clientSessionKey.aesKeyBytes.size)
    }

    @Test
    fun aes256Gcm_encryptDecryptRoundtripInnerRdFrame() {
        val clientKeys = E2eeCrypto.generateX25519KeyPair()
        val hostKeys = E2eeCrypto.generateX25519KeyPair()
        val sessionKey = E2eeCrypto.deriveSessionKey(clientKeys.privateKey, hostKeys.publicKey)

        val inner = WireProtocol.BinaryMediaFrame(
            frameType = WireProtocol.FrameType.VIDEO_KEY,
            flags = 1,
            seq = 99L,
            tsMs = 1_732_886_400_000L,
            payload = "h264-idr-nalu-payload-bytes".toByteArray(Charsets.UTF_8),
        )

        val wrapped = E2eeCrypto.encryptFrame(sessionKey, inner)
        assertEquals(WireProtocol.FrameType.E2EE_WRAPPED, wrapped.frameType)
        assertEquals(inner.seq, wrapped.seq)
        assertTrue(
            wrapped.payload.size ==
                E2eeCrypto.GCM_NONCE_SIZE_BYTES +
                WireProtocol.BINARY_HEADER_SIZE +
                inner.payload.size +
                E2eeCrypto.GCM_TAG_SIZE_BYTES,
        )

        val wireBytes = WireProtocol.encodeBinaryFrame(wrapped)
        val decodedOuter = WireProtocol.decodeBinaryFrame(wireBytes)
        val decryptedInner = E2eeCrypto.decryptFrame(sessionKey, decodedOuter)

        assertEquals(inner, decryptedInner)
        assertArrayEquals(inner.payload, decryptedInner.payload)
    }

    @Test(expected = E2eeTamperException::class)
    fun aes256Gcm_detectsCiphertextBitFlipTamper() {
        val k1 = E2eeCrypto.generateX25519KeyPair()
        val k2 = E2eeCrypto.generateX25519KeyPair()
        val sessionKey = E2eeCrypto.deriveSessionKey(k1.privateKey, k2.publicKey)

        val inner = WireProtocol.BinaryMediaFrame(
            frameType = WireProtocol.FrameType.AUDIO,
            seq = 12L,
            tsMs = 5_000L,
            payload = byteArrayOf(10, 20, 30, 40, 50, 60),
        )
        val wrapped = E2eeCrypto.encryptFrame(sessionKey, inner)
        val tamperedPayload = wrapped.payload.copyOf()
        // Flip 1 bit in the encrypted ciphertext body
        tamperedPayload[E2eeCrypto.GCM_NONCE_SIZE_BYTES + 2] =
            (tamperedPayload[E2eeCrypto.GCM_NONCE_SIZE_BYTES + 2].toInt() xor 0x01).toByte()

        val tamperedFrame = wrapped.copy(payload = tamperedPayload)
        E2eeCrypto.decryptFrame(sessionKey, tamperedFrame)
    }

    @Test(expected = E2eeTamperException::class)
    fun aes256Gcm_rejectsWrongSessionKey() {
        val a = E2eeCrypto.generateX25519KeyPair()
        val b = E2eeCrypto.generateX25519KeyPair()
        val c = E2eeCrypto.generateX25519KeyPair()

        val rightKey = E2eeCrypto.deriveSessionKey(a.privateKey, b.publicKey)
        val wrongKey = E2eeCrypto.deriveSessionKey(a.privateKey, c.publicKey)

        val inner = WireProtocol.BinaryMediaFrame(
            frameType = WireProtocol.FrameType.VIDEO_DELTA,
            seq = 2L,
            tsMs = 1_000L,
            payload = byteArrayOf(1, 2, 3, 4),
        )
        val wrapped = E2eeCrypto.encryptFrame(rightKey, inner)
        E2eeCrypto.decryptFrame(wrongKey, wrapped)
    }

    @Test
    fun ed25519Identity_signVerifyAndDeterministicFingerprint() {
        val identity = E2eeCrypto.generateEd25519Identity()
        val msg = "tetherpane-device-auth".toByteArray(Charsets.UTF_8)
        val sig = E2eeCrypto.signEd25519(identity.privateKey, msg)

        assertEquals(64, sig.size)
        assertTrue(E2eeCrypto.verifyEd25519(identity.publicKey, msg, sig))
        assertFalse(E2eeCrypto.verifyEd25519(identity.publicKey, "tampered".toByteArray(), sig))

        val fp1 = E2eeCrypto.computeFingerprint(identity.publicKey)
        val fp2 = E2eeCrypto.computeFingerprint(identity.publicKey)
        assertEquals(64, fp1.length)
        assertEquals(fp1, fp2)

        val shortFp = E2eeCrypto.formatShortFingerprint(identity.publicKey)
        assertEquals(8, shortFp.split(":").size)
    }
}
