use std::{
    env,
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::VerifyingKey;
use tetherpane_host::{
    build_router,
    capture::CaptureMode,
    relay_client::{self, AttachRequest},
    state::{HostConfig, HostState},
};
use tokio::{net::TcpListener, sync::watch, task::JoinHandle, time};

use crate::AppResult;

pub struct Host {
    pub state: Arc<HostState>,
    pub url: String,
    shutdown: watch::Sender<bool>,
    tasks: Vec<JoinHandle<std::io::Result<()>>>,
}

impl Host {
    pub async fn start(smoke: bool, synthetic: bool) -> AppResult<Self> {
        let bind = if smoke {
            "127.0.0.1:0".into()
        } else {
            env::var("TETHERPANE_BIND").unwrap_or_else(|_| "0.0.0.0:19420".into())
        };
        let listener = TcpListener::bind(bind.parse::<SocketAddr>()?).await?;
        let addr = listener.local_addr()?;
        // A Host bound to a specific LAN interface still needs a loopback admin listener.
        let mut listeners = vec![listener];
        let admin_port = if addr.ip() == Ipv4Addr::UNSPECIFIED || addr.ip() == Ipv4Addr::LOCALHOST {
            addr.port()
        } else {
            let local = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
            let port = local.local_addr()?.port();
            listeners.push(local);
            port
        };
        let state = HostState::new(HostConfig {
            bind_addr: addr.to_string(),
            capture_mode: if synthetic {
                CaptureMode::SyntheticOnly
            } else {
                CaptureMode::LiveDxgiWithFallback
            },
            privacy_software_only: synthetic,
            audio_synthetic_only: synthetic,
            input_dry_run: synthetic,
            entitlement_verifying_key: if smoke { None } else { entitlement_key()? },
            ..HostConfig::default()
        });
        let discovery = if smoke {
            "127.0.0.1:0".into()
        } else {
            env::var("TETHERPANE_DISCOVERY_ADDR").unwrap_or_else(|_| {
                if addr.ip().is_loopback() {
                    "127.0.0.1:38444".into()
                } else {
                    "0.0.0.0:38444".into()
                }
            })
        };
        let discovery_result = state
            .discovery
            .start(
                discovery.parse()?,
                addr.port(),
                &state.host_id,
                &state.host_name,
            )
            .await;
        if let Err(error) = discovery_result {
            if smoke {
                return Err(error.into());
            }
            tracing::warn!(%error, "Could not start LAN discovery");
        }
        if !smoke {
            attach_configured_relay(&state).await;
        }

        let app = build_router(state.clone());
        let (shutdown, _) = watch::channel(false);
        let tasks = listeners
            .into_iter()
            .map(|listener| {
                let mut shutdown = shutdown.subscribe();
                let app = app.clone();
                tokio::spawn(async move {
                    axum::serve(
                        listener,
                        app.into_make_service_with_connect_info::<SocketAddr>(),
                    )
                    .with_graceful_shutdown(async move {
                        let _ = shutdown.wait_for(|closing| *closing).await;
                    })
                    .await
                })
            })
            .collect();
        let url = format!("http://127.0.0.1:{admin_port}/");
        tracing::info!(%addr, %url, "TetherPane Host listening");
        Ok(Self {
            state,
            url,
            shutdown,
            tasks,
        })
    }

    pub async fn stop(mut self) -> AppResult<()> {
        self.state.disconnect_all_sessions();
        self.shutdown.send_replace(true);
        relay_client::detach(&self.state).await;
        let deadline = time::Instant::now() + Duration::from_secs(5);
        for task in &mut self.tasks {
            match time::timeout_at(deadline, &mut *task).await {
                Ok(result) => result??,
                Err(_) => task.abort(),
            }
        }
        // WebSocket upgrade callbacks have their own tasks. Wait for the last topology guard
        // to complete rollback before clearing the curtain and returning to the GUI.
        while !self.state.active_sessions.lock().unwrap().is_empty() {
            if time::Instant::now() >= deadline {
                return Err("Timed out waiting for display topology rollback".into());
            }
            time::sleep(Duration::from_millis(20)).await;
        }
        self.state.privacy.set_enabled(false);
        Ok(())
    }
}

fn entitlement_key() -> AppResult<Option<VerifyingKey>> {
    let Ok(value) = env::var("ENTITLEMENT_ED25519_PUBLIC_KEY_B64") else {
        return Ok(None);
    };
    if value.trim().is_empty() {
        return Ok(None);
    }
    let bytes: [u8; 32] = STANDARD
        .decode(value.trim())?
        .try_into()
        .map_err(|_| "ENTITLEMENT_ED25519_PUBLIC_KEY_B64 must decode to 32 bytes")?;
    Ok(Some(VerifyingKey::from_bytes(&bytes)?))
}

async fn attach_configured_relay(state: &Arc<HostState>) {
    let url = env::var("TETHERPANE_RELAY_URL")
        .ok()
        .filter(|val| !val.trim().is_empty());
    let ticket = env::var("TETHERPANE_RELAY_TICKET")
        .ok()
        .filter(|val| !val.trim().is_empty());
    match (url, ticket) {
        (Some(relay_url), Some(relay_ticket)) => {
            if let Err(error) = relay_client::attach(
                state.clone(),
                AttachRequest {
                    relay_url,
                    relay_ticket,
                },
            )
            .await
            {
                tracing::warn!(%error, "Could not configure relay attachment");
            }
        }
        (None, None) => {}
        _ => tracing::warn!(
            "Set both TETHERPANE_RELAY_URL and TETHERPANE_RELAY_TICKET to attach at startup"
        ),
    }
}
