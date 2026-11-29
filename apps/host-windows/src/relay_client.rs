use axum::{
    extract::ws::{CloseFrame, Message},
    http::{HeaderValue, Request, Uri},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::{
    future::ready,
    sync::{Arc, Mutex},
    time::Duration,
};
use tetherpane_protocol::{RelayClaims, RelayRole};
use tokio::{sync::oneshot, task::JoinHandle, time::timeout};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Error, Message as RelayMessage},
};

use crate::{
    api::{handle_stream_session, StreamEnd, StreamPeer},
    state::HostState,
};

const TUNNEL_PATH: &str = "/relay/v1/tunnel";

#[derive(Deserialize)]
pub struct AttachRequest {
    pub relay_url: String,
    pub relay_ticket: String,
}

#[derive(Clone, Default, Serialize)]
pub struct RelayStatus {
    pub attached: bool,
    pub relay_url: Option<String>,
    pub session_id: Option<String>,
    pub frames_forwarded: u64,
    pub last_error: Option<String>,
    pub last_close_reason: Option<String>,
}

struct AttachmentTask {
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

#[derive(Default)]
pub struct RelayAttachment {
    status: Mutex<RelayStatus>,
    task: tokio::sync::Mutex<Option<AttachmentTask>>,
}

impl RelayAttachment {
    pub fn status(&self) -> RelayStatus {
        self.status.lock().unwrap().clone()
    }

    pub(crate) fn frame_forwarded(&self) {
        self.status.lock().unwrap().frames_forwarded += 1;
    }
}

pub async fn attach(
    state: Arc<HostState>,
    config: AttachRequest,
) -> Result<RelayStatus, &'static str> {
    let url = tunnel_url(config.relay_url.trim())?;
    let ticket = config.relay_ticket.trim();
    // Only routing metadata is read here. The configured relay authenticates the ticket.
    let (payload, _) = ticket.split_once('.').ok_or("invalid_relay_ticket")?;
    let payload = URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| "invalid_relay_ticket")?;
    let claims: RelayClaims =
        serde_json::from_slice(&payload).map_err(|_| "invalid_relay_ticket")?;
    if claims.role != RelayRole::Host || claims.session_id.is_empty() {
        return Err("host_relay_ticket_required");
    }

    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|_| "invalid_relay_url")?;
    let mut header = HeaderValue::from_str(ticket).map_err(|_| "invalid_relay_ticket")?;
    header.set_sensitive(true);
    request.headers_mut().insert("X-Relay-Ticket", header);

    let mut current = state.relay.task.lock().await;
    stop_attachment(&mut current).await;
    let status = RelayStatus {
        relay_url: Some(url),
        session_id: Some(claims.session_id.clone()),
        ..RelayStatus::default()
    };
    *state.relay.status.lock().unwrap() = status.clone();

    let (stop, cancelled) = oneshot::channel();
    let session_state = state.clone();
    let task = tokio::spawn(async move {
        let end = run_attachment(&session_state, request, claims.session_id, cancelled).await;
        let mut status = session_state.relay.status.lock().unwrap();
        status.attached = false;
        status.last_close_reason = Some(end.reason);
        status.last_error = end.error;
    });
    *current = Some(AttachmentTask {
        stop: Some(stop),
        task,
    });
    Ok(status)
}

pub async fn detach(state: &HostState) -> RelayStatus {
    let mut current = state.relay.task.lock().await;
    stop_attachment(&mut current).await;
    state.relay.status()
}

async fn stop_attachment(current: &mut Option<AttachmentTask>) {
    if let Some(attachment) = current.as_mut() {
        // Keep the handle in the slot while awaiting so cancellation of an HTTP
        // handler cannot let another attachment start before rollback completes.
        if let Some(stop) = attachment.stop.take() {
            let _ = stop.send(());
        }
        let _ = (&mut attachment.task).await;
    }
    *current = None;
}

