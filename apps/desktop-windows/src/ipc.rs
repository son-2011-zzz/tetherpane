use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
};

use axum::http::Method;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::{
    assistant::{text, Assistant},
    host::{self, Host, LocalHost},
    mcp,
    viewer::{self, Viewer},
    AppResult,
};

pub const APP_URL: &str = "tetherpane://localhost/";
pub const HTML: &str = include_str!("../ui/app.html");

pub fn allowed_origin(uri: &axum::http::Uri) -> bool {
    match (uri.scheme_str(), uri.authority().map(|host| host.as_str())) {
        (Some("tetherpane"), Some("localhost")) | (Some("http"), Some("tetherpane.localhost")) => {
            true
        }
        _ => false,
    }
}

pub fn asset(uri: &axum::http::Uri) -> (u16, &'static str, &'static [u8]) {
    if allowed_origin(uri) {
        match uri.path() {
            "/" | "/app.html" => return (200, "text/html; charset=utf-8", HTML.as_bytes()),
            "/app.js" => {
                return (
                    200,
                    "text/javascript; charset=utf-8",
                    include_bytes!("../ui/app.js"),
                )
            }
            "/app.css" => {
                return (
                    200,
                    "text/css; charset=utf-8",
                    include_bytes!("../ui/app.css"),
                )
            }
            "/hud_palette.js" => {
                return (
                    200,
                    "text/javascript; charset=utf-8",
                    include_str!("../ui/hud_palette.js").as_bytes(),
                )
            }
            "/arena_radar.js" => {
                return (
                    200,
                    "text/javascript; charset=utf-8",
                    include_str!("../ui/arena_radar.js").as_bytes(),
                )
            }
            "/mark.svg" => return (200, "image/svg+xml", include_bytes!("../ui/mark.svg")),
            "/manifest.json" => {
                return (
                    200,
                    "application/json",
                    br#"{"name":"TetherPane","protocol":1}"#,
                )
            }
            _ => {}
        }
    }
    (404, "text/plain; charset=utf-8", b"Not found")
}

#[derive(Deserialize)]
struct Request {
    id: String,
    method: String,
    #[serde(default)]
    params: Value,
}

struct Sharing {
    local: Arc<LocalHost>,
    running: Option<Host>,
    error: Option<String>,
}

#[derive(Default)]
struct Viewing {
    current: Option<Viewer>,
    preview: Option<Host>,
}

impl Viewing {
    async fn disconnect(&mut self) -> AppResult<()> {
        if let Some(current) = self.current.take() {
            current.close().await;
        }
        if let Some(preview) = self.preview.take() {
            preview.stop().await?;
        }
        Ok(())
    }
}

pub struct App {
    pub assistant: Arc<Assistant>,
    sharing: Mutex<Sharing>,
    viewing: Mutex<Viewing>,
    root: PathBuf,
    smoke: bool,
    synthetic: bool,
}

impl App {
    pub fn new(root: PathBuf, smoke: bool, synthetic: bool) -> AppResult<Arc<Self>> {
        let assistant = Arc::new(Assistant::open(root.clone(), smoke)?);
        let local = LocalHost::new(
            host::offline_address(),
            synthetic,
            false,
            Some(host::identity_path(&root)),
        )?;
        Ok(Arc::new(Self {
            assistant,
            root,
            smoke,
            synthetic,
            sharing: Mutex::new(Sharing {
                local,
                running: None,
                error: None,
            }),
            viewing: Mutex::new(Viewing::default()),
        }))
    }

    pub async fn start(&self) -> AppResult<()> {
        if self.assistant.share_preference()? {
            if let Err(error) = self.set_sharing(true, false).await {
                tracing::warn!(%error, "Sharing did not start");
            }
        }
        Ok(())
    }

