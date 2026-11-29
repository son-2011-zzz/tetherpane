use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tetherpane_protocol::KvmMode;
use std::collections::HashSet;

/// Strict 2 MB in-memory cap for transient KVM clipboard payloads (zero disk persistence).
pub const MAX_CLIPBOARD_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenEdge {
    Top,
    Right,
    Bottom,
    Left,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KvmPeerLink {
    pub peer_host_id: String,
    pub peer_name: String,
    pub os_platform: String,
    pub edge: ScreenEdge,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KvmMeshState {
    pub enabled: bool,
    pub clipboard_sync_enabled: bool,
    pub peers: Vec<KvmPeerLink>,
    pub updated_at: DateTime<Utc>,
}

/// Transient in-memory clipboard entry; never written to disk or cloud storage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransientClipboard {
    pub mime: String,
    pub data_b64: String,
    pub byte_len: usize,
    pub seq: u64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug)]
pub struct KvmManager {
    host_id: String,
    mesh: KvmMeshState,
    clipboard: Option<TransientClipboard>,
}

impl KvmManager {
    pub fn new(host_id: String) -> Self {
        Self {
            host_id,
            mesh: KvmMeshState {
                enabled: false,
                clipboard_sync_enabled: true,
                peers: Vec::new(),
                updated_at: Utc::now(),
            },
            clipboard: None,
        }
    }

    pub fn snapshot(&self) -> KvmMeshState {
        self.mesh.clone()
    }

    /// Validate and update 4-edge KVM layout against the active tier's `KvmMode`.
    pub fn update_mesh(
        &mut self,
        enabled: bool,
        clipboard_sync_enabled: bool,
        peers: Vec<KvmPeerLink>,
        allowed_mode: KvmMode,
    ) -> Result<KvmMeshState, String> {
        if enabled && allowed_mode == KvmMode::None {
            return Err("Multi-PC KVM requires Pro, Premium, or Ultra plan.".to_string());
        }

        let max_peers = match allowed_mode {
            KvmMode::None => 0,
            KvmMode::SameOs2 | KvmMode::CrossOs2 => 1, // 2 PCs total = self + 1 peer
            KvmMode::Multi4Edge => 4,                  // up to 4 screen edges active simultaneously
        };

        if peers.len() > max_peers {
            return Err(format!(
                "KVM mode {:?} allows at most {} peer edge links (got {}).",
                allowed_mode,
                max_peers,
                peers.len()
            ));
        }

        let mut seen_edges = HashSet::new();
        for peer in &peers {
            if peer.peer_host_id == self.host_id {
                return Err("Cannot link a host to itself on a KVM edge.".to_string());
            }
            if !seen_edges.insert(peer.edge) {
                return Err(format!("Duplicate KVM peer assigned to edge {:?}.", peer.edge));
            }
            if allowed_mode == KvmMode::SameOs2
                && !peer.os_platform.eq_ignore_ascii_case("windows")
            {
                return Err("Pro tier KVM supports Windows-to-Windows only; upgrade to Premium/Ultra for cross-OS.".to_string());
            }
        }

        self.mesh = KvmMeshState {
            enabled,
            clipboard_sync_enabled,
            peers,
            updated_at: Utc::now(),
        };
        if !clipboard_sync_enabled {
            self.clipboard = None;
        }
        Ok(self.mesh.clone())
    }

    /// Store transient clipboard bytes strictly in RAM, enforcing the 2 MB ceiling.
    pub fn set_clipboard(&mut self, mime: String, data_b64: String) -> Result<TransientClipboard, String> {
        if !self.mesh.clipboard_sync_enabled {
            return Err("Transient clipboard sync is disabled.".to_string());
        }
        let decoded = B64_STD
            .decode(data_b64.trim())
            .map_err(|e| format!("invalid base64 clipboard payload: {e}"))?;
        if decoded.len() > MAX_CLIPBOARD_BYTES {
            return Err(format!(
                "Clipboard payload ({} bytes) exceeds strict 2 MB in-memory limit ({} bytes).",
                decoded.len(),
                MAX_CLIPBOARD_BYTES
            ));
        }
        let next_seq = self.clipboard.as_ref().map(|c| c.seq + 1).unwrap_or(1);
        let entry = TransientClipboard {
            mime,
            data_b64,
            byte_len: decoded.len(),
            seq: next_seq,
            updated_at: Utc::now(),
        };
        self.clipboard = Some(entry.clone());
        Ok(entry)
    }

    pub fn get_clipboard(&self) -> Option<TransientClipboard> {
        self.clipboard.clone()
    }

    pub fn clear_clipboard(&mut self) {
        self.clipboard = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_tier_gates_and_2mb_clipboard_cap() {
        let mut mgr = KvmManager::new("host-self".into());
        let peer = KvmPeerLink {
            peer_host_id: "host-2".into(),
            peer_name: "Workstation-B".into(),
            os_platform: "windows".into(),
            edge: ScreenEdge::Right,
            status: "active".into(),
        };

        assert!(mgr
            .update_mesh(true, true, vec![peer.clone()], KvmMode::None)
            .is_err());

        assert!(mgr
            .update_mesh(true, true, vec![peer.clone()], KvmMode::SameOs2)
            .is_ok());

        // 2 MB exact is allowed, 2 MB + 1 byte is rejected
        let ok_payload = B64_STD.encode(vec![b'a'; 1024]);
        let stored = mgr.set_clipboard("text/plain".into(), ok_payload).unwrap();
        assert_eq!(stored.byte_len, 1024);

        let too_big = B64_STD.encode(vec![b'x'; MAX_CLIPBOARD_BYTES + 1]);
        assert!(mgr.set_clipboard("application/octet-stream".into(), too_big).is_err());
    }
}
