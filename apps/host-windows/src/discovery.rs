use serde::Serialize;
use std::{
    io,
    net::SocketAddr,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use tokio::{net::UdpSocket, sync::Mutex, task::JoinHandle};

const PROBE: &[u8] = b"TETHERPANE_DISCOVER_V1";

#[derive(Serialize)]
pub struct DiscoveryStatus {
    pub bind_addr: Option<SocketAddr>,
    pub packets_received: u64,
    pub replies_sent: u64,
}

#[derive(Default)]
struct PacketStats {
    received: AtomicU64,
    sent: AtomicU64,
}

struct Listener {
    addr: SocketAddr,
    stats: Arc<PacketStats>,
    task: JoinHandle<()>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Default)]
pub struct DiscoveryResponder {
    listener: Mutex<Option<Listener>>,
}

impl DiscoveryResponder {
    pub async fn start(
        &self,
        bind_addr: SocketAddr,
        http_port: u16,
        host_id: &str,
        host_name: &str,
    ) -> io::Result<SocketAddr> {
        let mut listener = self.listener.lock().await;
        if let Some(listener) = listener.as_ref() {
            return Ok(listener.addr);
        }

        let socket = UdpSocket::bind(bind_addr).await?;
        let addr = socket.local_addr()?;
        let reply = serde_json::to_vec(&serde_json::json!({
            "service": "_tetherpane._tcp.local",
            "host_id": host_id,
            "host_name": host_name,
            "port": http_port,
            "protocol_version": tetherpane_protocol::PROTOCOL_VERSION,
        }))?;
        let stats = Arc::new(PacketStats::default());
        let task_stats = stats.clone();
        let task = tokio::spawn(async move {
            // Windows reports oversized datagrams as errors on short buffers.
            let mut buf = vec![0; 65_536];
            loop {
                let (len, sender) = match socket.recv_from(&mut buf).await {
                    Ok(packet) => packet,
                    Err(error) => {
                        tracing::warn!(%error, "LAN discovery receive failed");
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        continue;
                    }
                };
                task_stats.received.fetch_add(1, Ordering::Relaxed);
                if &buf[..len] == PROBE && socket.send_to(&reply, sender).await.is_ok() {
                    task_stats.sent.fetch_add(1, Ordering::Relaxed);
                }
            }
        });
        *listener = Some(Listener { addr, stats, task });
        Ok(addr)
    }

    pub async fn status(&self) -> DiscoveryStatus {
        match self.listener.lock().await.as_ref() {
            Some(listener) => DiscoveryStatus {
                bind_addr: Some(listener.addr),
                packets_received: listener.stats.received.load(Ordering::Relaxed),
                replies_sent: listener.stats.sent.load(Ordering::Relaxed),
            },
            None => DiscoveryStatus {
                bind_addr: None,
                packets_received: 0,
                replies_sent: 0,
            },
        }
    }
}