    async fn set_sharing(&self, enabled: bool, persist: bool) -> AppResult<Value> {
        let mut sharing = self.sharing.lock().await;
        let result = self.change_sharing(&mut sharing, enabled).await;
        sharing.error = result.as_ref().err().map(ToString::to_string);
        result?;
        if persist {
            self.assistant.set_share_preference(enabled)?;
        }
        Ok(json!({"enabled": sharing.running.is_some()}))
    }

    async fn change_sharing(&self, sharing: &mut Sharing, enabled: bool) -> AppResult<()> {
        if enabled && sharing.running.is_none() {
            let local = LocalHost::new(
                host::offline_address(),
                self.synthetic,
                false,
                Some(host::identity_path(&self.root)),
            )?;
            let host =
                Host::start(self.smoke, false, local.clone(), self.assistant.clone()).await?;
            if !self.smoke {
                host::attach_configured_relay(&local).await;
            }
            sharing.local = local;
            sharing.running = Some(host);
        } else if !enabled {
            if let Some(running) = sharing.running.take() {
                running.stop().await?;
            }
        }
        Ok(())
    }

    pub async fn stop(&self) -> AppResult<()> {
        let viewer = self.viewing.lock().await.disconnect().await;
        let sharing = self.set_sharing(false, false).await;
        let voice = self.assistant.dispatch("voice.stop", &json!({})).await;
        viewer.and(sharing).and(voice).map(|_| ())
    }

    pub async fn handle(&self, raw: &str) -> (String, Value) {
        let request = match serde_json::from_str::<Request>(raw) {
            Ok(request) => request,
            Err(_) => {
                return (
                    String::new(),
                    json!({"ok":false,"error":"Malformed IPC request"}),
                )
            }
        };
        let result = self.dispatch(&request.method, &request.params).await;
        let reply = match result {
            Ok(value) => json!({"ok": true, "result": value}),
            Err(error) => json!({"ok": false, "error": error.to_string()}),
        };
        (request.id, reply)
    }

    async fn home(&self) -> AppResult<Value> {
        let (status, sharing, sharing_error) = {
            let sharing = self.sharing.lock().await;
            let status = sharing
                .local
                .api(Method::GET, "/local/v1/status", &Value::Null)
                .await?;
            (status, sharing.running.is_some(), sharing.error.clone())
        };
        let recent = self.assistant.dispatch("chat.list", &Value::Null).await?;
        Ok(json!({
            "sharing": sharing, "sharing_error": sharing_error,
            "pc_name": status["host_name"], "pc_id": status["host_id"], "privacy": status["privacy_active"],
            "displays": status["displays_count"], "paired_devices": status["paired_devices_count"],
            "sessions": status["active_sessions"],
            "assistant": self.assistant.status().await?,
            "recent": recent.as_array().into_iter().flatten().take(4).map(|chat| json!({
                "id": chat["id"], "title": chat["title"], "pinned": chat["pinned"],
            })).collect::<Vec<_>>()
        }))
    }

    fn lan_addresses(&self) -> AppResult<Vec<IpAddr>> {
        if self.smoke {
            return Ok(vec![Ipv4Addr::new(192, 0, 2, 1).into()]);
        }
        let addresses = if_addrs::get_if_addrs()?
            .into_iter()
            .filter_map(|interface| {
                let ip = interface.ip();
                (!ip.is_loopback() && !ip.is_unspecified() && !ip.is_multicast()).then_some(ip)
            })
            .collect::<std::collections::BTreeSet<_>>();
        Ok(addresses.into_iter().collect())
    }

