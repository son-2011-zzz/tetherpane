use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::{automation, voice, AppResult};

pub fn text<'a>(value: &'a Value, key: &str) -> AppResult<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Missing string field {key}").into())
}

pub fn id() -> String {
    Uuid::new_v4().simple().to_string()
}

pub fn timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn data_root() -> AppResult<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?)
            .join("TetherPane")
            .join("data"),
    )
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Tier {
    Free,
    Pro,
    Premium,
    #[default]
    Ultra,
}

impl Tier {
    fn slots(self) -> Option<usize> {
        match self {
            Self::Free => Some(1),
            Self::Pro => Some(2),
            Self::Premium => Some(5),
            Self::Ultra => None,
        }
    }

    fn media_cap(self) -> Option<u64> {
        match self {
            Self::Free => Some(5 * 1024 * 1024),
            Self::Pro => Some(20 * 1024 * 1024),
            _ => None,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    tier: Tier,
    share: Option<bool>,
    voices: BTreeMap<String, Value>,
    chats: BTreeMap<String, Chat>,
    playbooks: BTreeMap<String, Value>,
    staged: BTreeMap<String, Value>,
    workflows: BTreeMap<String, automation::Workflow>,
    brain: automation::BrainConfig,
    prefs: Prefs,
    feedback: Vec<Value>,
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
struct Prefs {
    ui_theme: String,
    ui_lang: String,
    talk_mode: String,
    brain_mode: String,
    compute_mode: String,
    vision_model: String,
    active_ide: String,
    auto_speak: bool,
    narrate_ide_tasks: bool,
    passive_hotword: bool,
    play_on_pc: bool,
    auto_dubbing: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            ui_theme: "dark".into(),
            ui_lang: "en".into(),
            talk_mode: "assistant".into(),
            brain_mode: "agent".into(),
            compute_mode: "auto".into(),
            vision_model: "auto".into(),
            active_ide: "antigravity".into(),
            auto_speak: true,
            narrate_ide_tasks: true,
            passive_hotword: true,
            play_on_pc: true,
            auto_dubbing: false,
        }
    }
}

impl Prefs {
    fn update(&mut self, patch: &Value) -> AppResult<Value> {
        let patch = patch.as_object().ok_or("Expected a preference object")?;
        let mut merged = serde_json::to_value(&*self)?;
        for (key, value) in patch {
            let selected = value.as_str().unwrap_or_default();
            let valid = match key.as_str() {
                "ui_theme" => matches!(selected, "dark" | "light" | "system"),
                "ui_lang" => voice::LANGUAGES
                    .iter()
                    .any(|language| language.0 == selected),
                "talk_mode" => matches!(selected, "assistant" | "agent"),
                "brain_mode" => {
                    matches!(selected, "agent" | "agent_direct" | "byok" | "custom_key")
                }
                "compute_mode" => matches!(selected, "auto" | "gpu" | "cpu"),
                "vision_model" => matches!(selected, "auto" | "auto_task"),
                "active_ide" => automation::is_ide(selected),
                "auto_speak" | "narrate_ide_tasks" | "passive_hotword" | "play_on_pc"
                | "auto_dubbing" => value.is_boolean(),
                _ => return Err(format!("Unknown preference {key}").into()),
            };
            if !valid {
                return Err(format!("Invalid value for {key}").into());
            }
            merged[key] = value.clone();
        }
        *self = serde_json::from_value(merged.clone())?;
        Ok(merged)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Chat {
    id: String,
    title: String,
    pinned: bool,
    starred: bool,
    archived: bool,
    updated_at: u64,
    messages: Vec<Value>,
}

struct Upload {
    file: NamedTempFile,
    filename: String,
    chat_id: Option<String>,
    digest: Option<String>,
    hash: Sha256,
    size: u64,
    written: u64,
    mobile: Option<MobileUpload>,
}

struct MobileUpload {
    device_id: String,
    next_index: u64,
}

pub const MOBILE_CHUNK_SIZE: usize = 262_144;

pub struct Assistant {
    root: PathBuf,
    uploads: Mutex<HashMap<String, Upload>>,
    keys: Mutex<HashMap<String, Zeroizing<String>>>,
    workflow_run: tokio::sync::Mutex<()>,
    http: reqwest::Client,
    pub headless: bool,
}

impl Assistant {
    pub fn open(root: PathBuf, headless: bool) -> AppResult<Self> {
        fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            uploads: Mutex::new(HashMap::new()),
            keys: Mutex::new(HashMap::new()),
            workflow_run: tokio::sync::Mutex::new(()),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(45))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            headless,
        })
    }

