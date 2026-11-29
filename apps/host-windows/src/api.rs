use axum::{
    body::{self, Body},
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, Request, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use qrcode::{render::svg, QrCode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tetherpane_protocol::{
    frame_flags, BinaryFrame, ControlAction, ControlMessage, EphemeralKeyPair, FrameType,
    NegotiatedStream, PROTOCOL_VERSION,
};
use tokio::sync::watch;
use uuid::Uuid;

use crate::{
    audio::spawn_audio_capture,
    capture::CaptureEngine,
    discovery::DiscoveryStatus,
    displays::{
        detect_vdd_readiness, virtual_display_presets, DisplayBounds, DisplayInventory,
        VirtualDisplayRequest, VirtualDisplayResponse,
    },
    kvm::{KvmPeerLink, MAX_CLIPBOARD_BYTES},
    relay_client::{self, AttachRequest, RelayStatus},
    state::{
        fingerprint_pubkey, ActiveSessionHandle, ActiveSessionSummary, DeviceStatus,
        DisplayTopologyGuard, HostSettings, HostState, PairedDeviceRecord,
    },
};

#[derive(Debug, Deserialize, Default)]
pub struct PairingInviteRequest {
    #[serde(default = "default_ttl")]
    pub ttl_sec: i64,
}

fn default_ttl() -> i64 {
    300
}

#[derive(Debug, Serialize)]
pub struct PairingInviteResponse {
    pub invite_id: String,
    pub nonce: String,
    pub host_id: String,
    pub host_name: String,
    pub host_ephemeral_pub_b64: String,
    pub lan_addrs: Vec<String>,
    pub qr_payload: String,
    pub qr_svg: String,
    pub expires_at: String,
}

/// `POST /local/v1/pairing/invite`
pub async fn create_pairing_invite(
    State(state): State<Arc<HostState>>,
    body: Option<Json<PairingInviteRequest>>,
) -> impl IntoResponse {
    let ttl = body.map(|b| b.ttl_sec).unwrap_or(300);
    let invite = state.create_pairing_invite(ttl);

    let qr_obj = json!({
        "v": PROTOCOL_VERSION,
        "app": "TetherPane",
        "invite_id": invite.invite_id,
        "nonce": invite.nonce,
        "host_id": state.host_id,
        "host_name": state.host_name,
        "host_ephemeral_pub_b64": invite.host_ephemeral_pub_b64,
        "lan_addrs": invite.lan_addrs,
        "expires_at": invite.expires_at.to_rfc3339(),
    });
    let qr_payload = qr_obj.to_string();
    let qr_svg = QrCode::new(qr_payload.as_bytes())
        .map(|code| {
            code.render::<svg::Color>()
                .min_dimensions(220, 220)
                .quiet_zone(true)
                .dark_color(svg::Color("#0f172a"))
                .light_color(svg::Color("#ffffff"))
                .build()
        })
        .unwrap_or_default();

    (
        StatusCode::OK,
        Json(PairingInviteResponse {
            invite_id: invite.invite_id,
            nonce: invite.nonce,
            host_id: state.host_id.clone(),
            host_name: state.host_name.clone(),
            host_ephemeral_pub_b64: invite.host_ephemeral_pub_b64,
            lan_addrs: invite.lan_addrs,
            qr_payload,
            qr_svg,
            expires_at: invite.expires_at.to_rfc3339(),
        }),
    )
}

#[derive(Debug, Deserialize)]
pub struct PairingRedeemRequest {
    pub invite_id: String,
    pub nonce: String,
    pub device_name: String,
    pub pubkey_ed25519: String,
    #[serde(default = "default_platform")]
    pub platform: String,
}

fn default_platform() -> String {
    "android".to_string()
}

#[derive(Debug, Serialize)]
pub struct PairingRedeemResponse {
    pub host_id: String,
    pub device_id: String,
    pub peer_ticket: String,
    pub session_token: String,
    pub host_pubkey: String,
    pub public_key_fp: String,
}

/// `POST /local/v1/pairing/redeem`
pub async fn redeem_pairing_invite(
    State(state): State<Arc<HostState>>,
    Json(req): Json<PairingRedeemRequest>,
) -> impl IntoResponse {
    if req.pubkey_ed25519.trim().is_empty() || req.device_name.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "device_name and pubkey_ed25519 are required" })),
        )
            .into_response();
    }

    let pub_fp = fingerprint_pubkey(&req.pubkey_ed25519);

    // Reject previously revoked devices with HTTP 403.
    {
        let devices = state.devices.read().unwrap();
        if let Some(existing) = devices.values().find(|d| d.public_key_fp == pub_fp) {
            if existing.status == DeviceStatus::Revoked {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "error": "device_revoked",
                        "message": "This device has been revoked and cannot redeem pairing invites."
                    })),
                )
                    .into_response();
            }
        }
    }

    // Validate invite existence, nonce, expiry, and single-use flag.
    {
        let mut invites = state.invites.write().unwrap();
        let Some(inv) = invites.get_mut(&req.invite_id) else {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "invite_not_found" })),
            )
                .into_response();
        };
        if inv.consumed {
            return (
                StatusCode::GONE,
                Json(json!({ "error": "invite_already_used" })),
            )
                .into_response();
        }
        if Utc::now() >= inv.expires_at {
            return (StatusCode::GONE, Json(json!({ "error": "invite_expired" }))).into_response();
        }
        if inv.nonce != req.nonce {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "invalid_nonce" })),
            )
                .into_response();
        }
        inv.consumed = true;
    }

    let now = Utc::now();
    let device_lock_default =
        state.settings.read().unwrap().device_lock_default && state.tier_caps().allow_device_lock;

    let device_id = {
        let mut devices = state.devices.write().unwrap();
        if let Some(existing) = devices.values_mut().find(|d| d.public_key_fp == pub_fp) {
            existing.device_name = req.device_name.clone();
            existing.last_seen_at = Some(now);
            existing.device_id.clone()
        } else {
            let new_id = format!("dev-{}", Uuid::new_v4().simple());
            devices.insert(
                new_id.clone(),
                PairedDeviceRecord {
                    device_id: new_id.clone(),
                    device_name: req.device_name.clone(),
                    platform: req.platform.clone(),
                    public_key_fp: pub_fp.clone(),
                    device_lock_enforced: device_lock_default,
                    status: DeviceStatus::Active,
                    paired_at: now,
                    revoked_at: None,
                    last_seen_at: Some(now),
                },
            );
            new_id
        }
    };

    let Ok(peer_ticket) = state.issue_peer_ticket(&device_id, &pub_fp) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "ticket_signing_failed" })),
        )
            .into_response();
    };

    (
        StatusCode::OK,
        Json(PairingRedeemResponse {
            host_id: state.host_id.clone(),
            device_id,
            session_token: peer_ticket.clone(),
            peer_ticket,
            host_pubkey: state.host_pubkey_b64(),
            public_key_fp: pub_fp,
        }),
    )
        .into_response()
}

