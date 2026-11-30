use std::{
    collections::BTreeMap,
    net::SocketAddr,
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::SigningKey;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tetherpane_protocol::{
    BinaryFrame, ClientCapabilities, ControlAction, ControlMessage, EphemeralKeyPair, FrameType,
    InputEvent, PROTOCOL_VERSION,
};
use tokio::{
    net::UdpSocket,
    sync::{mpsc, watch},
    task::JoinHandle,
    time,
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Message},
};

use crate::{
    assistant::{text, timestamp},
    AppResult,
};

pub struct Viewer {
    requests: mpsc::Sender<Request>,
    screen: watch::Receiver<Option<Frame>>,
    status: watch::Receiver<Value>,
    worker: JoinHandle<AppResult<()>>,
}

enum Request {
    Input(InputEvent),
    Control(ControlAction),
    Close,
}

struct Frame {
    seq: u32,
    jpeg: String,
    flags: u8,
}

pub async fn scan(target: Option<SocketAddr>) -> AppResult<Value> {
    let udp = UdpSocket::bind("0.0.0.0:0").await?;
    udp.set_broadcast(true)?;
    let targets: Vec<_> = match target {
        Some(address) => vec![address],
        None => vec!["255.255.255.255:38444".parse()?, "127.0.0.1:38444".parse()?],
    };
    let mut sent = false;
    let mut error = None;
    for addr in targets {
        match udp.send_to(b"TETHERPANE_DISCOVER_V1", addr).await {
            Ok(_) => sent = true,
            Err(err) => error = Some(err),
        }
    }
    if !sent {
        return Err(error.ok_or("No discovery targets")?.into());
    }
    let deadline = time::Instant::now() + Duration::from_millis(850);
    let mut peers = BTreeMap::new();
    let mut packet = vec![0; 65536];
    while let Ok(Ok((length, source))) =
        time::timeout_at(deadline, udp.recv_from(&mut packet)).await
    {
        let Ok(mut peer) = serde_json::from_slice::<Value>(&packet[..length]) else {
            continue;
        };
        if peer["service"] != "_tetherpane._tcp.local"
            || peer["protocol_version"] != PROTOCOL_VERSION
        {
            continue;
        }
        let Some(port) = peer["port"]
            .as_u64()
            .and_then(|port| u16::try_from(port).ok())
            .filter(|p| *p != 0)
        else {
            continue;
        };
        let Some(id) = peer["host_id"].as_str().map(str::to_owned) else {
            continue;
        };
        peer["address"] = json!(SocketAddr::new(source.ip(), port).to_string());
        if !source.ip().is_loopback() || !peers.contains_key(&id) {
            peers.insert(id, peer);
        }
    }
    Ok(json!(peers.into_values().collect::<Vec<_>>()))
}

struct Endpoint {
    url: reqwest::Url,
    relay: bool,
}

impl Endpoint {
    fn parse(address: &str, relay: bool) -> AppResult<Self> {
        let address = address.trim();
        let mut url = reqwest::Url::parse(&if address.contains("://") {
            address.to_owned()
        } else {
            format!("ws://{address}")
        })?;
        let scheme = match url.scheme() {
            "ws" | "http" if !relay => "ws",
            "wss" | "https" => "wss",
            _ => return Err("Use a PC address or a secure Cloud Relay URL".into()),
        };
        if url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err("Enter an address without credentials, query, or fragment".into());
        }
        url.set_scheme(scheme)
            .map_err(|_| "Invalid WebSocket scheme")?;
        url.set_path(if relay {
            "/relay/v1/tunnel"
        } else {
            "/local/v1/stream"
        });
        Ok(Self { url, relay })
    }
}

pub fn pairing_request(invite: &Value) -> AppResult<Value> {
    if invite["app"] != "TetherPane" || invite["v"] != PROTOCOL_VERSION {
        return Err("Expected a TetherPane pairing code".into());
    }
    // Pairing uses a separate device identity from the streaming X25519 key.
    let key = SigningKey::generate(&mut rand::rngs::OsRng);
    Ok(json!({
        "invite_id": text(invite, "invite_id")?, "nonce": text(invite, "nonce")?,
        "device_name": std::env::var("COMPUTERNAME").unwrap_or_else(|_| "TetherPane Desktop".to_owned()),
        "pubkey_ed25519": STANDARD.encode(key.verifying_key().to_bytes()), "platform": "windows"
    }))
}