    fn with_state<T>(
        &self,
        write: bool,
        action: impl FnOnce(&mut State) -> AppResult<T>,
    ) -> AppResult<T> {
        let guard = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.root.join("state.lock"))?;
        guard.lock()?;
        let path = self.root.join("state.json");
        let mut state = match fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => State::default(),
            Err(error) => return Err(error.into()),
        };
        state.tier = Tier::Ultra;
        let result = action(&mut state)?;
        if write {
            atomic_write(&path, &serde_json::to_vec_pretty(&state)?)?;
        }
        Ok(result)
    }

    pub fn share_preference(&self) -> AppResult<bool> {
        self.with_state(false, |s| Ok(s.share.unwrap_or(true)))
    }

    pub fn set_share_preference(&self, share: bool) -> AppResult<()> {
        self.with_state(true, |s| {
            s.share = Some(share);
            Ok(())
        })
    }

    pub async fn status(&self) -> AppResult<Value> {
        let catalog = self.model_catalog(false).await?;
        self.with_state(false, |s| Ok(json!({
            "service": "TetherPane", "version": env!("CARGO_PKG_VERSION"),
            "tier": s.tier, "languages": voice::LANGUAGES.map(|item| item.0),
            "voice_count": 56, "personal_voice_slots": s.voices.len(), "voice_slot_cap": s.tier.slots(),
            "media_cap_bytes": s.tier.media_cap(), "conversations_count": s.chats.len(),
            "verified_playbooks_count": s.playbooks.len(), "staged_playbooks_count": s.staged.len(),
            "workflows_count": s.workflows.len(), "brain": s.brain,
            "mcp_tool_count": crate::mcp::tools()["tools"].as_array().map_or(0, Vec::len),
            "model_catalog": catalog, "configured_providers": catalog["configured_providers"]
        })))
    }

    fn provider_keys(&self) -> BTreeMap<&'static str, Zeroizing<String>> {
        let keys = self.keys.lock().unwrap();
        automation::CLOUD_PROVIDERS
            .into_iter()
            .filter_map(|provider| {
                let key = keys
                    .get(provider)
                    .filter(|key| !key.trim().is_empty())
                    .cloned()
                    .or_else(|| automation::provider_env_key(provider))?;
                Some((provider, key))
            })
            .collect()
    }

    async fn model_catalog(&self, refresh: bool) -> AppResult<Value> {
        let root = self.ide_root()?;
        let brain = self.with_state(false, |s| Ok(s.brain.clone()))?;
        let keys = self.provider_keys();
        self.turn_catalog(&root, brain, &keys, refresh).await
    }

    async fn turn_catalog(
        &self,
        root: &Path,
        brain: automation::BrainConfig,
        keys: &BTreeMap<&'static str, Zeroizing<String>>,
        refresh: bool,
    ) -> AppResult<Value> {
        let root = root.to_owned();
        let headless = self.headless;
        let cache_root = self.root.clone();
        let configured: Vec<_> = keys.keys().copied().collect();
        Ok(tokio::task::spawn_blocking(move || {
            automation::discover_model_catalog(
                &root,
                headless,
                &configured,
                &brain,
                &cache_root,
                refresh,
            )
        })
        .await?)
    }

    async fn run_workflow(
        &self,
        id: &str,
        approved: Option<&str>,
        prompt: Option<&str>,
        project: Option<&Path>,
    ) -> AppResult<Value> {
        let _run = self.workflow_run.lock().await;
        let root = self.ide_root()?;
        let keys = self.provider_keys();
        // Release the state file lock during provider calls, then check for intervening edits.
        let (original, brain) = self.with_state(false, |s| {
            Ok((
                serde_json::to_value(s.workflows.get(id).ok_or("Workflow not found")?)?,
                s.brain.clone(),
            ))
        })?;
        let catalog = self.turn_catalog(&root, brain, &keys, false).await?;
        let ctx = automation::AgentContext {
            home_root: &root,
            headless: self.headless,
            catalog: &catalog,
            client: &self.http,
            keys: &keys,
        };
        let mut graph: automation::Workflow = serde_json::from_value(original.clone())?;
        let execution = match graph
            .execute_with_context(approved, prompt, project, &ctx)
            .await
        {
            Err(error) if !graph.failed() => return Err(error),
            result => result,
        };
        let result = serde_json::to_value(&graph)?;
        self.with_state(true, |s| {
            let existing = s.workflows.get_mut(id).ok_or("Workflow not found")?;
            if serde_json::to_value(&*existing)? != original {
                return Err("Workflow changed during execution".into());
            }
            *existing = graph;
            Ok(())
        })?;
        execution?;
        Ok(result)
    }

    fn ide_root(&self) -> AppResult<PathBuf> {
        if self.headless {
            return Ok(self.root.join("ide-config"));
        }
        Ok(PathBuf::from(
            std::env::var_os("USERPROFILE").ok_or("USERPROFILE is unavailable")?,
        ))
    }

    pub async fn dispatch(&self, method: &str, p: &Value) -> AppResult<Value> {
        match method {
            "assistant.status" => self.status().await,
            "model.catalog" => self.model_catalog(p["refresh"] == true).await,
            "prefs.get" => self.with_state(false, |s| Ok(json!(s.prefs))),
            "prefs.set" => self.with_state(true, |s| s.prefs.update(p.get("prefs").unwrap_or(p))),
            "prefs.feedback" => {
                let message = p["message"].as_str().or_else(|| p["text"].as_str())
                    .ok_or("Expected feedback text")?.trim();
                if message.is_empty() || message.chars().count() > 4_000 {
                    return Err("Feedback must contain 1–4,000 characters".into());
                }
                self.with_state(true, |s| {
                    let entry = json!({"id": id(), "message": voice::redact_credentials_for_speech(message),
                        "created_at": timestamp()});
                    s.feedback.push(entry.clone());
                    s.feedback.drain(..s.feedback.len().saturating_sub(100));
                    Ok(json!({"saved": true, "feedback": entry, "count": s.feedback.len()}))
                })
            }
            "system.hardware" => {
                let headless = self.headless;
                tokio::task::spawn_blocking(move || crate::desktop::hardware_scan(headless)).await?
            }
            "desktop.ocr" => {
                let headless = self.headless;
                let mut request = p.as_object().cloned().map(Value::Object).unwrap_or_else(|| json!({}));
                request["op"] = json!("ocr_read");
                tokio::task::spawn_blocking(move || crate::desktop::action(&request, headless)).await?
            }
            "voice.catalog" => Ok(voice::catalog()),
            "voice.system_voices" => {
                let headless = self.headless;
                tokio::task::spawn_blocking(move || voice::system_voices(headless)).await?
            }
            "voice.stt" => {
                let cfg = self.with_state(false, |s| Ok(s.brain.clone()))?;
                let key = self.keys.lock().unwrap().get(&cfg.provider).cloned();
                voice::transcribe_live(&self.http, &cfg, key.as_deref().map(String::as_str), p, self.headless).await
            }
            "voice.speak" => {
                let slot = p["voice_slot_id"].as_str().or_else(|| p["voice_id"].as_str().filter(|id| id.starts_with("voice-")));
                let personal = slot.map(|id| self.with_state(false, |s| s.voices.get(id).cloned().ok_or("Voice slot not found".into()))).transpose()?;
                let mut params = if p.is_null() { json!({}) } else {
                    p.as_object().cloned().map(Value::Object).ok_or("Expected speech parameters")?
                };
                let lang = p["lang"].as_str().unwrap_or("en");
                if params["text"].is_null() || params["text"].as_str().is_some_and(|text| text.trim().is_empty()) {
                    params["text"] = json!(voice::greeting(lang));
                }
                if let Some(slot) = slot { params["voice_id"] = json!(slot); }
                if params["voice_id"].is_null() {
                    params["voice_id"] = json!(format!("{lang}_aria"));
                }
                let headless = self.headless;
                tokio::task::spawn_blocking(move || voice::speak(&params, headless, personal.as_ref())).await?
            }
            "voice.stop" => voice::stop(),
            "voice.clone.list" => self.with_state(false, |s| Ok(json!({
                "slots": s.voices.values().collect::<Vec<_>>(), "cap": s.tier.slots()
            }))),
            "voice.clone.create" => {
                let name = text(p, "name")?.trim();
                if name.is_empty() { return Err("Voice name is required".into()); }
                let lang = p["lang"].as_str().unwrap_or("en");
                if !voice::LANGUAGES.iter().any(|item| item.0 == lang) { return Err("Unsupported language".into()); }
                let bytes = voice::wav_input(p)?;
                let pcm = voice::Pcm::parse(&bytes)?;
                let duration = pcm.duration_ms();
                let vector = pcm.embedding();
                drop(bytes);
                self.with_state(true, |s| {
                    let id = format!("voice-{}", id());
                    let slot = json!({"id": id, "name": name, "lang": lang, "duration_ms": duration, "embedding": vector, "raw_audio_deleted": true});
                    s.voices.insert(id, slot.clone());
                    Ok(slot)
                })
            }
            "voice.clone.delete" => self.with_state(true, |s| Ok(json!({"deleted": s.voices.remove(text(p, "id")?).is_some()}))),
            "chat.list" => self.with_state(false, |s| {
                let mut list: Vec<_> = s.chats.values().filter(|chat| p["include_archived"] == true || !chat.archived).collect();
                list.sort_by_key(|chat| (std::cmp::Reverse(chat.pinned), std::cmp::Reverse(chat.updated_at)));
                Ok(json!(list))
            }),
            "chat.get" => self.with_state(false, |s| Ok(json!(s.chats.get(text(p, "id")?).ok_or("Conversation not found")?))),
            "chat.create" => self.with_state(true, |s| {
                let id = id();
                let chat = Chat {
                    id: id.clone(), title: p["title"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or("New conversation").to_owned(),
                    pinned: false, starred: false, archived: false, updated_at: timestamp(), messages: Vec::new(),
                };
                let value = json!(chat);
                s.chats.insert(id, chat);
                Ok(value)
            }),
            "chat.rename" | "chat.pin" | "chat.star" | "chat.archive" | "chat.message" => self.with_state(true, |s| {
                let chat = s.chats.get_mut(text(p, "id")?).ok_or("Conversation not found")?;
                match method {
                    "chat.rename" => {
                        let title = text(p, "title")?.trim();
                        if title.is_empty() { return Err("Conversation title is required".into()); }
                        chat.title = title.to_owned();
                    }
                    "chat.pin" => chat.pinned = p["enabled"].as_bool().unwrap_or(!chat.pinned),
                    "chat.star" => chat.starred = p["enabled"].as_bool().unwrap_or(!chat.starred),
                    "chat.archive" => chat.archived = p["enabled"].as_bool().unwrap_or(!chat.archived),
                    _ => {
                        let content = text(p, "content")?.trim();
                        let role = p["role"].as_str().unwrap_or("user");
                        if content.is_empty() || !matches!(role, "user" | "assistant" | "system") {
                            return Err("Expected a message and a valid role".into());
                        }
                        chat.messages.push(json!({"id": id(), "role": role, "content": content, "created_at": timestamp()}));
                    }
                }
                chat.updated_at = timestamp();
                Ok(json!(chat))
            }),
            "chat.delete" => self.with_state(true, |s| Ok(json!({"deleted": s.chats.remove(text(p, "id")?).is_some()}))),
            "media.begin" => self.media_begin(p, None),
            "media.chunk" => self.media_chunk(p, None),
            "media.finish" => self.media_finish(p, None),
            "media.cancel" => self.media_cancel(p, None),
            "media.read" => self.media_read(p),
            "playbook.verify" => {
                let manifest = &p["manifest"];
                let trusted = p["trusted_keys"].as_array();
                automation::verify_manifest(manifest, trusted.map(Vec::as_slice))?;
                if p["install"] == true {
                    let trusted = trusted.ok_or("A trusted publisher key is required to install a playbook")?;
                    let kind = automation::playbook_kind(manifest)?;
                    let target = automation::playbook_target(kind, text(manifest, "target")?)?;
                    self.with_state(true, |s| {
                        // Check again under the state lock before accepting a replacement.
                        automation::verify_manifest(manifest, Some(trusted))?;
                        s.playbooks.insert(format!("{kind}:{target}"), manifest.clone());
                        Ok(())
                    })?;
                }
                Ok(json!({"verified": true}))
            }
            "playbook.list" | "playbook.find" => self.with_state(false, |s| {
                let kind = p["kind"].as_str();
                let query = p["query"].as_str().unwrap_or_default().to_lowercase();
                let found = s.playbooks.iter().filter(|(key, value)| {
                    automation::verify_manifest(value, None).is_ok() && kind.is_none_or(|kind| key.starts_with(&format!("{kind}:")))
                        && if method == "playbook.find" { key.split_once(':').is_some_and(|(_, target)| target == query) } else { key.contains(&query) }
                }).map(|(_, value)| value).collect::<Vec<_>>();
                Ok(json!({"playbooks": found, "staged_count": s.staged.len()}))
            }),
            "playbook.contribute" => self.with_state(true, |s| {
                let kind = automation::playbook_kind(p)?;
                let target = automation::playbook_target(kind, text(p, "target")?)?;
                let anchors = p["anchors"].as_object().ok_or("Expected a structural anchors object")?;
                let id = id();
                let item = json!({"id": id, "kind": kind, "target": target, "anchors": automation::scrub(&json!(anchors)),
                    "status": "pending_review", "verified": false});
                s.staged.insert(id, item.clone());
                Ok(item)
            }),
            "workflow.list" => self.with_state(false, |s| Ok(json!(s.workflows.values().collect::<Vec<_>>()))),
            "workflow.create" | "workflow.save" => self.with_state(true, |s| {
                let id = if method == "workflow.save" {
                    Some(text(p, "id")?)
                } else {
                    p["id"].as_str()
                };
                let existing = id.and_then(|id| s.workflows.get_mut(id));
                if method == "workflow.save" && existing.is_none() {
                    return Err("Workflow not found".into());
                }
                let graph = automation::Workflow::create(p)?;
                if let Some(existing) = existing {
                    existing.update(graph);
                    return Ok(json!(existing));
                }
                let result = json!(graph);
                s.workflows.insert(graph.id.clone(), graph);
                Ok(result)
            }),
            "workflow.rename" => self.with_state(true, |s| {
                let graph = s.workflows.get_mut(text(p, "id")?).ok_or("Workflow not found")?;
                graph.name = automation::Workflow::validated_name(p)?.to_owned();
                Ok(json!(graph))
            }),
            "workflow.delete" => self.with_state(true, |s| {
                Ok(json!({"deleted": s.workflows.remove(text(p, "id")?).is_some()}))
            }),
            "workflow.run" | "workflow.approve_gate" => {
                let id = text(p, "id")?;
                let (approved, prompt) = if method == "workflow.run" {
                    (None, p["prompt"].as_str().map(str::trim).filter(|prompt| !prompt.is_empty()))
                } else {
                    (Some(text(p, "node_id")?), None)
                };
                let project = p["project"].as_str().map(str::trim).filter(|path| !path.is_empty()).map(Path::new);
                self.run_workflow(id, approved, prompt, project).await
            }
            "workflow.rollback" => self.with_state(true, |s| {
                let graph = s.workflows.get_mut(text(p, "id")?).ok_or("Workflow not found")?;
                graph.rollback()?;
                Ok(json!(graph))
            }),
            "workflow.templates" => {
                let catalog = self.model_catalog(false).await?;
                Ok(automation::templates_from_catalog(&catalog))
            }
            "workflow.history" => Ok(automation::workflow_history(&self.root, history_limit(p, 15))),
            "workflow.export_markdown" => {
                let graph = match p.get("graph").filter(|graph| graph.is_object()) {
                    Some(graph) => graph.clone(),
                    None => self.with_state(false, |s| {
                        Ok(serde_json::to_value(s.workflows.get(text(p, "id")?).ok_or("Workflow not found")?)?)
                    })?,
                };
                Ok(json!({"markdown": automation::export_workflow_markdown(&graph)}))
            }
            "system.telemetry" => tokio::task::spawn_blocking(crate::telemetry::collect_system_telemetry).await?,
            "git.radar" => {
                let workdir = p["workdir"].as_str().map(str::trim).filter(|dir| !dir.is_empty()).map(PathBuf::from);
                let diff_chars = (p["include_diff"] == true)
                    .then(|| p["max_chars"].as_u64().unwrap_or(24_000).clamp(1_000, 200_000) as usize);
                tokio::task::spawn_blocking(move || -> AppResult<Value> {
                    let mut radar = crate::git_radar::scan_git_radar(workdir.as_deref())?;
                    if let Some(max_chars) = diff_chars {
                        radar["diff_context"] = crate::git_radar::build_diff_prompt_context(workdir.as_deref(), max_chars)?;
                    }
                    Ok(radar)
                }).await?
            }
            "arena.run" => {
                let mut req = p.clone();
                let needs_catalog = req["judge"].is_string()
                    || req["contestants"].as_array().is_some_and(|list| list.iter().any(Value::is_string));
                if needs_catalog {
                    let models = catalog_models(&self.model_catalog(false).await?);
                    resolve_arena_entrants(&mut req, &models)?;
                }
                let data = self.root.clone();
                if self.headless {
                    return tokio::task::spawn_blocking(move || {
                        crate::arena::run_arena_with_runner(&data, &req, |agent, model, prompt, _| {
                            Ok((format!("[{agent} · {model}] {}", prompt.trim()), prompt.split_whitespace().count() as u64 + 4))
                        })
                    }).await?;
                }
                let root = self.ide_root()?;
                let keys = self.provider_keys();
                tokio::task::spawn_blocking(move || crate::arena::run_arena(&data, &root, &req, &keys)).await?
            }
            "arena.list" | "arena.history" => {
                let (data, limit) = (self.root.clone(), history_limit(p, 10));
                tokio::task::spawn_blocking(move || crate::arena::list_arena_history(&data, limit)).await?
            }
            "arena.clear" => {
                let data = self.root.clone();
                tokio::task::spawn_blocking(move || crate::arena::clear_arena_history(&data)).await?
            }
            "brain.configure" => {
                let cfg: automation::BrainConfig = serde_json::from_value(p.clone())?;
                cfg.validate()?;
                self.with_state(true, |s| { s.brain = cfg.clone(); Ok(()) })?;
                if let Some(key) = p["api_key"].as_str().filter(|key| !key.trim().is_empty()) {
                    self.keys.lock().unwrap().insert(cfg.provider.clone(), Zeroizing::new(key.trim().to_owned()));
                }
                Ok(json!(cfg))
            }
            "brain.reply" => {
                self.brain_reply(p, None).await
            }
            "ide.scan" | "ide.detect" => {
                let root = self.ide_root()?;
                let exe = std::env::current_exe()?;
                let headless = self.headless;
                tokio::task::spawn_blocking(move || automation::scan_ides(&root, &exe, headless)).await?
            }
            "ide.link" | "tools.ides.link" => {
                let root = self.ide_root()?;
                let exe = std::env::current_exe()?;
                let params = p.clone();
                let headless = self.headless;
                tokio::task::spawn_blocking(move || automation::link_ides(&root, &exe, &params, headless)).await?
            }
            "ide.sessions" => {
                let chats = self.with_state(false, |s| Ok(json!(s.chats.values().map(|chat| {
                    json!({"id": chat.id, "title": chat.title, "updated_at": chat.updated_at,
                        "pinned": chat.pinned, "archived": chat.archived})
                }).collect::<Vec<_>>())) )?;
                let root = self.ide_root()?;
                let headless = self.headless;
                tokio::task::spawn_blocking(move || automation::ide_sessions(&root, &chats, headless)).await?
            }
            "account.tier" => self.with_state(false, |s| {
                Ok(json!({"tier": s.tier, "voice_slot_cap": s.tier.slots(), "media_cap_bytes": s.tier.media_cap()}))
            }),
            "account.clear" => {
                let mut uploads = self.uploads.lock().unwrap();
                self.with_state(true, |s| {
                    let media = self.root.join("media");
                    if media.exists() { fs::remove_dir_all(media)?; }
                    *s = State::default();
                    Ok(())
                })?;
                uploads.clear();
                self.keys.lock().unwrap().clear();
                voice::stop()?;
                Ok(json!({"cleared": true}))
            }
            _ => Err(format!("Unknown assistant action {method}").into())
        }
    }

    pub async fn brain_reply(&self, p: &Value, source: Option<&str>) -> AppResult<Value> {
        let (mut cfg, active_ide) =
            self.with_state(false, |s| Ok((s.brain.clone(), s.prefs.active_ide.clone())))?;
        match source {
            None => {}
            Some("local_agent") => cfg.source = "local".into(),
            Some("byok_llm") => cfg.source = "byok".into(),
            Some(_) => return Err("Unknown brain source".into()),
        }
        let requested_model = p["model"]
            .as_str()
            .filter(|model| !matches!(*model, "" | "auto"));
        let route = |field| {
            p[field]
                .as_str()
                .filter(|route| !matches!(*route, "" | "auto"))
        };
        let agent = route("agent").or_else(|| route("provider"));
        let use_configured_byok = cfg.source == "byok"
            && agent.is_none()
            && (requested_model.is_none() || source.is_some());
        if let Some(model) = requested_model {
            cfg.model = model.into();
        }
        cfg.validate()?;
        let keys = self.provider_keys();
        if use_configured_byok {
            let reply = automation::respond(
                &self.http,
                &cfg,
                keys.get(cfg.provider.as_str()).map(|key| key.as_str()),
                p,
            )
            .await?;
            return Ok(serde_json::to_value(reply)?);
        }
        let root = self.ide_root()?;
        let catalog = self.turn_catalog(&root, cfg.clone(), &keys, false).await?;
        let ctx = automation::AgentContext {
            home_root: &root,
            headless: self.headless,
            catalog: &catalog,
            client: &self.http,
            keys: &keys,
        };
        let params = json!({
            "prompt": text(p, "prompt")?,
            "history": p["history"],
            "active_ide": p["active_ide"].as_str().unwrap_or(&active_ide),
        });
        let result = automation::execute_agent_turn(
            &ctx,
            agent.unwrap_or_default(),
            &cfg.model,
            route("provider").unwrap_or(&cfg.provider),
            None,
            &params,
        )
        .await?;
        Ok(serde_json::to_value(result)?)
    }

    pub fn media_begin(&self, p: &Value, device_id: Option<&str>) -> AppResult<Value> {
        let filename = text(p, "filename")?
            .split(['/', '\\'])
            .next_back()
            .unwrap_or("")
            .trim();
        if filename.is_empty() || filename.len() > 255 || filename.chars().any(char::is_control) {
            return Err("Invalid attachment file name".into());
        }
        let digest = p
            .get("sha256")
            .filter(|value| !value.is_null())
            .map(|value| check_digest(value.as_str().ok_or("Expected a SHA-256 string")?))
            .transpose()?;
        let size = p["size"].as_u64().ok_or("Expected attachment byte size")?;
        let chat_id = p["chat_id"].as_str().map(str::to_owned);
        let mut uploads = self.uploads.lock().unwrap();
        if uploads.len() >= 32 {
            return Err("Finish or cancel an open upload before starting another".into());
        }
        self.with_state(false, |s| {
            if chat_id.as_ref().is_some_and(|id| !s.chats.contains_key(id)) {
                return Err("Conversation not found".into());
            }
            Ok(())
        })?;
        let id = id();
        uploads.insert(
            id.clone(),
            Upload {
                file: NamedTempFile::new_in(&self.root)?,
                filename: filename.to_owned(),
                chat_id,
                digest,
                hash: Sha256::new(),
                size,
                written: 0,
                mobile: device_id.map(|device_id| MobileUpload {
                    device_id: device_id.to_owned(),
                    next_index: 0,
                }),
            },
        );
        Ok(json!({"upload_id": id}))
    }

    pub fn media_chunk(&self, p: &Value, device_id: Option<&str>) -> AppResult<Value> {
        let chunk = text(p, "data_b64")?;
        if chunk.len() > 1_398_104 {
            return Err("Attachment chunks must be at most 1 MiB".into());
        }
        let bytes = STANDARD.decode(chunk)?;
        if bytes.len() > 1024 * 1024 {
            return Err("Attachment chunks must be at most 1 MiB".into());
        }
        let mut uploads = self.uploads.lock().unwrap();
        let current = uploads
            .get_mut(text(p, "upload_id")?)
            .ok_or("Upload not found")?;
        current.check_owner(device_id)?;
        if let Some(mobile) = &current.mobile {
            // Android sends one empty chunk for an empty attachment.
            let empty_file = current.size == 0 && mobile.next_index == 0;
            if p["index"].as_u64() != Some(mobile.next_index)
                || (bytes.is_empty() && !empty_file)
                || bytes.len() > MOBILE_CHUNK_SIZE
            {
                return Err("Unexpected attachment chunk index or length".into());
            }
        } else if p["offset"].as_u64() != Some(current.written) {
            return Err("Unexpected attachment chunk offset".into());
        }
        if bytes.len() as u64 > current.size - current.written {
            return Err("Unexpected attachment chunk offset or length".into());
        }
        let file = current.file.as_file_mut();
        file.seek(SeekFrom::Start(current.written))?;
        file.write_all(&bytes)?;
        current.hash.update(&bytes);
        current.written += bytes.len() as u64;
        if let Some(mobile) = &mut current.mobile {
            mobile.next_index += 1;
            return Ok(json!({"uploaded_chunks": mobile.next_index}));
        }
        Ok(json!({"received": current.written}))
    }

    pub fn media_finish(&self, p: &Value, device_id: Option<&str>) -> AppResult<Value> {
        let mut uploads = self.uploads.lock().unwrap();
        let key = text(p, "upload_id")?;
        let upload = uploads.get(key).ok_or("Upload not found")?;
        upload.check_owner(device_id)?;
        if upload.written != upload.size {
            return Err("Attachment upload is incomplete".into());
        }
        let mut upload = uploads.remove(key).expect("locked upload");
        let digest = hex::encode(upload.hash.finalize());
        if upload.digest.is_some_and(|expected| expected != digest) {
            return Err("Attachment SHA-256 does not match".into());
        }
        let file = upload.file.as_file_mut();
        file.sync_all()?;
        file.seek(SeekFrom::Start(0))?;
        let mut saved = Sha256::new();
        if std::io::copy(file, &mut saved)? != upload.size
            || hex::encode(saved.finalize()) != digest
        {
            return Err("Stored attachment SHA-256 does not match".into());
        }
        self.with_state(true, |s| {
            let chat = upload.chat_id.as_ref().map(|id| s.chats.get_mut(id).ok_or("Conversation not found")).transpose()?;
            let media = self.root.join("media");
            fs::create_dir_all(&media)?;
            upload.file.persist(media.join(&digest))?;
            let attachment = json!({"sha256": digest, "name": upload.filename, "size": upload.size, "verified": true});
            if let Some(chat) = chat {
                chat.updated_at = timestamp();
                chat.messages.push(json!({"id": id(), "role": "user", "attachment": attachment, "created_at": chat.updated_at}));
            }
            Ok(attachment)
        })
    }

    pub fn media_cancel(&self, p: &Value, device_id: Option<&str>) -> AppResult<Value> {
        let mut uploads = self.uploads.lock().unwrap();
        let key = text(p, "upload_id")?;
        if let Some(upload) = uploads.get(key) {
            upload.check_owner(device_id)?;
        }
        Ok(json!({"cancelled": uploads.remove(key).is_some()}))
    }

    fn media_read(&self, p: &Value) -> AppResult<Value> {
        let digest = check_digest(text(p, "sha256")?)?;
        let offset = p["offset"].as_u64().unwrap_or_default();
        let mut file = fs::File::open(self.root.join("media").join(digest))?;
        let size = file.metadata()?.len();
        if offset > size {
            return Err("Attachment offset is out of range".into());
        }
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::new();
        file.take(1024 * 1024).read_to_end(&mut bytes)?;
        Ok(
            json!({"data_b64": STANDARD.encode(&bytes), "next_offset": offset + bytes.len() as u64, "size": size}),
        )
    }
}

