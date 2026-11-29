use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64_URL, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::error::ProtocolError;

/// Commercial subscription tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Free,
    Pro,
    Premium,
    Ultra,
}

impl Tier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Tier::Free => "free",
            Tier::Pro => "pro",
            Tier::Premium => "premium",
            Tier::Ultra => "ultra",
        }
    }

    /// Canonical tier capability caps matching `replica/recon.md` and `replica/schema.sql`.
    pub fn capabilities(&self) -> TierCapabilities {
        match self {
            Tier::Free => TierCapabilities {
                tier: Tier::Free,
                max_pcs: 1,
                max_res_w: 1920,
                max_res_h: 1080,
                max_fps: 30,
                allow_relay: false,
                allow_444_stylus: false,
                allow_device_lock: false,
                kvm_mode: KvmMode::None,
                relay_priority: 0,
            },
            Tier::Pro => TierCapabilities {
                tier: Tier::Pro,
                max_pcs: 2,
                max_res_w: 2560,
                max_res_h: 1440,
                max_fps: 60,
                allow_relay: true,
                allow_444_stylus: false,
                allow_device_lock: false,
                kvm_mode: KvmMode::SameOs2,
                relay_priority: 1,
            },
            Tier::Premium => TierCapabilities {
                tier: Tier::Premium,
                max_pcs: 5,
                max_res_w: 3840,
                max_res_h: 2160,
                max_fps: 60,
                allow_relay: true,
                allow_444_stylus: false,
                allow_device_lock: true,
                kvm_mode: KvmMode::CrossOs2,
                relay_priority: 2,
            },
            Tier::Ultra => TierCapabilities {
                tier: Tier::Ultra,
                max_pcs: 10,
                max_res_w: 3840,
                max_res_h: 2160,
                max_fps: 120,
                allow_relay: true,
                allow_444_stylus: true,
                allow_device_lock: true,
                kvm_mode: KvmMode::Multi4Edge,
                relay_priority: 3,
            },
        }
    }
}

/// Multi-PC KVM capability tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KvmMode {
    None,
    SameOs2,
    CrossOs2,
    Multi4Edge,
}

/// Capability ceiling for a subscription tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierCapabilities {
    pub tier: Tier,
    pub max_pcs: u32,
    pub max_res_w: u32,
    pub max_res_h: u32,
    pub max_fps: u32,
    pub allow_relay: bool,
    pub allow_444_stylus: bool,
    pub allow_device_lock: bool,
    pub kvm_mode: KvmMode,
    pub relay_priority: u8,
}

/// Offline-grace Ed25519-signed host entitlement claims.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitlementClaims {
    pub ticket_id: String,
    pub user_id: String,
    pub host_id: String,
    pub hardware_fp_hash: String,
    pub tier: Tier,
    pub max_pcs: u32,
    pub max_res_w: u32,
    pub max_res_h: u32,
    pub max_fps: u32,
    pub allow_relay: bool,
    pub allow_444_stylus: bool,
    pub allow_device_lock: bool,
    pub kvm_mode: KvmMode,
    pub issued_at_unix: i64,
    pub expires_at_unix: i64,
}

impl EntitlementClaims {
    /// Construct canonical claims for a tier with its exact capability limits.
    pub fn for_tier(
        ticket_id: impl Into<String>,
        user_id: impl Into<String>,
        host_id: impl Into<String>,
        hardware_fp_hash: impl Into<String>,
        tier: Tier,
        issued_at_unix: i64,
        expires_at_unix: i64,
    ) -> Self {
        let caps = tier.capabilities();
        Self {
            ticket_id: ticket_id.into(),
            user_id: user_id.into(),
            host_id: host_id.into(),
            hardware_fp_hash: hardware_fp_hash.into(),
            tier,
            max_pcs: caps.max_pcs,
            max_res_w: caps.max_res_w,
            max_res_h: caps.max_res_h,
            max_fps: caps.max_fps,
            allow_relay: caps.allow_relay,
            allow_444_stylus: caps.allow_444_stylus,
            allow_device_lock: caps.allow_device_lock,
            kvm_mode: caps.kvm_mode,
            issued_at_unix,
            expires_at_unix,
        }
    }