pub async fn redeem(address: &str, invite: &Value) -> AppResult<Value> {
    let endpoint = Endpoint::parse(address, false)?;
    let request = pairing_request(invite)?;
    let mut url = endpoint.url;
    let scheme = if url.scheme() == "wss" {
        "https"
    } else {
        "http"
    };
    url.set_scheme(scheme).map_err(|_| "Invalid pairing URL")?;
    url.set_path("/local/v1/pairing/redeem");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let reply: Value = client
        .post(url)
        .json(&request)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    if reply["host_id"] != invite["host_id"] {
        return Err("The pairing response came from a different PC".into());
    }
    Ok(
        json!({"peer_ticket": text(&reply, "peer_ticket")?, "device_id": text(&reply, "device_id")?}),
    )
}

impl Viewer {
    pub async fn connect(
        address: &str,
        relay: bool,
        ticket: &str,
        device_id: &str,
        sharp: bool,
        high_quality: bool,
    ) -> AppResult<Self> {
        if ticket.trim().is_empty() {
            return Err("Enter a pairing or relay ticket first".into());
        }
        let endpoint = Endpoint::parse(address, relay)?;
        let mut request = endpoint.url.as_str().into_client_request()?;
        request.headers_mut().insert(
            if endpoint.relay {
                "X-Relay-Ticket"
            } else {
                "X-Peer-Ticket"
            },
            ticket.trim().parse()?,
        );
        let key = EphemeralKeyPair::generate();
        let (mut socket, _) =
            time::timeout(Duration::from_secs(8), connect_async(request)).await??;
        let (max_w, max_h, max_fps) = if high_quality {
            (3840, 2160, 120)
        } else {
            (1920, 1080, 30)
        };
        let hello = ControlMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            client_ephemeral_pub_b64: key.public_key_b64(),
            device_id: device_id.to_owned(),
            capabilities: ClientCapabilities {
                codecs: vec!["mjpeg".into()],
                max_w,
                max_h,
                max_fps,
                chroma_444: sharp,
                stylus: false,
                audio: false,
            },
        };
        socket.send(Message::Text(hello.to_json()?)).await?;
        let (session_id, public_key, negotiated, displays) =
            time::timeout(Duration::from_secs(10), async {
                while let Some(msg) = socket.next().await {
                    if let Message::Text(data) = msg? {
                        match ControlMessage::from_json(&data) {
                            Ok(ControlMessage::Welcome {
                                protocol_version: PROTOCOL_VERSION,
                                session_id,
                                host_ephemeral_pub_b64,
                                negotiated,
                                displays,
                            }) => {
                                return Ok((
                                    session_id,
                                    host_ephemeral_pub_b64,
                                    negotiated,
                                    displays,
                                ))
                            }
                            Ok(ControlMessage::Error { message, .. }) => return Err(message.into()),
                            _ => {}
                        }
                    }
                }
                Err::<_, Box<dyn std::error::Error + Send + Sync>>(
                    "Connection closed before the PC responded".into(),
                )
            })
            .await??;
        if negotiated.codec != "mjpeg" {
            return Err("Unsupported video codec".into());
        }
        let cipher = key.derive_session_cipher(&public_key, session_id.as_bytes())?;
        let (requests, mut incoming) = mpsc::channel(128);
        let (frames, screen) = watch::channel(None);
        let mut telemetry = json!({"connected": true, "session_id": session_id, "negotiated": negotiated, "displays": displays,
            "encrypted": true, "fps": 0, "rtt_ms": null});
        let (status_tx, status) = watch::channel(telemetry.clone());
        let worker = tokio::spawn(async move {
            let result: AppResult<()> = async {
                let (mut sink, mut stream) = socket.split();
                let mut ticks = time::interval(Duration::from_secs(1));
                let (mut count, mut seq) = (0u32, 0u64);
                let mut last_measurement = Instant::now();
                let mut last_packet = Instant::now();
                let mut pending_ping = None;
                loop {
                    tokio::select! {
                        msg = incoming.recv() => {
                            let outgoing = match msg {
                                Some(Request::Input(event)) => { seq += 1; ControlMessage::Input { seq, event } }
                                Some(Request::Control(action)) => ControlMessage::Control { action },
                                _ => {
                                    let _ = time::timeout(Duration::from_millis(500), sink.send(Message::Close(None))).await;
                                    return Ok(());
                                }
                            };
                            time::timeout(Duration::from_secs(2), sink.send(Message::Text(outgoing.to_json()?))).await??;
                        }
                        _ = ticks.tick() => {
                            if last_packet.elapsed() > Duration::from_secs(10) { return Err("The PC stopped responding".into()); }
                            let ts_ms = timestamp();
                            pending_ping = Some((ts_ms, Instant::now()));
                            time::timeout(Duration::from_secs(2), sink.send(Message::Text(ControlMessage::Ping { ts_ms }.to_json()?))).await??;
                            telemetry["fps"] = json!((f64::from(count) / last_measurement.elapsed().as_secs_f64().max(0.1)).round() as u32);
                            count = 0;
                            last_measurement = Instant::now();
                            status_tx.send_replace(telemetry.clone());
                        }
                        msg = stream.next() => {
                            let Some(msg) = msg else { return Ok(()); };
                            last_packet = Instant::now();
                            match msg? {
                                Message::Binary(bytes) => {
                                    let outer = BinaryFrame::decode(&bytes)?;
                                    if outer.frame_type != FrameType::E2eeWrapped { return Err("The PC sent an unencrypted media frame".into()); }
                                    let inner = cipher.unwrap_frame(&outer)?;
                                    if matches!(inner.frame_type, FrameType::VideoKey | FrameType::VideoDelta) {
                                        count += 1;
                                        frames.send_replace(Some(Frame { seq: inner.seq, jpeg: STANDARD.encode(inner.payload), flags: inner.flags }));
                                    }
                                }
                                Message::Text(data) => match ControlMessage::from_json(&data) {
                                    Ok(ControlMessage::Pong { ts_ms }) => {
                                        if let Some((_, start)) = pending_ping.filter(|(stamp, _)| *stamp == ts_ms) {
                                            telemetry["rtt_ms"] = json!(start.elapsed().as_millis());
                                            status_tx.send_replace(telemetry.clone());
                                        }
                                    }
                                    Ok(ControlMessage::Error { message, .. }) => {
                                        telemetry["notice"] = json!(message);
                                        status_tx.send_replace(telemetry.clone());
                                    }
                                    _ => {}
                                },
                                Message::Close(_) => return Ok(()),
                                _ => {}
                            }
                        }
                    }
                }
            }.await;
            telemetry["connected"] = json!(false);
            if let Err(error) = &result {
                telemetry["error"] = json!(error.to_string());
            }
            status_tx.send_replace(telemetry);
            result
        });
        Ok(Self {
            requests,
            screen,
            status,
            worker,
        })
    }

    pub fn poll(&self, previous: Option<u64>) -> Value {
        let screen = self.screen.borrow();
        let frame = screen.as_ref().filter(|f| Some(u64::from(f.seq)) != previous)
            .map(|f| json!({"seq": f.seq, "jpeg": f.jpeg, "chroma_444": f.flags & tetherpane_protocol::frame_flags::CHROMA_444 != 0}));
        json!({"status": *self.status.borrow(), "frame": frame})
    }

    pub async fn input(&self, event: InputEvent) -> AppResult<()> {
        if matches!(event, InputEvent::MouseMove { .. }) {
            match self.requests.try_send(Request::Input(event)) {
                Ok(()) | Err(mpsc::error::TrySendError::Full(_)) => return Ok(()),
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    return Err("The viewer is disconnected".into())
                }
            }
        }
        time::timeout(
            Duration::from_secs(2),
            self.requests.send(Request::Input(event)),
        )
        .await??;
        Ok(())
    }

    pub async fn control(&self, action: ControlAction) -> AppResult<()> {
        time::timeout(
            Duration::from_secs(2),
            self.requests.send(Request::Control(action)),
        )
        .await??;
        Ok(())
    }

    pub async fn close(mut self) {
        let _ = time::timeout(
            Duration::from_millis(100),
            self.requests.send(Request::Close),
        )
        .await;
        if time::timeout(Duration::from_secs(1), &mut self.worker)
            .await
            .is_err()
        {
            self.worker.abort();
            let _ = (&mut self.worker).await;
        }
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.worker.abort();
    }
}
