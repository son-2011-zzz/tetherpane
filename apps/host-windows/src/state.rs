use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use chrono::{DateTime, Duration, Utc};
use ed25519_dalek::{SigningKey, VerifyingKey};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::UdpSocket;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    Arc, Mutex, RwLock,
};
use tetherpane_protocol::{
    DisplayDescriptor, EntitlementClaims, EphemeralKeyPair, PeerTicketClaims,
    SignedEntitlementTicket, SignedPeerTicket, Tier, TierCapabilities,
};
use tokio::sync::watch;
use uuid::Uuid;

use crate::{
    capture::CaptureMode,
    displays::{
        compute_virtual_display_origin, detect_vdd_readiness, enumerate_physical_monitors,
        DisplayTopologySnapshot, VirtualDisplayProfile, VirtualDisplayRequest,
    },
    input::InputInjector,
    kvm::KvmManager,
    privacy::PrivacyCurtainController,
};

/// Configuration for running the TetherPane Windows Host daemon.
#[derive(Debug, Clone)]
pub struct HostConfig {
    pub host_name: String,
    pub bind_addr: String,
    pub capture_mode: CaptureMode,
    pub input_dry_run: bool,
    pub privacy_software_only: bool,
    pub audio_synthetic_only: bool,
    /// Optional Ed25519 verifying key used to verify signed cloud `EntitlementTicket`s.
    pub entitlement_verifying_key: Option<VerifyingKey>,
}