    /// Validate that the claims do not exceed the maximum capability bounds of `self.tier`.
    pub fn validate_tier_bounds(&self) -> Result<(), ProtocolError> {
        let max = self.tier.capabilities();
        if self.max_pcs > max.max_pcs {
            return Err(ProtocolError::TierCapabilityViolation(format!(
                "max_pcs {} exceeds {} cap {}",
                self.max_pcs,
                self.tier.as_str(),
                max.max_pcs
            )));
        }
        if self.max_res_w > max.max_res_w || self.max_res_h > max.max_res_h {
            return Err(ProtocolError::TierCapabilityViolation(format!(
                "resolution {}x{} exceeds {} cap {}x{}",
                self.max_res_w,
                self.max_res_h,
                self.tier.as_str(),
                max.max_res_w,
                max.max_res_h
            )));
        }
        if self.max_fps > max.max_fps {
            return Err(ProtocolError::TierCapabilityViolation(format!(
                "max_fps {} exceeds {} cap {}",
                self.max_fps,
                self.tier.as_str(),
                max.max_fps
            )));
        }
        if self.allow_relay && !max.allow_relay {
            return Err(ProtocolError::TierCapabilityViolation(format!(
                "relay not permitted on {} tier",
                self.tier.as_str()
            )));
        }
        if self.allow_444_stylus && !max.allow_444_stylus {
            return Err(ProtocolError::TierCapabilityViolation(format!(
                "4:4:4/stylus not permitted on {} tier",
                self.tier.as_str()
            )));
        }
        if self.allow_device_lock && !max.allow_device_lock {
            return Err(ProtocolError::TierCapabilityViolation(format!(
                "device_lock not permitted on {} tier",
                self.tier.as_str()
            )));
        }
        if self.kvm_mode > max.kvm_mode {
            return Err(ProtocolError::TierCapabilityViolation(format!(
                "kvm_mode {:?} exceeds {} cap {:?}",
                self.kvm_mode,
                self.tier.as_str(),
                max.kvm_mode
            )));
        }
        Ok(())
    }
}

/// Signed Ed25519 entitlement ticket carrying raw payload bytes + signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedEntitlementTicket {
    pub payload_b64: String,
    pub signature_ed25519_b64: String,
}

impl SignedEntitlementTicket {
    pub fn sign(signing_key: &SigningKey, claims: &EntitlementClaims) -> Result<Self, ProtocolError> {
        claims.validate_tier_bounds()?;
        let payload_bytes = serde_json::to_vec(claims)?;
        let sig = signing_key.sign(&payload_bytes);
        Ok(Self {
            payload_b64: B64_URL.encode(&payload_bytes),
            signature_ed25519_b64: B64_URL.encode(sig.to_bytes()),
        })
    }

    pub fn encode_compact(&self) -> String {
        format!("{}.{}", self.payload_b64, self.signature_ed25519_b64)
    }

    pub fn decode_compact(token: &str) -> Result<Self, ProtocolError> {
        let (payload_b64, signature_ed25519_b64) = token
            .trim()
            .split_once('.')
            .ok_or_else(|| ProtocolError::InvalidTicketFormat("missing '.' separator".into()))?;
        Ok(Self {
            payload_b64: payload_b64.to_string(),
            signature_ed25519_b64: signature_ed25519_b64.to_string(),
        })
    }

    /// Verify Ed25519 signature, clock validity, optional hardware fingerprint binding, and tier caps.
    pub fn verify(
        &self,
        verifying_key: &VerifyingKey,
        now_unix: i64,
        expected_hardware_fp: Option<&str>,
    ) -> Result<EntitlementClaims, ProtocolError> {
        let payload_bytes = verify_ed25519_parts(
            verifying_key,
            &self.payload_b64,
            &self.signature_ed25519_b64,
        )?;
        let claims: EntitlementClaims = serde_json::from_slice(&payload_bytes)?;
        check_time_window(claims.issued_at_unix, claims.expires_at_unix, now_unix)?;
        if let Some(expected_fp) = expected_hardware_fp {
            if claims.hardware_fp_hash != expected_fp {
                return Err(ProtocolError::HardwareFingerprintMismatch);
            }
        }
        claims.validate_tier_bounds()?;
        Ok(claims)
    }
}

/// Role inside a Cloud Relay tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayRole {
    Host,
    Client,
}

/// Claims embedded in `X-Relay-Ticket` for `WS /relay/v1/tunnel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayClaims {
    pub session_id: String,
    pub user_id: String,
    pub host_id: String,
    pub device_id: String,
    pub role: RelayRole,
    pub tier: Tier,
    pub priority: u8,
    pub region: String,
    pub issued_at_unix: i64,
    pub expires_at_unix: i64,
}

/// Ed25519-signed Cloud Relay ticket (`base64url(payload).base64url(signature)`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedRelayTicket {
    pub payload_b64: String,
    pub signature_ed25519_b64: String,
}

impl SignedRelayTicket {
    pub fn sign(signing_key: &SigningKey, claims: &RelayClaims) -> Result<Self, ProtocolError> {
        if !claims.tier.capabilities().allow_relay {
            return Err(ProtocolError::RelayNotAllowed(
                claims.tier.as_str().to_string(),
            ));
        }
        let payload_bytes = serde_json::to_vec(claims)?;
        let sig = signing_key.sign(&payload_bytes);
        Ok(Self {
            payload_b64: B64_URL.encode(&payload_bytes),
            signature_ed25519_b64: B64_URL.encode(sig.to_bytes()),
        })
    }