/// `GET /local/v1/devices`
pub async fn list_devices(State(state): State<Arc<HostState>>) -> impl IntoResponse {
    let mut devices: Vec<PairedDeviceRecord> =
        state.devices.read().unwrap().values().cloned().collect();
    devices.sort_by(|a, b| b.paired_at.cmp(&a.paired_at));
    Json(json!({
        "devices": devices,
        "allow_device_lock": state.tier_caps().allow_device_lock
    }))
}

/// `DELETE /local/v1/devices/:deviceId`
pub async fn revoke_device(
    State(state): State<Arc<HostState>>,
    Path(device_id): Path<String>,
) -> impl IntoResponse {
    match state.revoke_device(&device_id) {
        Ok(terminated_sessions) => (
            StatusCode::OK,
            Json(json!({
                "revoked": true,
                "device_id": device_id,
                "terminated_sessions": terminated_sessions
            })),
        )
            .into_response(),
        Err(msg) => (StatusCode::NOT_FOUND, Json(json!({ "error": msg }))).into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct ToggleLockRequest {
    pub enabled: bool,
}

/// `POST /local/v1/devices/:deviceId/lock`
pub async fn toggle_device_lock(
    State(state): State<Arc<HostState>>,
    Path(device_id): Path<String>,
    Json(req): Json<ToggleLockRequest>,
) -> impl IntoResponse {
    if req.enabled && !state.tier_caps().allow_device_lock {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "plan_gated",
                "message": "Hardware-bound Device Lock requires Premium or Ultra tier."
            })),
        )
            .into_response();
    }
    let mut devices = state.devices.write().unwrap();
    let Some(dev) = devices.get_mut(&device_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "device_not_found" })),
        )
            .into_response();
    };
    dev.device_lock_enforced = req.enabled;
    (StatusCode::OK, Json(json!({ "device": dev.clone() }))).into_response()
}

/// `GET /local/v1/displays`
pub async fn get_displays(State(state): State<Arc<HostState>>) -> impl IntoResponse {
    let (vdd_ready, vdd_driver_note) = detect_vdd_readiness();
    let displays = state.all_displays();
    let active_display_id = state.active_display_id.read().unwrap().clone();
    let rollback_guard_armed = state.rollback_guard_armed();
    let topology_rollbacks = state.topology_rollbacks_count.load(Ordering::Relaxed);
    Json(DisplayInventory {
        displays,
        active_display_id,
        vdd_ready,
        vdd_driver_note,
        max_tier_caps: state.tier_caps(),
        presets: virtual_display_presets(),
        rollback_guard_armed,
        topology_rollbacks,
    })
}

