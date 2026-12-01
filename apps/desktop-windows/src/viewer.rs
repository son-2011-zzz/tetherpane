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
    meta: ViewerFrameMeta,
}

/// Per-frame metadata surfaced to the viewer UI and mobile clients so they can
/// show the exact resolution, frame rate, encoder quality, and frame latency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewerFrameMeta {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub captured_at_ms: u64,
    pub bytes: usize,
    pub jpeg_quality: u8,
}

impl ViewerFrameMeta {
    /// Builds metadata for an MJPEG payload. Dimensions and quality come from the
    /// JPEG header when present, otherwise from the negotiated stream size and 0.
    pub fn from_jpeg(jpeg: &[u8], fallback: (u32, u32), fps: f32, captured_at_ms: u64) -> Self {
        let header = parse_jpeg_header(jpeg);
        let (width, height) = header.dimensions.unwrap_or(fallback);
        Self {
            width,
            height,
            fps: if fps.is_finite() { fps.max(0.0) } else { 0.0 },
            captured_at_ms,
            bytes: jpeg.len(),
            jpeg_quality: header.quality.unwrap_or(0),
        }
    }

    /// Milliseconds between capture and `now_ms`; zero when clocks are skewed.
    pub fn latency_ms(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.captured_at_ms)
    }

    pub fn to_json(&self, now_ms: u64) -> Value {
        json!({
            "width": self.width, "height": self.height,
            "fps": (f64::from(self.fps) * 10.0).round() / 10.0,
            "captured_at_ms": self.captured_at_ms, "latency_ms": self.latency_ms(now_ms),
            "bytes": self.bytes, "jpeg_quality": self.jpeg_quality,
        })
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct JpegHeader {
    dimensions: Option<(u32, u32)>,
    quality: Option<u8>,
}

/// Annex K luminance quantization table (order is irrelevant for the sum below).
const STD_LUMA_QUANT: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

/// Reads SOF dimensions and estimates the IJG quality factor from the first
/// luminance quantization table. Stops at start-of-scan and never panics.
fn parse_jpeg_header(jpeg: &[u8]) -> JpegHeader {
    let mut header = JpegHeader::default();
    if jpeg.get(..2) != Some(&[0xFF, 0xD8][..]) {
        return header;
    }
    let mut at = 2;
    while at + 4 <= jpeg.len() && jpeg[at] == 0xFF {
        let marker = jpeg[at + 1];
        if marker == 0xFF {
            at += 1;
            continue;
        }
        let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        let Some(body) = length
            .checked_sub(2)
            .and_then(|size| jpeg.get(at + 4..at + 4 + size))
        else {
            break;
        };
        match marker {
            0xDB if header.quality.is_none() => header.quality = estimate_quality(body),
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) && body.len() >= 5 => {
                let height = u32::from(u16::from_be_bytes([body[1], body[2]]));
                let width = u32::from(u16::from_be_bytes([body[3], body[4]]));
                if width > 0 && height > 0 {
                    header.dimensions = Some((width, height));
                }
            }
            0xDA => break,
            _ => {}
        }
        at += 2 + length;
    }
    header
}

/// Estimates quality from the first table of a DQT segment, which IJG-style
/// encoders (including the host's) always emit as the luminance table 0.
fn estimate_quality(dqt: &[u8]) -> Option<u8> {
    let (&info, table) = dqt.split_first()?;
    if info & 0x0F != 0 {
        return None;
    }
    let sum: u32 = if info >> 4 == 0 {
        table.get(..64)?.iter().map(|&v| u32::from(v)).sum()
    } else {
        table
            .get(..128)?
            .chunks_exact(2)
            .map(|pair| u32::from(u16::from_be_bytes([pair[0], pair[1]])))
            .sum()
    };
    let reference: u32 = STD_LUMA_QUANT.iter().map(|&v| u32::from(v)).sum();
    let scale = f64::from(sum) * 100.0 / f64::from(reference);
    let quality = if scale <= 100.0 {
        (200.0 - scale) / 2.0
    } else {
        5000.0 / scale
    };
    Some(quality.round().clamp(1.0, 100.0) as u8)
}

/// Largest wheel delta a single mobile gesture may inject (100 notches).
pub const MAX_SCROLL_DELTA: i32 = 120 * 100;

/// Maps a normalized touch/trackpad point onto a `width`x`height` surface.
/// Inputs are clamped to `0.0..=1.0` (NaN maps to 0) and the result always
/// lies inside `0..width` / `0..height`; empty surfaces map to the origin.
#[cfg_attr(not(test), allow(dead_code))] // Wired into mobile touch input in Wave 21.
pub fn map_normalized_point(norm_x: f64, norm_y: f64, width: i32, height: i32) -> (i32, i32) {
    fn axis(norm: f64, size: i32) -> i32 {
        if size <= 0 {
            return 0;
        }
        let norm = if norm.is_nan() {
            0.0
        } else {
            norm.clamp(0.0, 1.0)
        };
        let last = i64::from(size) - 1;
        // `last` <= i32::MAX - 1, so the clamped result always fits in i32.
        ((norm * last as f64).round() as i64).clamp(0, last) as i32
    }
    (axis(norm_x, width), axis(norm_y, height))
}