    pub async fn dispatch(&self, method: &str, p: &Value) -> AppResult<Value> {
        match method {
            "home" => self.home().await,
            "dashboard.overview" => {
                let mut dashboard = self.home().await?;
                dashboard["model_catalog"] = dashboard["assistant"]["model_catalog"].clone();
                dashboard["configured_providers"] =
                    dashboard["assistant"]["configured_providers"].clone();
                let host_id = text(&dashboard, "pc_id")?;
                let digest = Sha256::digest(host_id);
                let code = u32::from_be_bytes(digest[..4].try_into()?) % 1_000_000_000;
                dashboard["pc_code_9digit"] = json!(format!(
                    "{:03}-{:03}-{:03}",
                    code / 1_000_000,
                    code / 1_000 % 1_000,
                    code % 1_000
                ));
                let port = self
                    .sharing
                    .lock()
                    .await
                    .running
                    .as_ref()
                    .map_or(host::offline_address().port(), |host| {
                        host.http_address().port()
                    });
                let addresses = self.lan_addresses()?;
                dashboard["lan_addrs"] = json!(addresses
                    .iter()
                    .map(|ip| SocketAddr::new(*ip, port))
                    .collect::<Vec<_>>());
                dashboard["lan_addresses"] = json!(addresses);
                dashboard["prefs"] = self.assistant.dispatch("prefs.get", &Value::Null).await?;
                dashboard["ides"] =
                    self.assistant.dispatch("ide.scan", &Value::Null).await?["ides"].take();
                dashboard["hardware"] = self
                    .assistant
                    .dispatch("system.hardware", &Value::Null)
                    .await?;
                Ok(dashboard)
            }

            "share.set" => {
                self.set_sharing(
                    p["enabled"].as_bool().ok_or("Expected sharing state")?,
                    true,
                )
                .await
            }
            "share.toggle" => {
                let mut sharing = self.sharing.lock().await;
                let enabled = sharing.running.is_none();
                let result = self.change_sharing(&mut sharing, enabled).await;
                sharing.error = result.as_ref().err().map(ToString::to_string);
                result?;
                self.assistant.set_share_preference(enabled)?;
                Ok(json!({"enabled": enabled}))
            }
            "share.discovery" => {
                let sharing = self.sharing.lock().await;
                let (addr, lan) = if let Some(running) = &sharing.running {
                    let lan = self
                        .lan_addresses()?
                        .into_iter()
                        .find(IpAddr::is_ipv4)
                        .map(|ip| SocketAddr::new(ip, running.http_address().port()));
                    (running.probe_address().await, lan)
                } else {
                    (None, None)
                };
                Ok(json!({"address": addr, "lan_address": lan}))
            }
            "share.invite" => {
                self.local_api(Method::POST, "/local/v1/pairing/invite", p, true)
                    .await
            }
            "share.displays" => {
                self.local_api(Method::GET, "/local/v1/displays", p, false)
                    .await
            }
            "share.display.active" => {
                self.local_api(Method::POST, "/local/v1/displays/active", p, false)
                    .await
            }
            "share.display.virtual" => {
                self.local_api(Method::POST, "/local/v1/displays/virtual", p, true)
                    .await
            }
            "share.privacy" => {
                self.local_api(Method::POST, "/local/v1/privacy-curtain", p, true)
                    .await
            }
            "share.privacy.toggle" => {
                let sharing = self.sharing.lock().await;
                if sharing.running.is_none() {
                    return Err("Turn on Share This PC first".into());
                }
                let enabled = !sharing.local.state.privacy.is_active();
                sharing
                    .local
                    .api(
                        Method::POST,
                        "/local/v1/privacy-curtain",
                        &json!({"enabled": enabled}),
                    )
                    .await
            }
            "share.kvm.get" => self.local_api(Method::GET, "/local/v1/kvm", p, false).await,
            "share.kvm.set" => self.local_api(Method::PUT, "/local/v1/kvm", p, false).await,
            "share.clipboard.get" => {
                self.local_api(Method::GET, "/local/v1/kvm/clipboard", p, true)
                    .await
            }
            "share.clipboard.set" => {
                self.local_api(Method::POST, "/local/v1/kvm/clipboard", p, true)
                    .await
            }
            "share.clipboard.clear" => {
                self.local_api(Method::DELETE, "/local/v1/kvm/clipboard", p, true)
                    .await
            }
            "share.devices" => {
                self.local_api(Method::GET, "/local/v1/devices", p, false)
                    .await
            }
            "share.device.lock" | "share.device.revoke" => {
                let id = text(p, "id")?;
                if id.is_empty()
                    || !id
                        .bytes()
                        .all(|ch| ch.is_ascii_hexdigit() || b"v-".contains(&ch))
                {
                    return Err("Invalid device ID".into());
                }
                let path = format!("/local/v1/devices/{id}");
                if method == "share.device.lock" {
                    self.local_api(Method::POST, &format!("{path}/lock"), p, false)
                        .await
                } else {
                    self.local_api(Method::DELETE, &path, p, false).await
                }
            }
            "share.relay.status" => {
                self.local_api(Method::GET, "/local/v1/relay/status", p, false)
                    .await
            }
            "share.relay.attach" => {
                self.local_api(Method::POST, "/local/v1/relay/attach", p, true)
                    .await
            }
            "share.relay.detach" => {
                self.local_api(Method::POST, "/local/v1/relay/detach", p, false)
                    .await
            }
            "viewer.scan" => {
                let probe = if self.smoke {
                    let sharing = self.sharing.lock().await;
                    match &sharing.running {
                        Some(host) => host.probe_address().await,
                        None => return Ok(json!([])),
                    }
                } else {
                    None
                };
                viewer::scan(probe).await
            }
            "viewer.pair" => viewer::redeem(text(p, "address")?, &p["invite"]).await,
            "viewer.connect" => {
                let mut viewing = self.viewing.lock().await;
                viewing.disconnect().await?;
                viewing.current = Some(
                    Viewer::connect(
                        text(p, "address")?,
                        p["relay"] == true,
                        text(p, "ticket")?,
                        p["device_id"].as_str().unwrap_or("desktop"),
                        p["sharp"] == true,
                        p["high_quality"] == true,
                    )
                    .await?,
                );
                Ok(viewing.current.as_ref().unwrap().poll(None))
            }
            "viewer.loopback" => {
                self.loopback(p["sharp"] == true, p["high_quality"] == true)
                    .await
            }
            "viewer.disconnect" => {
                self.viewing.lock().await.disconnect().await?;
                Ok(json!({"connected": false}))
            }
            "viewer.poll" => {
                let viewing = self.viewing.lock().await;
                Ok(viewing
                    .current
                    .as_ref()
                    .map(|v| v.poll(p["seq"].as_u64()))
                    .unwrap_or_else(|| json!({"status": {"connected": false}})))
            }
            "viewer.input" | "viewer.control" => {
                let viewing = self.viewing.lock().await;
                let viewer = viewing.current.as_ref().ok_or("Connect to a PC first")?;
                if method == "viewer.input" {
                    viewer.input(serde_json::from_value(p.clone())?).await?;
                } else {
                    viewer.control(serde_json::from_value(p.clone())?).await?;
                }
                Ok(json!({"sent":true}))
            }
            "mcp.list" => Ok(mcp::tools()),
            "mcp.call" => {
                let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":p});
                Ok(mcp::request(&self.assistant, &request)
                    .await
                    .unwrap_or(Value::Null))
            }
            "account.startup" => startup(p["enabled"].as_bool(), self.smoke),
            "account.clear" => self.clear().await,
            _ => self.assistant.dispatch(method, p).await,
        }
    }

