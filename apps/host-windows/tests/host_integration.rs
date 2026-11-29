use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::time::Duration;
use tetherpane_host::{
    build_router,
    capture::CaptureMode,
    state::{HostConfig, HostState},
};
use tetherpane_protocol::{
    BinaryFrame, ClientCapabilities, ControlAction, ControlMessage, EntitlementClaims,
    EphemeralKeyPair, FrameType, InputEvent, MouseButton, Tier, TouchDragPhase, PROTOCOL_VERSION,
};
use tokio::net::TcpListener;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Message},
};

#[tokio::test]
async fn end_to_end_qr_pairing_e2ee_stream_input_and_instant_revocation_403() {
    let config = HostConfig {
        host_name: "TetherPane-TestHost".into(),
        bind_addr: "127.0.0.1:0".into(),
        capture_mode: CaptureMode::SyntheticOnly,
        input_dry_run: true,
        privacy_software_only: true,
        audio_synthetic_only: true,
        entitlement_verifying_key: None,
    };
    let state = HostState::new(config);
    let app = build_router(state.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    *state.bind_addr.write().unwrap() = addr.to_string();

    tokio::spawn(async move {
        axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>())
            .await.expect("serve host");
    });

    let base_http = format!("http://{addr}");
    let http = reqwest::Client::new();

    // 0. Verify embedded UI (S01-S06) serves cleanly
    let ui_resp = http.get(format!("{base_http}/")).send().await.unwrap();
    assert_eq!(ui_resp.status(), 200);
    let html = ui_resp.text().await.unwrap();
    assert!(html.contains("TetherPane Host"));
    assert!(html.contains("#0f766e"));
    assert!(html.contains("portrait-tablet"));
    assert!(html.contains("id=\"s01\"") && html.contains("id=\"s06\""));

    let expired = state.create_pairing_invite(300);
    state.invites.write().unwrap().get_mut(&expired.invite_id).unwrap().expires_at =
        chrono::Utc::now() - chrono::Duration::seconds(1);
    let rejected = http
        .post(format!("{base_http}/local/v1/pairing/redeem"))
        .json(&serde_json::json!({
            "invite_id": expired.invite_id,
            "nonce": expired.nonce,
            "device_name": "Expired invite fixture",
            "pubkey_ed25519": "expired-invite-test-key"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(rejected.status(), 410);
    assert!(state.devices.read().unwrap().is_empty());

    // 1. POST /local/v1/pairing/invite
    let invite: Value = http
        .post(format!("{base_http}/local/v1/pairing/invite"))
        .json(&serde_json::json!({ "ttl_sec": 300 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let invite_id = invite["invite_id"].as_str().unwrap().to_string();
    let nonce = invite["nonce"].as_str().unwrap().to_string();
    assert!(invite["qr_svg"].as_str().unwrap().contains("<svg"));

    // 2. POST /local/v1/pairing/redeem
    let redeem_resp = http
        .post(format!("{base_http}/local/v1/pairing/redeem"))
        .json(&serde_json::json!({
            "invite_id": invite_id,
            "nonce": nonce,
            "device_name": "Pixel-9-Test",
            "pubkey_ed25519": "client-ed25519-pub-key-sample-001"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(redeem_resp.status(), 200);
    let redeem: Value = redeem_resp.json().await.unwrap();
    let device_id = redeem["device_id"].as_str().unwrap().to_string();
    let peer_ticket = redeem["peer_ticket"].as_str().unwrap().to_string();

    // 3. Check GET /local/v1/displays & POST /local/v1/displays/virtual & privacy curtain
    let displays: Value = http
        .get(format!("{base_http}/local/v1/displays"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!displays["displays"].as_array().unwrap().is_empty());

    let vd_resp = http
        .post(format!("{base_http}/local/v1/displays/virtual"))
        .json(&serde_json::json!({
            "enabled": true,
            "width": 1920,
            "height": 1080,
            "refresh_hz": 30,
            "dpi_scale": 150
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(vd_resp.status(), 200);

    // 4K60 on Free tier must be plan-gated (403)
    let vd_gated = http
        .post(format!("{base_http}/local/v1/displays/virtual"))
        .json(&serde_json::json!({
            "enabled": true,
            "width": 3840,
            "height": 2160,
            "refresh_hz": 60,
            "dpi_scale": 200
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(vd_gated.status(), 403);

    let priv_resp: Value = http
        .post(format!("{base_http}/local/v1/privacy-curtain"))
        .json(&serde_json::json!({ "enabled": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(priv_resp["privacy_active"], true);

    // 4. Connect WS /local/v1/stream with X-Peer-Ticket header
    let mut ws_req = format!("ws://{addr}/local/v1/stream")
        .into_client_request()
        .unwrap();
    ws_req.headers_mut().insert(
        "X-Peer-Ticket",
        HeaderValue::from_str(&peer_ticket).unwrap(),
    );
    let (mut ws, _) = connect_async(ws_req).await.expect("connect ws stream");

    // 5. Perform hello/welcome handshake & X25519 key agreement
    let client_kp = EphemeralKeyPair::generate();
    let hello = ControlMessage::Hello {
        protocol_version: PROTOCOL_VERSION,
        client_ephemeral_pub_b64: client_kp.public_key_b64(),
        device_id: device_id.clone(),
        capabilities: ClientCapabilities {
            codecs: vec!["h264".into(), "mjpeg".into()],
            max_w: 1920,
            max_h: 1080,
            max_fps: 30,
            chroma_444: false,
            stylus: false,
            audio: true,
        },
    };
    ws.send(Message::Text(hello.to_json().unwrap()))
        .await
        .unwrap();

    let welcome_raw = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("welcome timeout")
        .unwrap()
        .unwrap();
    let welcome_txt = welcome_raw.into_text().unwrap();
    let welcome = ControlMessage::from_json(&welcome_txt).expect("parse welcome");
    let (host_pub_b64, session_id) = match welcome {
        ControlMessage::Welcome {
            protocol_version,
            host_ephemeral_pub_b64,
            session_id,
            negotiated,
            displays,
        } => {
            assert_eq!(protocol_version, 1);
            assert_eq!(negotiated.codec, "mjpeg");
            assert_eq!(negotiated.fps, 30);
            assert!(!displays.is_empty());
            (host_ephemeral_pub_b64, session_id)
        }
        other => panic!("expected welcome, got {other:?}"),
    };

    let client_cipher = client_kp
        .derive_session_cipher(&host_pub_b64, session_id.as_bytes())
        .expect("derive e2ee cipher");

    // 6. Receive an encrypted binary RD frame (frame_type = 4) and decrypt inner VideoKey JPEG
    let mut decrypted_video = false;
    for _ in 0..10 {
        let msg = tokio::time::timeout(Duration::from_secs(3), ws.next())
            .await
            .expect("media timeout")
            .unwrap()
            .unwrap();
        if let Message::Binary(bytes) = msg {
            let outer = BinaryFrame::decode(&bytes).expect("decode outer RD");
            assert_eq!(outer.frame_type, FrameType::E2eeWrapped);
            let inner = client_cipher
                .unwrap_frame(&outer)
                .expect("decrypt inner RD");
            if inner.frame_type == FrameType::VideoKey || inner.frame_type == FrameType::VideoDelta
            {
                // Valid JPEG starts with 0xFF 0xD8
                assert_eq!(&inner.payload[0..2], &[0xFF, 0xD8]);
                decrypted_video = true;
                break;
            }
        }
    }
    assert!(decrypted_video, "must receive and decrypt E2EE video frame");

    // 7. Send ping, mouse/touch_drag input, and control messages; verify pong & input injection
    ws.send(Message::Text(
        ControlMessage::Input {
            seq: 1,
            event: InputEvent::MouseMove {
                x: 0.5,
                y: 0.5,
                normalized: true,
                display_id: None,
            },
        }
        .to_json()
        .unwrap(),
    ))
    .await
    .unwrap();
    ws.send(Message::Text(
        ControlMessage::Input {
            seq: 2,
            event: InputEvent::MouseBtn {
                button: MouseButton::Left,
                pressed: true,
                x: None,
                y: None,
            },
        }
        .to_json()
        .unwrap(),
    ))
    .await
    .unwrap();
    ws.send(Message::Text(
        ControlMessage::Input {
            seq: 3,
            event: InputEvent::TouchDrag {
                phase: TouchDragPhase::HoldDragStart,
                x: 0.25,
                y: 0.25,
                hold_ms: 320,
                fingers: 1,
                dx: 0.0,
                dy: 0.0,
            },
        }
        .to_json()
        .unwrap(),
    ))
    .await
    .unwrap();
    let text = "Xin chào Thế giới 你好";
    ws.send(Message::Text(
        ControlMessage::Input {
            seq: 4,
            event: InputEvent::Text { text: text.into() },
        }.to_json().unwrap(),
    )).await.unwrap();
    ws.send(Message::Text(
        ControlMessage::Control {
            action: ControlAction::TogglePrivacy { enabled: false },
        }
        .to_json()
        .unwrap(),
    ))
    .await
    .unwrap();
    ws.send(Message::Text(
        ControlMessage::Ping { ts_ms: 7777 }.to_json().unwrap(),
    ))
    .await
    .unwrap();

    let got_pong = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(Ok(msg)) = ws.next().await {
            if let Message::Text(txt) = msg {
                if let Ok(ControlMessage::Pong { ts_ms: 7777 }) = ControlMessage::from_json(&txt) {
                    return true;
                }
            }
        }
        false
    })
    .await
    .expect("pong timeout");
    assert!(got_pong, "must receive pong for ping");
    assert!(
        !state.privacy.is_active(),
        "toggle_privacy control must take effect"
    );
    assert!(
        state.input.recorded_actions().len() >= 3,
        "input events must be processed by InputInjector"
    );
    assert!(state.input.recorded_actions().iter().any(|action| {
        action.kind == "text" && action.detail == format!("len={}", text.chars().count())
    }));

    // 8. DELETE /local/v1/devices/{deviceId} -> immediate disconnect + HTTP 403 on reconnect & redeem
    let del_resp: Value = http
        .delete(format!("{base_http}/local/v1/devices/{device_id}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(del_resp["revoked"], true);
    assert_eq!(del_resp["terminated_sessions"], 1);

    // Active WebSocket must close promptly
    let closed = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(item) = ws.next().await {
            if matches!(item, Ok(Message::Close(_)) | Err(_)) {
                return true;
            }
        }
        true
    })
    .await
    .expect("ws close timeout");
    assert!(closed);

    // Reconnecting WS with revoked peer_ticket must return HTTP 403
    let mut ws_req2 = format!("ws://{addr}/local/v1/stream")
        .into_client_request()
        .unwrap();
    ws_req2.headers_mut().insert(
        "X-Peer-Ticket",
        HeaderValue::from_str(&peer_ticket).unwrap(),
    );
    let err = connect_async(ws_req2)
        .await
        .expect_err("revoked ticket must fail handshake");
    match err {
        tokio_tungstenite::tungstenite::Error::Http(resp) => {
            assert_eq!(resp.status(), 403);
        }
        other => panic!("expected HTTP 403 rejection, got {other:?}"),
    }

    // Re-redeeming a new invite with the revoked device's public key must also return HTTP 403
    let invite2: Value = http
        .post(format!("{base_http}/local/v1/pairing/invite"))
        .json(&serde_json::json!({ "ttl_sec": 300 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let redeem2 = http
        .post(format!("{base_http}/local/v1/pairing/redeem"))
        .json(&serde_json::json!({
            "invite_id": invite2["invite_id"],
            "nonce": invite2["nonce"],
            "device_name": "Pixel-9-Test",
            "pubkey_ed25519": "client-ed25519-pub-key-sample-001"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(redeem2.status(), 403);
}

#[tokio::test]
async fn virtual_display_presets_and_ws_disconnect_topology_rollback() {
    let config = HostConfig {
        host_name: "TetherPane-PresetRollbackHost".into(),
        bind_addr: "127.0.0.1:0".into(),
        capture_mode: CaptureMode::SyntheticOnly,
        input_dry_run: true,
        privacy_software_only: true,
        audio_synthetic_only: true,
        entitlement_verifying_key: None,
    };
    let state = HostState::new(config);
    // Elevate test host entitlement to Ultra so all 4 presets can be exercised over HTTP.
    let now = chrono::Utc::now().timestamp();
    *state.entitlement.write().unwrap() = EntitlementClaims::for_tier(
        "tkt-ultra",
        "usr-test",
        &state.host_id,
        &state.hardware_fp_hash,
        Tier::Ultra,
        now - 10,
        now + 3600,
    );
    let initial_active = state.active_display_id.read().unwrap().clone();

    let app = build_router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    *state.bind_addr.write().unwrap() = addr.to_string();

    tokio::spawn(async move {
        axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>())
            .await.expect("serve host");
    });

    let base_http = format!("http://{addr}");
    let http = reqwest::Client::new();

    // 1. Verify GET /local/v1/displays advertises all 4 presets.
    let inv: Value = http
        .get(format!("{base_http}/local/v1/displays"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let presets = inv["presets"].as_array().expect("presets array");
    let preset_ids: Vec<&str> = presets.iter().filter_map(|p| p["id"].as_str()).collect();
    assert_eq!(preset_ids, vec!["1080p", "2K", "4K", "portrait-tablet"]);

    // 2. Exercise all 4 presets over POST /local/v1/displays/virtual.
    for (preset, exp_w, exp_h) in [
        ("1080p", 1920u64, 1080u64),
        ("2K", 2560, 1440),
        ("4K", 3840, 2160),
        ("portrait-tablet", 1600, 2560),
    ] {
        let resp = http
            .post(format!("{base_http}/local/v1/displays/virtual"))
            .json(&serde_json::json!({ "enabled": true, "preset": preset }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 200, "preset {preset} must succeed");
        let body: Value = resp.json().await.unwrap();
        assert_eq!(body["profile"]["preset"], preset);
        assert_eq!(body["profile"]["width"], exp_w);
        assert_eq!(body["profile"]["height"], exp_h);
    }

    // Unknown preset returns HTTP 400.
    let bad_preset = http
        .post(format!("{base_http}/local/v1/displays/virtual"))
        .json(&serde_json::json!({ "enabled": true, "preset": "invalid-mode" }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_preset.status(), 400);

    // Disable the profile before connecting. Rollback must retain this exact baseline.
    let disabled = http
        .post(format!("{base_http}/local/v1/displays/virtual"))
        .json(&serde_json::json!({ "enabled": false }))
        .send()
        .await
        .unwrap();
    assert_eq!(disabled.status(), 200);
    let baseline = state.virtual_display.read().unwrap().clone();
    assert!(!baseline.as_ref().unwrap().enabled);

    // 3. Pair device & connect WS /local/v1/stream; enable virtual display + switch monitor during stream.
    let invite: Value = http
        .post(format!("{base_http}/local/v1/pairing/invite"))
        .json(&serde_json::json!({ "ttl_sec": 300 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let redeem: Value = http
        .post(format!("{base_http}/local/v1/pairing/redeem"))
        .json(&serde_json::json!({
            "invite_id": invite["invite_id"],
            "nonce": invite["nonce"],
            "device_name": "Tablet-Rollback-Test",
            "pubkey_ed25519": "client-ed25519-pub-key-rollback-002"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    let device_id = redeem["device_id"].as_str().unwrap().to_string();
    let peer_ticket = redeem["peer_ticket"].as_str().unwrap().to_string();

    let mut ws_req = format!("ws://{addr}/local/v1/stream")
        .into_client_request()
        .unwrap();
    ws_req.headers_mut().insert(
        "X-Peer-Ticket",
        HeaderValue::from_str(&peer_ticket).unwrap(),
    );
    let (mut ws, _) = connect_async(ws_req).await.expect("connect ws");

    let client_kp = EphemeralKeyPair::generate();
    let hello = ControlMessage::Hello {
        protocol_version: PROTOCOL_VERSION,
        client_ephemeral_pub_b64: client_kp.public_key_b64(),
        device_id,
        capabilities: ClientCapabilities {
            codecs: vec!["mjpeg".into()],
            max_w: 1920,
            max_h: 1080,
            max_fps: 30,
            chroma_444: false,
            stylus: false,
            audio: false,
        },
    };
    ws.send(Message::Text(hello.to_json().unwrap()))
        .await
        .unwrap();
    let _welcome = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("welcome timeout")
        .unwrap()
        .unwrap();

    // Mutate virtual display & switch active display inside live stream.
    ws.send(Message::Text(
        ControlMessage::Control {
            action: ControlAction::VirtualDisplay {
                enabled: true,
                width: 2560,
                height: 1440,
                refresh_hz: 60,
                dpi_scale: 150,
            },
        }
        .to_json()
        .unwrap(),
    ))
    .await
    .unwrap();
    ws.send(Message::Text(
        ControlMessage::Control {
            action: ControlAction::SwitchMonitor {
                display_id: "vdd-1".into(),
            },
        }
        .to_json()
        .unwrap(),
    ))
    .await
    .unwrap();
    ws.send(Message::Text(
        ControlMessage::Ping { ts_ms: 9001 }.to_json().unwrap(),
    ))
    .await
    .unwrap();

    let got_pong = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(Ok(msg)) = ws.next().await {
            if let Message::Text(txt) = msg {
                if let Ok(ControlMessage::Pong { ts_ms: 9001 }) = ControlMessage::from_json(&txt) {
                    return true;
                }
            }
        }
        false
    })
    .await
    .expect("pong timeout");
    assert!(got_pong);
    assert_eq!(*state.active_display_id.read().unwrap(), "vdd-1");

    // 4. Abruptly close client connection -> host guard must roll back to initial physical topology.
    let _ = ws.close(None).await;
    drop(ws);

    let mut rolled_back = false;
    for _ in 0..40 {
        if *state.virtual_display.read().unwrap() == baseline
            && *state.active_display_id.read().unwrap() == initial_active
        {
            rolled_back = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        rolled_back,
        "host must automatically roll back display topology on WS disconnect"
    );
}

async fn start_test_host(state: &std::sync::Arc<HostState>) -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    *state.bind_addr.write().unwrap() = addr.to_string();
    let app = build_router(state.clone());
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    addr
}

#[tokio::test]
async fn outbound_host_relay_stream_rolls_back_when_revoked() {
    use tetherpane_protocol::{sign_hmac_sha256, RelayClaims, RelayRole, SignedRelayTicket};
    use tetherpane_relay::{RelayConfig, RelayState};

    let state = HostState::new(HostConfig {
        capture_mode: CaptureMode::SyntheticOnly,
        input_dry_run: true,
        privacy_software_only: true,
        audio_synthetic_only: true,
        ..HostConfig::default()
    });
    let now = chrono::Utc::now().timestamp();
    *state.entitlement.write().unwrap() = EntitlementClaims::for_tier(
        "test-entitlement",
        "relay-user",
        &state.host_id,
        &state.hardware_fp_hash,
        Tier::Ultra,
        now - 1,
        now + 60,
    );
    let host_addr = start_test_host(&state).await;
    let baseline = state.all_displays();

    let relay_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let relay_addr = relay_listener.local_addr().unwrap();
    let signing_key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
    let relay_secret = b"local-test-relay-signature-secret";
    let relay = tetherpane_relay::build_router(RelayState::new(RelayConfig {
        region: "test".into(),
        ticket_verifying_key: signing_key.verifying_key(),
        internal_hmac_secret: relay_secret.to_vec(),
    }));
    tokio::spawn(async move { axum::serve(relay_listener, relay).await.unwrap() });

    let relay_url = format!("ws://{relay_addr}/relay/v1/tunnel");
    let mut claims = RelayClaims {
        session_id: "test-cloud-stream".into(),
        user_id: "relay-user".into(),
        host_id: state.host_id.clone(),
        device_id: state.host_id.clone(),
        role: RelayRole::Host,
        tier: Tier::Ultra,
        priority: 3,
        region: "test".into(),
        issued_at_unix: now - 1,
        expires_at_unix: now + 60,
    };
    let host_ticket = SignedRelayTicket::sign(&signing_key, &claims)
        .unwrap()
        .encode_token();
    claims.device_id = "remote-android-tablet".into();
    claims.role = RelayRole::Client;
    let client_ticket = SignedRelayTicket::sign(&signing_key, &claims)
        .unwrap()
        .encode_token();

    let http = reqwest::Client::new();
    let admin_url = format!("http://{host_addr}/local/v1");
    let attach_url = format!("{admin_url}/relay/attach");
    let status_url = format!("{admin_url}/relay/status");
    let attach_body = serde_json::json!({ "relay_url": relay_url, "relay_ticket": host_ticket });
    let response = http
        .post(&attach_url)
        .header("Origin", "https://remote.invalid")
        .json(&attach_body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    let response = http
        .post(&attach_url)
        .json(&attach_body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 202);
    let status: Value = response.json().await.unwrap();
    assert_eq!(status["session_id"], claims.session_id);
    assert!(status.get("relay_ticket").is_none());

    let client_request = || {
        let mut req = relay_url.as_str().into_client_request().unwrap();
        req.headers_mut().insert(
            "X-Relay-Ticket",
            HeaderValue::from_str(&client_ticket).unwrap(),
        );
        req
    };
    let (mut ws, _) = connect_async(client_request()).await.unwrap();
    let ephemeral = EphemeralKeyPair::generate();
    let hello = ControlMessage::Hello {
        protocol_version: PROTOCOL_VERSION,
        client_ephemeral_pub_b64: ephemeral.public_key_b64(),
        device_id: claims.device_id.clone(),
        capabilities: ClientCapabilities {
            codecs: vec!["mjpeg".into()],
            max_w: 320,
            max_h: 180,
            max_fps: 20,
            chroma_444: false,
            stylus: false,
            audio: true,
        },
    };
    ws.send(Message::Text(hello.to_json().unwrap()))
        .await
        .unwrap();

    let watchdog = Duration::from_secs(5);
    let welcome = tokio::time::timeout(watchdog, ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let ControlMessage::Welcome {
        host_ephemeral_pub_b64,
        session_id,
        negotiated,
        ..
    } = ControlMessage::from_json(welcome.to_text().unwrap()).unwrap()
    else {
        panic!("expected host welcome")
    };
    assert_eq!(session_id, claims.session_id);
    assert_eq!(negotiated.codec, "mjpeg");
    let cipher = ephemeral
        .derive_session_cipher(&host_ephemeral_pub_b64, session_id.as_bytes())
        .unwrap();

    tokio::time::timeout(watchdog, async {
        let (mut video, mut audio) = (false, false);
        while !(video && audio) {
            let message = ws.next().await.unwrap().unwrap();
            let outer = BinaryFrame::decode(&message.into_data()).unwrap();
            assert_eq!(outer.frame_type, FrameType::E2eeWrapped);
            let frame = cipher.unwrap_frame(&outer).unwrap();
            match frame.frame_type {
                FrameType::VideoKey => {
                    assert!(frame.payload.starts_with(&[0xff, 0xd8]));
                    video = true;
                }
                FrameType::Audio => {
                    assert!(!frame.payload.is_empty());
                    audio = true;
                }
                _ => {}
            }
        }
    })
    .await
    .expect("encrypted live video and audio");

    let text = "Xin chào Thế giới 你好";
    for message in [
        ControlMessage::Input {
            seq: 1,
            event: InputEvent::Text { text: text.into() },
        },
        ControlMessage::Control {
            action: ControlAction::TogglePrivacy { enabled: true },
        },
        ControlMessage::Control {
            action: ControlAction::VirtualDisplay {
                enabled: true,
                width: 1600,
                height: 2560,
                refresh_hz: 60,
                dpi_scale: 200,
            },
        },
        ControlMessage::Control {
            action: ControlAction::SwitchMonitor {
                display_id: "vdd-1".into(),
            },
        },
        ControlMessage::Ping { ts_ms: 531 },
    ] {
        ws.send(Message::Text(message.to_json().unwrap()))
            .await
            .unwrap();
    }
    tokio::time::timeout(watchdog, async {
        loop {
            if let Message::Text(text) = ws.next().await.unwrap().unwrap() {
                assert_eq!(
                    ControlMessage::from_json(&text).unwrap(),
                    ControlMessage::Pong { ts_ms: 531 }
                );
                break;
            }
        }
    })
    .await
    .expect("relay control messages handled");
    assert!(state
        .input
        .recorded_actions()
        .iter()
        .any(|action| action.kind == "text"
            && action.detail == format!("len={}", text.chars().count())));
    assert!(state.privacy.is_active());
    assert_eq!(state.active_display_id.read().unwrap().as_str(), "vdd-1");
    let profile = state.virtual_display.read().unwrap().clone().unwrap();
    assert_eq!(profile.preset.as_deref(), Some("portrait-tablet"));
    assert_eq!((profile.width, profile.height), (1600, 2560));

    let raw =
        serde_json::to_vec(&serde_json::json!({ "session_ids": [&claims.session_id] })).unwrap();
    let killed: Value = http
        .post(format!("http://{relay_addr}/internal/v1/kill-session"))
        .header("X-Internal-Signature", sign_hmac_sha256(relay_secret, &raw))
        .body(raw)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(killed["terminated_sessions"], 1);
    tokio::time::timeout(watchdog, async {
        loop {
            if let Message::Close(Some(frame)) = ws.next().await.unwrap().unwrap() {
                assert_eq!(frame.reason, "revoked");
                ws.flush()
                    .await
                    .expect("flush client close acknowledgement");
                assert!(
                    ws.next().await.is_none(),
                    "relay should finish the close handshake"
                );
                break;
            }
        }
    })
    .await
    .expect("signed kill closes the Android peer");

    let health: Value = http
        .get(format!("http://{relay_addr}/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["active_sessions"], 0);

    let stopped = tokio::time::timeout(watchdog, async {
        loop {
            let status: Value = http
                .get(&status_url)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if status["attached"] == false {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("signed kill closes the Host attachment");
    assert_eq!(stopped["last_close_reason"], "revoked");
    assert!(stopped["last_error"].is_null());
    assert!(stopped["frames_forwarded"].as_u64().unwrap() >= 2);
    assert!(state.active_sessions.lock().unwrap().is_empty());
    assert!(state.virtual_display.read().unwrap().is_none());
    assert_eq!(state.all_displays(), baseline);
    assert_eq!(
        state
            .topology_rollbacks_count
            .load(std::sync::atomic::Ordering::Relaxed),
        1
    );

    let error = connect_async(client_request())
        .await
        .expect_err("revoked session must refuse reconnect");
    assert!(
        matches!(error, tokio_tungstenite::tungstenite::Error::Http(response) if response.status() == 403)
    );

    let detached: Value = http
        .post(format!("{admin_url}/relay/detach"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(detached["attached"], false);
    assert_eq!(detached["last_close_reason"], "revoked");

    // A fresh ticket can start a new stream after revocation. Explicit detach
    // must wait for its display guard to restore the baseline.
    claims.session_id = "test-explicit-detach".into();
    let new_client = SignedRelayTicket::sign(&signing_key, &claims)
        .unwrap()
        .encode_token();
    claims.role = RelayRole::Host;
    claims.device_id.clone_from(&state.host_id);
    let new_host = SignedRelayTicket::sign(&signing_key, &claims)
        .unwrap()
        .encode_token();
    let response = http
        .post(&attach_url)
        .json(&serde_json::json!({ "relay_url": relay_url, "relay_ticket": new_host }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 202);
    let mut request = relay_url.as_str().into_client_request().unwrap();
    request.headers_mut().insert(
        "X-Relay-Ticket",
        HeaderValue::from_str(&new_client).unwrap(),
    );
    let (mut ws, _) = connect_async(request).await.unwrap();
    ws.send(Message::Text(hello.to_json().unwrap()))
        .await
        .unwrap();
    let welcome = tokio::time::timeout(watchdog, ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(matches!(
        ControlMessage::from_json(welcome.to_text().unwrap()).unwrap(),
        ControlMessage::Welcome { session_id, .. } if session_id == claims.session_id
    ));
    http.post(format!("{admin_url}/displays/virtual"))
        .json(&serde_json::json!({ "enabled": true, "preset": "portrait-tablet" }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert!(state.virtual_display.read().unwrap().is_some());
    let detached: Value = http
        .post(format!("{admin_url}/relay/detach"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(detached["attached"], false);
    assert_eq!(detached["last_close_reason"], "detached");
    assert_eq!(state.all_displays(), baseline);
    assert!(state.active_sessions.lock().unwrap().is_empty());
}

#[tokio::test]
async fn udp_discovery_responds_with_host_http_port() {
    let state = HostState::new(HostConfig::default());
    let host_addr = start_test_host(&state).await;
    let bind_addr = state
        .discovery
        .start(
            "127.0.0.1:0".parse().unwrap(),
            host_addr.port(),
            &state.host_id,
            &state.host_name,
        )
        .await
        .unwrap();
    let probe = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    probe
        .send_to(b"TETHERPANE_DISCOVER_V1-invalid", bind_addr)
        .await
        .unwrap();
    probe
        .send_to(b"TETHERPANE_DISCOVER_V1", bind_addr)
        .await
        .unwrap();
    let mut response = [0; 2048];
    let (size, source) =
        tokio::time::timeout(Duration::from_secs(5), probe.recv_from(&mut response))
            .await
            .unwrap()
            .unwrap();
    assert_eq!(source, bind_addr);
    assert_eq!(
        serde_json::from_slice::<Value>(&response[..size]).unwrap(),
        serde_json::json!({
            "service": "_tetherpane._tcp.local",
            "host_id": state.host_id,
            "host_name": state.host_name,
            "port": host_addr.port(),
            "protocol_version": 1,
        })
    );
    let url = format!("http://{host_addr}/local/v1/discovery");
    let stats: Value = reqwest::Client::new()
        .get(url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(stats["bind_addr"], bind_addr.to_string());
    assert_eq!(stats["packets_received"], 2);
    assert_eq!(stats["replies_sent"], 1);
}