/// Converts a two-finger pan/pinch delta into wheel deltas. Non-finite deltas
/// yield 0, negative or non-finite sensitivity is treated as 0, and results
/// are clamped to `±MAX_SCROLL_DELTA`.
#[cfg_attr(not(test), allow(dead_code))] // Wired into mobile touch input in Wave 21.
pub fn map_pinch_scroll(delta_x: f64, delta_y: f64, sensitivity: f64) -> (i32, i32) {
    let sensitivity = if sensitivity.is_finite() {
        sensitivity.max(0.0)
    } else {
        0.0
    };
    let limit = f64::from(MAX_SCROLL_DELTA);
    let axis = |delta: f64| {
        if delta.is_finite() {
            (delta * sensitivity).round().clamp(-limit, limit) as i32
        } else {
            0
        }
    };
    (axis(delta_x), axis(delta_y))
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
        let negotiated_size = (negotiated.w, negotiated.h);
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
                let mut current_fps = 0f32;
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
                            let measured = f64::from(count) / last_measurement.elapsed().as_secs_f64().max(0.1);
                            current_fps = measured as f32;
                            telemetry["fps"] = json!(measured.round() as u32);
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
                                        let captured_at_ms = if inner.ts_ms == 0 { timestamp() } else { inner.ts_ms };
                                        let meta = ViewerFrameMeta::from_jpeg(&inner.payload, negotiated_size, current_fps, captured_at_ms);
                                        frames.send_replace(Some(Frame { seq: inner.seq, jpeg: STANDARD.encode(inner.payload), flags: inner.flags, meta }));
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
            .map(|f| json!({"seq": f.seq, "jpeg": f.jpeg, "chroma_444": f.flags & tetherpane_protocol::frame_flags::CHROMA_444 != 0,
                "meta": f.meta.to_json(timestamp())}));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg_with(width: u16, height: u16, quality: u8) -> Vec<u8> {
        let mut out = Vec::new();
        let rgb = vec![128u8; usize::from(width) * usize::from(height) * 3];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
            .encode(
                &rgb,
                u32::from(width),
                u32::from(height),
                image::ExtendedColorType::Rgb8,
            )
            .expect("encode test jpeg");
        out
    }

    #[test]
    fn normalized_point_scales_and_clamps() {
        assert_eq!(map_normalized_point(0.0, 0.0, 1920, 1080), (0, 0));
        assert_eq!(map_normalized_point(1.0, 1.0, 1920, 1080), (1919, 1079));
        assert_eq!(map_normalized_point(0.5, 0.5, 1921, 1081), (960, 540));
        assert_eq!(map_normalized_point(-3.0, 7.5, 800, 600), (0, 599));
        assert_eq!(
            map_normalized_point(f64::NAN, f64::INFINITY, 800, 600),
            (0, 599)
        );
        assert_eq!(
            map_normalized_point(f64::NEG_INFINITY, 0.25, 800, 601),
            (0, 150)
        );
        assert_eq!(map_normalized_point(0.7, 0.7, 0, -5), (0, 0));
        assert_eq!(map_normalized_point(0.7, 0.3, 1, 1), (0, 0));
        assert_eq!(
            map_normalized_point(1.0, 1.0, i32::MAX, i32::MAX),
            (i32::MAX - 1, i32::MAX - 1)
        );
    }

    #[test]
    fn pinch_scroll_applies_sensitivity_and_bounds() {
        assert_eq!(map_pinch_scroll(10.0, -20.0, 1.0), (10, -20));
        assert_eq!(map_pinch_scroll(10.0, -20.0, 2.5), (25, -50));
        assert_eq!(map_pinch_scroll(0.4, -0.6, 1.0), (0, -1));
        assert_eq!(
            map_pinch_scroll(1e12, -1e12, 1.0),
            (MAX_SCROLL_DELTA, -MAX_SCROLL_DELTA)
        );
        assert_eq!(map_pinch_scroll(f64::NAN, f64::INFINITY, 1.0), (0, 0));
        assert_eq!(map_pinch_scroll(50.0, 50.0, -1.0), (0, 0));
        assert_eq!(map_pinch_scroll(50.0, 50.0, f64::NAN), (0, 0));
    }

    #[test]
    fn frame_meta_reads_jpeg_header_and_reports_latency() {
        for quality in [35u8, 75, 92] {
            let jpeg = jpeg_with(64, 48, quality);
            let meta = ViewerFrameMeta::from_jpeg(&jpeg, (1, 1), 59.94, 1_000);
            assert_eq!((meta.width, meta.height), (64, 48));
            assert_eq!(meta.bytes, jpeg.len());
            assert!(
                meta.jpeg_quality.abs_diff(quality) <= 2,
                "estimated {} for {quality}",
                meta.jpeg_quality
            );
            let value = meta.to_json(1_045);
            assert_eq!(value["latency_ms"], 45);
            assert_eq!(value["fps"], 59.9);
            assert_eq!(value["width"], 64);
            assert_eq!(value["jpeg_quality"], meta.jpeg_quality);
        }
        let fallback = ViewerFrameMeta::from_jpeg(b"not a jpeg", (1280, 720), f32::NAN, 500);
        assert_eq!((fallback.width, fallback.height), (1280, 720));
        assert_eq!(
            (fallback.jpeg_quality, fallback.fps, fallback.bytes),
            (0, 0.0, 10)
        );
        assert_eq!(fallback.latency_ms(100), 0);
        let truncated = jpeg_with(16, 16, 80);
        for end in 0..truncated.len().min(700) {
            let _ = parse_jpeg_header(&truncated[..end]);
        }
    }
}
