use std::{
    collections::HashMap,
    env, fs,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    body::{to_bytes, Body},
    extract::{ConnectInfo, Request, State},
    http::{Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    Router,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tetherpane_host::{
    build_router,
    capture::CaptureMode,
    discovery::DiscoveryResponder,
    kvm::{KvmManager, KvmMeshState},
    relay_client::{self, AttachRequest},
    state::{HostConfig, HostState, PairedDeviceRecord},
};
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle, time};
use tower::ServiceExt;

use crate::{assistant::atomic_write, AppResult};

pub struct Host {
    pub local: Arc<LocalHost>,
    pub address: SocketAddr,
    discovery: DiscoveryResponder,
    closing: oneshot::Sender<()>,
    task: JoinHandle<std::io::Result<()>>,
}

#[derive(Serialize, Deserialize)]
struct Identity {
    host_id: String,
    signing_key: [u8; 32],
    devices: HashMap<String, PairedDeviceRecord>,
    entitlement: Option<String>,
    #[serde(default)]
    kvm: Option<KvmMeshState>,
}

pub struct LocalHost {
    pub state: Arc<HostState>,
    router: Router,
    identity: Option<PathBuf>,
    save_lock: Mutex<()>,
}

impl LocalHost {
    pub fn new(
        addr: SocketAddr,
        synthetic: bool,
        preview: bool,
        identity: Option<PathBuf>,
    ) -> AppResult<Arc<Self>> {
        let verifying_key = if identity.is_some() {
            entitlement_key()?
        } else {
            None
        };
        let mut state = HostState::new(HostConfig {
            bind_addr: addr.to_string(),
            capture_mode: if synthetic {
                CaptureMode::SyntheticOnly
            } else {
                CaptureMode::LiveDxgiWithFallback
            },
            privacy_software_only: synthetic || preview,
            audio_synthetic_only: synthetic,
            input_dry_run: synthetic || preview,
            entitlement_verifying_key: verifying_key,
            ..HostConfig::default()
        });
        if let Some(file) = &identity {
            match fs::read(file) {
                Ok(bytes) => {
                    let saved: Identity = serde_json::from_slice(&bytes)?;
                    let state = Arc::get_mut(&mut state).expect("fresh sharing state");
                    state.host_id = saved.host_id.clone();
                    state.host_signing_key = SigningKey::from_bytes(&saved.signing_key);
                    state.entitlement_verifying_key =
                        verifying_key.unwrap_or_else(|| state.host_verifying_key());
                    state.entitlement.get_mut().unwrap().host_id = saved.host_id.clone();
                    *state.devices.get_mut().unwrap() = saved.devices;
                    *state.kvm.get_mut().unwrap() = KvmManager::new(saved.host_id);
                    if let Some(token) = saved.entitlement {
                        let _ = state.apply_entitlement_token(&token);
                    }
                    if let Some(mesh) = saved.kvm {
                        let mode = state.tier_caps().kvm_mode;
                        let _ = state.kvm.get_mut().unwrap().update_mesh(
                            mesh.enabled,
                            mesh.clipboard_sync_enabled,
                            mesh.peers,
                            mode,
                        );
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        if preview {
            let mut claims = state.entitlement.write().unwrap();
            *claims = tetherpane_protocol::EntitlementClaims::for_tier(
                "preview",
                "local",
                &state.host_id,
                &state.hardware_fp_hash,
                tetherpane_protocol::Tier::Ultra,
                claims.issued_at_unix,
                claims.expires_at_unix,
            );
        }
        let router = build_router(state.clone());
        let local = Arc::new(Self {
            state,
            router,
            identity,
            save_lock: Mutex::new(()),
        });
        local.save()?;
        Ok(local)
    }

    fn save(&self) -> AppResult<()> {
        let Some(file) = &self.identity else {
            return Ok(());
        };
        let _guard = self.save_lock.lock().unwrap();
        let snapshot = Identity {
            host_id: self.state.host_id.clone(),
            signing_key: self.state.host_signing_key.to_bytes(),
            devices: self.state.devices.read().unwrap().clone(),
            entitlement: self.state.cached_entitlement_token.read().unwrap().clone(),
            kvm: Some(self.state.kvm.read().unwrap().snapshot()),
        };
        atomic_write(file, &serde_json::to_vec(&snapshot)?)
    }

    pub async fn api(&self, method: Method, uri: &str, body: &Value) -> AppResult<Value> {
        let changed = method != Method::GET
            && (uri.starts_with("/local/v1/devices/")
                || matches!(uri, "/local/v1/entitlement" | "/local/v1/kvm"));
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("host", "localhost")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(body)?))?;
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 0))));
        let response = self.router.clone().oneshot(request).await?;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024).await?;
        let data: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(data["message"]
                .as_str()
                .or_else(|| data["error"].as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned())
                .into());
        }
        if changed {
            self.save()?;
        }
        Ok(data)
    }
}