impl Upload {
    fn check_owner(&self, device_id: Option<&str>) -> AppResult<()> {
        if self.mobile.as_ref().map(|mobile| mobile.device_id.as_str()) != device_id {
            return Err("Upload not found".into());
        }
        Ok(())
    }
}

fn check_digest(value: &str) -> AppResult<String> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Expected a hexadecimal SHA-256 digest".into());
    }
    Ok(value.to_ascii_lowercase())
}

fn history_limit(p: &Value, default: u64) -> usize {
    p["limit"].as_u64().unwrap_or(default).clamp(1, 50) as usize
}

/// Flattens `model.catalog` groups into `{agent, provider, model, is_default}` entries
/// that are reachable and name a concrete model.
pub fn catalog_models(catalog: &Value) -> Vec<Value> {
    let Some(groups) = catalog["groups"].as_object() else {
        return Vec::new();
    };
    let mut models: Vec<Value> = groups
        .iter()
        .flat_map(|(group, models)| {
            models
                .as_array()
                .into_iter()
                .flatten()
                .map(move |model| (group, model))
        })
        .filter_map(|(group, model)| {
            let id = model["id"].as_str().map(str::trim).filter(|id| {
                !id.is_empty()
                    && !matches!(
                        id.to_ascii_lowercase().as_str(),
                        "auto" | "_custom" | "_mixed" | "undefined" | "null"
                    )
            })?;
            if model["reachable"] == false || model["installed"] == false || model["available"] == false {
                return None;
            }
            let agent = model["agent"].as_str().filter(|agent| !agent.is_empty()).unwrap_or(group);
            if matches!(agent, "auto" | "local") {
                return None;
            }
            let provider = model["provider"].as_str().unwrap_or(agent);
            Some(json!({"agent": agent, "provider": provider, "model": id,
                "label": model["label"], "is_default": model["is_default"] == true}))
        })
        .collect();
    // Stable sort keeps catalog order within each tier.
    models.sort_by_key(|model| model["is_default"] != true);
    models
}

