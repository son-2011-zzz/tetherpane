use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use rand::{rngs::OsRng, RngCore};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};

use crate::{
    error::ProtocolError,
    frames::{frame_flags, BinaryFrame, FrameType},
};

/// 96-bit AES-256-GCM nonce length in bytes.
pub const AES_GCM_NONCE_LEN: usize = 12;

/// Protocol v1 HKDF domain separator. Its bytes are fixed independently of product branding.
const HKDF_INFO: &[u8] = b"\x73\x74\x61\x67\x65\x64\x65\x73\x6b-e2ee-v1-aes256gcm";

/// Ephemeral X25519 key pair used during `hello` / `welcome` key agreement.
pub struct EphemeralKeyPair {
    secret: StaticSecret,
    public: PublicKey,
}

impl EphemeralKeyPair {
    /// Generate a fresh random X25519 key pair using `OsRng`.
    pub fn generate() -> Self {
        let secret = StaticSecret::random_from_rng(OsRng);
        let public = PublicKey::from(&secret);
        Self { secret, public }
    }

    /// Raw 32-byte public key.
    pub fn public_bytes(&self) -> [u8; 32] {
        *self.public.as_bytes()
    }

    /// Standard base64-encoded 32-byte X25519 public key for JSON wire messages.
    pub fn public_key_b64(&self) -> String {
        B64_STD.encode(self.public.as_bytes())
    }

    /// Derive a symmetric AES-256-GCM session cipher from the peer's base64 X25519 public key.
    ///
    /// Both sides pass the same `session_salt` (e.g., empty slice or shared `session_id` bytes)
    /// to obtain identical 256-bit keys.
    pub fn derive_session_cipher(
        &self,
        peer_pub_b64: &str,
        session_salt: &[u8],
    ) -> Result<SessionCipher, ProtocolError> {
        let raw = B64_STD
            .decode(peer_pub_b64.trim())
            .map_err(|e| ProtocolError::InvalidBase64(e.to_string()))?;
        if raw.len() != 32 {
            return Err(ProtocolError::InvalidKeyLength {
                expected: 32,
                actual: raw.len(),
            });
        }
        let mut peer_bytes = [0u8; 32];
        peer_bytes.copy_from_slice(&raw);
        let peer_pub = PublicKey::from(peer_bytes);
        let shared = self.secret.diffie_hellman(&peer_pub);
        if !shared.was_contributory() {
            return Err(ProtocolError::CryptoFailure);
        }

        let salt = if session_salt.is_empty() {
            None
        } else {
            Some(session_salt)
        };
        let hk = Hkdf::<Sha256>::new(salt, shared.as_bytes());
        let mut okm = [0u8; 32];
        hk.expand(HKDF_INFO, &mut okm)
            .map_err(|_| ProtocolError::CryptoFailure)?;

        SessionCipher::from_key_bytes(&okm)
    }
}

/// Authenticated AES-256-GCM cipher for wrapping and unwrapping `RD` binary frames.
#[derive(Clone)]
pub struct SessionCipher {
    cipher: Aes256Gcm,
}

impl SessionCipher {
    pub fn from_key_bytes(key: &[u8; 32]) -> Result<Self, ProtocolError> {
        let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| ProtocolError::CryptoFailure)?;
        Ok(Self { cipher })
    }

    /// Wrap an inner `RD` binary frame inside an outer `FrameType::E2eeWrapped` frame (`frame_type = 4`).
    ///
    /// Outer payload format: `[12-byte random nonce][AES-256-GCM ciphertext || 16-byte tag]`.
    pub fn wrap_frame(
        &self,
        inner: &BinaryFrame,
        outer_seq: u32,
        ts_ms: u64,
    ) -> Result<BinaryFrame, ProtocolError> {
        let plaintext = inner.encode();
        let mut nonce_bytes = [0u8; AES_GCM_NONCE_LEN];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = self
            .cipher
            .encrypt(nonce, plaintext.as_ref())
            .map_err(|_| ProtocolError::CryptoFailure)?;

        let mut payload = Vec::with_capacity(AES_GCM_NONCE_LEN + ciphertext.len());
        payload.extend_from_slice(&nonce_bytes);
        payload.extend_from_slice(&ciphertext);

        Ok(BinaryFrame::new(
            FrameType::E2eeWrapped,
            frame_flags::NONE,
            outer_seq,
            ts_ms,
            payload,
        ))
    }

    /// Unwrap an outer `FrameType::E2eeWrapped` frame, decrypting and decoding the inner `RD` frame.
    pub fn unwrap_frame(&self, outer: &BinaryFrame) -> Result<BinaryFrame, ProtocolError> {
        if outer.frame_type != FrameType::E2eeWrapped {
            return Err(ProtocolError::NotEncryptedFrame(outer.frame_type as u8));
        }
        if outer.payload.len() < AES_GCM_NONCE_LEN + 16 {
            return Err(ProtocolError::FrameTooShort {
                expected: AES_GCM_NONCE_LEN + 16,
                actual: outer.payload.len(),
            });
        }
        let (nonce_bytes, ciphertext) = outer.payload.split_at(AES_GCM_NONCE_LEN);
        let nonce = Nonce::from_slice(nonce_bytes);
        let plaintext = self
            .cipher
            .decrypt(nonce, ciphertext)
            .map_err(|_| ProtocolError::CryptoFailure)?;
        BinaryFrame::decode(&plaintext)
    }
}

type HmacSha256 = Hmac<Sha256>;

/// Compute lowercase hex HMAC-SHA256 for internal signed webhooks (`X-Internal-Signature`).
pub fn sign_hmac_sha256(secret: &[u8], body: &[u8]) -> String {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(secret).expect("HMAC accepts any key length");
    mac.update(body);
    hex::encode(mac.finalize().into_bytes())
}

/// Constant-time verification of hex-encoded HMAC-SHA256 (`X-Internal-Signature`).
pub fn verify_hmac_sha256(secret: &[u8], body: &[u8], signature_hex: &str) -> bool {
    let trimmed = signature_hex
        .trim()
        .strip_prefix("sha256=")
        .unwrap_or(signature_hex.trim());
    let Ok(provided) = hex::decode(trimmed) else {
        return false;
    };
    let mut mac = <HmacSha256 as Mac>::new_from_slice(secret).expect("HMAC accepts any key length");
    mac.update(body);
    mac.verify_slice(&provided).is_ok()
}