impl Host {
    pub async fn start(smoke: bool, preview: bool, local: Arc<LocalHost>) -> AppResult<Self> {
        let bind = if smoke || preview {
            "127.0.0.1:0".into()
        } else {
            env::var("TETHERPANE_BIND").unwrap_or_else(|_| "0.0.0.0:19420".into())
        };
        let listener = TcpListener::bind(bind.parse::<SocketAddr>()?).await?;
        let address = listener.local_addr()?;
        *local.state.bind_addr.write().unwrap() = address.to_string();
        let discovery = DiscoveryResponder::default();
        if !preview {
            let bind = if smoke {
                "127.0.0.1:0".into()
            } else {
                env::var("TETHERPANE_DISCOVERY_ADDR").unwrap_or_else(|_| "0.0.0.0:38444".into())
            };
            discovery
                .start(
                    bind.parse()?,
                    address.port(),
                    &local.state.host_id,
                    &local.state.host_name,
                )
                .await?;
        }
        let app = local.router.clone().layer(middleware::from_fn_with_state(
            local.clone(),
            transport_only,
        ));
        let (closing, shutdown) = oneshot::channel();
        let task = tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async {
                let _ = shutdown.await;
            })
            .await
        });
        Ok(Self {
            local,
            address,
            discovery,
            closing,
            task,
        })
    }

    pub async fn probe_address(&self) -> Option<SocketAddr> {
        self.discovery.status().await.bind_addr
    }

    pub async fn stop(self) -> AppResult<()> {
        let Self {
            local,
            discovery,
            closing,
            mut task,
            ..
        } = self;
        local.state.disconnect_all_sessions();
        drop(discovery);
        let _ = closing.send(());
        relay_client::detach(&local.state).await;
        let deadline = time::Instant::now() + Duration::from_secs(5);
        let shutdown = match time::timeout_at(deadline, &mut task).await {
            Ok(result) => result
                .map_err(std::io::Error::other)
                .and_then(|result| result),
            Err(_) => {
                task.abort();
                let _ = task.await;
                Ok(())
            }
        };
        while !local.state.active_sessions.lock().unwrap().is_empty() {
            if time::Instant::now() >= deadline {
                local.state.privacy.set_enabled(false);
                return Err("Timed out waiting for display topology rollback".into());
            }
            time::sleep(Duration::from_millis(20)).await;
        }
        local.state.privacy.set_enabled(false);
        shutdown?;
        Ok(())
    }
}

async fn transport_only(
    State(local): State<Arc<LocalHost>>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    let changed = (request.method() == Method::POST && path == "/local/v1/pairing/redeem")
        || (request.method() == Method::DELETE && path.starts_with("/local/v1/devices/"));
    if !changed
        && !matches!(
            path,
            "/local/v1/stream"
                | "/local/v1/displays"
                | "/local/v1/displays/virtual"
                | "/local/v1/privacy-curtain"
        )
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let response = next.run(request).await;
    if changed && response.status().is_success() {
        if let Err(error) = local.save() {
            tracing::error!(%error, "Could not save paired devices");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(json!({"error": "Could not save paired devices"})),
            )
                .into_response();
        }
    }
    response
}

fn entitlement_key() -> AppResult<Option<VerifyingKey>> {
    let Ok(value) = env::var("ENTITLEMENT_ED25519_PUBLIC_KEY_B64") else {
        return Ok(None);
    };
    if value.trim().is_empty() {
        return Ok(None);
    }
    let bytes = STANDARD
        .decode(value.trim())?
        .try_into()
        .map_err(|_| "Expected a 32-byte entitlement signing key")?;
    Ok(Some(VerifyingKey::from_bytes(&bytes)?))
}

pub async fn attach_configured_relay(local: &LocalHost) {
    if let (Ok(relay_url), Ok(relay_ticket)) = (
        env::var("TETHERPANE_RELAY_URL"),
        env::var("TETHERPANE_RELAY_TICKET"),
    ) {
        if !relay_url.trim().is_empty() && !relay_ticket.trim().is_empty() {
            if let Err(error) = relay_client::attach(
                local.state.clone(),
                AttachRequest {
                    relay_url,
                    relay_ticket,
                },
            )
            .await
            {
                tracing::warn!(%error, "Could not attach configured Cloud Relay");
            }
        }
    }
}

pub fn identity_path(root: &Path) -> PathBuf {
    root.join("sharing.json")
}

pub fn offline_address() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::UNSPECIFIED, 19420))
}