/// Resolves arena entrants given by name: `judge: "auto"` picks the first reachable
/// real model (or no judge when none exists), `"none"` disables the judge, and any
/// other string matches a catalog model ID or `agent:model` pair.
fn resolve_arena_entrants(req: &mut Value, models: &[Value]) -> AppResult<()> {
    let find = |name: &str| -> AppResult<Value> {
        let name = name.trim();
        models
            .iter()
            .find(|model| {
                model["model"] == name
                    || name.split_once(':').is_some_and(|(agent, id)| {
                        model["agent"] == agent.trim() && model["model"] == id.trim()
                    })
            })
            .map(|model| json!({"agent": model["agent"], "provider": model["provider"], "model": model["model"]}))
            .ok_or_else(|| format!("Model {name} is not available on this PC").into())
    };
    if let Some(judge) = req["judge"].as_str().map(str::to_owned) {
        req["judge"] = match judge.trim() {
            "" | "none" => Value::Null,
            "auto" => models
                .first()
                .map(|model| json!({"agent": model["agent"], "provider": model["provider"], "model": model["model"]}))
                .unwrap_or(Value::Null),
            name => find(name)?,
        };
    }
    if let Some(list) = req["contestants"].as_array_mut() {
        for entry in list.iter_mut() {
            if let Some(name) = entry.as_str().map(str::to_owned) {
                *entry = find(&name)?;
            }
        }
    }
    Ok(())
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> AppResult<()> {
    let mut file = NamedTempFile::new_in(path.parent().ok_or("Missing file parent directory")?)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
