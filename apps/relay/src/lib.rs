use axum::{
    body::Bytes,
    extract::{
        ws::{close_code, CloseFrame, Message, WebSocket, WebSocketUpgrade},
        Query, State,
    },
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use ed25519_dalek::VerifyingKey;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex, RwLock,
};
use std::time::Duration;
use tetherpane_protocol::{
    verify_hmac_sha256, ProtocolError, RelayClaims, RelayRole, SignedRelayTicket,
};
use tokio::sync::{mpsc, watch};
use tower_http::cors::{Any, CorsLayer};

/// Configuration for the stateless TetherPane E2EE Cloud Relay server.
#[derive(Debug, Clone)]
pub struct RelayConfig {
    pub region: String,
    pub ticket_verifying_key: VerifyingKey,
    pub internal_hmac_secret: Vec<u8>,
}

struct SessionSlot {
    priority: u8,
    device_ids: HashSet<String>,
    host_tx: Option<mpsc::Sender<Message>>,
    client_tx: Option<mpsc::Sender<Message>>,
    pending_for_host: Vec<Message>,
    pending_for_client: Vec<Message>,
    close_tx: watch::Sender<Option<&'static str>>,
}

impl SessionSlot {
    fn new(priority: u8) -> Self {
        let (close_tx, _) = watch::channel(None);
        Self {
            priority,
            device_ids: HashSet::new(),
            host_tx: None,
            client_tx: None,
            pending_for_host: Vec::new(),
            pending_for_client: Vec::new(),
            close_tx,
        }
    }
}

/// Stateless runtime state of the E2EE Cloud Relay node (holds zero decryption keys).
pub struct RelayState {
    pub region: String,
    pub ticket_verifying_key: VerifyingKey,
    pub internal_hmac_secret: Vec<u8>,
    sessions: Mutex<HashMap<String, SessionSlot>>,
    revoked_sessions: RwLock<HashSet<String>>,
    revoked_devices: RwLock<HashSet<String>>,
    pub forwarded_frames: AtomicU64,
    pub forwarded_bytes: AtomicU64,
}

impl RelayState {
    pub fn new(config: RelayConfig) -> Arc<Self> {
        Arc::new(Self {
            region: config.region,
            ticket_verifying_key: config.ticket_verifying_key,
            internal_hmac_secret: config.internal_hmac_secret,
            sessions: Mutex::new(HashMap::new()),
            revoked_sessions: RwLock::new(HashSet::new()),
            revoked_devices: RwLock::new(HashSet::new()),
            forwarded_frames: AtomicU64::new(0),
            forwarded_bytes: AtomicU64::new(0),
        })
    }

    pub fn is_revoked(&self, session_id: &str, device_id: &str) -> bool {
        self.revoked_sessions.read().unwrap().contains(session_id)
            || self.revoked_devices.read().unwrap().contains(device_id)
    }
}

/// Build the Axum router for the E2EE Cloud Relay.
pub fn build_router(state: Arc<RelayState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/health", get(health_handler))
        .route("/relay/v1/tunnel", get(ws_tunnel_handler))
        .route("/internal/v1/kill-session", post(kill_session_handler))
        .layer(cors)
        .with_state(state)
}

async fn health_handler(State(state): State<Arc<RelayState>>) -> impl IntoResponse {
    let active_sessions = state.sessions.lock().unwrap().len();
    let revoked_sessions = state.revoked_sessions.read().unwrap().len();
    let revoked_devices = state.revoked_devices.read().unwrap().len();
    Json(json!({
        "status": "ok",
        "service": "tetherpane-relay",
        "region": state.region,
        "active_sessions": active_sessions,
        "revoked_sessions": revoked_sessions,
        "revoked_devices": revoked_devices,
        "forwarded_frames": state.forwarded_frames.load(Ordering::Relaxed),
        "forwarded_bytes": state.forwarded_bytes.load(Ordering::Relaxed),
    }))
}

#[derive(Debug, Deserialize, Default)]
struct TunnelQuery {
    ticket: Option<String>,
}

/// `WS /relay/v1/tunnel` (auth header: `X-Relay-Ticket`)
async fn ws_tunnel_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<RelayState>>,
    headers: HeaderMap,
    Query(query): Query<TunnelQuery>,
) -> impl IntoResponse {
    let token = headers
        .get("X-Relay-Ticket")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .or(query.ticket);

    let Some(token) = token else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "missing_relay_ticket" })),
        )
            .into_response();
    };

    let claims = match SignedRelayTicket::decode_and_verify(
        &token,
        &state.ticket_verifying_key,
        Utc::now().timestamp(),
    ) {
        Ok(c) => c,
        Err(ProtocolError::RelayNotAllowed(tier)) => {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "error": "plan_gated",
                    "message": format!("Cloud relay is not enabled for tier {tier}")
                })),
            )
                .into_response();
        }
        Err(err) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "invalid_relay_ticket", "detail": err.to_string() })),
            )
                .into_response();
        }
    };

    if state.is_revoked(&claims.session_id, &claims.device_id) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "revoked",
                "message": "Session or device has been revoked."
            })),
        )
            .into_response();
    }

    ws.on_upgrade(move |socket| run_tunnel(socket, state, claims))
        .into_response()
}