    pub fn encode_token(&self) -> String {
        format!("{}.{}", self.payload_b64, self.signature_ed25519_b64)
    }

    pub fn decode_and_verify(
        token: &str,
        verifying_key: &VerifyingKey,
        now_unix: i64,
    ) -> Result<RelayClaims, ProtocolError> {
        let (payload_b64, sig_b64) = token
            .trim()
            .split_once('.')
            .ok_or_else(|| ProtocolError::InvalidTicketFormat("missing '.' separator".into()))?;
        let payload_bytes = verify_ed25519_parts(verifying_key, payload_b64, sig_b64)?;
        let claims: RelayClaims = serde_json::from_slice(&payload_bytes)?;
        check_time_window(claims.issued_at_unix, claims.expires_at_unix, now_unix)?;
        let caps = claims.tier.capabilities();
        if !caps.allow_relay {
            return Err(ProtocolError::RelayNotAllowed(
                claims.tier.as_str().to_string(),
            ));
        }
        if claims.priority > caps.relay_priority {
            return Err(ProtocolError::TierCapabilityViolation(format!(
                "relay priority {} exceeds {} cap {}",
                claims.priority,
                claims.tier.as_str(),
                caps.relay_priority
            )));
        }
        Ok(claims)
    }
}

/// Local LAN peer ticket claims embedded in `X-Peer-Ticket` after QR pairing redemption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerTicketClaims {
    pub host_id: String,
    pub device_id: String,
    pub public_key_fp: String,
    pub issued_at_unix: i64,
    pub expires_at_unix: i64,
}

/// Ed25519-signed local peer ticket (`X-Peer-Ticket`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedPeerTicket {
    pub payload_b64: String,
    pub signature_ed25519_b64: String,
}

impl SignedPeerTicket {
    pub fn sign(signing_key: &SigningKey, claims: &PeerTicketClaims) -> Result<Self, ProtocolError> {
        let payload_bytes = serde_json::to_vec(claims)?;
        let sig = signing_key.sign(&payload_bytes);
        Ok(Self {
            payload_b64: B64_URL.encode(&payload_bytes),
            signature_ed25519_b64: B64_URL.encode(sig.to_bytes()),
        })
    }

    pub fn encode_token(&self) -> String {
        format!("{}.{}", self.payload_b64, self.signature_ed25519_b64)
    }

    pub fn decode_and_verify(
        token: &str,
        verifying_key: &VerifyingKey,
        now_unix: i64,
    ) -> Result<PeerTicketClaims, ProtocolError> {
        let (payload_b64, sig_b64) = token
            .trim()
            .split_once('.')
            .ok_or_else(|| ProtocolError::InvalidTicketFormat("missing '.' separator".into()))?;
        let payload_bytes = verify_ed25519_parts(verifying_key, payload_b64, sig_b64)?;
        let claims: PeerTicketClaims = serde_json::from_slice(&payload_bytes)?;
        check_time_window(claims.issued_at_unix, claims.expires_at_unix, now_unix)?;
        Ok(claims)
    }
}

fn verify_ed25519_parts(
    verifying_key: &VerifyingKey,
    payload_b64: &str,
    sig_b64: &str,
) -> Result<Vec<u8>, ProtocolError> {
    let payload_bytes = B64_URL
        .decode(payload_b64)
        .map_err(|e| ProtocolError::InvalidBase64(e.to_string()))?;
    let sig_bytes = B64_URL
        .decode(sig_b64)
        .map_err(|e| ProtocolError::InvalidBase64(e.to_string()))?;
    let sig_arr: [u8; 64] = sig_bytes.try_into().map_err(|v: Vec<u8>| {
        ProtocolError::InvalidKeyLength {
            expected: 64,
            actual: v.len(),
        }
    })?;
    let signature = Signature::from_bytes(&sig_arr);
    verifying_key
        .verify(&payload_bytes, &signature)
        .map_err(|_| ProtocolError::InvalidSignature)?;
    Ok(payload_bytes)
}

fn check_time_window(issued_at: i64, expires_at: i64, now_unix: i64) -> Result<(), ProtocolError> {
    // Allow 60s clock skew for issued_at.
    if now_unix + 60 < issued_at {
        return Err(ProtocolError::TicketNotYetValid {
            issued_at_unix: issued_at,
            now_unix,
        });
    }
    if now_unix >= expires_at {
        return Err(ProtocolError::TicketExpired {
            expires_at_unix: expires_at,
            now_unix,
        });
    }
    Ok(())
}
