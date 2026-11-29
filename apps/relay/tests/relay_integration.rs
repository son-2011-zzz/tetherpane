use chrono::Utc;
use ed25519_dalek::SigningKey;
use futures_util::{SinkExt, StreamExt};
use rand::rngs::OsRng;
use serde_json::Value;
use tetherpane_protocol::{
    frame_flags, sign_hmac_sha256, BinaryFrame, EphemeralKeyPair, FrameType, RelayClaims,
    RelayRole, SignedRelayTicket, Tier,
};
use tetherpane_relay::{build_router, RelayConfig, RelayState};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Message},
};

#[tokio::test]
async fn relay_forwards_opaque_e2ee_frames_and_enforces_signed_kill_session_403() {
    let signing_key = SigningKey::generate(&mut OsRng);
    let hmac_secret = b"relay-internal-hmac-secret-test".to_vec();

    let state = RelayState::new(RelayConfig {
        region: "sin-test".into(),
        ticket_verifying_key: signing_key.verifying_key(),
        internal_hmac_secret: hmac_secret.clone(),
    });
    let app = build_router(state.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind relay");
    let addr = listener.local_addr().expect("local_addr");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve relay");
    });

    let http = reqwest::Client::new();
    let base_http = format!("http://{addr}");

    // 1. GET /health
    let health: Value = http
        .get(format!("{base_http}/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(health["region"], "sin-test");

    // 2. Mint Ed25519-signed relay tickets for host and client (Premium tier, priority 2)
    let now = Utc::now().timestamp();
    let session_id = "relay-sess-42".to_string();
    let host_claims = RelayClaims {
        session_id: session_id.clone(),
        user_id: "usr-99".into(),
        host_id: "host-99".into(),
        device_id: "host-99".into(),
        role: RelayRole::Host,
        tier: Tier::Premium,
        priority: 2,
        region: "sin-test".into(),
        issued_at_unix: now - 5,
        expires_at_unix: now + 600,
    };
    let client_claims = RelayClaims {
        session_id: session_id.clone(),
        user_id: "usr-99".into(),
        host_id: "host-99".into(),
        device_id: "android-dev-77".into(),
        role: RelayRole::Client,
        tier: Tier::Premium,
        priority: 2,
        region: "sin-test".into(),
        issued_at_unix: now - 5,
        expires_at_unix: now + 600,
    };
    let host_ticket = SignedRelayTicket::sign(&signing_key, &host_claims)
        .unwrap()
        .encode_token();
    let client_ticket = SignedRelayTicket::sign(&signing_key, &client_claims)
        .unwrap()
        .encode_token();

    // Connect host and client sockets to WS /relay/v1/tunnel with X-Relay-Ticket
    let mut host_req = format!("ws://{addr}/relay/v1/tunnel")
        .into_client_request()
        .unwrap();
    host_req.headers_mut().insert(
        "X-Relay-Ticket",
        HeaderValue::from_str(&host_ticket).unwrap(),
    );
    let (mut host_ws, _) = connect_async(host_req).await.expect("connect host ws");

    let mut client_req = format!("ws://{addr}/relay/v1/tunnel")
        .into_client_request()
        .unwrap();
    client_req.headers_mut().insert(
        "X-Relay-Ticket",
        HeaderValue::from_str(&client_ticket).unwrap(),
    );
    let (mut client_ws, _) = connect_async(client_req).await.expect("connect client ws");

    // 3. Exchange X25519 E2EE wrapped binary RD frame through relay without relay holding keys
    let host_kp = EphemeralKeyPair::generate();
    let client_kp = EphemeralKeyPair::generate();
    let host_cipher = host_kp
        .derive_session_cipher(&client_kp.public_key_b64(), session_id.as_bytes())
        .unwrap();
    let client_cipher = client_kp
        .derive_session_cipher(&host_kp.public_key_b64(), session_id.as_bytes())
        .unwrap();

    let inner = BinaryFrame::new(
        FrameType::VideoKey,
        frame_flags::CODEC_H264,
        101,
        1_700_000_001_000,
        b"opaque-h264-idr-payload".to_vec(),
    );
    let wrapped = host_cipher.wrap_frame(&inner, 1, 1_700_000_001_001).unwrap();
    let wire_bytes = wrapped.encode();

    host_ws
        .send(Message::Binary(wire_bytes.clone()))
        .await
        .unwrap();

    let recv = tokio::time::timeout(Duration::from_secs(3), client_ws.next())
        .await
        .expect("client recv timeout")
        .unwrap()
        .unwrap();
    let recv_bytes = recv.into_data();
    assert_eq!(recv_bytes, wire_bytes, "relay must forward exact opaque bytes");

    let decoded_outer = BinaryFrame::decode(&recv_bytes).unwrap();
    let decrypted = client_cipher.unwrap_frame(&decoded_outer).unwrap();
    assert_eq!(decrypted, inner);

    // Client -> Host text message forwarding check
    client_ws
        .send(Message::Text(r#"{"type":"ping","ts_ms":42}"#.into()))
        .await
        .unwrap();
    let host_recv = tokio::time::timeout(Duration::from_secs(3), host_ws.next())
        .await
        .expect("host recv timeout")
        .unwrap()
        .unwrap();
    assert_eq!(
        host_recv.into_text().unwrap(),
        r#"{"type":"ping","ts_ms":42}"#
    );

    // 4. Unsigned or invalid HMAC POST /internal/v1/kill-session must fail with 401
    let kill_body = serde_json::to_vec(&serde_json::json!({
        "session_id": session_id,
        "device_id": "android-dev-77",
        "reason": "device_revoked"
    }))
    .unwrap();

    let bad_kill = http
        .post(format!("{base_http}/internal/v1/kill-session"))
        .header("X-Internal-Signature", "deadbeef")
        .header("Content-Type", "application/json")
        .body(kill_body.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(bad_kill.status(), 401);

    // 5. Valid HMAC-signed POST /internal/v1/kill-session drops active tunnels immediately
    let sig = sign_hmac_sha256(&hmac_secret, &kill_body);
    let kill_resp = http
        .post(format!("{base_http}/internal/v1/kill-session"))
        .header("X-Internal-Signature", sig)
        .header("Content-Type", "application/json")
        .body(kill_body)
        .send()
        .await
        .unwrap();
    assert_eq!(kill_resp.status(), 200);
    let kill_json: Value = kill_resp.json().await.unwrap();
    assert_eq!(kill_json["killed"], true);
    assert_eq!(kill_json["terminated_sessions"], 1);

    // Both host and client sockets close immediately
    let client_closed = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(item) = client_ws.next().await {
            if matches!(item, Ok(Message::Close(_)) | Err(_)) {
                return true;
            }
        }
        true
    })
    .await
    .expect("client close timeout");
    assert!(client_closed);

    let host_closed = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(item) = host_ws.next().await {
            if matches!(item, Ok(Message::Close(_)) | Err(_)) {
                return true;
            }
        }
        true
    })
    .await
    .expect("host close timeout");
    assert!(host_closed);

    // 6. Reconnect attempt for killed session/device returns HTTP 403
    let mut reconnect_req = format!("ws://{addr}/relay/v1/tunnel")
        .into_client_request()
        .unwrap();
    reconnect_req.headers_mut().insert(
        "X-Relay-Ticket",
        HeaderValue::from_str(&client_ticket).unwrap(),
    );
    let err = connect_async(reconnect_req)
        .await
        .expect_err("revoked relay ticket must fail");
    match err {
        tokio_tungstenite::tungstenite::Error::Http(resp) => {
            assert_eq!(resp.status(), 403);
        }
        other => panic!("expected HTTP 403 rejection, got {other:?}"),
    }
}
