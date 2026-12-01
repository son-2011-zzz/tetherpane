use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    io::Read,
    path::Path,
    sync::LazyLock,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use toml_edit::{value, DocumentMut};

use crate::{
    assistant::{atomic_write, id, text},
    voice::redact_credentials_for_speech,
    AppResult,
};

pub fn verify_manifest(manifest: &Value, trusted: Option<&[Value]>) -> AppResult<()> {
    if manifest["signature_alg"] != "ed25519" {
        return Err("Expected an Ed25519 manifest".into());
    }
    let encoded_key = text(manifest, "public_key_b64")?;
    if trusted.is_some_and(|keys| !keys.iter().any(|key| key.as_str() == Some(encoded_key))) {
        return Err("Playbook publisher key is not trusted".into());
    }
    let key = VerifyingKey::from_bytes(
        &STANDARD
            .decode(encoded_key)?
            .try_into()
            .map_err(|_| "Invalid Ed25519 public key length")?,
    )?;
    let signature = Signature::from_slice(&STANDARD.decode(text(manifest, "signature_b64")?)?)?;
    key.verify_strict(&manifest_bytes(manifest)?, &signature)?;
    Ok(())
}

pub fn manifest_bytes(manifest: &Value) -> AppResult<Vec<u8>> {
    let mut unsigned = manifest
        .as_object()
        .ok_or("Expected a manifest object")?
        .clone();
    unsigned.remove("signature_b64");
    unsigned.remove("verified");
    let mut unsigned = Value::Object(unsigned);
    unsigned.sort_all_objects();
    let raw = serde_json::to_string(&unsigned)?;
    let mut canonical = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii() && ch != '\u{7f}' {
            canonical.push(ch);
        } else {
            use std::fmt::Write;
            for unit in ch.encode_utf16(&mut [0; 2]) {
                write!(&mut canonical, "\\u{unit:04x}")?;
            }
        }
    }
    Ok(canonical.into_bytes())
}

pub fn playbook_kind(p: &Value) -> AppResult<&str> {
    let kind = text(p, "kind")?;
    if !matches!(kind, "app" | "web") {
        return Err("Playbook kind must be app or web".into());
    }
    Ok(kind)
}

pub fn playbook_target(kind: &str, target: &str) -> AppResult<String> {
    if kind == "web" {
        let url = if target.contains("://") {
            target.to_owned()
        } else {
            format!("https://{target}")
        };
        let url = reqwest::Url::parse(&url)?;
        if !matches!(url.scheme(), "https" | "http")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Expected a public web domain".into());
        }
        let host = url.host_str().ok_or("Expected a public domain")?;
        if host.parse::<std::net::IpAddr>().is_ok()
            || !host.contains('.')
            || host.ends_with(".localhost")
        {
            return Err("Expected a public web domain".into());
        }
        return Ok(host.trim_start_matches("www.").to_ascii_lowercase());
    }
    let target = target.trim().to_lowercase();
    if target.is_empty()
        || target.len() > 100
        || target
            .chars()
            .any(|ch| !ch.is_alphanumeric() && !matches!(ch, ' ' | '.' | '-' | '_'))
        || scrub(&json!(target)) != json!(target)
    {
        return Err("Expected a public application name".into());
    }
    Ok(target)
}

static PII: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?i)\b(?:javascript:|file://|data:|vbscript:)[^\s\x22'<>]*",
        r"\b[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}\b",
        r"\+?[0-9](?:[ .()\-]*[0-9]){6,}",
        r"\b(?:[0-9]{1,3}\.){3}[0-9]{1,3}\b",
        r"(?i)\bhttps?://[^\s\x22'<>]+",
        r"(?i)(?:[A-Z]:\\(?:Users|Documents and Settings)\\|/(?:home|Users)/)[^\s\x22'<>]+",
    ]
    .iter()
    .map(|re| Regex::new(re).expect("static privacy regex"))
    .collect()
});

