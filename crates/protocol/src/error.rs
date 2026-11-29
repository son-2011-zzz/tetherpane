use thiserror::Error;

/// Unified error type for the TetherPane wire protocol, E2EE layer, and ticket verification.
#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("binary frame too short: expected at least {expected} bytes, got {actual}")]
    FrameTooShort { expected: usize, actual: usize },

    #[error("invalid binary frame magic: expected [0x52, 0x44], got [{0:#04x}, {1:#04x}]")]
    InvalidMagic(u8, u8),

    #[error("unknown binary frame type: {0}")]
    InvalidFrameType(u8),

    #[error("expected E2EE wrapped frame (type 4), got {0:?}")]
    NotEncryptedFrame(u8),

    #[error("invalid base64 encoding: {0}")]
    InvalidBase64(String),

    #[error("invalid key length: expected {expected} bytes, got {actual}")]
    InvalidKeyLength { expected: usize, actual: usize },

    #[error("encryption or decryption failed")]
    CryptoFailure,

    #[error("ticket format invalid: {0}")]
    InvalidTicketFormat(String),

    #[error("invalid Ed25519 signature")]
    InvalidSignature,

    #[error("ticket expired at {expires_at_unix} (now {now_unix})")]
    TicketExpired { expires_at_unix: i64, now_unix: i64 },

    #[error("ticket not yet valid (issued at {issued_at_unix}, now {now_unix})")]
    TicketNotYetValid { issued_at_unix: i64, now_unix: i64 },

    #[error("hardware fingerprint mismatch")]
    HardwareFingerprintMismatch,

    #[error("ticket capability exceeds tier limit: {0}")]
    TierCapabilityViolation(String),

    #[error("relay access not allowed for tier {0}")]
    RelayNotAllowed(String),

    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}