/// `POST /local/v1/displays/virtual`
pub async fn configure_virtual_display(
    State(state): State<Arc<HostState>>,
    Json(req): Json<VirtualDisplayRequest>,
) -> impl IntoResponse {
    match state.configure_virtual_display_request(&req) {
        Ok((profile, vdd_ready)) => {
            let active_bounds = if profile.enabled {
                Some(DisplayBounds {
                    x: profile.x,
                    y: profile.y,
                    width: profile.width,
                    height: profile.height,
                    dpi_scale: profile.dpi_scale,
                })
            } else {
                None
            };
            (
                StatusCode::OK,
                Json(VirtualDisplayResponse {
                    display_id: profile.id.clone(),
                    active_bounds,
                    profile,
                    vdd_ready,
                }),
            )
                .into_response()
        }
        Err((code, message)) => {
            let err_code = if code == 400 {
                "invalid_preset"
            } else {
                "plan_gated"
            };
            (
                StatusCode::from_u16(code).unwrap_or(StatusCode::FORBIDDEN),
                Json(json!({ "error": err_code, "message": message })),
            )
                .into_response()
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct SwitchDisplayRequest {
    pub display_id: String,
}

/// `POST /local/v1/displays/active`
pub async fn switch_active_display(
    State(state): State<Arc<HostState>>,
    Json(req): Json<SwitchDisplayRequest>,
) -> impl IntoResponse {
    match state.switch_active_display(&req.display_id) {
        Ok(display) => (StatusCode::OK, Json(json!({ "active_display": display }))).into_response(),
        Err(msg) => (StatusCode::NOT_FOUND, Json(json!({ "error": msg }))).into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct PrivacyCurtainRequest {
    pub enabled: bool,
}

/// `POST /local/v1/privacy-curtain`
pub async fn set_privacy_curtain(
    State(state): State<Arc<HostState>>,
    Json(req): Json<PrivacyCurtainRequest>,
) -> impl IntoResponse {
    let status = state.privacy.set_enabled(req.enabled);
    (StatusCode::OK, Json(status))
}

/// `GET /local/v1/status`
pub async fn get_status(State(state): State<Arc<HostState>>) -> impl IntoResponse {
    let sessions: Vec<ActiveSessionSummary> = state
        .active_sessions
        .lock()
        .unwrap()
        .values()
        .map(|h| h.summary.clone())
        .collect();
    let devices_count = state
        .devices
        .read()
        .unwrap()
        .values()
        .filter(|d| d.status == DeviceStatus::Active)
        .count();
    let (vdd_ready, vdd_note) = detect_vdd_readiness();
    let settings = state.settings.read().unwrap().clone();
    let ent = state.entitlement.read().unwrap().clone();

    Json(json!({
        "service": "TetherPane Host",
        "host_id": state.host_id,
        "host_name": state.host_name,
        "hardware_fp_hash": state.hardware_fp_hash,
        "bind_addr": state.bind_addr.read().unwrap().clone(),
        "online": true,
        "transport_mode": settings.transport_mode,
        "privacy_active": state.privacy.is_active(),
        "active_sessions": sessions,
        "paired_devices_count": devices_count,
        "displays_count": state.all_displays().len(),
        "vdd_ready": vdd_ready,
        "vdd_note": vdd_note,
        "tier": ent.tier.as_str(),
        "tier_caps": state.tier_caps(),
        "entitlement_expires_at": ent.expires_at_unix,
        "telemetry": {
            "frames_sent": state.frames_sent.load(Ordering::Relaxed),
            "bytes_sent": state.bytes_sent.load(Ordering::Relaxed),
            "current_fps": state.current_fps.load(Ordering::Relaxed),
        },
        "capabilities": {
            "dxgi_capture": cfg!(windows),
            "wasapi_loopback": cfg!(windows),
            "win32_send_input": cfg!(windows),
            "mjpeg_encoder": true,
            "e2ee_x25519_aes256gcm": true,
        },
        "settings": settings,
    }))
}

/// `POST /local/v1/sessions/:sessionId/disconnect`
pub async fn disconnect_session(
    State(state): State<Arc<HostState>>,
    Path(session_id): Path<String>,
) -> impl IntoResponse {
    if state.disconnect_session(&session_id) {
        (
            StatusCode::OK,
            Json(json!({ "disconnected": true, "session_id": session_id })),
        )
            .into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "session_not_found" })),
        )
            .into_response()
    }
}

/// `GET /local/v1/kvm`
pub async fn get_kvm(State(state): State<Arc<HostState>>) -> impl IntoResponse {
    let kvm = state.kvm.read().unwrap();
    Json(json!({
        "mesh": kvm.snapshot(),
        "clipboard_max_bytes": MAX_CLIPBOARD_BYTES,
        "clipboard_has_entry": kvm.get_clipboard().is_some(),
        "allowed_kvm_mode": state.tier_caps().kvm_mode,
    }))
}

#[derive(Debug, Deserialize)]
pub struct UpdateKvmRequest {
    pub enabled: bool,
    pub clipboard_sync_enabled: bool,
    #[serde(default)]
    pub peers: Vec<KvmPeerLink>,
}

/// `PUT /local/v1/kvm`
pub async fn update_kvm(
    State(state): State<Arc<HostState>>,
    Json(req): Json<UpdateKvmRequest>,
) -> impl IntoResponse {
    let allowed_mode = state.tier_caps().kvm_mode;
    let mut kvm = state.kvm.write().unwrap();
    match kvm.update_mesh(
        req.enabled,
        req.clipboard_sync_enabled,
        req.peers,
        allowed_mode,
    ) {
        Ok(mesh) => (StatusCode::OK, Json(json!({ "mesh": mesh }))).into_response(),
        Err(msg) => (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "kvm_policy", "message": msg })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct SetClipboardRequest {
    pub mime: String,
    pub data_b64: String,
}

/// `POST /local/v1/kvm/clipboard`
pub async fn set_kvm_clipboard(
    State(state): State<Arc<HostState>>,
    Json(req): Json<SetClipboardRequest>,
) -> impl IntoResponse {
    let mut kvm = state.kvm.write().unwrap();
    match kvm.set_clipboard(req.mime, req.data_b64) {
        Ok(entry) => (StatusCode::OK, Json(json!({ "clipboard": entry }))).into_response(),
        Err(msg) => (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({ "error": "clipboard_rejected", "message": msg })),
        )
            .into_response(),
    }
}

/// `GET /local/v1/kvm/clipboard`
pub async fn get_kvm_clipboard(State(state): State<Arc<HostState>>) -> impl IntoResponse {
    let kvm = state.kvm.read().unwrap();
    Json(json!({
        "clipboard": kvm.get_clipboard(),
        "max_bytes": MAX_CLIPBOARD_BYTES
    }))
}

/// `DELETE /local/v1/kvm/clipboard`
pub async fn clear_kvm_clipboard(State(state): State<Arc<HostState>>) -> impl IntoResponse {
    state.kvm.write().unwrap().clear_clipboard();
    Json(json!({ "cleared": true }))
}

/// `GET /local/v1/settings`
pub async fn get_settings(State(state): State<Arc<HostState>>) -> impl IntoResponse {
    Json(state.settings.read().unwrap().clone())
}

/// `PUT /local/v1/settings`
pub async fn update_settings(
    State(state): State<Arc<HostState>>,
    Json(updated): Json<HostSettings>,
) -> impl IntoResponse {
    *state.settings.write().unwrap() = updated.clone();
    if updated.default_privacy_blanking && !state.privacy.is_active() {
        let _ = state.privacy.set_enabled(true);
    }
    Json(updated)
}

#[derive(Debug, Deserialize)]
pub struct InstallEntitlementRequest {
    pub entitlement_ticket: String,
}

/// `POST /local/v1/entitlement`
pub async fn install_entitlement(
    State(state): State<Arc<HostState>>,
    Json(req): Json<InstallEntitlementRequest>,
) -> impl IntoResponse {
    match state.apply_entitlement_token(&req.entitlement_ticket) {
        Ok(claims) => (StatusCode::OK, Json(json!({ "entitlement": claims }))).into_response(),
        Err(msg) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_entitlement", "message": msg })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct StreamQuery {
    pub ticket: Option<String>,
}

pub async fn attach_relay(
    State(state): State<Arc<HostState>>,
    Json(request): Json<AttachRequest>,
) -> impl IntoResponse {
    match relay_client::attach(state, request).await {
        Ok(status) => (StatusCode::ACCEPTED, Json(status)).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))).into_response(),
    }
}