pub fn scrub(input: &Value) -> Value {
    match input {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, _)| {
                    !matches!(
                        key.to_ascii_lowercase().as_str(),
                        "text"
                            | "value"
                            | "title"
                            | "name"
                            | "password"
                            | "token"
                            | "command"
                            | "script"
                            | "cookie"
                            | "clipboard"
                    )
                })
                .map(|(k, v)| (scrub_string(k), scrub(v)))
                .collect(),
        ),
        Value::Array(values) => Value::Array(values.iter().map(scrub).collect()),
        Value::String(value) => json!(scrub_string(value)),
        _ => input.clone(),
    }
}

fn scrub_string(value: &str) -> String {
    PII.iter()
        .fold(redact_credentials_for_speech(value), |clean, pattern| {
            pattern.replace_all(&clean, "[redacted]").into_owned()
        })
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BrainConfig {
    pub source: String,
    pub provider: String,
    pub model: String,
}

impl Default for BrainConfig {
    fn default() -> Self {
        Self {
            source: "local".into(),
            provider: "gemini".into(),
            model: String::new(),
        }
    }
}

impl BrainConfig {
    pub fn validate(&self) -> AppResult<()> {
        if !matches!(self.source.as_str(), "local" | "byok")
            || !matches!(self.provider.as_str(), "gemini" | "openai" | "anthropic")
            || self.model.len() > 100
            || !self
                .model
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || b"._-".contains(&ch))
        {
            return Err("Invalid brain source, provider, or model".into());
        }
        Ok(())
    }
}

pub const CLOUD_PROVIDERS: [&str; 3] = ["gemini", "openai", "anthropic"];

pub fn provider_env_key(provider: &str) -> Option<zeroize::Zeroizing<String>> {
    let name = match provider {
        "gemini" => "GEMINI_API_KEY",
        "openai" => "OPENAI_API_KEY",
        "anthropic" => "ANTHROPIC_API_KEY",
        _ => return None,
    };
    std::env::var(name)
        .ok()
        .map(zeroize::Zeroizing::new)
        .filter(|key| !key.trim().is_empty())
}

pub fn infer_provider(model: &str, provider_hint: &str) -> &'static str {
    match provider_hint {
        "gemini" => return "gemini",
        "openai" => return "openai",
        "anthropic" => return "anthropic",
        "local" => return "local",
        _ => {}
    }
    let model = model.to_ascii_lowercase();
    if ["gpt-", "o1", "o3", "o4", "codex"]
        .iter()
        .any(|prefix| model.starts_with(prefix))
    {
        "openai"
    } else if model.starts_with("claude-") {
        "anthropic"
    } else if model.starts_with("gemini-") {
        "gemini"
    } else {
        "local"
    }
}

pub fn model_groups() -> Value {
    let groups: BTreeMap<_, _> = [
        ("auto", &[("auto", "Auto (Follow Agent)")][..]),
        (
            "local",
            &[
                ("local", "Local Offline Engine"),
                ("qwen3-vl-2b", "Qwen3-VL 2B (Vision)"),
                ("gui-owl-4b", "GUI-Owl 4B (Desktop)"),
            ],
        ),
        (
            "openai",
            &[
                ("gpt-5.4", "GPT-5.4"),
                ("gpt-5.3-codex", "GPT-5.3 Codex"),
                ("gpt-4.1", "GPT-4.1"),
                ("o4-mini", "o4-mini"),
                ("gpt-4o-mini", "GPT-4o mini"),
            ],
        ),
        (
            "anthropic",
            &[
                ("claude-opus-4-6", "Claude Opus 4.6"),
                ("claude-sonnet-4-6", "Claude Sonnet 4.6"),
                ("claude-haiku-4-5", "Claude Haiku 4.5"),
            ],
        ),
        (
            "gemini",
            &[
                ("gemini-2.5-pro", "Gemini 2.5 Pro"),
                ("gemini-2.5-flash", "Gemini 2.5 Flash"),
            ],
        ),
    ]
    .into_iter()
    .map(|(provider, models)| {
        let entries: Vec<_> = models
            .iter()
            .map(|(id, label)| json!({"id": id, "label": label, "provider": provider}))
            .collect();
        (provider, entries)
    })
    .collect();
    json!(groups)
}