    async fn local_api(
        &self,
        method: Method,
        path: &str,
        p: &Value,
        require_sharing: bool,
    ) -> AppResult<Value> {
        let sharing = self.sharing.lock().await;
        if require_sharing && sharing.running.is_none() {
            return Err("Turn on Share This PC first".into());
        }
        sharing.local.api(method, path, p).await
    }

    async fn loopback(&self, sharp: bool, high_quality: bool) -> AppResult<Value> {
        let mut viewing = self.viewing.lock().await;
        viewing.disconnect().await?;
        let state = LocalHost::new("127.0.0.1:0".parse()?, self.synthetic, true, None)?;
        let preview = Host::start(self.smoke, true, state.clone(), self.assistant.clone()).await?;
        let connect = async {
            let invite = state
                .api(
                    Method::POST,
                    "/local/v1/pairing/invite",
                    &json!({"ttl_sec":30}),
                )
                .await?;
            let payload = serde_json::from_str(text(&invite, "qr_payload")?)?;
            let pair = viewer::pairing_request(&payload)?;
            let reply = state
                .api(Method::POST, "/local/v1/pairing/redeem", &pair)
                .await?;
            Viewer::connect(
                &preview.http_address().to_string(),
                false,
                text(&reply, "peer_ticket")?,
                text(&reply, "device_id")?,
                sharp,
                high_quality,
            )
            .await
        }
        .await;
        match connect {
            Ok(current) => {
                let initial = current.poll(None);
                viewing.current = Some(current);
                viewing.preview = Some(preview);
                Ok(initial)
            }
            Err(error) => {
                let _ = preview.stop().await;
                Err(error)
            }
        }
    }