async fn run_tunnel(socket: WebSocket, state: Arc<RelayState>, claims: RelayClaims) {
    enum TunnelEnd {
        RelayClose(&'static str),
        PeerClose,
        Disconnected,
    }

    let (mut ws_tx, mut ws_rx) = socket.split();

    // Tier-aware bounded queue capacity (Pro=64, Premium=128, Ultra=256).
    let queue_cap = match claims.priority {
        3.. => 256,
        2 => 128,
        _ => 64,
    };
    let (peer_in_tx, mut peer_in_rx) = mpsc::channel::<Message>(queue_cap);

    let registration = {
        let mut map = state.sessions.lock().unwrap();
        if state.is_revoked(&claims.session_id, &claims.device_id) {
            Err("revoked")
        } else {
            let slot = map
                .entry(claims.session_id.clone())
                .or_insert_with(|| SessionSlot::new(claims.priority));
            let (peer_tx, pending) = match claims.role {
                RelayRole::Host => (&mut slot.host_tx, &mut slot.pending_for_host),
                RelayRole::Client => (&mut slot.client_tx, &mut slot.pending_for_client),
            };
            if peer_tx.is_some() {
                Err("peer_already_attached")
            } else {
                slot.priority = slot.priority.max(claims.priority);
                slot.device_ids.insert(claims.device_id.clone());
                *peer_tx = Some(peer_in_tx.clone());
                Ok((
                    slot.close_tx.subscribe(),
                    std::mem::take(pending).into_iter(),
                ))
            }
        }
    };
    let (mut close_rx, mut pending) = match registration {
        Ok(registered) => registered,
        Err(reason) => {
            close_tunnel(&mut ws_tx, &mut ws_rx, reason).await;
            return;
        }
    };

    let end = loop {
        tokio::select! {
            biased;
            _ = close_rx.changed() => {
                break match *close_rx.borrow() {
                    Some(reason) => TunnelEnd::RelayClose(reason),
                    None => TunnelEnd::Disconnected,
                };
            }
            outbound = async {
                match pending.next() {
                    Some(message) => Some(message),
                    None => peer_in_rx.recv().await,
                }
            } => {
                match outbound {
                    Some(msg) => {
                        if !send_tunnel_message(&mut ws_tx, msg).await {
                            break TunnelEnd::Disconnected;
                        }
                    }
                    None => break TunnelEnd::Disconnected,
                }
            }
            inbound = ws_rx.next() => {
                match inbound {
                    Some(Ok(msg @ (Message::Binary(_) | Message::Text(_)))) => {
                        let byte_len = match &msg {
                            Message::Binary(b) => b.len() as u64,
                            Message::Text(t) => t.len() as u64,
                            _ => 0,
                        };
                        forward_opaque(&state, &claims, &peer_in_tx, msg);
                        state.forwarded_frames.fetch_add(1, Ordering::Relaxed);
                        state.forwarded_bytes.fetch_add(byte_len, Ordering::Relaxed);
                    }
                    Some(Ok(Message::Ping(p))) => {
                        if !send_tunnel_message(&mut ws_tx, Message::Pong(p)).await {
                            break TunnelEnd::Disconnected;
                        }
                    }
                    Some(Ok(Message::Pong(_))) => {}
                    Some(Ok(Message::Close(_))) => break TunnelEnd::PeerClose,
                    None | Some(Err(_)) => break TunnelEnd::Disconnected,
                }
            }
        }
    };

    cleanup_peer(&state, &claims, &peer_in_tx);
    match end {
        TunnelEnd::RelayClose(reason) => close_tunnel(&mut ws_tx, &mut ws_rx, reason).await,
        TunnelEnd::PeerClose => {
            // Flush Tungstenite's automatic close response after releasing the slot.
            let _ = tokio::time::timeout(Duration::from_millis(250), ws_tx.flush()).await;
        }
        TunnelEnd::Disconnected => {}
    }
}

async fn close_tunnel(
    tx: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    rx: &mut futures_util::stream::SplitStream<WebSocket>,
    reason: &'static str,
) {
    let _ = tokio::time::timeout(Duration::from_millis(300), async {
        tx.feed(close_message(reason)).await?;
        tx.flush().await?;

        // Consume in-flight frames until the peer acknowledges the close. Unread
        // data at socket drop can reset the TCP connection on Windows.
        while let Some(Ok(message)) = rx.next().await {
            if matches!(message, Message::Close(_)) {
                break;
            }
        }
        Ok::<(), axum::Error>(())
    })
    .await;
}

fn close_message(reason: &'static str) -> Message {
    let code = if reason == "peer_disconnected" {
        close_code::NORMAL
    } else {
        close_code::POLICY
    };
    Message::Close(Some(CloseFrame {
        code,
        reason: reason.into(),
    }))
}

async fn send_tunnel_message(
    tx: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    message: Message,
) -> bool {
    matches!(
        tokio::time::timeout(Duration::from_secs(2), tx.send(message)).await,
        Ok(Ok(()))
    )
}

/// Forward opaque bytes to the opposite peer with zero inspection or decryption.
fn forward_opaque(
    state: &RelayState,
    claims: &RelayClaims,
    source: &mpsc::Sender<Message>,
    msg: Message,
) {
    let target_tx = {
        let mut map = state.sessions.lock().unwrap();
        let Some(slot) = map.get_mut(&claims.session_id) else {
            return;
        };
        if !is_current_peer(slot, claims.role, source) {
            return;
        }
        match claims.role {
            RelayRole::Host => {
                if let Some(tx) = &slot.client_tx {
                    Some(tx.clone())
                } else {
                    if slot.pending_for_client.len() < 32 {
                        slot.pending_for_client.push(msg);
                    }
                    return;
                }
            }
            RelayRole::Client => {
                if let Some(tx) = &slot.host_tx {
                    Some(tx.clone())
                } else {
                    if slot.pending_for_host.len() < 32 {
                        slot.pending_for_host.push(msg);
                    }
                    return;
                }
            }
        }
    };

    if let Some(tx) = target_tx {
        // Non-blocking try_send prevents slow receivers from stalling the relay router.
        let _ = tx.try_send(msg);
    }
}

fn is_current_peer(slot: &SessionSlot, role: RelayRole, source: &mpsc::Sender<Message>) -> bool {
    let current = match role {
        RelayRole::Host => &slot.host_tx,
        RelayRole::Client => &slot.client_tx,
    };
    current.as_ref().is_some_and(|tx| tx.same_channel(source))
}

fn cleanup_peer(state: &RelayState, claims: &RelayClaims, source: &mpsc::Sender<Message>) {
    let mut map = state.sessions.lock().unwrap();
    if let Some(slot) = map.get_mut(&claims.session_id) {
        if is_current_peer(slot, claims.role, source) {
            // Each host attachment negotiates a single stream. Tear down the
            // opposite socket too so a departed viewer releases Host state.
            let _ = slot.close_tx.send(Some("peer_disconnected"));
            map.remove(&claims.session_id);
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct KillSessionRequest {
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub session_ids: Vec<String>,
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

/// `POST /internal/v1/kill-session` (HMAC-SHA256 header: `X-Internal-Signature`)
async fn kill_session_handler(
    State(state): State<Arc<RelayState>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let Some(sig) = headers
        .get("X-Internal-Signature")
        .and_then(|v| v.to_str().ok())
    else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "missing_internal_signature" })),
        )
            .into_response();
    };

    if !verify_hmac_sha256(&state.internal_hmac_secret, &body, sig) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid_internal_signature" })),
        )
            .into_response();
    }

    let req: KillSessionRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "invalid_json", "detail": err.to_string() })),
            )
                .into_response();
        }
    };

    let mut requested_sessions: HashSet<String> = req.session_ids.into_iter().collect();
    if let Some(sid) = &req.session_id {
        requested_sessions.insert(sid.clone());
    }
    if requested_sessions.is_empty() && req.device_id.is_none() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "session_id, session_ids or device_id is required" })),
        )
            .into_response();
    }

    state
        .revoked_sessions
        .write()
        .unwrap()
        .extend(requested_sessions.iter().cloned());
    if let Some(did) = &req.device_id {
        state.revoked_devices.write().unwrap().insert(did.clone());
    }

    let mut terminated_sessions = 0usize;
    {
        let mut sessions = state.sessions.lock().unwrap();
        sessions.retain(|sid, slot| {
            let match_session = requested_sessions.contains(sid);
            let match_device = req
                .device_id
                .as_deref()
                .map(|did| slot.device_ids.contains(did))
                .unwrap_or(false);
            if match_session || match_device {
                let _ = slot.close_tx.send(Some("revoked"));
                terminated_sessions += 1;
                false
            } else {
                true
            }
        });
    }

    (
        StatusCode::OK,
        Json(json!({
            "killed": true,
            "terminated_sessions": terminated_sessions,
            "session_id": req.session_id,
            "device_id": req.device_id,
        })),
    )
        .into_response()
}