pub async fn respond(
    client: &reqwest::Client,
    cfg: &BrainConfig,
    key: Option<&str>,
    p: &Value,
) -> AppResult<Value> {
    cfg.validate()?;
    let prompt = text(p, "prompt")?;
    if prompt.trim().is_empty() {
        return Err("Message is empty".into());
    }
    if cfg.source == "local" {
        return Ok(
            json!({"reply_text": format!("Received locally. {}", prompt.trim()), "source": "local",
            "provider": "local", "model": "offline_acknowledgement"}),
        );
    }
    let default_model = match cfg.provider.as_str() {
        "gemini" => "gemini-2.5-flash",
        "openai" => "gpt-4o-mini",
        _ => "claude-sonnet-4-6",
    };
    let env_key = provider_env_key(&cfg.provider);
    let key = key
        .filter(|key| !key.trim().is_empty())
        .or(env_key.as_deref().map(String::as_str))
        .ok_or("Configure an API key for this provider")?;
    let model = if cfg.model.is_empty() {
        default_model
    } else {
        &cfg.model
    };
    let history = p["history"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut messages: Vec<_> = history
        .iter()
        .skip(history.len().saturating_sub(10))
        .filter_map(|message| {
            let role = message["role"].as_str()?;
            let content = message["content"].as_str()?;
            matches!(role, "user" | "assistant").then(|| json!({"role": role, "content": content}))
        })
        .collect();
    messages.push(json!({"role": "user", "content": prompt}));
    let request = match cfg.provider.as_str() {
        "gemini" => {
            let contents: Vec<_> = messages
                .iter()
                .map(|message| {
                    json!({
                        "role": if message["role"] == "assistant" { "model" } else { "user" },
                        "parts": [{"text": message["content"]}]
                    })
                })
                .collect();
            client.post(format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"))
                .header("x-goog-api-key", key).json(&json!({"contents": contents}))
        }
        "openai" => client
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(key)
            .json(&json!({"model": model, "messages": messages})),
        _ => client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({"model": model, "max_tokens": 1024, "messages": messages})),
    };
    let response = request.send().await?.error_for_status()?;
    let data: Value = response.json().await?;
    let reply = match cfg.provider.as_str() {
        "gemini" => join_text(&data["candidates"][0]["content"]["parts"]),
        "openai" => data["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_owned(),
        _ => join_text(&data["content"]),
    };
    if reply.trim().is_empty() {
        return Err("The provider returned no text".into());
    }
    Ok(json!({"reply_text": reply, "source": "byok", "provider": cfg.provider, "model": model}))
}

fn join_text(blocks: &Value) -> String {
    blocks
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["text"].as_str())
        .collect()
}

struct Ide {
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    config: &'static str,
    table: &'static str,
    candidate: Option<&'static str>,
    process: &'static str,
}

const IDES: [Ide; 10] = [
    Ide {
        id: "antigravity",
        name: "Antigravity IDE",
        kind: "ide",
        config: ".gemini/antigravity/mcp_config.json",
        table: "mcpServers",
        candidate: Some("AppData/Local/Programs/antigravity/Antigravity.exe"),
        process: "antigravity.exe",
    },
    Ide {
        id: "agy_cli",
        name: "Antigravity CLI (agy)",
        kind: "cli",
        config: ".gemini/config/mcp_config.json",
        table: "mcpServers",
        candidate: Some("AppData/Local/agy/bin/agy.exe"),
        process: "agy.exe",
    },
    Ide {
        id: "claude_code",
        name: "Claude Code",
        kind: "cli",
        config: ".claude.json",
        table: "mcpServers",
        candidate: Some(".local/bin/claude.exe"),
        process: "claude.exe",
    },
    Ide {
        id: "codex",
        name: "Codex CLI",
        kind: "cli",
        config: ".codex/config.toml",
        table: "mcp_servers",
        candidate: Some("AppData/Local/Programs/OpenAI/Codex/bin/codex.exe"),
        process: "codex.exe",
    },
    Ide {
        id: "cursor",
        name: "Cursor IDE",
        kind: "ide",
        config: ".cursor/mcp.json",
        table: "mcpServers",
        candidate: Some("AppData/Local/Programs/cursor/Cursor.exe"),
        process: "cursor.exe",
    },
    Ide {
        id: "windsurf",
        name: "Windsurf IDE",
        kind: "ide",
        config: ".codeium/windsurf/mcp_config.json",
        table: "mcpServers",
        candidate: Some("AppData/Local/Programs/Windsurf/Windsurf.exe"),
        process: "windsurf.exe",
    },
    Ide {
        id: "gemini_cli",
        name: "Gemini CLI",
        kind: "cli",
        config: ".gemini/settings.json",
        table: "mcpServers",
        candidate: None,
        process: "gemini.exe",
    },
    Ide {
        id: "opencode",
        name: "OpenCode CLI",
        kind: "cli",
        config: ".config/opencode/opencode.json",
        table: "mcp",
        candidate: None,
        process: "opencode.exe",
    },
    Ide {
        id: "goose_cli",
        name: "Goose CLI",
        kind: "cli",
        config: ".config/goose/config.yaml",
        table: "extensions",
        candidate: None,
        process: "goose.exe",
    },
    Ide {
        id: "auggie_cli",
        name: "Auggie CLI",
        kind: "cli",
        config: ".augment/settings.json",
        table: "mcpServers",
        candidate: None,
        process: "auggie.exe",
    },
];

pub fn is_ide(id: &str) -> bool {
    IDES.iter().any(|ide| ide.id == id)
}

#[cfg(windows)]
fn processes() -> AppResult<BTreeSet<String>> {
    use windows::Win32::{
        Foundation::{CloseHandle, ERROR_NO_MORE_FILES},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
    };
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? };
    let names = (|| {
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut names = BTreeSet::new();
        let mut result = unsafe { Process32FirstW(snapshot, &mut entry) };
        while result.is_ok() {
            let end = entry
                .szExeFile
                .iter()
                .position(|&ch| ch == 0)
                .unwrap_or(entry.szExeFile.len());
            names.insert(String::from_utf16_lossy(&entry.szExeFile[..end]).to_ascii_lowercase());
            result = unsafe { Process32NextW(snapshot, &mut entry) };
        }
        match result {
            Err(error) if error.code() != ERROR_NO_MORE_FILES.to_hresult() => Err(error.into()),
            _ => Ok(names),
        }
    })();
    unsafe { CloseHandle(snapshot)? };
    names
}