async fn run_attachment(
    state: &Arc<HostState>,
    request: Request<()>,
    session_id: String,
    mut cancelled: oneshot::Receiver<()>,
) -> StreamEnd {
    let (mut socket, _) = match tokio::select! {
        biased;
        _ = &mut cancelled => return StreamEnd::closed("detached"),
        result = timeout(Duration::from_secs(10), connect_async(request)) => result,
    } {
        Ok(Ok(connection)) => connection,
        Ok(Err(Error::Http(response))) => {
            let status = response.status();
            let revoked = response
                .body()
                .as_deref()
                .and_then(|body| serde_json::from_slice::<serde_json::Value>(body).ok())
                .is_some_and(|body| body["error"] == "revoked");
            let reason = if revoked {
                "revoked"
            } else {
                "connection_rejected"
            };
            return StreamEnd::failed(reason, format!("relay returned HTTP {}", status.as_u16()));
        }
        Ok(Err(error)) => return StreamEnd::failed("connection_failed", error.to_string()),
        Err(_) => {
            return StreamEnd::failed("connection_timeout", "relay connection timed out".into())
        }
    };
    state.relay.status.lock().unwrap().attached = true;

    let end = {
        let (tx, rx) = (&mut socket).split();
        let tx = tx.with(|message| {
            ready(Ok::<_, Error>(match message {
                Message::Text(text) => RelayMessage::Text(text),
                Message::Binary(bytes) => RelayMessage::Binary(bytes),
                Message::Ping(bytes) => RelayMessage::Ping(bytes),
                Message::Pong(bytes) => RelayMessage::Pong(bytes),
                Message::Close(frame) => RelayMessage::Close(frame.map(|frame| {
                    tokio_tungstenite::tungstenite::protocol::CloseFrame {
                        code: frame.code.into(),
                        reason: frame.reason,
                    }
                })),
            }))
        });
        let rx = rx.filter_map(|result| {
            ready(match result {
                Ok(RelayMessage::Text(text)) => Some(Ok(Message::Text(text))),
                Ok(RelayMessage::Binary(bytes)) => Some(Ok(Message::Binary(bytes))),
                Ok(RelayMessage::Ping(bytes)) => Some(Ok(Message::Ping(bytes))),
                Ok(RelayMessage::Pong(bytes)) => Some(Ok(Message::Pong(bytes))),
                Ok(RelayMessage::Close(frame)) => {
                    Some(Ok(Message::Close(frame.map(|frame| CloseFrame {
                        code: frame.code.into(),
                        reason: frame.reason,
                    }))))
                }
                Ok(RelayMessage::Frame(_)) => None,
                Err(error) => Some(Err(error)),
            })
        });
        tokio::select! {
            biased;
            _ = &mut cancelled => StreamEnd::closed("detached"),
            end = handle_stream_session(tx, rx, state.clone(), StreamPeer::Relay { session_id }) => end,
        }
    };
    let _ = timeout(Duration::from_millis(250), async {
        if end.received_close {
            // Reading a peer close queues Tungstenite's matching response.
            let _ = socket.flush().await;
        } else if socket.close(None).await.is_ok() {
            while let Some(Ok(message)) = socket.next().await {
                if message.is_close() {
                    break;
                }
            }
        }
    })
    .await;
    end
}

fn tunnel_url(url: &str) -> Result<String, &'static str> {
    let uri: Uri = url.parse().map_err(|_| "invalid_relay_url")?;
    let scheme = match uri.scheme_str() {
        Some("ws" | "http") => "ws",
        Some("wss" | "https") => "wss",
        _ => return Err("invalid_relay_url"),
    };
    let authority = uri.authority().ok_or("invalid_relay_url")?;
    if authority.as_str().contains('@')
        || uri.query().is_some()
        || url.contains('#')
        || !matches!(uri.path(), "" | "/" | TUNNEL_PATH)
    {
        return Err("invalid_relay_url");
    }
    Ok(format!("{scheme}://{authority}{TUNNEL_PATH}"))
}
