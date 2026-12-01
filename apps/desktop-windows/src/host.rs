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
use ed25519_dalek::SigningKey;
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
use tetherpane_protocol::{EntitlementClaims, Tier};
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle, time};
use tower::ServiceExt;

use crate::{
    assistant::{atomic_write, Assistant},
    mobile, AppResult,
};

pub struct Host {
    pub local: Arc<LocalHost>,
    address: SocketAddr,
    discovery: DiscoveryResponder,
    closing: oneshot::Sender<()>,
    task: JoinHandle<std::io::Result<()>>,
}

#[derive(Serialize, Deserialize)]
struct Identity {
    host_id: String,
    signing_key: [u8; 32],
    devices: HashMap<String, PairedDeviceRecord>,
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
            ..HostConfig::default()
        });
        let mut saved_mesh = None;
        if let Some(file) = &identity {
            match fs::read(file) {
                Ok(bytes) => {
                    let saved: Identity = serde_json::from_slice(&bytes)?;
                    let state = Arc::get_mut(&mut state).expect("fresh sharing state");
                    state.host_id = saved.host_id.clone();
                    state.host_signing_key = SigningKey::from_bytes(&saved.signing_key);
                    state.entitlement_verifying_key = state.host_verifying_key();
                    *state.devices.get_mut().unwrap() = saved.devices;
                    *state.kvm.get_mut().unwrap() = KvmManager::new(saved.host_id);
                    saved_mesh = saved.kvm;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        {
            let mut claims = state.entitlement.write().unwrap();
            *claims = EntitlementClaims::for_tier(
                "local-ultra",
                "local-user",
                &state.host_id,
                &state.hardware_fp_hash,
                Tier::Ultra,
                claims.issued_at_unix,
                claims.expires_at_unix,
            );
        }
        if let Some(mesh) = saved_mesh {
            let mode = state.tier_caps().kvm_mode;
            if let Err(error) = state.kvm.write().unwrap().update_mesh(
                mesh.enabled,
                mesh.clipboard_sync_enabled,
                mesh.peers,
                mode,
            ) {
                tracing::warn!(%error, "Could not restore the saved KVM topology");
            }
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
            kvm: Some(self.state.kvm.read().unwrap().snapshot()),
        };
        atomic_write(file, &serde_json::to_vec(&snapshot)?)
    }

    pub async fn api(&self, method: Method, uri: &str, body: &Value) -> AppResult<Value> {
        let changed = method != Method::GET
            && (uri.starts_with("/local/v1/devices/") || uri == "/local/v1/kvm");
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
    pub async fn start(
        smoke: bool,
        preview: bool,
        local: Arc<LocalHost>,
        assistant: Arc<Assistant>,
    ) -> AppResult<Self> {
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
        let app = local
            .router
            .clone()
            .merge(mobile::router_with_v2(
                local.state.clone(),
                assistant.clone(),
                mobile_v2_handlers(local.clone(), assistant),
            ))
            .layer(middleware::from_fn_with_state(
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

    pub fn http_address(&self) -> SocketAddr {
        self.address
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
        && !path.starts_with("/local/v1/voice/")
        && !path.starts_with("/local/v1/media/")
        && !path.starts_with("/local/v1/conversations/")
        && !path.starts_with("/api/mobile/v2/")
        && !matches!(
            path,
            "/local/v1/stream"
                | "/local/v1/displays"
                | "/local/v1/displays/virtual"
                | "/local/v1/privacy-curtain"
                | "/local/v1/conversations"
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

/// Live PC hooks behind the authenticated `/api/mobile/v2/*` routes.
pub fn mobile_v2_handlers(local: Arc<LocalHost>, assistant: Arc<Assistant>) -> mobile::MobileV2Handlers {
    fn hook<F, Fut>(assistant: &Arc<Assistant>, action: F) -> Option<mobile::MobileV2Hook>
    where
        F: Fn(Arc<Assistant>, Value) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = AppResult<Value>> + Send + 'static,
    {
        let assistant = assistant.clone();
        Some(mobile::mobile_v2_hook(move |params| action(assistant.clone(), params)))
    }
    let quick_local = local;
    mobile::MobileV2Handlers {
        on_catalog: hook(&assistant, |assistant, _| async move {
            let ides = assistant.dispatch("ide.scan", &Value::Null).await?;
            let catalog = assistant.dispatch("model.catalog", &json!({})).await?;
            Ok(json!({"installed_ides": ides["ides"],
                "models": crate::assistant::catalog_models(&catalog)}))
        }),
        on_telemetry: hook(&assistant, |assistant, _| async move {
            assistant.dispatch("system.telemetry", &json!({})).await
        }),
        on_git_radar: hook(&assistant, |assistant, params| async move {
            assistant
                .dispatch("git.radar", &json!({"workdir": params["workdir"]}))
                .await
        }),
        on_templates: hook(&assistant, |assistant, _| async move {
            let templates = assistant.dispatch("workflow.templates", &json!({})).await?;
            let history = assistant
                .dispatch("workflow.history", &json!({"limit": 15}))
                .await?;
            Ok(json!({"templates": templates["templates"], "history": history["runs"]}))
        }),
        on_acp_run: hook(&assistant, |assistant, params| async move {
            mobile_acp_run(&assistant, &params).await
        }),
        on_arena_run: hook(&assistant, |assistant, mut params| async move {
            if let Some(fields) = params.as_object_mut() {
                fields.remove("device_id");
            }
            assistant.dispatch("arena.run", &params).await
        }),
        on_quick_action: hook(&assistant, move |assistant, params| {
            let local = quick_local.clone();
            async move { mobile_quick_action(&local, &assistant, &params).await }
        }),
    }
}

/// Runs a template, a supplied graph, or a one-step prompt as a saved ACP workflow.
async fn mobile_acp_run(assistant: &Assistant, p: &Value) -> AppResult<Value> {
    let mut graph = if let Some(template) = p["template_id"].as_str() {
        let templates = assistant.dispatch("workflow.templates", &json!({})).await?;
        templates["templates"]
            .as_array()
            .and_then(|list| list.iter().find(|item| item["id"] == template))
            .map(|item| item["graph"].clone())
            .ok_or_else(|| format!("Unknown ACP template {template}"))?
    } else if p["graph"].is_object() {
        p["graph"].clone()
    } else {
        let mut config = json!({});
        for key in ["agent", "model"] {
            if let Some(value) = p[key].as_str() {
                config[key] = json!(value);
            }
        }
        json!({"name": "Mobile task", "nodes": [{"id": "step_1", "kind": "agent",
            "label": "Mobile task", "config": config}], "edges": []})
    };
    if graph["name"].as_str().is_none_or(|name| name.trim().is_empty()) {
        graph["name"] = json!("Mobile task");
    }
    if graph["edges"].is_null() {
        graph["edges"] = json!([]);
    }
    let auto_approve = p["auto_approve"] == true;
    graph["auto_approve"] = json!(auto_approve);
    let created = assistant.dispatch("workflow.create", &graph).await?;
    let id = created["id"].as_str().ok_or("Workflow was not created")?.to_owned();
    let mut result = assistant
        .dispatch("workflow.run", &json!({"id": id, "prompt": p["prompt"]}))
        .await?;
    let nodes = graph["nodes"].as_array().map_or(0, Vec::len);
    for _ in 0..nodes {
        let Some(gate) = result["paused_node_id"].as_str().filter(|_| auto_approve) else {
            break;
        };
        let gate = gate.to_owned();
        result = assistant
            .dispatch("workflow.approve_gate", &json!({"id": id, "node_id": gate}))
            .await?;
    }
    Ok(result)
}

/// Executes one allowlisted quick action from `mobile::QUICK_ACTIONS`.
async fn mobile_quick_action(local: &LocalHost, assistant: &Assistant, p: &Value) -> AppResult<Value> {
    let payload = &p["payload"];
    match p["action"].as_str().unwrap_or_default() {
        "focus_window" => mobile_focus_window(payload, assistant.headless),
        "stop_speaking" => assistant.dispatch("voice.stop", &json!({})).await,
        "capture_snapshot" => {
            let mut params = json!({"op": "capture_screen"});
            params["hwnd"] = payload["hwnd"].clone();
            crate::desktop::action(&params, assistant.headless)
        }
        "refresh_models" => {
            let catalog = assistant
                .dispatch("model.catalog", &json!({"refresh": true}))
                .await?;
            Ok(json!({"models": crate::assistant::catalog_models(&catalog)}))
        }
        action @ ("lock_input" | "unlock_input") => {
            local
                .api(
                    Method::POST,
                    "/local/v1/privacy-curtain",
                    &json!({"enabled": action == "lock_input"}),
                )
                .await
        }
        other => Err(format!("Unsupported quick action {other}").into()),
    }
}

fn mobile_focus_window(payload: &Value, headless: bool) -> AppResult<Value> {
    let mut handle = None;
    for field in ["hwnd", "window_handle"] {
        let value = match &payload[field] {
            Value::Null => continue,
            Value::String(s) if s.trim().is_empty() => continue,
            Value::String(s) => s.trim().parse::<u64>()?,
            v => v.as_u64().ok_or("Expected an unsigned window handle")?,
        };
        if value != 0 {
            handle = Some(value);
            break;
        }
    }
    if handle.is_none() && !headless {
        let list = crate::desktop::action(&json!({"op": "list_windows"}), false)?;
        handle = list["windows"].as_array().and_then(|windows| {
            windows.iter().find(|w| w["title"] == "TetherPane")
                .or_else(|| windows.first())
                .and_then(|w| w["hwnd"].as_u64())
        });
    }
    let Some(hwnd) = handle else {
        return Ok(json!({"focused": false, "reason": "No visible window"}));
    };
    let mut result = crate::desktop::action(&json!({"op": "focus_window", "hwnd": hwnd}), headless)?;
    result["hwnd"] = json!(hwnd);
    result["focused"] = result["performed"].clone();
    Ok(result)
}

#[test]
fn mobile_focus_window_with_omitted_handle_is_a_headless_noop() -> AppResult<()> {
    let request = mobile::validate_quick_action(&json!({"action": "focus_window"}))?;
    let result = mobile_focus_window(&request["payload"], true)?;
    assert_eq!(result["focused"], false);
    assert_eq!(result["reason"], "No visible window");
    Ok(())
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