#[cfg(not(windows))]
fn processes() -> AppResult<BTreeSet<String>> {
    Ok(BTreeSet::new())
}

fn read_ide_config(path: &Path) -> Option<String> {
    const MAX_CONFIG: usize = 4 * 1024 * 1024;
    let mut contents = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_CONFIG as u64 + 1)
        .read_to_string(&mut contents)
        .ok()?;
    (contents.len() <= MAX_CONFIG).then_some(contents)
}

fn parse_configured_model(contents: &str, codex: bool) -> Option<String> {
    #[derive(Deserialize)]
    struct ModelSetting {
        model: String,
    }

    let model = if codex {
        let doc = contents.parse::<DocumentMut>().ok()?;
        doc.get("model")?.as_str()?.to_owned()
    } else {
        serde_json::from_str::<ModelSetting>(contents).ok()?.model
    };
    let model = model.trim();
    ((1..=80).contains(&model.len())
        && model
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"._:/-".contains(&ch))
        && redact_credentials_for_speech(model) == model)
        .then(|| model.to_owned())
}

fn ide_status(root: &Path, exe: &Path, ide: &Ide, processes: &BTreeSet<String>) -> Value {
    let path = root.join(ide.config);
    let exe_name = exe.to_string_lossy().to_lowercase().replace('\\', "/");
    let contents = read_ide_config(&path);
    let linked = contents.as_ref().is_some_and(|contents| {
        let contents = contents
            .to_lowercase()
            .replace("\\\\", "\\")
            .replace('\\', "/");
        contents.contains("tetherpane") || (!exe_name.is_empty() && contents.contains(&exe_name))
    });
    let settings = match ide.id {
        "claude_code" => Some(".claude/settings.json"),
        "antigravity" => Some(".gemini/antigravity/settings.json"),
        _ => None,
    }
    .map(|path| root.join(path));
    let configured_model = settings
        .as_deref()
        .and_then(read_ide_config)
        .and_then(|contents| parse_configured_model(&contents, false))
        .or_else(|| {
            let codex = ide.id == "codex";
            if codex || ide.config.ends_with(".json") {
                parse_configured_model(contents.as_deref()?, codex)
            } else {
                None
            }
        });
    let running = processes.contains(ide.process);
    let installed = running
        || path.is_file()
        || settings.as_deref().is_some_and(Path::is_file)
        || path
            .parent()
            .filter(|parent| *parent != root)
            .is_some_and(Path::is_dir)
        || ide
            .candidate
            .is_some_and(|candidate| root.join(candidate).is_file());
    let status = if running {
        "Live"
    } else if linked {
        "Connected"
    } else if installed {
        "Installed · Closed"
    } else {
        "Not installed"
    };
    json!({"id": ide.id, "name": ide.name, "kind": ide.kind, "detected": installed,
        "installed": installed, "linked": linked, "running": running, "status_badge": status,
        "config": path, "configured_model": configured_model})
}