pub async fn detach_relay(State(state): State<Arc<HostState>>) -> Json<RelayStatus> {
    Json(relay_client::detach(&state).await)
}

pub async fn relay_status(State(state): State<Arc<HostState>>) -> Json<RelayStatus> {
    Json(state.relay.status())
}

pub async fn discovery_status(State(state): State<Arc<HostState>>) -> Json<DiscoveryStatus> {
    Json(state.discovery.status().await)
}

pub async fn bridge_status(State(state): State<Arc<HostState>>) -> Json<serde_json::Value> {
    let port = *state.bridge_port.read().unwrap();
    let port = match port {
        Ok(port) => port,
        Err(reason) => {
            return Json(json!({
                "available": false, "running": false, "bridge_url": null,
                "mcp_tools_count": 0, "reason": reason,
            }));
        }
    };
    let url = format!("http://127.0.0.1:{port}");
    let health = async {
        state
            .bridge_client
            .get(format!("{url}/health"))
            .timeout(Duration::from_secs(2))
            .send()
            .await?
            .error_for_status()?
            .json::<serde_json::Value>()
            .await
    }
    .await;
    let tools = health.ok().and_then(|health| {
        (health["status"] == "ok" && health["service"] == "tetherpane-bridge")
            .then(|| health["tools"].as_u64())
            .flatten()
    });
    Json(json!({
        "available": tools.is_some(), "running": tools.is_some(), "bridge_url": url,
        "mcp_tools_count": tools.unwrap_or(0),
        "reason": tools.is_none().then_some("bridge_unreachable"),
    }))
}

