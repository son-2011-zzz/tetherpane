pub mod crypto;
pub mod error;
pub mod frames;
pub mod tickets;

pub use crypto::{sign_hmac_sha256, verify_hmac_sha256, EphemeralKeyPair, SessionCipher};
pub use error::ProtocolError;
pub use frames::{
    frame_flags, BinaryFrame, ClientCapabilities, ControlAction, ControlMessage, DisplayDescriptor,
    FrameType, InputEvent, KeyModifiers, MouseButton, NegotiatedStream, TouchDragPhase,
    PROTOCOL_VERSION, RD_HEADER_LEN, RD_MAGIC,
};
pub use tickets::{
    EntitlementClaims, KvmMode, PeerTicketClaims, RelayClaims, RelayRole, SignedEntitlementTicket,
    SignedPeerTicket, SignedRelayTicket, Tier, TierCapabilities,
};

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::SigningKey;
    use rand::rngs::OsRng;

    #[test]
    fn binary_frame_roundtrip_big_endian() {
        let frame = BinaryFrame::new(
            FrameType::VideoKey,
            frame_flags::CODEC_H264,
            0x0102_0304,
            0x1122_3344_5566_7788,
            vec![0xDE, 0xAD, 0xBE, 0xEF],
        );
        let wire = frame.encode();
        assert_eq!(&wire[0..2], &[0x52, 0x44]);
        assert_eq!(wire[2], 1);
        assert_eq!(wire[3], frame_flags::CODEC_H264);
        assert_eq!(&wire[4..8], &[0x01, 0x02, 0x03, 0x04]);
        assert_eq!(
            &wire[8..16],
            &[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]
        );
        assert_eq!(&wire[16..], &[0xDE, 0xAD, 0xBE, 0xEF]);

        let decoded = BinaryFrame::decode(&wire).expect("decode valid frame");
        assert_eq!(decoded, frame);
    }

    #[test]
    fn binary_frame_rejects_bad_magic_and_short_header() {
        assert!(matches!(
            BinaryFrame::decode(&[0x52, 0x44, 1]),
            Err(ProtocolError::FrameTooShort { .. })
        ));
        let mut bad = vec![0u8; 16];
        bad[0] = 0x00;
        bad[1] = 0x00;
        assert!(matches!(
            BinaryFrame::decode(&bad),
            Err(ProtocolError::InvalidMagic(0, 0))
        ));
    }

    #[test]
    fn x25519_aes_gcm_frame_wrap_unwrap_roundtrip() {
        let host_kp = EphemeralKeyPair::generate();
        let client_kp = EphemeralKeyPair::generate();
        let salt = b"session-123";

        let host_cipher = host_kp
            .derive_session_cipher(&client_kp.public_key_b64(), salt)
            .expect("host cipher");
        let client_cipher = client_kp
            .derive_session_cipher(&host_kp.public_key_b64(), salt)
            .expect("client cipher");

        let inner = BinaryFrame::new(
            FrameType::VideoDelta,
            frame_flags::CODEC_MJPEG,
            42,
            1_700_000_000_000,
            b"synthetic-frame-bytes".to_vec(),
        );
        let wrapped = host_cipher
            .wrap_frame(&inner, 99, 1_700_000_000_001)
            .expect("wrap");
        assert_eq!(wrapped.frame_type, FrameType::E2eeWrapped);
        assert_eq!(wrapped.seq, 99);
        assert!(wrapped.payload.len() > 12 + 16);

        let wire = wrapped.encode();
        let decoded_outer = BinaryFrame::decode(&wire).expect("decode outer");
        let unwrapped = client_cipher
            .unwrap_frame(&decoded_outer)
            .expect("unwrap inner");
        assert_eq!(unwrapped, inner);

        // Tampering ciphertext must fail authentication.
        let mut tampered = decoded_outer.clone();
        let last = tampered.payload.len() - 1;
        tampered.payload[last] ^= 0xFF;
        assert!(matches!(
            client_cipher.unwrap_frame(&tampered),
            Err(ProtocolError::CryptoFailure)
        ));
    }

    #[test]
    fn rejects_non_contributory_x25519_public_key() {
        use base64::{engine::general_purpose::STANDARD, Engine};

        let peer_key = STANDARD.encode([0; 32]);
        assert!(matches!(
            EphemeralKeyPair::generate().derive_session_cipher(&peer_key, b"session-123"),
            Err(ProtocolError::CryptoFailure)
        ));
    }

    #[test]
    fn control_messages_match_wire_json_contract() {
        let hello_json = r#"{
            "type": "hello",
            "protocol_version": 1,
            "client_ephemeral_pub_b64": "AAAA",
            "device_id": "dev-1",
            "capabilities": { "codecs": ["h264","mjpeg"], "max_w": 1920, "max_h": 1080, "max_fps": 30 }
        }"#;
        let parsed = ControlMessage::from_json(hello_json).expect("parse hello");
        assert!(matches!(parsed, ControlMessage::Hello { protocol_version: 1, .. }));

        let ctrl = ControlMessage::Control {
            action: ControlAction::TogglePrivacy { enabled: true },
        };
        let v: serde_json::Value =
            serde_json::from_str(&ctrl.to_json().unwrap()).expect("json value");
        assert_eq!(v["type"], "control");
        assert_eq!(v["action"], "toggle_privacy");
        assert_eq!(v["enabled"], true);

        let input = ControlMessage::Input {
            seq: 7,
            event: InputEvent::TouchDrag {
                phase: TouchDragPhase::HoldDragStart,
                x: 0.5,
                y: 0.25,
                hold_ms: 320,
                fingers: 1,
                dx: 0.0,
                dy: 0.0,
            },
        };
        let iv: serde_json::Value =
            serde_json::from_str(&input.to_json().unwrap()).expect("input value");
        assert_eq!(iv["type"], "input");
        assert_eq!(iv["seq"], 7);
        assert_eq!(iv["event"]["kind"], "touch_drag");
        assert_eq!(iv["event"]["hold_ms"], 320);

        let ping = ControlMessage::Ping { ts_ms: 12345 };
        let pv: serde_json::Value = serde_json::from_str(&ping.to_json().unwrap()).unwrap();
        assert_eq!(pv["type"], "ping");
        assert_eq!(pv["ts_ms"], 12345);
    }

    #[test]
    fn ed25519_entitlement_and_relay_tickets_verify_and_reject_expired_or_tampered() {
        let signing_key = SigningKey::generate(&mut OsRng);
        let verifying_key = signing_key.verifying_key();
        let now = 1_800_000_000;

        // Valid Ultra entitlement ticket
        let claims = EntitlementClaims::for_tier(
            "tkt-1",
            "usr-1",
            "host-1",
            "hwfp-abc",
            Tier::Ultra,
            now - 10,
            now + 3600,
        );
        let signed = SignedEntitlementTicket::sign(&signing_key, &claims).expect("sign");
        let compact = signed.encode_compact();
        let decoded = SignedEntitlementTicket::decode_compact(&compact).expect("decode");
        let verified = decoded
            .verify(&verifying_key, now, Some("hwfp-abc"))
            .expect("verify");
        assert_eq!(verified.max_fps, 120);
        assert!(verified.allow_444_stylus);
        assert_eq!(verified.kvm_mode, KvmMode::Multi4Edge);

        // Hardware fingerprint mismatch rejected
        assert!(matches!(
            decoded.verify(&verifying_key, now, Some("hwfp-other")),
            Err(ProtocolError::HardwareFingerprintMismatch)
        ));

        // Expired ticket rejected
        assert!(matches!(
            decoded.verify(&verifying_key, now + 4000, Some("hwfp-abc")),
            Err(ProtocolError::TicketExpired { .. })
        ));

        // Inflated Free tier claims rejected at sign time
        let mut inflated = EntitlementClaims::for_tier(
            "tkt-2",
            "usr-1",
            "host-1",
            "hwfp-abc",
            Tier::Free,
            now,
            now + 600,
        );
        inflated.max_fps = 120;
        assert!(matches!(
            SignedEntitlementTicket::sign(&signing_key, &inflated),
            Err(ProtocolError::TierCapabilityViolation(_))
        ));

        // Relay ticket verification
        let relay_claims = RelayClaims {
            session_id: "sess-1".into(),
            user_id: "usr-1".into(),
            host_id: "host-1".into(),
            device_id: "dev-1".into(),
            role: RelayRole::Client,
            tier: Tier::Pro,
            priority: 1,
            region: "sin".into(),
            issued_at_unix: now - 5,
            expires_at_unix: now + 300,
        };
        let relay_tkt = SignedRelayTicket::sign(&signing_key, &relay_claims)
            .expect("sign relay")
            .encode_token();
        let verified_relay =
            SignedRelayTicket::decode_and_verify(&relay_tkt, &verifying_key, now)
                .expect("verify relay");
        assert_eq!(verified_relay.session_id, "sess-1");

        // Expired relay ticket rejected
        assert!(matches!(
            SignedRelayTicket::decode_and_verify(&relay_tkt, &verifying_key, now + 500),
            Err(ProtocolError::TicketExpired { .. })
        ));

        // Free tier cannot obtain relay ticket
        let mut free_relay = relay_claims.clone();
        free_relay.tier = Tier::Free;
        assert!(matches!(
            SignedRelayTicket::sign(&signing_key, &free_relay),
            Err(ProtocolError::RelayNotAllowed(_))
        ));
    }

    #[test]
    fn hmac_sha256_sign_and_verify() {
        let secret = b"super-secret-hmac";
        let body = br#"{"session_id":"sess-1"}"#;
        let sig = sign_hmac_sha256(secret, body);
        assert!(verify_hmac_sha256(secret, body, &sig));
        assert!(verify_hmac_sha256(secret, body, &format!("sha256={sig}")));
        assert!(!verify_hmac_sha256(secret, b"tampered", &sig));
    }
}