impl Default for HostConfig {
    fn default() -> Self {
        let host_name = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "TetherPane-WinHost".to_string());
        Self {
            host_name,
            bind_addr: "127.0.0.1:19420".to_string(),
            capture_mode: CaptureMode::LiveDxgiWithFallback,
            input_dry_run: false,
            privacy_software_only: false,
            audio_synthetic_only: false,
            entitlement_verifying_key: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingInviteRecord {
    pub invite_id: String,
    pub nonce: String,
    pub host_ephemeral_pub_b64: String,
    pub lan_addrs: Vec<String>,
    pub expires_at: DateTime<Utc>,
    pub consumed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    Active,
    Revoked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedDeviceRecord {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub public_key_fp: String,
    pub device_lock_enforced: bool,
    pub status: DeviceStatus,
    pub paired_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveSessionSummary {
    pub session_id: String,
    pub device_id: String,
    pub device_name: String,
    pub transport: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub started_at: DateTime<Utc>,
}

pub struct ActiveSessionHandle {
    pub summary: ActiveSessionSummary,
    pub kill_tx: watch::Sender<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostSettings {
    pub onboarding_completed: bool,
    pub terms_accepted: bool,
    pub initial_mode: String, // "lan_only" | "cloud_account"
    pub auto_start: bool,
    pub uac_service_enabled: bool,
    pub default_privacy_blanking: bool,
    pub device_lock_default: bool,
    pub account_email: Option<String>,
    pub relay_url: String,
    pub transport_mode: String, // "lan" | "relay"
}

impl Default for HostSettings {
    fn default() -> Self {
        Self {
            onboarding_completed: false,
            terms_accepted: false,
            initial_mode: "lan_only".to_string(),
            auto_start: false,
            uac_service_enabled: false,
            default_privacy_blanking: false,
            device_lock_default: false,
            account_email: None,
            relay_url: "wss://relay.tetherpane.local/relay/v1/tunnel".to_string(),
            transport_mode: "lan".to_string(),
        }
    }
}

/// Keep the first viewer's layout until the last stream exits, including
/// an error, cancelled task, or panic unwind.
pub(crate) struct DisplayTopologyGuard {
    state: Arc<HostState>,
    session_id: String,
    audio_stop: Arc<AtomicBool>,
}

struct SessionTopology {
    host: DisplayTopologySnapshot,
    #[cfg(windows)]
    native: Option<crate::displays::NativeDisplayTopology>,
}

impl DisplayTopologyGuard {
    pub(crate) fn register(
        state: Arc<HostState>,
        handle: ActiveSessionHandle,
        audio_stop: Arc<AtomicBool>,
    ) -> Self {
        let session_id = handle.summary.session_id.clone();
        {
            let mut sessions = state
                .active_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let mut baseline = state
                .topology_snapshot
                .write()
                .unwrap_or_else(|e| e.into_inner());
            baseline.get_or_insert_with(|| SessionTopology {
                host: state.snapshot_display_topology(format!("session:{session_id}")),
                #[cfg(windows)]
                native: match state.capture_mode {
                    CaptureMode::SyntheticOnly => None,
                    CaptureMode::LiveDxgiWithFallback => {
                        match crate::displays::NativeDisplayTopology::capture() {
                            Ok(topology) => Some(topology),
                            Err(error) => {
                                tracing::warn!(
                                    ?error,
                                    "Could not snapshot Windows display topology"
                                );
                                None
                            }
                        }
                    }
                },
            });
            if state.shutting_down.load(Ordering::Relaxed) {
                let _ = handle.kill_tx.send(true);
            }
            sessions.insert(session_id.clone(), handle);
        }
        Self {
            state,
            session_id,
            audio_stop,
        }
    }
}

impl Drop for DisplayTopologyGuard {
    fn drop(&mut self) {
        self.audio_stop.store(true, Ordering::Relaxed);
        let mut sessions = self
            .state
            .active_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        sessions.remove(&self.session_id);
        if sessions.is_empty() {
            let mut baseline = self
                .state
                .topology_snapshot
                .write()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(snapshot) = baseline.take() {
                self.state.restore_session_topology(&snapshot);
            }
            self.state.current_fps.store(0, Ordering::Relaxed);
        }
    }
}

/// Shared runtime state for the TetherPane Windows Host daemon.
pub struct HostState {
    pub host_id: String,
    pub host_name: String,
    pub hardware_fp_hash: String,
    pub bind_addr: RwLock<String>,
    pub host_signing_key: SigningKey,
    pub entitlement_verifying_key: VerifyingKey,
    pub capture_mode: CaptureMode,
    pub audio_synthetic_only: bool,

    pub entitlement: RwLock<EntitlementClaims>,
    pub cached_entitlement_token: RwLock<Option<String>>,
    pub invites: RwLock<HashMap<String, PairingInviteRecord>>,
    pub devices: RwLock<HashMap<String, PairedDeviceRecord>>,
    pub active_sessions: Mutex<HashMap<String, ActiveSessionHandle>>,

    pub physical_displays: RwLock<Vec<DisplayDescriptor>>,
    pub virtual_display: RwLock<Option<VirtualDisplayProfile>>,
    pub active_display_id: RwLock<String>,
    pub active_output_index: Arc<AtomicUsize>,
    topology_snapshot: RwLock<Option<SessionTopology>>,
    pub topology_rollbacks_count: AtomicU64,

    pub privacy: PrivacyCurtainController,
    pub input: InputInjector,
    pub kvm: RwLock<KvmManager>,
    pub settings: RwLock<HostSettings>,
    pub relay: crate::relay_client::RelayAttachment,
    pub discovery: crate::discovery::DiscoveryResponder,
    pub bridge_port: RwLock<Result<u16, &'static str>>,
    pub(crate) bridge_client: reqwest::Client,
    shutting_down: AtomicBool,

    pub frames_sent: AtomicU64,
    pub bytes_sent: AtomicU64,
    pub current_fps: AtomicU64,
}

impl HostState {
    pub fn new(config: HostConfig) -> Arc<Self> {
        let host_signing_key = SigningKey::generate(&mut OsRng);
        let entitlement_verifying_key = config
            .entitlement_verifying_key
            .unwrap_or_else(|| host_signing_key.verifying_key());

        let host_id = format!("host-{}", Uuid::new_v4().simple());
        let hardware_fp_hash = compute_hardware_fingerprint(&config.host_name);
        let now = Utc::now().timestamp();
        let default_entitlement = EntitlementClaims::for_tier(
            "local-free",
            "local-user",
            &host_id,
            &hardware_fp_hash,
            Tier::Free,
            now,
            now + 86_400 * 365,
        );

        let physical_displays = enumerate_physical_monitors();
        let active_display_id = physical_displays
            .first()
            .map(|d| d.id.clone())
            .unwrap_or_else(|| "disp-0".to_string());

        Arc::new(Self {
            host_id: host_id.clone(),
            host_name: config.host_name,
            hardware_fp_hash,
            bind_addr: RwLock::new(config.bind_addr),
            host_signing_key,
            entitlement_verifying_key,
            capture_mode: config.capture_mode,
            audio_synthetic_only: config.audio_synthetic_only,
            entitlement: RwLock::new(default_entitlement),
            cached_entitlement_token: RwLock::new(None),
            invites: RwLock::new(HashMap::new()),
            devices: RwLock::new(HashMap::new()),
            active_sessions: Mutex::new(HashMap::new()),
            physical_displays: RwLock::new(physical_displays),
            virtual_display: RwLock::new(None),
            active_display_id: RwLock::new(active_display_id),
            active_output_index: Arc::new(AtomicUsize::new(0)),
            topology_snapshot: RwLock::new(None),
            topology_rollbacks_count: AtomicU64::new(0),
            privacy: PrivacyCurtainController::new(config.privacy_software_only),
            input: InputInjector::new(config.input_dry_run),
            kvm: RwLock::new(KvmManager::new(host_id)),
            settings: RwLock::new(HostSettings::default()),
            relay: crate::relay_client::RelayAttachment::default(),
            discovery: crate::discovery::DiscoveryResponder::default(),
            bridge_port: RwLock::new(Err("bridge_not_configured")),
            bridge_client: reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(std::time::Duration::from_secs(2))
                .timeout(std::time::Duration::from_secs(120))
                .build()
                .expect("loopback bridge HTTP client"),
            shutting_down: AtomicBool::new(false),
            frames_sent: AtomicU64::new(0),
            bytes_sent: AtomicU64::new(0),
            current_fps: AtomicU64::new(0),
        })
    }

    pub fn host_verifying_key(&self) -> VerifyingKey {
        self.host_signing_key.verifying_key()
    }

    pub fn host_pubkey_b64(&self) -> String {
        B64_STD.encode(self.host_verifying_key().to_bytes())
    }

    pub fn tier_caps(&self) -> TierCapabilities {
        let ent = self.entitlement.read().unwrap();
        TierCapabilities {
            tier: ent.tier,
            max_pcs: ent.max_pcs,
            max_res_w: ent.max_res_w,
            max_res_h: ent.max_res_h,
            max_fps: ent.max_fps,
            allow_relay: ent.allow_relay,
            allow_444_stylus: ent.allow_444_stylus,
            allow_device_lock: ent.allow_device_lock,
            kvm_mode: ent.kvm_mode,
            relay_priority: ent.tier.capabilities().relay_priority,
        }
    }

    /// Install and cache an offline-grace Ed25519-signed `EntitlementTicket`.
    pub fn apply_entitlement_token(&self, token: &str) -> Result<EntitlementClaims, String> {
        let signed = SignedEntitlementTicket::decode_compact(token).map_err(|e| e.to_string())?;
        let claims = signed
            .verify(
                &self.entitlement_verifying_key,
                Utc::now().timestamp(),
                Some(&self.hardware_fp_hash),
            )
            .map_err(|e| e.to_string())?;
        *self.entitlement.write().unwrap() = claims.clone();
        *self.cached_entitlement_token.write().unwrap() = Some(token.to_string());
        Ok(claims)
    }

    /// Create a short-lived rotating pairing invite with ephemeral X25519 public key.
    pub fn create_pairing_invite(&self, ttl_sec: i64) -> PairingInviteRecord {
        let ttl = ttl_sec.clamp(30, 900);
        let mut nonce_bytes = [0u8; 16];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = hex::encode(nonce_bytes);
        let ephemeral = EphemeralKeyPair::generate();
        let invite_id = format!("inv-{}", Uuid::new_v4().simple());
        let bind = self.bind_addr.read().unwrap().clone();
        let lan_addrs = detect_lan_addrs(&bind);

        let record = PairingInviteRecord {
            invite_id: invite_id.clone(),
            nonce,
            host_ephemeral_pub_b64: ephemeral.public_key_b64(),
            lan_addrs,
            expires_at: Utc::now() + Duration::seconds(ttl),
            consumed: false,
        };

        let mut map = self.invites.write().unwrap();
        // Clean up expired invites on rotation
        let now = Utc::now();
        map.retain(|_, v| v.expires_at > now && !v.consumed);
        map.insert(invite_id, record.clone());
        record
    }

    /// Sign a local `X-Peer-Ticket` bound to `device_id` and `public_key_fp`.
    pub fn issue_peer_ticket(
        &self,
        device_id: &str,
        public_key_fp: &str,
    ) -> Result<String, String> {
        let now = Utc::now().timestamp();
        let claims = PeerTicketClaims {
            host_id: self.host_id.clone(),
            device_id: device_id.to_string(),
            public_key_fp: public_key_fp.to_string(),
            issued_at_unix: now,
            expires_at_unix: now + 86_400 * 30,
        };
        let signed =
            SignedPeerTicket::sign(&self.host_signing_key, &claims).map_err(|e| e.to_string())?;
        Ok(signed.encode_token())
    }

    /// Verify `X-Peer-Ticket` and ensure the device is paired and not revoked.
    /// Returns `Err((status_code, message))` where revoked devices strictly receive HTTP 403.
    pub fn verify_peer_ticket(&self, token: &str) -> Result<PairedDeviceRecord, (u16, String)> {
        let claims = SignedPeerTicket::decode_and_verify(
            token,
            &self.host_verifying_key(),
            Utc::now().timestamp(),
        )
        .map_err(|e| (401, format!("invalid peer ticket: {e}")))?;

        let devices = self.devices.read().unwrap();
        let Some(dev) = devices.get(&claims.device_id) else {
            return Err((403, "device is not paired or has been removed".to_string()));
        };
        if dev.status == DeviceStatus::Revoked {
            return Err((403, "device has been revoked".to_string()));
        }
        if dev.public_key_fp != claims.public_key_fp {
            return Err((403, "device public key fingerprint mismatch".to_string()));
        }
        Ok(dev.clone())
    }

    /// Immediately revoke a device and terminate any active WebSocket streams belonging to it.
    pub fn revoke_device(&self, device_id: &str) -> Result<usize, String> {
        {
            let mut devices = self.devices.write().unwrap();
            let Some(dev) = devices.get_mut(device_id) else {
                return Err(format!("device {device_id} not found"));
            };
            dev.status = DeviceStatus::Revoked;
            dev.revoked_at = Some(Utc::now());
        }

        let mut terminated = 0usize;
        let sessions = self.active_sessions.lock().unwrap();
        for handle in sessions
            .values()
            .filter(|handle| handle.summary.device_id == device_id)
        {
            if handle.kill_tx.send_if_modified(|killed| {
                let was_alive = !*killed;
                *killed = true;
                was_alive
            }) {
                terminated += 1;
            }
        }
        Ok(terminated)
    }

    /// Signal a stream to close. Its guard removes it after stream cleanup.
    pub fn disconnect_session(&self, session_id: &str) -> bool {
        let sessions = self.active_sessions.lock().unwrap();
        sessions
            .get(session_id)
            .is_some_and(|handle| handle.kill_tx.send(true).is_ok())
    }

    /// Close streams and signal any stream still completing its handshake.
    pub fn disconnect_all_sessions(&self) {
        let sessions = self.active_sessions.lock().unwrap();
        self.shutting_down.store(true, Ordering::Relaxed);
        for handle in sessions.values() {
            let _ = handle.kill_tx.send(true);
        }
    }

    /// Return combined list of physical monitors and active virtual extended display.
    pub fn all_displays(&self) -> Vec<DisplayDescriptor> {
        let active_id = self.active_display_id.read().unwrap().clone();
        let mut list = self.physical_displays.read().unwrap().clone();
        if let Some(vd) = self.virtual_display.read().unwrap().clone() {
            if vd.enabled {
                list.push(DisplayDescriptor {
                    id: vd.id,
                    name: vd.label,
                    x: vd.x,
                    y: vd.y,
                    width: vd.width,
                    height: vd.height,
                    refresh_hz: vd.refresh_hz,
                    dpi_scale: vd.dpi_scale,
                    is_primary: false,
                    is_virtual: true,
                    active: false,
                });
            }
        }
        for d in &mut list {
            d.active = d.id == active_id;
        }
        list
    }

    pub fn switch_active_display(&self, display_id: &str) -> Result<DisplayDescriptor, String> {
        let _topology = self
            .topology_snapshot
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let list = self.all_displays();
        let Some((idx, disp)) = list.iter().enumerate().find(|(_, d)| d.id == display_id) else {
            return Err(format!("display {display_id} not found"));
        };
        *self.active_display_id.write().unwrap() = disp.id.clone();
        self.active_output_index.store(idx, Ordering::Relaxed);
        let mut updated = disp.clone();
        updated.active = true;
        Ok(updated)
    }

    fn snapshot_display_topology(&self, reason: impl Into<String>) -> DisplayTopologySnapshot {
        let physical = self
            .physical_displays
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let virtual_disp = self
            .virtual_display
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let active_id = self
            .active_display_id
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let output_idx = self.active_output_index.load(Ordering::Relaxed);
        DisplayTopologySnapshot::capture(physical, virtual_disp, active_id, output_idx, reason)
    }

    pub(crate) fn rollback_guard_armed(&self) -> bool {
        self.topology_snapshot
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    fn restore_session_topology(&self, snapshot: &SessionTopology) {
        let host_changed = self.restore_display_topology_snapshot(&snapshot.host);
        #[cfg(windows)]
        let native_changed =
            snapshot
                .native
                .as_ref()
                .is_some_and(|native| match native.restore_if_changed() {
                    Ok(changed) => changed,
                    Err(error) => {
                        tracing::warn!(?error, "Windows display topology rollback failed");
                        false
                    }
                });
        #[cfg(not(windows))]
        let native_changed = false;
        if host_changed || native_changed {
            self.topology_rollbacks_count
                .fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Restore the host's physical & virtual display topology from a specific snapshot.
    /// Poison-safe so it can always execute cleanly during panic unwinding in `Drop`.
    fn restore_display_topology_snapshot(&self, snapshot: &DisplayTopologySnapshot) -> bool {
        let mut physical_guard = self
            .physical_displays
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let mut virtual_guard = self
            .virtual_display
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let mut active_guard = self
            .active_display_id
            .write()
            .unwrap_or_else(|e| e.into_inner());

        let changed = *physical_guard != snapshot.physical_displays
            || *virtual_guard != snapshot.virtual_display
            || *active_guard != snapshot.active_display_id
            || self.active_output_index.load(Ordering::Relaxed) != snapshot.active_output_index;

        *physical_guard = snapshot.physical_displays.clone();
        *virtual_guard = snapshot.virtual_display.clone();

        // Ensure restored active display actually exists (fallback to primary physical monitor).
        let restored_active = if physical_guard
            .iter()
            .any(|d| d.id == snapshot.active_display_id)
            || virtual_guard
                .as_ref()
                .map(|v| v.enabled && v.id == snapshot.active_display_id)
                .unwrap_or(false)
        {
            snapshot.active_display_id.clone()
        } else {
            physical_guard
                .iter()
                .find(|d| d.is_primary)
                .or_else(|| physical_guard.first())
                .map(|d| d.id.clone())
                .unwrap_or_else(|| "disp-0".to_string())
        };
        *active_guard = restored_active;
        self.active_output_index
            .store(snapshot.active_output_index, Ordering::Relaxed);

        changed
    }

    pub fn configure_virtual_display_request(
        &self,
        req: &VirtualDisplayRequest,
    ) -> Result<(VirtualDisplayProfile, bool), (u16, String)> {
        let resolved = req.resolve().map_err(|msg| (400u16, msg))?;
        self.configure_virtual_display_with_preset(
            req.enabled,
            resolved.width,
            resolved.height,
            resolved.refresh_hz,
            resolved.dpi_scale,
            resolved.label,
            resolved.preset,
        )
    }

    pub fn configure_virtual_display(
        &self,
        enabled: bool,
        width: u32,
        height: u32,
        refresh_hz: u32,
        dpi_scale: u32,
        label: Option<String>,
    ) -> Result<(VirtualDisplayProfile, bool), (u16, String)> {
        self.configure_virtual_display_with_preset(
            enabled, width, height, refresh_hz, dpi_scale, label, None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn configure_virtual_display_with_preset(
        &self,
        enabled: bool,
        width: u32,
        height: u32,
        refresh_hz: u32,
        dpi_scale: u32,
        label: Option<String>,
        preset: Option<String>,
    ) -> Result<(VirtualDisplayProfile, bool), (u16, String)> {
        let caps = self.tier_caps();
        if enabled {
            // Orientation-aware resolution cap check so portrait presets (e.g. 1600x2560)
            // are compared fairly against the tier's long & short axis ceiling.
            let req_long = width.max(height);
            let req_short = width.min(height);
            let cap_long = caps.max_res_w.max(caps.max_res_h);
            let cap_short = caps.max_res_w.min(caps.max_res_h);
            if req_long > cap_long || req_short > cap_short {
                return Err((
                    403,
                    format!(
                        "Requested {}x{} exceeds {} tier ceiling {}x{}",
                        width,
                        height,
                        caps.tier.as_str(),
                        caps.max_res_w,
                        caps.max_res_h
                    ),
                ));
            }
            if refresh_hz > caps.max_fps {
                return Err((
                    403,
                    format!(
                        "Requested {}Hz exceeds {} tier ceiling {}fps",
                        refresh_hz,
                        caps.tier.as_str(),
                        caps.max_fps
                    ),
                ));
            }
        }

        let _topology = self
            .topology_snapshot
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let physical = self.physical_displays.read().unwrap().clone();
        let (vx, vy) = compute_virtual_display_origin(&physical);
        let profile = VirtualDisplayProfile {
            id: "vdd-1".to_string(),
            label: label.unwrap_or_else(|| "TetherPane Virtual Extended Display".to_string()),
            preset,
            width: width.clamp(800, 7680),
            height: height.clamp(600, 4320),
            refresh_hz: refresh_hz.clamp(30, 120),
            dpi_scale: dpi_scale.clamp(100, 300),
            enabled,
            x: vx,
            y: vy,
        };
        *self.virtual_display.write().unwrap() = Some(profile.clone());

        if !enabled && *self.active_display_id.read().unwrap() == "vdd-1" {
            if let Some(first) = physical.first() {
                *self.active_display_id.write().unwrap() = first.id.clone();
                self.active_output_index.store(0, Ordering::Relaxed);
            }
        }

        let (vdd_ready, _) = detect_vdd_readiness();
        Ok((profile, vdd_ready))
    }
}

pub fn fingerprint_pubkey(pubkey: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(pubkey.trim().as_bytes());
    hex::encode(&hasher.finalize()[..16])
}

fn compute_hardware_fingerprint(host_name: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"tetherpane-hwfp-v1:");
    hasher.update(host_name.as_bytes());
    hasher.update(std::env::consts::OS.as_bytes());
    hasher.update(std::env::consts::ARCH.as_bytes());
    hex::encode(hasher.finalize())
}

fn detect_lan_addrs(bind_addr: &str) -> Vec<String> {
    let port = bind_addr
        .rsplit_once(':')
        .map(|(_, p)| p)
        .unwrap_or("19420");
    let mut out = Vec::new();
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(local) = sock.local_addr() {
                let ip = local.ip();
                if !ip.is_loopback() {
                    out.push(format!("{ip}:{port}"));
                }
            }
        }
    }
    if out.is_empty() {
        out.push(format!("127.0.0.1:{port}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state_with_tier(tier: Tier) -> Arc<HostState> {
        let state = HostState::new(HostConfig {
            host_name: "TetherPane-UnitTestHost".into(),
            bind_addr: "127.0.0.1:0".into(),
            capture_mode: CaptureMode::SyntheticOnly,
            input_dry_run: true,
            privacy_software_only: true,
            audio_synthetic_only: true,
            entitlement_verifying_key: None,
        });
        let now = Utc::now().timestamp();
        let ent = EntitlementClaims::for_tier(
            "unit-tkt",
            "unit-user",
            &state.host_id,
            &state.hardware_fp_hash,
            tier,
            now - 10,
            now + 3600,
        );
        *state.entitlement.write().unwrap() = ent;
        state
    }

    fn register_test_stream(state: &Arc<HostState>, session_id: &str) -> DisplayTopologyGuard {
        let (kill_tx, _) = watch::channel(false);
        DisplayTopologyGuard::register(
            state.clone(),
            ActiveSessionHandle {
                summary: ActiveSessionSummary {
                    session_id: session_id.into(),
                    device_id: "test-device".into(),
                    device_name: "Test Device".into(),
                    transport: "lan".into(),
                    codec: "mjpeg".into(),
                    width: 1920,
                    height: 1080,
                    fps: 30,
                    started_at: Utc::now(),
                },
                kill_tx,
            },
            Arc::new(AtomicBool::new(false)),
        )
    }

    #[test]
    fn display_topology_guard_rolls_back_on_disconnect_and_panic() {
        let state = test_state_with_tier(Tier::Ultra);
        let initial_active = state.active_display_id.read().unwrap().clone();
        assert!(state.virtual_display.read().unwrap().is_none());

        // 1. Simulate client session enabling a virtual display + switching monitor, then disconnecting.
        {
            let _guard = register_test_stream(&state, "unit_disconnect");
            let req = VirtualDisplayRequest {
                enabled: true,
                preset: Some("2K".into()),
                width: None,
                height: None,
                refresh_hz: None,
                dpi_scale: None,
                label: None,
            };
            let (profile, _) = state.configure_virtual_display_request(&req).unwrap();
            assert!(profile.enabled);
            assert_eq!((profile.width, profile.height), (2560, 1440));
            state.switch_active_display("vdd-1").unwrap();
            assert_eq!(*state.active_display_id.read().unwrap(), "vdd-1");
        } // guard drops here -> simulates disconnect / stream error exit

        assert!(
            state.virtual_display.read().unwrap().is_none(),
            "virtual display must roll back cleanly on disconnect"
        );
        assert_eq!(
            *state.active_display_id.read().unwrap(),
            initial_active,
            "active display must return to primary physical monitor"
        );
        assert_eq!(state.topology_rollbacks_count.load(Ordering::Relaxed), 1);

        // 2. Simulate panic during stream session -> Drop unwind must still roll back topology!
        let state_for_panic = state.clone();
        let unwind_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _guard = register_test_stream(&state_for_panic, "unit_panic");
            let req = VirtualDisplayRequest {
                enabled: true,
                preset: Some("portrait-tablet".into()),
                width: None,
                height: None,
                refresh_hz: None,
                dpi_scale: None,
                label: None,
            };
            state_for_panic
                .configure_virtual_display_request(&req)
                .unwrap();
            state_for_panic.switch_active_display("vdd-1").unwrap();
            panic!("simulated stream crash");
        }));
        assert!(unwind_res.is_err(), "panic must occur");
        assert!(
            state.virtual_display.read().unwrap().is_none(),
            "virtual display must roll back cleanly on panic unwind"
        );
        assert_eq!(*state.active_display_id.read().unwrap(), initial_active);
        assert_eq!(state.topology_rollbacks_count.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn last_stream_error_restores_the_first_streams_baseline() {
        fn fail_stream(
            state: &Arc<HostState>,
            first: DisplayTopologyGuard,
        ) -> Result<(), &'static str> {
            let _second = register_test_stream(state, "second");
            drop(first);
            assert_eq!(state.active_sessions.lock().unwrap().len(), 1);
            assert!(
                state
                    .virtual_display
                    .read()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .enabled
            );
            assert_eq!(state.topology_rollbacks_count.load(Ordering::Relaxed), 0);
            Err("stream write failed")
        }

        let state = test_state_with_tier(Tier::Ultra);
        let first = register_test_stream(&state, "first");
        state
            .configure_virtual_display(true, 1920, 1080, 30, 125, None)
            .unwrap();
        assert_eq!(fail_stream(&state, first), Err("stream write failed"));
        assert!(state.active_sessions.lock().unwrap().is_empty());
        assert!(state.virtual_display.read().unwrap().is_none());
        assert_eq!(state.topology_rollbacks_count.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn virtual_display_presets_cover_1080p_2k_4k_and_portrait_tablet() {
        let ultra = test_state_with_tier(Tier::Ultra);
        let cases = [
            ("1080p", 1920u32, 1080u32, 125u32),
            ("2K", 2560, 1440, 150),
            ("4K", 3840, 2160, 200),
            ("portrait-tablet", 1600, 2560, 200),
        ];

        for (preset, exp_w, exp_h, exp_dpi) in cases {
            let req = VirtualDisplayRequest {
                enabled: true,
                preset: Some(preset.to_string()),
                width: None,
                height: None,
                refresh_hz: None,
                dpi_scale: None,
                label: None,
            };
            let (profile, _) = ultra.configure_virtual_display_request(&req).expect(preset);
            assert!(profile.enabled);
            assert_eq!(profile.preset.as_deref(), Some(preset));
            assert_eq!((profile.width, profile.height), (exp_w, exp_h));
            assert_eq!(profile.dpi_scale, exp_dpi);
        }

        // Free tier allows 1080p preset (30Hz) and gates 4K / portrait-tablet with 403.
        let free = test_state_with_tier(Tier::Free);
        let ok_1080 = free.configure_virtual_display_request(&VirtualDisplayRequest {
            enabled: true,
            preset: Some("1080p".into()),
            width: None,
            height: None,
            refresh_hz: None,
            dpi_scale: None,
            label: None,
        });
        assert!(ok_1080.is_ok());

        let gated_portrait = free.configure_virtual_display_request(&VirtualDisplayRequest {
            enabled: true,
            preset: Some("portrait-tablet".into()),
            width: None,
            height: None,
            refresh_hz: None,
            dpi_scale: None,
            label: None,
        });
        assert_eq!(gated_portrait.unwrap_err().0, 403);
    }
}