pub fn scan_ides(root: &Path, exe: &Path, smoke: bool) -> AppResult<Value> {
    let processes = if smoke { BTreeSet::new() } else { processes()? };
    let targets: Vec<_> = IDES
        .iter()
        .map(|ide| ide_status(root, exe, ide, &processes))
        .collect();
    Ok(json!({"targets": targets, "ides": targets, "command": exe, "args": ["--mcp"]}))
}

pub fn link_ides(root: &Path, exe: &Path, p: &Value, write: bool) -> AppResult<Value> {
    let requested = p["targets"].as_array();
    let mut results = Vec::new();
    for ide in &IDES {
        if write && requested.is_some_and(|ids| !ids.iter().any(|value| value == ide.id)) {
            continue;
        }
        let error = write
            .then(|| write_ide(&root.join(ide.config), ide.id, ide.table, exe))
            .and_then(Result::err)
            .map(|error| error.to_string());
        let mut status = ide_status(root, exe, ide, &BTreeSet::new());
        status["error"] = json!(error);
        results.push(status);
    }
    Ok(json!({"targets": results, "command": exe, "args": ["--mcp"]}))
}

pub fn ide_sessions(home_root: &Path, chats: &Value, smoke: bool) -> AppResult<Value> {
    let mut sessions: Vec<_> = chats
        .as_array()
        .into_iter()
        .flatten()
        .map(|chat| {
            json!({"id": chat["id"], "title": chat["title"], "updated_at": chat["updated_at"],
            "source": "local", "pinned": chat["pinned"], "archived": chat["archived"]})
        })
        .collect();
    if !smoke {
        let path = home_root.join(".gemini/antigravity-cli/brain");
        match fs::read_dir(path) {
            Ok(entries) => sessions.extend(entries.filter_map(|entry| {
                let entry = entry.ok()?;
                if !entry.file_type().ok()?.is_dir() {
                    return None;
                }
                let id = entry.file_name().into_string().ok()?;
                let updated = entry
                    .metadata()
                    .ok()?
                    .modified()
                    .ok()?
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()?
                    .as_millis() as u64;
                Some(json!({"id": id, "title": id, "updated_at": updated, "source": "antigravity"}))
            })),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    sessions.sort_by_key(|session| {
        std::cmp::Reverse(session["updated_at"].as_u64().unwrap_or_default())
    });
    sessions.truncate(15);
    Ok(json!({"sessions": sessions}))
}

fn write_ide(path: &Path, id: &str, table: &str, exe: &Path) -> AppResult<()> {
    let old = match fs::read_to_string(path) {
        Ok(existing) => existing,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    let exe = exe.to_str().ok_or("Executable path is not valid Unicode")?;
    let new = if id == "codex" {
        let mut config = old.parse::<DocumentMut>()?;
        let servers = config
            .entry(table)
            .or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()));
        let servers = servers
            .as_table_like_mut()
            .ok_or("IDE MCP settings must contain a table")?;
        let server = servers
            .entry("tetherpane")
            .or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()));
        let server = server
            .as_table_like_mut()
            .ok_or("Existing TetherPane MCP entry must contain a table")?;
        let mut args = toml_edit::Array::new();
        args.push("--mcp");
        server.insert("command", value(exe));
        server.insert("args", value(args));
        config.to_string()
    } else if id == "goose_cli" {
        use serde_yaml::{Mapping, Value as Yaml};
        let mut config = if old.trim().is_empty() {
            Yaml::Mapping(Mapping::new())
        } else {
            serde_yaml::from_str(&old)?
        };
        let extensions = config
            .as_mapping_mut()
            .ok_or("Expected a YAML mapping")?
            .entry(Yaml::from(table))
            .or_insert_with(|| Yaml::Mapping(Mapping::new()))
            .as_mapping_mut()
            .ok_or("Goose extensions must be a mapping")?;
        let entry = extensions
            .entry(Yaml::from("tetherpane"))
            .or_insert_with(|| Yaml::Mapping(Mapping::new()))
            .as_mapping_mut()
            .ok_or("TetherPane extension must be a mapping")?;
        for (key, value) in [
            ("name", Yaml::from("tetherpane")),
            ("type", Yaml::from("stdio")),
            ("cmd", Yaml::from(exe)),
            ("args", Yaml::Sequence(vec![Yaml::from("--mcp")])),
            ("enabled", Yaml::Bool(true)),
        ] {
            entry.insert(Yaml::from(key), value);
        }
        serde_yaml::to_string(&config)?
    } else {
        let mut config = if old.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str::<Value>(&old)?
        };
        let root = config
            .as_object_mut()
            .ok_or("IDE config must contain an object")?;
        let servers = root
            .entry(table)
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or("IDE MCP settings must contain an object")?;
        let entry = if id == "opencode" {
            json!({"type": "local", "command": [exe, "--mcp"], "enabled": true})
        } else {
            json!({"command": exe, "args": ["--mcp"]})
        };
        servers.insert("tetherpane".to_owned(), entry);
        serde_json::to_string_pretty(&config)? + "\n"
    };
    fs::create_dir_all(path.parent().ok_or("Invalid IDE config path")?)?;
    atomic_write(path, new.as_bytes())
}