pub async fn bridge_proxy(
    State(state): State<Arc<HostState>>,
    request: Request,
) -> Result<Response, StatusCode> {
    if request
        .headers()
        .get("sec-fetch-site")
        .is_some_and(|site| site == "cross-site")
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let port = (*state.bridge_port.read().unwrap()).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let (parts, body) = request.into_parts();
    let path = parts.uri.path().strip_prefix("/bridge").unwrap_or_default();
    let path = match path {
        "" | "/" => match parts.uri.query() {
            Some("screen=S18") => "/chat",
            Some("screen=S19") => "/mcp",
            Some("screen=S20") => "/agents",
            _ => "/voice",
        },
        path => path,
    };
    let mut url = format!("http://127.0.0.1:{port}{path}");
    if let Some(query) = parts.uri.query() {
        url.push('?');
        url.push_str(query);
    }
    let content = body::to_bytes(body, 16 * 1024 * 1024)
        .await
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let mut upstream = state.bridge_client.request(parts.method, url).body(content);
    for name in [header::CONTENT_TYPE, header::ACCEPT] {
        if let Some(value) = parts.headers.get(&name) {
            upstream = upstream.header(name, value);
        }
    }
    let response = upstream.send().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    let mut out = Response::builder()
        .status(response.status())
        .header(header::X_FRAME_OPTIONS, "SAMEORIGIN")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store");
    if let Some(content_type) = response.headers().get(header::CONTENT_TYPE) {
        out = out.header(header::CONTENT_TYPE, content_type);
        if content_type.as_bytes().starts_with(b"text/html") {
            let html = response.text().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
            // The standalone Python UI uses root-relative actions and navigation.
            let html = html
                .replace(" action=\"/local/v1/", " action=\"/bridge/local/v1/")
                .replace(" href=\"/voice\"", " href=\"/bridge/?screen=S17\"")
                .replace(" href=\"/chat\"", " href=\"/bridge/?screen=S18\"")
                .replace(" href=\"/mcp\"", " href=\"/bridge/?screen=S19\"")
                .replace(" href=\"/agents\"", " href=\"/bridge/?screen=S20\"");
            return out
                .body(Body::from(html))
                .map_err(|_| StatusCode::BAD_GATEWAY);
        }
    }
    let body = response
        .bytes()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    out.body(Body::from(body))
        .map_err(|_| StatusCode::BAD_GATEWAY)
}

/// `WS /local/v1/stream` (auth header: `X-Peer-Ticket`)
pub async fn ws_stream_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Query(query): Query<StreamQuery>,
) -> impl IntoResponse {
    let ticket = headers
        .get("X-Peer-Ticket")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .or(query.ticket);

    let Some(token) = ticket else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "missing_peer_ticket" })),
        )
            .into_response();
    };

    let device = match state.verify_peer_ticket(&token) {
        Ok(dev) => dev,
        Err((code, msg)) => {
            return (
                StatusCode::from_u16(code).unwrap_or(StatusCode::FORBIDDEN),
                Json(json!({ "error": msg })),
            )
                .into_response();
        }
    };

    ws.on_upgrade(move |socket: WebSocket| async move {
        let (tx, rx) = socket.split();
        handle_stream_session(tx, rx, state, StreamPeer::Lan(device)).await;
    })
    .into_response()
}

pub(crate) enum StreamPeer {
    Lan(PairedDeviceRecord),
    Relay { session_id: String },
}