    async fn clear(&self) -> AppResult<Value> {
        self.viewing.lock().await.disconnect().await?;
        let mut sharing = self.sharing.lock().await;
        self.change_sharing(&mut sharing, false).await?;
        let data = self
            .assistant
            .dispatch("account.clear", &Value::Null)
            .await?;
        let path = host::identity_path(&self.root);
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        sharing.local = LocalHost::new(host::offline_address(), self.synthetic, false, Some(path))?;
        self.assistant.set_share_preference(false)?;
        startup(Some(false), self.smoke)?;
        Ok(data)
    }
}

#[cfg(windows)]
fn startup(enabled: Option<bool>, smoke: bool) -> AppResult<Value> {
    use std::{
        os::windows::ffi::OsStrExt,
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
            RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
            REG_OPTION_NON_VOLATILE, REG_SZ,
        },
    };
    if smoke {
        return Ok(json!({"enabled":enabled.unwrap_or(false), "mock":true}));
    }
    let path: Vec<_> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let name: Vec<_> = "TetherPane\0".encode_utf16().collect();
    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }
    let mut raw = null_mut();
    let access = if enabled.is_some() {
        KEY_SET_VALUE | KEY_QUERY_VALUE
    } else {
        KEY_QUERY_VALUE
    };
    let status = unsafe {
        if enabled == Some(true) {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                access,
                null(),
                &mut raw,
                null_mut(),
            )
        } else {
            RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut raw)
        }
    };
    if status == ERROR_FILE_NOT_FOUND && enabled != Some(true) {
        return Ok(json!({"enabled": false}));
    }
    if status != ERROR_SUCCESS {
        return Err(std::io::Error::from_raw_os_error(status as i32).into());
    }
    let key = Key(raw);
    let status = unsafe {
        match enabled {
            Some(true) => {
                let exe = std::env::current_exe()?;
                let command: Vec<_> = [u16::from(b'"')]
                    .into_iter()
                    .chain(exe.as_os_str().encode_wide())
                    .chain([u16::from(b'"'), 0])
                    .collect();
                RegSetValueExW(
                    key.0,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    command.as_ptr().cast(),
                    (command.len() * 2) as u32,
                )
            }
            Some(false) => RegDeleteValueW(key.0, name.as_ptr()),
            None => RegQueryValueExW(
                key.0,
                name.as_ptr(),
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            ),
        }
    };
    if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
        return Err(std::io::Error::from_raw_os_error(status as i32).into());
    }
    Ok(json!({"enabled": enabled.unwrap_or(status == ERROR_SUCCESS)}))
}

#[cfg(not(windows))]
fn startup(enabled: Option<bool>, smoke: bool) -> AppResult<Value> {
    if smoke {
        return Ok(json!({"enabled":enabled.unwrap_or(false), "mock":true}));
    }
    Err("Launch at startup requires Windows".into())
}