#[derive(Deserialize, PartialEq, Serialize)]
struct Node {
    id: String,
    kind: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    config: Value,
    #[serde(default)]
    requires_gate: bool,
    #[serde(default, flatten)]
    extra: BTreeMap<String, Value>,
}

#[derive(Deserialize, PartialEq, Serialize)]
struct Edge {
    source: String,
    target: String,
    #[serde(default, flatten)]
    extra: BTreeMap<String, Value>,
}

impl Edge {
    fn is_loop(&self) -> bool {
        self.extra.get("loop_edge") == Some(&Value::Bool(true))
            || self.extra.get("visualOnly") == Some(&Value::Bool(true))
            || matches!(
                self.extra.get("branch").and_then(Value::as_str),
                Some("reject" | "loop")
            )
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
struct Run {
    status: String,
    paused_node_id: Option<String>,
    executed_nodes: Vec<String>,
    node_outputs: BTreeMap<String, Value>,
    #[serde(default)]
    node_meta: BTreeMap<String, Value>,
    #[serde(default)]
    total_tokens: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run_prompt: Option<String>,
}

struct Step {
    id: String,
    agent: String,
    model: String,
    provider: &'static str,
    prompt: String,
    redact: bool,
}

impl Step {
    fn cleaned(&self, content: &str) -> String {
        if self.redact {
            redact_credentials_for_speech(content)
        } else {
            content.to_owned()
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct Workflow {
    pub id: String,
    pub(crate) name: String,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    #[serde(flatten)]
    current: Run,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    snapshot: Option<Run>,
    #[serde(default, flatten)]
    extra: BTreeMap<String, Value>,
}

impl Workflow {
    pub(crate) fn validated_name(p: &Value) -> AppResult<&str> {
        let name = text(p, "name")?.trim();
        if name.is_empty() {
            return Err("Workflow name is required".into());
        }
        if name.chars().count() > 256 {
            return Err("Workflow name exceeds 256 characters".into());
        }
        Ok(name)
    }

    pub fn create(p: &Value) -> AppResult<Self> {
        let name = Self::validated_name(p)?;
        if serde_json::to_vec(p)?.len() > 256 * 1024 {
            return Err("Workflow metadata is too large".into());
        }
        let graph = Self {
            id: id(),
            name: name.to_owned(),
            nodes: serde_json::from_value(p["nodes"].clone())?,
            edges: serde_json::from_value(p["edges"].clone())?,
            current: Run {
                status: "idle".into(),
                ..Run::default()
            },
            snapshot: None,
            extra: p
                .as_object()
                .ok_or("Expected workflow object")?
                .iter()
                .filter(|(key, _)| {
                    !matches!(
                        key.as_str(),
                        "id" | "name"
                            | "nodes"
                            | "edges"
                            | "status"
                            | "paused_node_id"
                            | "executed_nodes"
                            | "node_outputs"
                            | "node_meta"
                            | "total_tokens"
                            | "run_prompt"
                            | "snapshot"
                    )
                })
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        };
        if graph.nodes.len() > 100 || graph.edges.len() > 1000 {
            return Err("Workflow graph is too large".into());
        }
        if graph.nodes.iter().any(|node| {
            node.id.trim().is_empty()
                || node.id.len() > 256
                || node.label.chars().count() > 512
                || !matches!(
                    node.kind.as_str(),
                    "text"
                        | "coordinator"
                        | "agent"
                        | "tool"
                        | "redact"
                        | "build"
                        | "gate"
                        | "output"
                        | "image"
                        | "api"
                )
        }) {
            return Err("Expected valid workflow node IDs, labels, and kinds".into());
        }
        graph.order()?;
        Ok(graph)
    }

    pub fn update(&mut self, mut graph: Self) {
        graph.id.clone_from(&self.id);
        if self.nodes == graph.nodes && self.edges == graph.edges {
            graph.current = std::mem::take(&mut self.current);
            graph.snapshot = self.snapshot.take();
        }
        *self = graph;
    }

    fn order(&self) -> AppResult<Vec<usize>> {
        let indexes: BTreeMap<_, _> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, node)| (node.id.as_str(), i))
            .collect();
        if indexes.len() != self.nodes.len() {
            return Err("Duplicate workflow node ID".into());
        }
        let mut incoming = vec![0; self.nodes.len()];
        let mut outgoing = vec![BTreeSet::new(); self.nodes.len()];
        for edge in &self.edges {
            let from = *indexes
                .get(edge.source.as_str())
                .ok_or("Unknown edge source")?;
            let to = *indexes
                .get(edge.target.as_str())
                .ok_or("Unknown edge target")?;
            if !edge.is_loop() && outgoing[from].insert(to) {
                incoming[to] += 1;
            }
        }
        let mut pending: VecDeque<_> = incoming
            .iter()
            .enumerate()
            .filter_map(|(i, n)| (*n == 0).then_some(i))
            .collect();
        let mut order = Vec::new();
        while let Some(index) = pending.pop_front() {
            order.push(index);
            for &next in &outgoing[index] {
                incoming[next] -= 1;
                if incoming[next] == 0 {
                    pending.push_back(next);
                }
            }
        }
        if order.len() != self.nodes.len() {
            return Err("Workflow graph has a cycle".into());
        }
        Ok(order)
    }

    pub fn run(&mut self) -> AppResult<()> {
        self.run_with_prompt(None)
    }

    pub fn run_with_prompt(&mut self, prompt: Option<&str>) -> AppResult<()> {
        self.execute_local(None, prompt)
    }

    pub fn approve(&mut self, id: &str) -> AppResult<()> {
        self.execute_local(Some(id), None)
    }

    fn begin(&mut self, approved: Option<&str>, prompt: Option<&str>) -> AppResult<Vec<usize>> {
        if let Some(id) = approved {
            if self.current.paused_node_id.as_deref() != Some(id) {
                return Err("This node is not waiting for approval".into());
            }
        } else {
            if self.current.paused_node_id.is_some() {
                return Ok(Vec::new());
            }
            self.snapshot = Some(std::mem::take(&mut self.current));
            self.current.run_prompt = prompt.map(str::to_owned);
        }
        self.current.paused_node_id = None;
        let order = self.order()?;
        if order.is_empty() {
            self.current.run_prompt = None;
        }
        // Each step updates the status if it pauses. Reaching the end leaves it completed.
        self.current.status = "completed".into();
        Ok(order)
    }

    fn execute_local(&mut self, approved: Option<&str>, prompt: Option<&str>) -> AppResult<()> {
        let mut order = self.begin(approved, prompt)?.into_iter();
        while let Some(step) = self.next_step(&mut order, approved) {
            let output = step.cleaned(&step.prompt);
            self.record(step, output, "local");
        }
        Ok(())
    }

    pub async fn execute_with_models(
        &mut self,
        approved: Option<&str>,
        prompt: Option<&str>,
        client: &reqwest::Client,
        keys: &BTreeMap<&str, zeroize::Zeroizing<String>>,
    ) -> AppResult<()> {
        let mut order = self.begin(approved, prompt)?.into_iter();
        while let Some(step) = self.next_step(&mut order, approved) {
            let prompt = step.cleaned(&step.prompt);
            let mut source = "local";
            let mut output = prompt;
            if !matches!(step.model.as_str(), "" | "auto" | "local") {
                if let Some(key) = keys.get(step.provider) {
                    let cfg = BrainConfig {
                        source: "byok".into(),
                        provider: step.provider.into(),
                        model: step.model.clone(),
                    };
                    let response =
                        respond(client, &cfg, Some(key.as_str()), &json!({"prompt": output}))
                            .await?;
                    output = step.cleaned(text(&response, "reply_text")?);
                    source = "byok";
                }
            }
            self.record(step, output, source);
        }
        Ok(())
    }

    fn next_step(
        &mut self,
        order: &mut impl Iterator<Item = usize>,
        approved: Option<&str>,
    ) -> Option<Step> {
        for index in order {
            let node = &self.nodes[index];
            if self.current.node_outputs.contains_key(&node.id) {
                continue;
            }
            if (node.kind == "gate" || node.requires_gate) && approved != Some(&node.id) {
                self.current.status = "paused_gate".into();
                self.current.paused_node_id = Some(node.id.clone());
                return None;
            }
            let inputs: Vec<_> = self
                .edges
                .iter()
                .filter(|edge| edge.target == node.id && !edge.is_loop())
                .filter_map(|edge| {
                    self.current
                        .node_outputs
                        .get(&edge.source)
                        .and_then(Value::as_str)
                })
                .collect();
            let setting = |key| node.config[key].as_str().unwrap_or_default().trim();
            let root_prompt = (self.current.executed_nodes.is_empty())
                .then_some(self.current.run_prompt.as_deref())
                .flatten();
            let prompt = root_prompt.unwrap_or_else(|| setting("prompt"));
            let prompt = if prompt.is_empty() {
                node.config["text"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| inputs.join("\n"))
            } else {
                std::iter::once(prompt)
                    .chain(inputs.into_iter().filter(|input| !input.is_empty()))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let model = setting("model");
            return Some(Step {
                id: node.id.clone(),
                agent: setting("agent").to_owned(),
                model: model.to_owned(),
                provider: infer_provider(model, setting("provider")),
                prompt,
                redact: node.kind == "redact",
            });
        }
        None
    }

    fn record(&mut self, step: Step, output: String, source: &str) {
        // A four-character approximation keeps the local and provider counts comparable.
        let tokens = output.chars().count().div_ceil(4);
        self.current.total_tokens += tokens;
        self.current.node_meta.insert(
            step.id.clone(),
            json!({
                "agent": step.agent, "model": step.model, "provider": step.provider,
                "source": source, "tokens": tokens,
            }),
        );
        self.current
            .node_outputs
            .insert(step.id.clone(), json!(output));
        self.current.executed_nodes.push(step.id);
        self.current.run_prompt = None;
    }

    pub fn rollback(&mut self) -> AppResult<()> {
        self.current = self
            .snapshot
            .take()
            .ok_or("No workflow run is available to roll back")?;
        Ok(())
    }
}