pub(crate) struct StreamEnd {
    pub reason: String,
    pub error: Option<String>,
    pub received_close: bool,
}

impl StreamEnd {
    pub(crate) fn closed(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            error: None,
            received_close: false,
        }
    }

    pub(crate) fn failed(reason: &str, error: String) -> Self {
        Self {
            reason: reason.into(),
            error: Some(error),
            received_close: false,
        }
    }

    fn from_close(frame: Option<axum::extract::ws::CloseFrame<'_>>) -> Self {
        let reason = match frame {
            Some(frame) if !frame.reason.is_empty() => frame.reason.into_owned(),
            _ => "peer_closed".into(),
        };
        Self {
            received_close: true,
            ..Self::closed(reason)
        }
    }
}

pub(crate) async fn handle_stream_session<Tx, Rx, Error>(
    mut ws_tx: Tx,
    mut ws_rx: Rx,
    state: Arc<HostState>,
    peer: StreamPeer,
) -> StreamEnd
where
    Tx: Sink<Message> + Unpin,
    Rx: Stream<Item = Result<Message, Error>> + Unpin,
    Error: std::fmt::Display,
{
    let hello_msg = match tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match ws_rx.next().await {
                Some(Ok(Message::Text(text))) => {
                    if let Ok(parsed) = ControlMessage::from_json(&text) {
                        return Ok(parsed);
                    }
                }
                Some(Ok(Message::Close(frame))) => return Err(StreamEnd::from_close(frame)),
                Some(Err(error)) => {
                    return Err(StreamEnd::failed("receive_failed", error.to_string()))
                }
                None => return Err(StreamEnd::closed("connection_lost")),
                _ => {}
            }
        }
    })
    .await
    {
        Ok(Ok(message)) => Some(message),
        Ok(Err(end)) => return end,
        Err(_) => None,
    };

    let (client_pub_b64, client_caps, hello_device_id) = match hello_msg {
        Some(ControlMessage::Hello {
            protocol_version,
            client_ephemeral_pub_b64,
            device_id,
            capabilities,
        }) if protocol_version == PROTOCOL_VERSION => {
            (client_ephemeral_pub_b64, capabilities, device_id)
        }
        _ => {
            let error = "Expected valid protocol_version=1 hello frame.".to_string();
            send_ws_error(&mut ws_tx, "handshake_failed", error.clone()).await;
            send_ws_message(&mut ws_tx, Message::Close(None)).await;
            return StreamEnd::failed("handshake_failed", error);
        }
    };

    let (session_id, device_id, device_name, transport) = match peer {
        StreamPeer::Lan(device) => (
            format!("sess-{}", Uuid::new_v4().simple()),
            device.device_id,
            device.device_name,
            "lan",
        ),
        StreamPeer::Relay { session_id } => {
            (session_id, hello_device_id, "Relay client".into(), "relay")
        }
    };
    let host_ephemeral = EphemeralKeyPair::generate();
    let cipher = match host_ephemeral.derive_session_cipher(&client_pub_b64, session_id.as_bytes())
    {
        Ok(c) => c,
        Err(err) => {
            let error = err.to_string();
            send_ws_error(&mut ws_tx, "e2ee_key_error", error.clone()).await;
            send_ws_message(&mut ws_tx, Message::Close(None)).await;
            return StreamEnd::failed("e2ee_key_error", error);
        }
    };

    let caps = state.tier_caps();
    if !client_caps
        .codecs
        .iter()
        .any(|codec| codec.eq_ignore_ascii_case("mjpeg"))
    {
        let error = "This host supports MJPEG.".to_string();
        send_ws_error(&mut ws_tx, "unsupported_codec", error.clone()).await;
        return StreamEnd::failed("unsupported_codec", error);
    }
    let negotiated = NegotiatedStream {
        codec: "mjpeg".to_string(),
        w: client_caps.max_w.min(caps.max_res_w).max(320),
        h: client_caps.max_h.min(caps.max_res_h).max(180),
        fps: client_caps.max_fps.min(caps.max_fps).clamp(5, 120),
        chroma_444: client_caps.chroma_444 && caps.allow_444_stylus,
    };

    // 3. Register active session handle so revocation / UI disconnect terminates immediately.
    let (kill_tx, mut kill_rx) = watch::channel(false);
    let audio_stop = Arc::new(AtomicBool::new(false));
    let topology_guard = DisplayTopologyGuard::register(
        state.clone(),
        ActiveSessionHandle {
            summary: ActiveSessionSummary {
                session_id: session_id.clone(),
                device_id,
                device_name,
                transport: transport.into(),
                codec: negotiated.codec.clone(),
                width: negotiated.w,
                height: negotiated.h,
                fps: negotiated.fps,
                started_at: Utc::now(),
            },
            kill_tx,
        },
        audio_stop.clone(),
    );
    if *kill_rx.borrow() {
        return StreamEnd::closed("local_disconnect");
    }

    let welcome = ControlMessage::Welcome {
        protocol_version: PROTOCOL_VERSION,
        host_ephemeral_pub_b64: host_ephemeral.public_key_b64(),
        session_id: session_id.clone(),
        negotiated: negotiated.clone(),
        displays: state.all_displays(),
    };
    if let Ok(txt) = welcome.to_json() {
        if !send_ws_message(&mut ws_tx, Message::Text(txt)).await {
            return stream_send_failure(&mut ws_rx, "Could not send welcome.").await;
        }
    }

    // Auto-enable privacy blanking if host configured default privacy mode.
    if state.settings.read().unwrap().default_privacy_blanking {
        let _ = state.privacy.set_enabled(true);
    }

    let force_idr = Arc::new(AtomicBool::new(true));
    let mut capture = CaptureEngine::new(
        state.capture_mode,
        state.active_output_index.clone(),
        force_idr.clone(),
    );

    let mut audio_rx = spawn_audio_capture(state.audio_synthetic_only, audio_stop.clone());
    let mut audio_enabled = client_caps.audio;

    let frame_period_ms = (1000 / negotiated.fps.max(1)).max(8) as u64;
    let mut video_tick = tokio::time::interval(Duration::from_millis(frame_period_ms));
    video_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut inner_seq: u32 = 0;
    let mut outer_seq: u32 = 0;
    state
        .current_fps
        .store(negotiated.fps as u64, Ordering::Relaxed);

    let end = loop {
        tokio::select! {
            biased;
            changed = kill_rx.changed() => {
                if changed.is_ok() && *kill_rx.borrow() {
                    send_ws_message(&mut ws_tx, Message::Close(None)).await;
                    break Ok(StreamEnd::closed("local_disconnect"));
                }
            }
            incoming = ws_rx.next() => {
                match incoming {
                    Some(Ok(Message::Text(txt))) => {
                        match ControlMessage::from_json(&txt) {
                            Ok(ControlMessage::Input { seq: _, event }) => {
                                let displays = state.all_displays();
                                let active_id = state.active_display_id.read().unwrap().clone();
                                let allow_stylus = state.tier_caps().allow_444_stylus;
                                if let Err(err) = state.input.inject(&event, &displays, &active_id, allow_stylus) {
                                    if !send_ws_error(&mut ws_tx, "input_rejected", err).await {
                                        break Err("Could not send input error.");
                                    }
                                }
                            }
                            Ok(ControlMessage::Control { action }) => {
                                match action {
                                    ControlAction::SwitchMonitor { display_id } => {
                                        if let Err(err) = state.switch_active_display(&display_id) {
                                            if !send_ws_error(&mut ws_tx, "display_error", err).await {
                                                break Err("Could not send display error.");
                                            }
                                        } else {
                                            force_idr.store(true, Ordering::SeqCst);
                                        }
                                    }
                                    ControlAction::TogglePrivacy { enabled } => {
                                        let _ = state.privacy.set_enabled(enabled);
                                    }
                                    ControlAction::ToggleAudio { enabled } => {
                                        audio_enabled = enabled;
                                    }
                                    ControlAction::RequestIdr => {
                                        force_idr.store(true, Ordering::SeqCst);
                                    }
                                    ControlAction::VirtualDisplay {
                                        enabled,
                                        width,
                                        height,
                                        refresh_hz,
                                        dpi_scale,
                                    } => {
                                        let preset = virtual_display_presets().into_iter().find(|preset| {
                                            (preset.width, preset.height, preset.refresh_hz, preset.dpi_scale)
                                                == (width, height, refresh_hz, dpi_scale)
                                        });
                                        if let Err((_, msg)) = state.configure_virtual_display_with_preset(
                                            enabled, width, height, refresh_hz, dpi_scale,
                                            preset.as_ref().map(|preset| preset.label.clone()),
                                            preset.map(|preset| preset.id),
                                        ) {
                                            if !send_ws_error(&mut ws_tx, "plan_gated", msg).await {
                                                break Err("Could not send plan error.");
                                            }
                                        }
                                    }
                                    ControlAction::KvmClipboard { mime, data_b64, seq: _ } => {
                                        let clip_res = {
                                            let mut kvm = state.kvm.write().unwrap();
                                            kvm.set_clipboard(mime, data_b64)
                                        };
                                        if let Err(msg) = clip_res {
                                            if !send_ws_error(&mut ws_tx, "clipboard_rejected", msg).await {
                                                break Err("Could not send clipboard error.");
                                            }
                                        }
                                    }
                                }
                            }
                            Ok(ControlMessage::Ping { ts_ms }) => {
                                let pong = ControlMessage::Pong { ts_ms };
                                if let Ok(s) = pong.to_json() {
                                    if !send_ws_message(&mut ws_tx, Message::Text(s)).await {
                                        break Err("Could not send pong.");
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    Some(Ok(Message::Binary(bin))) => {
                        // Validate any client-originated encrypted binary frame (e.g., E2EE probe).
                        if let Ok(outer) = BinaryFrame::decode(&bin) {
                            let _ = cipher.unwrap_frame(&outer);
                        }
                    }
                    Some(Ok(Message::Close(frame))) => break Ok(StreamEnd::from_close(frame)),
                    Some(Err(error)) => break Ok(StreamEnd::failed("receive_failed", error.to_string())),
                    None => break Ok(StreamEnd::closed("connection_lost")),
                    _ => {}
                }
            }
            _ = video_tick.tick() => {
                let captured = capture.capture_frame(
                    negotiated.w,
                    negotiated.h,
                    negotiated.chroma_444,
                );
                inner_seq = inner_seq.wrapping_add(1);
                outer_seq = outer_seq.wrapping_add(1);
                let ts = now_ms();
                let inner = BinaryFrame::new(
                    captured.frame_type,
                    captured.flags,
                    inner_seq,
                    ts,
                    captured.payload,
                );
                if let Ok(wrapped) = cipher.wrap_frame(&inner, outer_seq, ts) {
                    let wire = wrapped.encode();
                    let wire_len = wire.len() as u64;
                    if !send_ws_message(&mut ws_tx, Message::Binary(wire)).await {
                        break Err("Could not send video.");
                    }
                    state.frames_sent.fetch_add(1, Ordering::Relaxed);
                    state.bytes_sent.fetch_add(wire_len, Ordering::Relaxed);
                    if transport == "relay" {
                        state.relay.frame_forwarded();
                    }
                }
            }
            maybe_audio = audio_rx.recv(), if audio_enabled => {
                if let Some(chunk) = maybe_audio {
                    inner_seq = inner_seq.wrapping_add(1);
                    outer_seq = outer_seq.wrapping_add(1);
                    let ts = now_ms();
                    let inner = BinaryFrame::new(
                        FrameType::Audio,
                        frame_flags::AUDIO_PCM_48K_STEREO,
                        inner_seq,
                        ts,
                        chunk.pcm_i16_le,
                    );
                    if let Ok(wrapped) = cipher.wrap_frame(&inner, outer_seq, ts) {
                        let wire = wrapped.encode();
                        if !send_ws_message(&mut ws_tx, Message::Binary(wire)).await {
                            break Err("Could not send audio.");
                        }
                        if transport == "relay" {
                            state.relay.frame_forwarded();
                        }
                    }
                } else {
                    audio_enabled = false;
                }
            }
        }
    };

    let end = match end {
        Ok(end) => end,
        Err(details) => stream_send_failure(&mut ws_rx, details).await,
    };

    // Explicit drop guarantees audio shutdown, session deregistration, and
    // display-topology rollback even if the loop exited via error or unwind.
    drop(topology_guard);
    end
}

async fn stream_send_failure<Error>(
    ws_rx: &mut (impl Stream<Item = Result<Message, Error>> + Unpin),
    details: &str,
) -> StreamEnd {
    // The peer can have queued a close while our outbound write was in flight.
    let close = tokio::time::timeout(Duration::from_millis(150), async {
        while let Some(Ok(message)) = ws_rx.next().await {
            if let Message::Close(frame) = message {
                return Some(StreamEnd::from_close(frame));
            }
        }
        None
    })
    .await;
    close
        .ok()
        .flatten()
        .unwrap_or_else(|| StreamEnd::failed("send_failed", details.into()))
}

async fn send_ws_error(
    ws_tx: &mut (impl Sink<Message> + Unpin),
    code: &str,
    message: String,
) -> bool {
    let emsg = ControlMessage::Error {
        code: code.to_string(),
        message,
    };
    if let Ok(s) = emsg.to_json() {
        return send_ws_message(ws_tx, Message::Text(s)).await;
    }
    true
}

async fn send_ws_message(ws_tx: &mut (impl Sink<Message> + Unpin), message: Message) -> bool {
    matches!(
        tokio::time::timeout(Duration::from_secs(3), ws_tx.send(message)).await,
        Ok(Ok(()))
    )
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
