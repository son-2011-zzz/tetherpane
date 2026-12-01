use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    ffi::OsString,
    fs,
    io::Read,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant, SystemTime},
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
            || self.model.contains("..")
            || !self
                .model
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || b"._:/-".contains(&ch))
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

pub async fn respond(
    client: &reqwest::Client,
    cfg: &BrainConfig,
    key: Option<&str>,
    p: &Value,
) -> AppResult<AgentTurnResult> {
    cfg.validate()?;
    let prompt = text(p, "prompt")?;
    if prompt.trim().is_empty() {
        return Err("Message is empty".into());
    }
    let env_key = provider_env_key(&cfg.provider);
    let key = key
        .filter(|key| !key.trim().is_empty())
        .or(env_key.as_deref().map(String::as_str))
        .ok_or("Configure an API key for this provider")?;
    let discovered;
    let model = if automatic(&cfg.model) || cfg.model == cfg.provider {
        discovered = discover_cloud_model(client, &cfg.provider, key).await?;
        discovered.as_str()
    } else if cfg.provider == "gemini" {
        cfg.model.strip_prefix("models/").unwrap_or(&cfg.model)
    } else {
        &cfg.model
    };
    let mut messages = chat_history(p);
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
    let tokens = match cfg.provider.as_str() {
        "gemini" => data["usageMetadata"]["totalTokenCount"].as_u64(),
        _ => usage_tokens(&data["usage"]),
    }
    .unwrap_or_else(|| estimated_tokens(&reply));
    Ok(AgentTurnResult {
        reply_text: reply,
        agent: String::new(),
        model: model.into(),
        provider: cfg.provider.clone(),
        source: "byok".into(),
        tokens,
    })
}

async fn discover_cloud_model(
    client: &reqwest::Client,
    provider: &str,
    key: &str,
) -> AppResult<String> {
    let request = match provider {
        "gemini" => client
            .get("https://generativelanguage.googleapis.com/v1beta/models")
            .header("x-goog-api-key", key),
        "openai" => client
            .get("https://api.openai.com/v1/models")
            .bearer_auth(key),
        _ => client
            .get("https://api.anthropic.com/v1/models")
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01"),
    };
    let data: Value = request.send().await?.error_for_status()?.json().await?;
    let entries = if provider == "gemini" {
        &data["models"]
    } else {
        &data["data"]
    };
    let mut models = entries
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let id = match provider {
                "gemini" => {
                    if !entry["supportedGenerationMethods"]
                        .as_array()?
                        .iter()
                        .any(|method| method == "generateContent")
                    {
                        return None;
                    }
                    entry["name"].as_str()?.strip_prefix("models/")?
                }
                "openai" => {
                    let id = entry["id"].as_str()?;
                    if infer_provider(id, "") != "openai"
                        || [
                            "audio",
                            "realtime",
                            "tts",
                            "transcrib",
                            "image",
                            "codex",
                            "search",
                            "instruct",
                            "deep-research",
                        ]
                        .iter()
                        .any(|word| id.contains(word))
                    {
                        return None;
                    }
                    id
                }
                _ => entry["id"].as_str()?,
            };
            Some((id, entry["created"].as_u64().unwrap_or_default()))
        });
    let model = if provider == "openai" {
        models.max_by_key(|&(id, created)| (created, id))
    } else {
        models.next()
    };
    model
        .map(|(id, _)| id.to_owned())
        .ok_or_else(|| format!("{provider} did not report an available chat model").into())
}

fn chat_history(p: &Value) -> Vec<Value> {
    let history = p["history"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    history
        .iter()
        .skip(history.len().saturating_sub(10))
        .filter_map(|message| {
            let role = message["role"].as_str()?;
            let content = message["content"].as_str()?;
            matches!(role, "user" | "assistant").then(|| json!({"role": role, "content": content}))
        })
        .collect()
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
    let model = if codex {
        let doc = contents.parse::<DocumentMut>().ok()?;
        doc.get("model")?.as_str()?.to_owned()
    } else {
        serde_json::from_str::<Value>(contents).ok()?["model"]
            .as_str()?
            .to_owned()
    };
    clean_model(&model).map(str::to_owned)
}

fn clean_model(model: &str) -> Option<&str> {
    let model = model.trim();
    ((1..=100).contains(&model.len())
        && !model.contains("..")
        && model
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"._:/-".contains(&ch))
        && redact_credentials_for_speech(model) == model)
        .then_some(model)
}

fn read_json(path: PathBuf) -> Value {
    read_ide_config(&path)
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_default()
}

fn resolve_ide_binary(home_root: &Path, ide: &Ide, headless: bool) -> Option<PathBuf> {
    let name = ide.process.trim_end_matches(".exe");
    let mut dirs = vec![home_root.join("bin")];
    if !headless {
        if let Some(root) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            if let Some(relative) = ide
                .candidate
                .and_then(|path| path.strip_prefix("AppData/Local/"))
            {
                if let Some(parent) = root.join(relative).parent() {
                    dirs.push(parent.to_owned());
                }
            }
            dirs.extend([
                root.join("Programs").join(name),
                root.join("Programs").join(name).join("bin"),
                root.join(name),
                root.join(name).join("bin"),
                root.join("Microsoft/WinGet/Links"),
                root,
            ]);
        }
        for var in ["PROGRAMFILES", "PROGRAMFILES(X86)"] {
            if let Some(root) = std::env::var_os(var).map(PathBuf::from) {
                if let Some(relative) = ide
                    .candidate
                    .and_then(|path| path.strip_prefix("AppData/Local/Programs/"))
                {
                    if let Some(parent) = root.join(relative).parent() {
                        dirs.push(parent.to_owned());
                    }
                }
                dirs.extend([root.join(name), root.join(name).join("bin"), root]);
            }
        }
        for (var, relative) in [("APPDATA", "npm"), ("USERPROFILE", ".local/bin")] {
            if let Some(root) = std::env::var_os(var) {
                dirs.push(PathBuf::from(root).join(relative));
            }
        }
        if let Some(path) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&path).filter(|dir| dir.is_absolute()));
        }
    }
    let explicit = ide.candidate.map(|path| home_root.join(path));
    #[cfg(windows)]
    let extensions = [".exe", ".cmd", ".bat"];
    #[cfg(not(windows))]
    let extensions = ["", ".exe", ".cmd", ".bat"];
    explicit
        .into_iter()
        .chain(extensions.into_iter().flat_map(|ext| {
            let file = format!("{name}{ext}");
            dirs.iter().map(move |dir| dir.join(&file))
        }))
        .find(|path| path.is_file())
        .and_then(|path| std::path::absolute(path).ok())
}

const AGY_SETTINGS: [&str; 2] = [
    ".gemini/antigravity-cli/settings.json",
    ".gemini/antigravity/settings.json",
];

fn configured_model(root: &Path, ide: &Ide) -> Option<String> {
    let settings: &[&str] = match ide.id {
        "claude_code" => {
            if let Some(model) = ClaudeSettings::load(root).default_model() {
                return Some(model.to_owned());
            }
            &[]
        }
        "antigravity" => &[".gemini/antigravity/settings.json"],
        "agy_cli" => &AGY_SETTINGS,
        _ => &[],
    };
    settings
        .iter()
        .copied()
        .chain([ide.config])
        .find_map(|path| {
            let contents = read_ide_config(&root.join(path))?;
            if path.ends_with(".yaml") {
                let doc: Value = serde_yaml::from_str(&contents).ok()?;
                return clean_model(doc["model"].as_str()?).map(str::to_owned);
            }
            parse_configured_model(&contents, ide.id == "codex")
        })
}

/// The fields of `~/.claude/settings.json` that TetherPane uses. Serde skips every other
/// key, so credentials such as `env.ANTHROPIC_AUTH_TOKEN` are never stored.
#[derive(Default, Deserialize)]
#[serde(default)]
struct ClaudeSettings {
    model: Option<String>,
    env: ClaudeEnv,
    #[serde(rename = "modelSettings")]
    model_settings: BTreeMap<String, ClaudeModelSettings>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ClaudeEnv {
    #[serde(rename = "ANTHROPIC_BASE_URL")]
    base_url: Option<String>,
    #[serde(rename = "ANTHROPIC_MODEL")]
    model: Option<String>,
    #[serde(rename = "ANTHROPIC_DEFAULT_SONNET_MODEL")]
    sonnet: Option<String>,
    #[serde(rename = "ANTHROPIC_DEFAULT_OPUS_MODEL")]
    opus: Option<String>,
    #[serde(rename = "ANTHROPIC_DEFAULT_HAIKU_MODEL")]
    haiku: Option<String>,
    #[serde(rename = "ANTHROPIC_DEFAULT_FABLE_MODEL")]
    fable: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ClaudeModelSettings {
    #[serde(rename = "effortLevel")]
    effort_level: Option<String>,
}

impl ClaudeSettings {
    fn load(root: &Path) -> Self {
        read_ide_config(&root.join(".claude/settings.json"))
            .map(zeroize::Zeroizing::new)
            .and_then(|contents| serde_json::from_str(&contents).ok())
            .unwrap_or_default()
    }

    /// Claude Code gives `ANTHROPIC_MODEL` priority over the settings `model` field.
    fn default_model(&self) -> Option<&str> {
        [&self.env.model, &self.model]
            .into_iter()
            .flatten()
            .find_map(|model| clean_model(model))
    }

    fn effort(&self, model: &str) -> Option<&str> {
        let level = self
            .model_settings
            .get(model)?
            .effort_level
            .as_deref()?
            .trim();
        ((1..=16).contains(&level.len())
            && level
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || b"-_".contains(&ch)))
        .then_some(level)
    }

    /// Model IDs and labels: the configured model, `modelSettings` entries, then CLI
    /// aliases with their `ANTHROPIC_DEFAULT_*_MODEL` targets.
    fn models(&self) -> Vec<(String, String)> {
        let env = &self.env;
        // The CLI always accepts sonnet, opus, and haiku. Fable is listed when mapped.
        let aliases = [
            ("sonnet", &env.sonnet, true),
            ("opus", &env.opus, true),
            ("haiku", &env.haiku, true),
            ("fable", &env.fable, false),
        ]
        .map(|(alias, model, builtin)| (alias, model.as_deref().and_then(clean_model), builtin));
        let explicit = [&env.model, &self.model]
            .into_iter()
            .flatten()
            .filter_map(|model| clean_model(model));
        let configured = self
            .model_settings
            .keys()
            .filter_map(|model| clean_model(model));
        let mapped = aliases.iter().flat_map(|&(alias, model, builtin)| {
            (builtin || model.is_some())
                .then_some(alias)
                .into_iter()
                .chain(model)
        });
        let mut ids: Vec<&str> = Vec::new();
        for id in explicit.chain(configured).chain(mapped) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids.into_iter()
            .map(|id| {
                let label = match aliases.iter().find(|(alias, ..)| *alias == id) {
                    Some((alias, Some(model), _)) if model != alias => format!("{model} ({alias})"),
                    _ => id.to_owned(),
                };
                let label = match self.effort(id) {
                    Some(level) => format!("{label} ({level} effort)"),
                    None => label,
                };
                (id.to_owned(), label)
            })
            .collect()
    }

    fn endpoint(&self) -> Option<ClaudeEndpoint> {
        claude_endpoint(self.env.base_url.as_deref()?)
    }
}

/// The API endpoint from `ANTHROPIC_BASE_URL`, without credentials, query, or fragment.
pub(crate) struct ClaudeEndpoint {
    pub(crate) url: String,
    pub(crate) reachable: bool,
}

/// Probes the endpoint only when it is a loopback proxy. Remote endpoints count as
/// reachable because Claude Code reports its own network errors.
pub(crate) fn claude_endpoint(base_url: &str) -> Option<ClaudeEndpoint> {
    let mut url = reqwest::Url::parse(base_url.trim()).ok()?;
    url.set_username("").ok()?;
    url.set_password(None).ok()?;
    url.set_query(None);
    url.set_fragment(None);
    let port = url.port_or_known_default()?;
    let host = url.host_str()?;
    let loopback: Vec<IpAddr> = if host.eq_ignore_ascii_case("localhost") {
        vec![Ipv4Addr::LOCALHOST.into(), Ipv6Addr::LOCALHOST.into()]
    } else {
        host.trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<IpAddr>()
            .ok()
            .filter(IpAddr::is_loopback)
            .into_iter()
            .collect()
    };
    // Windows retries refused connections before it fails them, so bound each probe.
    let reachable = loopback.is_empty()
        || loopback.into_iter().any(|ip| {
            TcpStream::connect_timeout(&SocketAddr::new(ip, port), Duration::from_millis(100))
                .is_ok()
        });
    Some(ClaudeEndpoint {
        url: redact_credentials_for_speech(url.as_str()),
        reachable,
    })
}

fn has_tetherpane_entry(ide: &Ide, contents: &str) -> bool {
    if ide.id == "codex" {
        return contents.parse::<DocumentMut>().ok().is_some_and(|doc| {
            doc.get(ide.table)
                .and_then(toml_edit::Item::as_table_like)
                .and_then(|table| table.get("tetherpane"))
                .and_then(toml_edit::Item::as_table_like)
                .is_some()
        });
    }
    let document = if ide.id == "goose_cli" {
        serde_yaml::from_str::<Value>(contents).ok()
    } else {
        serde_json::from_str::<Value>(contents).ok()
    };
    document.is_some_and(|doc| doc[ide.table]["tetherpane"].is_object())
}

fn ide_status(root: &Path, ide: &Ide, processes: &BTreeSet<String>, headless: bool) -> Value {
    let path = root.join(ide.config);
    let running = processes.contains(ide.process);
    let installed = running || resolve_ide_binary(root, ide, headless).is_some();
    let linked = installed
        && read_ide_config(&path).is_some_and(|contents| has_tetherpane_entry(ide, &contents));
    let endpoint = (ide.id == "claude_code")
        .then(|| ClaudeSettings::load(root).endpoint())
        .flatten();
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
        "config": path, "configured_model": configured_model(root, ide),
        "endpoint_reachable": endpoint.as_ref().map(|endpoint| endpoint.reachable),
        "endpoint_url": endpoint.map(|endpoint| endpoint.url)})
}

pub fn scan_ides(root: &Path, exe: &Path, headless: bool) -> AppResult<Value> {
    let processes = if headless {
        BTreeSet::new()
    } else {
        processes()?
    };
    let targets: Vec<_> = IDES
        .iter()
        .map(|ide| ide_status(root, ide, &processes, headless))
        .collect();
    Ok(json!({"targets": targets, "ides": targets, "command": exe, "args": ["--mcp"]}))
}

pub fn link_ides(root: &Path, exe: &Path, p: &Value, headless: bool) -> AppResult<Value> {
    let requested = p["targets"].as_array();
    let processes = if headless {
        BTreeSet::new()
    } else {
        processes()?
    };
    let mut results = Vec::new();
    for ide in &IDES {
        if requested.is_some_and(|ids| !ids.iter().any(|value| value == ide.id)) {
            continue;
        }
        let mut status = ide_status(root, ide, &processes, headless);
        if requested.is_none() && status["installed"] != true {
            continue;
        }
        let error = write_ide(&root.join(ide.config), ide.id, ide.table, exe)
            .err()
            .map(|error| error.to_string());
        if error.is_none() && status["installed"] == true {
            status["linked"] = json!(true);
            if status["running"] != true {
                status["status_badge"] = json!("Connected");
            }
        }
        status["error"] = json!(error);
        results.push(status);
    }
    Ok(json!({"targets": results, "command": exe, "args": ["--mcp"]}))
}

const LOCAL_MODEL_SERVERS: [(&str, &str, &str, &str); 2] = [
    ("ollama", "http://127.0.0.1:11434", "/api/tags", "/api/chat"),
    (
        "lmstudio",
        "http://127.0.0.1:1234",
        "/v1/models",
        "/v1/chat/completions",
    ),
];
const RUNNABLE_CLIS: [&str; 3] = ["codex", "agy_cli", "claude_code"];

fn agent_ide(agent: &str) -> Option<&'static Ide> {
    IDES.iter().find(|ide| ide.id == agent)
}

fn is_fixture_binary(root: &Path, bin: &Path) -> bool {
    std::path::absolute(root.join("bin")).is_ok_and(|directory| bin.starts_with(directory))
}

/// Windows `CREATE_NO_WINDOW`: CLI agents run without a console window.
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Markers a parent Claude Code or Orca terminal sets. A nested CLI that inherits them
/// refuses to start or reports into the parent session.
pub(crate) const PARENT_SESSION_ENV: [&str; 2] = ["CLAUDECODE", "ORCA_TERMINAL_HANDLE"];

pub(crate) fn agent_command(bin: &Path, root: &Path) -> tokio::process::Command {
    // Rust dispatches .cmd/.bat through cmd.exe on Windows and launches .exe directly.
    let mut command = tokio::process::Command::new(bin);
    command
        .current_dir(root)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    for name in PARENT_SESSION_ENV {
        command.env_remove(name);
    }
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

type ListedModels = Vec<(String, String)>;
const AGY_CACHE_TTL: Duration = Duration::from_secs(15 * 60);
type AgyCacheKey = (PathBuf, SystemTime);
static AGY_MODELS: LazyLock<Mutex<BTreeMap<AgyCacheKey, AgyModelCache>>> =
    LazyLock::new(Mutex::default);

#[derive(Deserialize, Serialize)]
struct AgyModelCache {
    bin: PathBuf,
    mtime: SystemTime,
    loaded: SystemTime,
    models: ListedModels,
}

impl AgyModelCache {
    fn matches(&self, bin: &Path, mtime: SystemTime) -> bool {
        self.bin == bin
            && self.mtime == mtime
            && self.loaded.elapsed().is_ok_and(|age| age < AGY_CACHE_TTL)
    }
}

pub(crate) fn cached_agy_models(
    cache_file: &Path,
    bin: &Path,
    refresh: bool,
    discover: impl FnOnce() -> Option<ListedModels>,
) -> ListedModels {
    let mut caches = AGY_MODELS.lock().unwrap();
    let Ok(mtime) = fs::metadata(bin).and_then(|metadata| metadata.modified()) else {
        return Vec::new();
    };
    let key = (bin.to_owned(), mtime);
    caches.retain(|(path, modified), _| path != bin || *modified == mtime);
    if !refresh {
        if let Some(cached) = caches.get(&key).filter(|entry| entry.matches(bin, mtime)) {
            return cached.models.clone();
        }
        if let Ok(bytes) = fs::read(cache_file) {
            if let Ok(cached) = serde_json::from_slice::<AgyModelCache>(&bytes) {
                if cached.matches(bin, mtime) {
                    let models = cached.models.clone();
                    caches.insert(key, cached);
                    return models;
                }
            }
        }
    }
    if refresh {
        caches.remove(&key);
        let _ = fs::remove_file(cache_file);
    }
    let Some(models) = discover() else {
        return Vec::new();
    };
    if fs::metadata(bin)
        .and_then(|metadata| metadata.modified())
        .ok()
        != Some(mtime)
    {
        return Vec::new();
    }
    let entry = AgyModelCache {
        bin: bin.to_owned(),
        mtime,
        loaded: SystemTime::now(),
        models: models.clone(),
    };
    if let Ok(bytes) = serde_json::to_vec(&entry) {
        let _ = atomic_write(cache_file, &bytes);
    }
    caches.insert(key, entry);
    models
}

#[cfg(test)]
pub(crate) fn forget_agy_models(bin: &Path) {
    AGY_MODELS
        .lock()
        .unwrap()
        .retain(|(path, _), _| path != bin);
}

fn list_agy_models(root: &Path, bin: &Path) -> Option<ListedModels> {
    let root = root.to_owned();
    let bin = bin.to_owned();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()?;
        let output = runtime.block_on(async {
            // `agy models` fetches the list over the network and can take several seconds.
            tokio::time::timeout(
                Duration::from_secs(60),
                agent_command(&bin, &root).arg("models").output(),
            )
            .await
            .ok()?
            .ok()
        })?;
        if !output.status.success() {
            return None;
        }
        Some(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(|line| {
                    let (id, label) = line.split_once('\t')?;
                    Some((clean_model(id)?.to_owned(), scrub_string(label.trim())))
                })
                .collect::<ListedModels>(),
        )
    })
    .join()
    .ok()
    .flatten()
}

fn model_entry(
    id: &str,
    label: &str,
    provider: &str,
    agent: &str,
    default: Option<&str>,
    reachable: bool,
) -> Value {
    json!({"id": id, "label": label, "provider": provider, "agent": agent,
        "is_default": default == Some(id), "reachable": reachable})
}

fn push_model(models: &mut Vec<Value>, entry: Value) {
    if !models.iter().any(|model| model["id"] == entry["id"]) {
        models.push(entry);
    }
}

fn cli_models(
    root: &Path,
    ide: &Ide,
    bin: &Path,
    headless: bool,
    cache_root: &Path,
    refresh: bool,
) -> Vec<Value> {
    let mut models = Vec::new();
    let configured = configured_model(root, ide);
    let provider = if ide.id == "agy_cli" {
        "antigravity"
    } else {
        ide.id
    };
    let claude = (ide.id == "claude_code").then(|| ClaudeSettings::load(root));
    let reachable = claude
        .as_ref()
        .and_then(ClaudeSettings::endpoint)
        .is_none_or(|endpoint| endpoint.reachable);
    let default = configured.as_deref();
    let mut add = |id: &str, label: &str| {
        push_model(
            &mut models,
            model_entry(id, label, provider, ide.id, default, reachable),
        );
    };
    match ide.id {
        "codex" => {
            let cache = read_json(root.join(".codex/models_cache.json"));
            for model in cache["models"].as_array().into_iter().flatten() {
                if let Some(id) = model["slug"].as_str().and_then(clean_model) {
                    if model["visibility"] != "hide" || default == Some(id) {
                        add(
                            id,
                            model["display_name"]
                                .as_str()
                                .filter(|label| !label.trim().is_empty())
                                .unwrap_or(id),
                        );
                    }
                }
            }
        }
        "agy_cli" => {
            if !headless || is_fixture_binary(root, bin) {
                for (id, label) in
                    cached_agy_models(&cache_root.join("agy-models.json"), bin, refresh, || {
                        list_agy_models(root, bin)
                    })
                {
                    add(&id, if label.is_empty() { &id } else { &label });
                }
            }
            return models;
        }
        "claude_code" => {
            for (id, label) in claude.iter().flat_map(ClaudeSettings::models) {
                add(&id, &label);
            }
        }
        _ => {}
    }
    if let Some(model) = default {
        add(model, model);
    }
    models
}

async fn local_server_models(
    client: &reqwest::Client,
    provider: &str,
    url: &str,
) -> AppResult<Vec<Value>> {
    let result: Value = client
        .get(url)
        .timeout(Duration::from_millis(250))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let (array, field) = if provider == "ollama" {
        ("models", "name")
    } else {
        ("data", "id")
    };
    let mut models = Vec::new();
    for model in result[array].as_array().into_iter().flatten() {
        if let Some(id) = model[field].as_str().and_then(clean_model) {
            push_model(
                &mut models,
                model_entry(id, id, provider, provider, None, true),
            );
        }
    }
    Ok(models)
}

pub fn discover_model_catalog(
    home_root: &Path,
    headless: bool,
    configured_byok: &[&str],
    brain: &BrainConfig,
    cache_root: &Path,
    refresh: bool,
) -> Value {
    let mut groups = BTreeMap::new();
    for ide in IDES.iter().filter(|ide| ide.kind == "cli") {
        if let Some(bin) = resolve_ide_binary(home_root, ide, headless) {
            let models = cli_models(home_root, ide, &bin, headless, cache_root, refresh);
            if !models.is_empty() {
                groups.insert(ide.id, models);
            }
        }
    }
    if !headless {
        let local = std::thread::spawn(|| -> AppResult<_> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let client = reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .build()?;
            let [(ollama, ollama_url, ollama_path, _), (studio, studio_url, studio_path, _)] =
                LOCAL_MODEL_SERVERS;
            let ollama_url = format!("{ollama_url}{ollama_path}");
            let studio_url = format!("{studio_url}{studio_path}");
            let (ollama_models, studio_models) = runtime.block_on(async {
                tokio::join!(
                    local_server_models(&client, ollama, &ollama_url),
                    local_server_models(&client, studio, &studio_url)
                )
            });
            Ok([(ollama, ollama_models), (studio, studio_models)])
        });
        if let Ok(Ok(local)) = local.join() {
            for (provider, models) in local {
                if let Ok(models) = models {
                    if !models.is_empty() {
                        groups.insert(provider, models);
                    }
                }
            }
        }
    }
    for &provider in configured_byok {
        if !CLOUD_PROVIDERS.contains(&provider) {
            continue;
        }
        let id = if brain.provider == provider && !automatic(&brain.model) {
            &brain.model
        } else {
            provider
        };
        groups.insert(
            provider,
            vec![model_entry(id, id, provider, "", Some(id), true)],
        );
    }
    json!({"groups": groups, "configured_providers": configured_byok})
}

const NO_AGENT: &str = "No installed AI CLI (Codex, Antigravity, Claude Code) or configured API key is available on this PC";

fn automatic(value: &str) -> bool {
    matches!(value, "" | "auto" | "local")
}

fn estimated_tokens(reply: &str) -> u64 {
    reply.chars().count().div_ceil(4) as u64
}

fn usage_tokens(usage: &Value) -> Option<u64> {
    usage["total_tokens"].as_u64().or_else(|| {
        Some(
            usage["input_tokens"]
                .as_u64()?
                .saturating_add(usage["output_tokens"].as_u64()?),
        )
    })
}

#[derive(Serialize)]
pub struct AgentTurnResult {
    pub reply_text: String,
    agent: String,
    model: String,
    provider: String,
    source: String,
    tokens: u64,
}

impl AgentTurnResult {
    fn local(
        reply_text: String,
        agent: &str,
        model: &str,
        provider: &str,
        tokens: Option<u64>,
    ) -> Self {
        Self {
            tokens: tokens.unwrap_or_else(|| estimated_tokens(&reply_text)),
            reply_text,
            agent: agent.into(),
            model: model.into(),
            provider: provider.into(),
            source: "local".into(),
        }
    }
}

pub struct AgentContext<'a> {
    pub home_root: &'a Path,
    pub headless: bool,
    pub catalog: &'a Value,
    pub client: &'a reqwest::Client,
    pub keys: &'a BTreeMap<&'static str, zeroize::Zeroizing<String>>,
}

impl AgentContext<'_> {
    fn binary(&self, agent: &str) -> Option<PathBuf> {
        let bin = resolve_ide_binary(self.home_root, agent_ide(agent)?, self.headless)?;
        (!self.headless || is_fixture_binary(self.home_root, &bin)).then_some(bin)
    }

    fn models(&self, agent: &str) -> &[Value] {
        self.catalog["groups"][agent]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn claude_proxy(&self) -> Option<String> {
        ClaudeSettings::load(self.home_root)
            .endpoint()
            .filter(|endpoint| !endpoint.reachable)
            .map(|endpoint| endpoint.url)
    }

    fn runnable(&self, agent: &str) -> bool {
        match agent {
            "codex" | "agy_cli" => self.binary(agent).is_some(),
            "claude_code" => self.binary(agent).is_some() && self.claude_proxy().is_none(),
            "ollama" | "lmstudio" => !self.models(agent).is_empty(),
            _ => false,
        }
    }

    fn deterministic(&self) -> bool {
        self.headless
            && RUNNABLE_CLIS
                .into_iter()
                .all(|agent| self.binary(agent).is_none())
    }
}

pub async fn execute_agent_turn(
    ctx: &AgentContext<'_>,
    requested_agent: &str,
    model: &str,
    provider_hint: &str,
    project: Option<&Path>,
    p: &Value,
) -> AppResult<AgentTurnResult> {
    let prompt = text(p, "prompt")?;
    if ctx.deterministic() {
        if p["fixture_output"].is_null() && prompt.trim().is_empty() {
            return Err("Message is empty".into());
        }
        let response = p["fixture_output"]
            .as_str()
            .unwrap_or("Headless assistant fixture.");
        return Ok(AgentTurnResult::local(
            response.into(),
            requested_agent,
            model,
            infer_provider(model, provider_hint),
            None,
        ));
    }
    if prompt.trim().is_empty() {
        return Err("Message is empty".into());
    }
    let requested = match requested_agent {
        "antigravity" => "agy_cli",
        other => other,
    };
    let priority = ["codex", "agy_cli", "claude_code", "ollama", "lmstudio"];
    let agent = if automatic(requested) {
        let active = match p["active_ide"].as_str().unwrap_or_default() {
            "antigravity" => "agy_cli",
            other => other,
        };
        priority
            .into_iter()
            .find(|agent| {
                ctx.models(agent).iter().any(|entry| entry["id"] == model)
                    && (ctx.runnable(agent)
                        || (*agent == "claude_code" && ctx.binary(agent).is_some()))
            })
            .or_else(|| ctx.runnable(active).then_some(active))
            .or_else(|| priority.into_iter().find(|agent| ctx.runnable(agent)))
            .unwrap_or_default()
    } else {
        requested
    };
    let configured = ctx.models(agent);
    let selected_model = if automatic(model) {
        configured
            .iter()
            .find(|entry| entry["is_default"] == true)
            .or_else(|| {
                matches!(agent, "ollama" | "lmstudio")
                    .then(|| configured.first())
                    .flatten()
            })
            .and_then(|entry| entry["id"].as_str())
            .unwrap_or_default()
    } else {
        model
    };
    if agent == "claude_code" && ctx.binary(agent).is_some() {
        if let Some(url) = ctx.claude_proxy() {
            return Err(format!("Claude Code local proxy ({url}) is not running").into());
        }
    }
    if RUNNABLE_CLIS.contains(&agent) {
        let bin = ctx
            .binary(agent)
            .ok_or_else(|| format!("{agent} executable is not installed"))?;
        let project = project.filter(|path| path.is_dir());
        let workdir = project.unwrap_or(ctx.home_root);
        return run_cli(
            agent,
            selected_model,
            &bin,
            workdir,
            project.is_some(),
            prompt,
        )
        .await;
    }
    if ctx.headless {
        return Err(NO_AGENT.into());
    }
    if let Some((_, base, _, path)) = LOCAL_MODEL_SERVERS
        .into_iter()
        .find(|&(id, ..)| id == agent)
    {
        if selected_model.is_empty() {
            return Err(format!("{agent} did not report an available model").into());
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(180))
            .build()?;
        let mut messages = chat_history(p);
        messages.push(json!({"role": "user", "content": prompt}));
        let data: Value = client
            .post(format!("{base}{path}"))
            .json(&json!({"model": selected_model, "stream": false, "messages": messages}))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let (reply, tokens) = if agent == "ollama" {
            (
                &data["message"]["content"],
                data["prompt_eval_count"]
                    .as_u64()
                    .zip(data["eval_count"].as_u64())
                    .map(|(input, output)| input.saturating_add(output)),
            )
        } else {
            (
                &data["choices"][0]["message"]["content"],
                usage_tokens(&data["usage"]),
            )
        };
        let reply = reply
            .as_str()
            .filter(|value| !value.trim().is_empty())
            .ok_or("The local model returned no text")?;
        return Ok(AgentTurnResult::local(
            reply.into(),
            agent,
            selected_model,
            agent,
            tokens,
        ));
    }
    let inferred = infer_provider(model, "");
    let provider = if CLOUD_PROVIDERS.contains(&agent) {
        Some(agent)
    } else if ctx.keys.contains_key(inferred) {
        Some(inferred)
    } else if automatic(model) {
        [provider_hint]
            .into_iter()
            .chain(CLOUD_PROVIDERS)
            .find(|provider| ctx.keys.contains_key(provider))
    } else {
        CLOUD_PROVIDERS.into_iter().find(|provider| {
            ctx.keys.contains_key(provider)
                && ctx
                    .models(provider)
                    .iter()
                    .any(|entry| entry["id"] == model)
        })
    };
    if let Some((provider, key)) = provider.and_then(|provider| ctx.keys.get_key_value(provider)) {
        let cfg = BrainConfig {
            source: "byok".into(),
            provider: (*provider).into(),
            model: if model == *provider || automatic(model) {
                String::new()
            } else {
                model.into()
            },
        };
        return respond(ctx.client, &cfg, Some(key.as_str()), p).await;
    }
    Err(NO_AGENT.into())
}

async fn run_cli(
    agent: &str,
    model: &str,
    bin: &Path,
    workdir: &Path,
    add_dir: bool,
    prompt: &str,
) -> AppResult<AgentTurnResult> {
    // A model ID that looks like an option would change the CLI command.
    if model.starts_with('-') {
        return Err(format!("Invalid model ID for {agent}").into());
    }
    let workdir = workdir.canonicalize()?;
    // Windows tools may reject UNC-style extended path prefixes.
    #[cfg(windows)]
    let workdir = strip_extended_prefix(&workdir);
    let temp = tempfile::tempdir()?;
    let codex_output = temp.path().join("last-message.txt");
    let mut command = agent_command(bin, &workdir);
    let model_arg = (!automatic(model)).then_some(model);
    match agent {
        "codex" => {
            command
                .args([
                    "exec",
                    "--skip-git-repo-check",
                    "--ephemeral",
                    "--json",
                    "-c",
                    "mcp_servers={}",
                    "-s",
                    "workspace-write",
                    "-C",
                ])
                .arg(&workdir)
                .arg("-o")
                .arg(&codex_output);
            if let Some(model) = model_arg {
                command.arg("-m").arg(model);
            }
            command.arg("--");
        }
        "agy_cli" => {
            command
                .args([
                    "--output-format",
                    "json",
                    "--disable-slash-commands",
                    "--mode",
                    "auto",
                    "--print-timeout",
                    "180s",
                    "--add-dir",
                ])
                .arg(&workdir);
            if let Some(model) = model_arg {
                command.arg("--model").arg(model);
            }
            command.arg("-p");
        }
        _ => {
            command.args(claude_args(model_arg, add_dir.then_some(&*workdir)));
        }
    }
    #[cfg(windows)]
    let batch_prompt;
    #[cfg(windows)]
    let prompt = if is_batch_script(bin) {
        // cmd.exe cannot transport CR or LF in a batch argument.
        batch_prompt = prompt.replace("\r\n", "\n").replace(['\r', '\n'], "\\n");
        &batch_prompt
    } else {
        prompt
    };
    let output = tokio::time::timeout(Duration::from_secs(180), command.arg(prompt).output())
        .await
        .map_err(|_| format!("{agent} timed out after 180 seconds"))??;
    let exit_error = || -> AppResult<AgentTurnResult> {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail: String = redact_credentials_for_speech(stderr.trim())
            .chars()
            .take(500)
            .collect();
        Err(format!("{agent} exited with {} {detail}", output.status)
            .trim_end()
            .to_owned()
            .into())
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let (reply, actual_model, tokens) = match agent {
        // Claude Code exits nonzero for API errors and still prints the result message.
        "claude_code" => match claude_result(&stdout) {
            Some(result) => claude_turn(&result, model)?,
            None if !output.status.success() => return exit_error(),
            None => return Err(format!("{agent} returned no result message").into()),
        },
        _ if !output.status.success() => return exit_error(),
        "codex" => {
            let mut last = String::new();
            let mut tokens = None;
            for event in stdout
                .lines()
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            {
                match event["type"].as_str() {
                    Some("item.completed") if event["item"]["type"] == "agent_message" => {
                        last = event["item"]["text"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned();
                    }
                    Some("agent_message") => {
                        last = event["text"].as_str().unwrap_or_default().to_owned();
                    }
                    Some("turn.completed") => tokens = usage_tokens(&event["usage"]),
                    _ => {}
                }
            }
            (
                fs::read_to_string(&codex_output)
                    .ok()
                    .filter(|reply| !reply.trim().is_empty())
                    .unwrap_or(last),
                model.to_owned(),
                tokens,
            )
        }
        _ => {
            let data: Value = serde_json::from_str(&stdout)?;
            if data["is_error"] == true {
                let error = data["result"].as_str().unwrap_or("no error details");
                return Err(format!(
                    "{agent} returned an error: {}",
                    redact_credentials_for_speech(error)
                )
                .into());
            }
            let actual_model = data["model"]
                .as_str()
                .or_else(|| {
                    data["modelUsage"]
                        .as_object()
                        .filter(|models| models.len() == 1)?
                        .keys()
                        .next()
                        .map(String::as_str)
                })
                .unwrap_or(model)
                .to_owned();
            (
                data["response"].as_str().unwrap_or_default().to_owned(),
                actual_model,
                usage_tokens(&data["usage"]),
            )
        }
    };
    let reply = reply.trim();
    if reply.is_empty() {
        return Err(format!("{agent} returned no text").into());
    }
    let provider = if agent == "agy_cli" {
        "antigravity"
    } else {
        agent
    };
    Ok(AgentTurnResult::local(
        reply.into(),
        agent,
        &actual_model,
        provider,
        tokens,
    ))
}

/// Arguments for one non-interactive Claude Code turn, before the prompt. `--safe-mode`
/// skips hooks, plugins, and MCP servers but keeps the auth, env, and model settings
/// from `~/.claude/settings.json`. `--add-dir` accepts several values, so `--` ends
/// the options and keeps the prompt from being read as a directory.
pub(crate) fn claude_args(model: Option<&str>, add_dir: Option<&Path>) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "-p",
        "--output-format",
        "json",
        "--no-session-persistence",
        "--safe-mode",
        "--permission-mode",
        "acceptEdits",
    ]
    .map(OsString::from)
    .into();
    if let Some(model) = model {
        args.extend(["--model".into(), model.into()]);
    }
    if let Some(dir) = add_dir {
        args.extend(["--add-dir".into(), dir.into()]);
    }
    args.push("--".into());
    args
}

/// Finds the `"type": "result"` message in `claude -p --output-format json` output.
/// Claude Code prints one object, or an array of all messages with `--verbose`.
pub(crate) fn claude_result(stdout: &str) -> Option<Value> {
    fn find(value: Value) -> Option<Value> {
        match value {
            Value::Array(items) => items.into_iter().rev().find_map(find),
            value if value["type"] == "result" => Some(value),
            _ => None,
        }
    }
    std::iter::once(stdout)
        .chain(stdout.lines().rev())
        .filter_map(|text| serde_json::from_str(text.trim()).ok())
        .find_map(find)
}

/// The reply text, model, and token count of a Claude Code result message.
pub(crate) fn claude_turn(
    result: &Value,
    requested_model: &str,
) -> AppResult<(String, String, Option<u64>)> {
    let text = result["result"].as_str().unwrap_or_default().trim();
    let failed = result["is_error"] == true
        || result["subtype"]
            .as_str()
            .is_some_and(|subtype| subtype.starts_with("error"));
    if failed {
        let errors = result["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("; ");
        let detail = [
            text,
            errors.trim(),
            result["subtype"].as_str().unwrap_or(""),
        ]
        .into_iter()
        .find(|detail| !detail.is_empty())
        .unwrap_or("no error details");
        let detail: String = redact_credentials_for_speech(detail)
            .chars()
            .take(500)
            .collect();
        return Err(format!("claude_code returned an error: {detail}").into());
    }
    // modelUsage also lists helper models, so prefer the requested one, then the busiest.
    let usage = result["modelUsage"].as_object();
    let model = usage
        .filter(|models| models.contains_key(requested_model))
        .map(|_| requested_model)
        .or_else(|| {
            usage?
                .iter()
                .max_by_key(|(_, usage)| usage["outputTokens"].as_u64().unwrap_or_default())
                .map(|(model, _)| model.as_str())
        })
        .unwrap_or(requested_model);
    Ok((text.to_owned(), model.to_owned(), claude_tokens(result)))
}

/// Uncached input, cache writes, cache reads, and output tokens. Falls back to the
/// per-model `modelUsage` totals when `usage` is missing or empty.
fn claude_tokens(result: &Value) -> Option<u64> {
    fn total(usage: &Value, keys: [&str; 4]) -> Option<u64> {
        keys.into_iter()
            .filter_map(|key| usage[key].as_u64())
            .reduce(u64::saturating_add)
            .filter(|&tokens| tokens > 0)
    }
    total(
        &result["usage"],
        [
            "input_tokens",
            "cache_creation_input_tokens",
            "cache_read_input_tokens",
            "output_tokens",
        ],
    )
    .or_else(|| {
        result["modelUsage"]
            .as_object()?
            .values()
            .filter_map(|usage| {
                total(
                    usage,
                    [
                        "inputTokens",
                        "cacheCreationInputTokens",
                        "cacheReadInputTokens",
                        "outputTokens",
                    ],
                )
            })
            .reduce(u64::saturating_add)
    })
}

#[cfg(windows)]
fn is_batch_script(bin: &Path) -> bool {
    bin.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

#[cfg(windows)]
fn strip_extended_prefix(path: &Path) -> PathBuf {
    let Some(path_text) = path.to_str() else {
        return path.to_owned();
    };
    if let Some(rest) = path_text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else {
        PathBuf::from(path_text.strip_prefix(r"\\?\").unwrap_or(path_text))
    }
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
    total_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run_project: Option<PathBuf>,
}

struct Step {
    id: String,
    agent: String,
    model: String,
    provider: String,
    prompt: String,
    fixture_output: String,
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
                            | "run_project"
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

    fn begin(
        &mut self,
        approved: Option<&str>,
        prompt: Option<&str>,
        project: Option<&Path>,
    ) -> AppResult<Vec<usize>> {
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
            self.current.run_project = project.map(Path::to_owned);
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

    pub async fn execute_with_context(
        &mut self,
        approved: Option<&str>,
        prompt: Option<&str>,
        project: Option<&Path>,
        ctx: &AgentContext<'_>,
    ) -> AppResult<()> {
        let started = Instant::now();
        let result = self.run_steps(approved, prompt, project, ctx).await;
        let finished = match (&result, self.current.status.as_str()) {
            (Ok(()), "completed") => self.current.paused_node_id.is_none(),
            (Err(_), "failed") => true,
            _ => false,
        };
        if finished {
            if let Some(dir) = history_dir(ctx) {
                // History is a convenience; a write failure must not fail the run itself.
                let _ = record_workflow_history(&dir, self.history_entry(started.elapsed()));
            }
        }
        result
    }

    async fn run_steps(
        &mut self,
        approved: Option<&str>,
        prompt: Option<&str>,
        project: Option<&Path>,
        ctx: &AgentContext<'_>,
    ) -> AppResult<()> {
        let mut order = self.begin(approved, prompt, project)?.into_iter();
        while let Some(step) = self.next_step(&mut order, approved) {
            let project = self
                .current
                .run_project
                .as_deref()
                .filter(|path| path.is_dir())
                .or_else(|| {
                    self.extra
                        .get("project")
                        .and_then(Value::as_str)
                        .map(Path::new)
                });
            let started = Instant::now();
            let result = execute_agent_turn(
                ctx, &step.agent, &step.model, &step.provider, project,
                &json!({"prompt": step.cleaned(&step.prompt), "fixture_output": step.cleaned(&step.fixture_output)}),
            ).await;
            let duration_ms = started.elapsed().as_millis() as u64;
            match result {
                Ok(result) => self.record(step, result, duration_ms),
                Err(error) => {
                    self.current.status = "failed".into();
                    self.current.run_project = None;
                    self.current.run_prompt = None;
                    self.current.node_meta.insert(
                        step.id,
                        json!({"duration_ms": duration_ms, "error": error.to_string()}),
                    );
                    return Err(error);
                }
            }
        }
        if self.current.paused_node_id.is_none() {
            self.current.run_project = None;
            self.current.run_prompt = None;
        }
        Ok(())
    }

    fn next_step(
        &mut self,
        order: &mut impl Iterator<Item = usize>,
        approved: Option<&str>,
    ) -> Option<Step> {
        let project_name = self.project_name();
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
            let resolve = |template: &str| self.resolve_template(template, &project_name);
            let configured_prompt = resolve(setting("prompt"));
            let configured_text = resolve(setting("text"));
            let root_prompt = (self.current.executed_nodes.is_empty())
                .then_some(self.current.run_prompt.as_deref())
                .flatten();
            let fixture_prompt = root_prompt.unwrap_or(&configured_prompt);
            let fixture_output = if fixture_prompt.is_empty() {
                node.config["text"]
                    .as_str()
                    .map(resolve)
                    .unwrap_or_else(|| inputs.join("\n"))
            } else {
                std::iter::once(fixture_prompt)
                    .chain(inputs.iter().copied().filter(|input| !input.is_empty()))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let instruction = [
                configured_prompt.as_str(),
                configured_text.as_str(),
                node.label.as_str(),
                node.id.as_str(),
            ]
            .into_iter()
            .find(|value| !value.trim().is_empty())
            .unwrap_or_default();
            let context = root_prompt
                .into_iter()
                .chain(inputs.iter().copied())
                .filter(|input| !input.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            let prompt =
                format!("Step instruction:\n{instruction}\n\nTask / Upstream context:\n{context}");
            let model = setting("model");
            return Some(Step {
                id: node.id.clone(),
                agent: setting("agent").to_owned(),
                model: model.to_owned(),
                provider: setting("provider").to_owned(),
                prompt,
                fixture_output,
                redact: node.kind == "redact",
            });
        }
        None
    }

    pub fn failed(&self) -> bool {
        self.current.status == "failed"
    }

    fn project_name(&self) -> String {
        let project = self
            .current
            .run_project
            .as_deref()
            .and_then(Path::to_str)
            .or_else(|| self.extra.get("project").and_then(Value::as_str))
            .map(str::trim)
            .unwrap_or_default()
            .trim_end_matches(std::path::is_separator);
        Path::new(project)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(project)
            .to_owned()
    }

    /// Resolves `{{...}}` placeholders against outputs recorded so far in this run.
    fn resolve_template(&self, template: &str, project_name: &str) -> String {
        if !template.contains("{{") {
            return template.to_owned();
        }
        let outputs: BTreeMap<String, String> = self
            .current
            .node_outputs
            .iter()
            .filter_map(|(id, output)| Some((id.clone(), output.as_str()?.to_owned())))
            .collect();
        let prev = self
            .current
            .executed_nodes
            .last()
            .and_then(|id| outputs.get(id))
            .map(String::as_str);
        resolve_step_prompt(template, prev, &outputs, project_name)
    }

    fn history_entry(&self, wall: Duration) -> Value {
        let steps: Vec<_> = self
            .order()
            .unwrap_or_default()
            .into_iter()
            .map(|index| &self.nodes[index])
            .filter_map(|node| {
                let meta = self.current.node_meta.get(&node.id)?;
                let error = meta["error"].as_str();
                Some(json!({
                    "id": node.id, "label": node.label,
                    "status": if error.is_some() { "failed" } else { "completed" },
                    "agent": meta["agent"].as_str().unwrap_or_default(),
                    "model": meta["model"].as_str().unwrap_or_default(),
                    "tokens": meta["tokens"].as_u64().unwrap_or_default(),
                    "duration_ms": meta["duration_ms"].as_u64().unwrap_or_default(),
                    "error": error,
                }))
            })
            .collect();
        json!({
            "id": id(), "workflow_id": self.id, "name": self.name,
            "status": self.current.status, "total_tokens": self.current.total_tokens,
            "wall_ms": wall.as_millis() as u64, "finished_at_ms": crate::assistant::timestamp(),
            "steps_count": steps.len(), "steps": steps,
        })
    }

    fn record(&mut self, step: Step, result: AgentTurnResult, duration_ms: u64) {
        self.current.total_tokens = self.current.total_tokens.saturating_add(result.tokens);
        self.current.node_meta.insert(
            step.id.clone(),
            json!({
                "agent": result.agent, "model": result.model, "provider": result.provider,
                "source": result.source, "tokens": result.tokens, "duration_ms": duration_ms,
            }),
        );
        self.current
            .node_outputs
            .insert(step.id.clone(), json!(step.cleaned(&result.reply_text)));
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

/// Replaces `{{prev}}`, `{{step:<id>}}`, `{{project}}`, and `{{os}}` in a workflow step prompt.
/// Unknown placeholders are kept verbatim, and substituted values are never re-scanned.
pub fn resolve_step_prompt(
    template: &str,
    prev_output: Option<&str>,
    step_outputs: &BTreeMap<String, String>,
    project_name: &str,
) -> String {
    if !template.contains("{{") {
        return template.to_owned();
    }
    let mut resolved = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        resolved.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            resolved.push_str(&rest[start..]);
            return resolved;
        };
        let key = after[..end].trim();
        let value = match key {
            "prev" => Some(prev_output.unwrap_or_default()),
            "project" => Some(project_name),
            "os" => Some(std::env::consts::OS),
            _ => key
                .strip_prefix("step:")
                .map(|id| step_outputs.get(id.trim()).map_or("", String::as_str)),
        };
        resolved.push_str(value.unwrap_or(&rest[start..start + end + 4]));
        rest = &after[end + 2..];
    }
    resolved.push_str(rest);
    resolved
}

const HISTORY_FILE: &str = "workflow_history.json";
const HISTORY_LIMIT: usize = 20;

fn history_dir(ctx: &AgentContext<'_>) -> Option<PathBuf> {
    if ctx.headless {
        // Headless sessions keep IDE fixtures in `<data_dir>/ide-config`.
        return (ctx.home_root.file_name()? == "ide-config")
            .then(|| ctx.home_root.parent().map(Path::to_owned))
            .flatten();
    }
    crate::assistant::data_root().ok()
}

fn record_workflow_history(data_dir: &Path, entry: Value) -> AppResult<()> {
    let mut runs = vec![entry];
    if let Value::Array(existing) = workflow_history(data_dir, HISTORY_LIMIT)["runs"].take() {
        runs.extend(existing);
    }
    runs.truncate(HISTORY_LIMIT);
    fs::create_dir_all(data_dir)?;
    atomic_write(
        &data_dir.join(HISTORY_FILE),
        &serde_json::to_vec_pretty(&json!({ "runs": runs }))?,
    )
}

/// Returns up to `limit` of the most recent workflow runs, newest first.
pub fn workflow_history(data_dir: &Path, limit: usize) -> Value {
    let mut history = read_json(data_dir.join(HISTORY_FILE));
    let mut runs = match history["runs"].take() {
        Value::Array(runs) => runs,
        _ => Vec::new(),
    };
    runs.retain(Value::is_object);
    runs.truncate(limit.min(HISTORY_LIMIT));
    json!({ "runs": runs })
}

const TEMPLATE_AGENTS: [&str; 3] = ["claude_code", "codex", "agy_cli"];

/// Builds workflow blueprints bound to an AI CLI and model discovered on this PC.
#[cfg_attr(not(test), allow(dead_code))] // IPC wiring lives outside this module.
pub fn workflow_templates(root: &Path) -> Value {
    let cache_root = crate::assistant::data_root().unwrap_or_else(|_| root.to_owned());
    let catalog = discover_model_catalog(
        root,
        false,
        &[],
        &BrainConfig::default(),
        &cache_root,
        false,
    );
    templates_from_catalog(&catalog)
}

/// Picks the first preferred CLI with a discovered model; prefers its default, reachable model.
fn template_binding(catalog: &Value) -> (String, String, String) {
    for agent in TEMPLATE_AGENTS {
        let models = catalog["groups"][agent].as_array();
        let models = models.map(Vec::as_slice).unwrap_or_default();
        let usable = |model: &&Value| model["id"].as_str().is_some_and(|id| !id.trim().is_empty());
        let reachable = |model: &&Value| model["reachable"] != false;
        let chosen = models
            .iter()
            .filter(usable)
            .find(|model| model["is_default"] == true && reachable(model))
            .or_else(|| models.iter().filter(usable).find(reachable))
            .or_else(|| models.iter().find(usable));
        if let Some(model) = chosen {
            return (
                agent.to_owned(),
                model["id"].as_str().unwrap_or_default().to_owned(),
                model["provider"].as_str().unwrap_or_default().to_owned(),
            );
        }
    }
    Default::default()
}

fn templates_from_catalog(catalog: &Value) -> Value {
    let (agent, model, provider) = template_binding(catalog);
    let blueprints: [(&str, &str, &str, &str, [(&str, &str); 3]); 4] = [
        (
            "deep-code-review",
            "Deep Code Review",
            "review",
            "Multi-step architecture and security review that ends in an actionable patch plan.",
            [
                ("Architecture & Security Scan", "Scan the {{project}} codebase (running on {{os}}). Map its architecture, entry points, and trust boundaries, then list every security-relevant finding with file paths and line references."),
                ("Risk Critique", "Critique the scan below. Rank each risk by severity and exploitability, drop false positives, and name any area the scan did not cover.\n\nScan:\n{{prev}}"),
                ("Actionable Patch Plan", "Turn the ranked risks below into an ordered patch plan. For each fix give the files to change, the smallest safe change, and the test that proves it.\n\nRanked risks:\n{{prev}}"),
            ],
        ),
        (
            "parallel-arena-spec",
            "Spec, Edge Cases & Test Matrix",
            "planning",
            "Drafts a feature spec, audits it for edge cases, and derives a test matrix.",
            [
                ("Spec Draft", "Write a concise technical spec for the requested change in {{project}}: goals, non-goals, interfaces, data flow, and acceptance criteria."),
                ("Edge-Case Audit", "Audit the spec below for edge cases, failure modes, concurrency hazards, and unclear requirements. Propose a concrete resolution for each.\n\nSpec:\n{{prev}}"),
                ("Test Matrix", "Build a test matrix from the audited spec below as a Markdown table: scenario, input, expected result, test level (unit, integration, end-to-end).\n\nAudit:\n{{prev}}"),
            ],
        ),
        (
            "git-diff-qa",
            "Git Diff QA",
            "quality",
            "Reviews the workspace diff, plans regression tests, and checks release readiness.",
            [
                ("Review Workspace Diff", "Inspect the uncommitted changes in {{project}} (git status and git diff). Summarize each change and flag bugs, risky edits, and missing tests."),
                ("Regression Test Plan", "From the diff review below, write a regression test plan that covers every changed behavior and the most likely breakages.\n\nDiff review:\n{{prev}}"),
                ("Release Readiness Check", "Decide whether these changes are ready to ship. Answer READY or NOT READY, then list blocking issues and remaining risks.\n\nDiff review:\n{{step:step_1}}\n\nTest plan:\n{{prev}}"),
            ],
        ),
        (
            "rapid-fix-verify",
            "Rapid Fix & Verify",
            "debugging",
            "Finds the root cause of a bug, applies a minimal fix, and verifies it against regressions.",
            [
                ("Root Cause", "Find the root cause of the reported problem in {{project}}. Reproduce it, trace it to the exact code path, and explain why it fails."),
                ("Minimal Fix", "Implement the smallest change that fixes the root cause below without unrelated edits. Show the diff.\n\nRoot cause:\n{{prev}}"),
                ("Regression Verification", "Verify the fix below: run or describe the tests that prove the bug is gone and that nearby behavior still works. Report anything still failing.\n\nRoot cause:\n{{step:step_1}}\n\nFix:\n{{prev}}"),
            ],
        ),
    ];
    let templates: Vec<_> = blueprints
        .into_iter()
        .map(|(id, title, category, description, steps)| {
            let nodes: Vec<_> = steps
                .iter()
                .enumerate()
                .map(|(index, (label, prompt))| {
                    let mut config = json!({
                        "agent": agent, "model": model, "prompt": prompt,
                        "x": 80 + index * 280, "y": 160,
                    });
                    if !provider.is_empty() {
                        config["provider"] = json!(provider);
                    }
                    json!({"id": format!("step_{}", index + 1), "kind": "agent",
                        "label": label, "config": config})
                })
                .collect();
            let edges: Vec<_> = (1..steps.len())
                .map(|index| json!({"source": format!("step_{index}"), "target": format!("step_{}", index + 1)}))
                .collect();
            json!({
                "id": id, "title": title, "category": category, "description": description,
                "estimated_steps": steps.len(),
                "graph": {"name": title, "project": "", "auto_approve": true,
                    "nodes": nodes, "edges": edges},
            })
        })
        .collect();
    json!({ "templates": templates })
}

fn markdown_cell(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        "—".to_owned()
    } else {
        value.replace('|', "\\|").replace(['\r', '\n'], " ")
    }
}

fn markdown_block(body: &str) -> String {
    let longest = body
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}text\n{}\n{fence}\n", body.trim_end())
}

fn format_duration(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms} ms")
    } else {
        format!("{:.1} s", ms as f64 / 1_000.0)
    }
}

/// Formats a workflow graph and its latest run results as Markdown.
#[cfg_attr(not(test), allow(dead_code))] // IPC wiring lives outside this module.
pub fn export_workflow_markdown(graph: &Value) -> String {
    let name = graph["name"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let mut out = format!("# {}\n\n", name.unwrap_or("Untitled workflow"));
    let status = graph["status"].as_str().filter(|status| !status.is_empty());
    out += &format!("- **Status:** {}\n", status.unwrap_or("idle"));
    out += &format!(
        "- **Total tokens:** {}\n",
        graph["total_tokens"].as_u64().unwrap_or_default()
    );
    let nodes = graph["nodes"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    out += &format!("- **Steps:** {}\n", nodes.len());
    for (index, node) in nodes.iter().enumerate() {
        let id = node["id"].as_str().unwrap_or_default();
        let label = node["label"]
            .as_str()
            .map(str::trim)
            .filter(|label| !label.is_empty());
        let meta = &graph["node_meta"][id];
        let config = &node["config"];
        let field = |key: &str| {
            meta[key]
                .as_str()
                .or_else(|| config[key].as_str())
                .unwrap_or_default()
                .to_owned()
        };
        out += &format!("\n## {}. {}", index + 1, markdown_cell(label.unwrap_or(id)));
        if label.is_some() {
            out += &format!(" (`{}`)", id.replace('`', "'"));
        }
        out += "\n\n| Agent | Model | Duration | Tokens |\n| --- | --- | --- | --- |\n";
        let duration = meta["duration_ms"].as_u64().map(format_duration);
        let tokens = meta["tokens"].as_u64().map(|tokens| tokens.to_string());
        out += &format!(
            "| {} | {} | {} | {} |\n\n",
            markdown_cell(&field("agent")),
            markdown_cell(&field("model")),
            duration.as_deref().unwrap_or("—"),
            tokens.as_deref().unwrap_or("—"),
        );
        if let Some(error) = meta["error"].as_str() {
            out += &format!("**Error:**\n\n{}", markdown_block(error));
        } else if let Some(output) = graph["node_outputs"][id].as_str() {
            out += &format!("**Output:**\n\n{}", markdown_block(output));
        } else {
            out += "_Not run._\n";
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAKE_MODELS: [&str; 4] = ["qwen3-vl-2b", "gui-owl-4b", "gpt-5.4", "claude-opus-4-6"];

    #[test]
    fn resolve_step_prompt_substitutes_placeholders() {
        let outputs = BTreeMap::from([("step_1".to_owned(), "scan result".to_owned())]);
        let resolved = resolve_step_prompt(
            "A {{prev}} B {{step:step_1}} C {{project}} D {{os}} E {{step:missing}} F {{ unknown }}",
            Some("previous"),
            &outputs,
            "demo",
        );
        assert_eq!(
            resolved,
            format!(
                "A previous B scan result C demo D {} E  F {{{{ unknown }}}}",
                std::env::consts::OS
            )
        );
        assert_eq!(
            resolve_step_prompt("{{prev}}|", None, &outputs, "demo"),
            "|"
        );
        let literal = "Plain prompt with { braces } and an open {{ tag";
        assert_eq!(
            resolve_step_prompt(literal, Some("x"), &outputs, "demo"),
            literal
        );
        // Substituted text is not expanded again.
        assert_eq!(
            resolve_step_prompt("{{prev}}", Some("{{project}}"), &outputs, "demo"),
            "{{project}}"
        );
    }

    #[test]
    fn workflow_steps_resolve_prior_outputs() {
        let mut graph = Workflow::create(&json!({
            "name": "chain", "project": "C:/work/demo-app",
            "nodes": [
                {"id": "step_1", "kind": "agent", "config": {"prompt": "literal first"}},
                {"id": "step_2", "kind": "agent", "config": {"prompt": "after {{prev}} in {{project}} / {{step:step_1}}"}},
            ],
            "edges": [{"source": "step_1", "target": "step_2"}],
        }))
        .unwrap();
        let mut order = graph.begin(None, None, None).unwrap().into_iter();
        let first = graph.next_step(&mut order, None).unwrap();
        assert!(first
            .prompt
            .starts_with("Step instruction:\nliteral first\n"));
        graph
            .current
            .node_outputs
            .insert("step_1".into(), json!("one"));
        graph.current.executed_nodes.push("step_1".into());
        let second = graph.next_step(&mut order, None).unwrap();
        assert!(second
            .prompt
            .starts_with("Step instruction:\nafter one in demo-app / one\n"));
        assert_eq!(second.fixture_output, "after one in demo-app / one\none");
    }

    #[test]
    fn workflow_templates_bind_only_discovered_models() {
        let home = tempfile::tempdir().unwrap();
        let catalogs = [
            (workflow_templates(home.path()), None),
            (
                templates_from_catalog(&json!({"groups": {}})),
                Some(("", "")),
            ),
            (
                templates_from_catalog(&json!({"groups": {
                    "ollama": [{"id": "local-model", "agent": ""}],
                    "codex": [
                        {"id": "codex-unreachable", "provider": "codex", "is_default": true, "reachable": false},
                        {"id": "codex-live", "provider": "codex", "is_default": false, "reachable": true},
                    ],
                }})),
                Some(("codex", "codex-live")),
            ),
        ];
        for (templates, expected) in catalogs {
            let templates = templates["templates"].as_array().unwrap().clone();
            let ids: Vec<_> = templates
                .iter()
                .map(|t| t["id"].as_str().unwrap())
                .collect();
            assert_eq!(
                ids,
                [
                    "deep-code-review",
                    "parallel-arena-spec",
                    "git-diff-qa",
                    "rapid-fix-verify"
                ]
            );
            let text = serde_json::to_string(&templates).unwrap();
            for fake in FAKE_MODELS {
                assert!(!text.contains(fake), "template used fake model {fake}");
            }
            for template in &templates {
                assert_eq!(template["estimated_steps"], 3);
                assert_eq!(template["graph"]["auto_approve"], true);
                assert!(text.contains("{{prev}}"));
                Workflow::create(&template["graph"]).unwrap();
                for node in template["graph"]["nodes"].as_array().unwrap() {
                    let (agent, model) = (&node["config"]["agent"], &node["config"]["model"]);
                    match expected {
                        Some((want_agent, want_model)) => {
                            assert_eq!(agent, want_agent);
                            assert_eq!(model, want_model);
                        }
                        None => assert_eq!(agent == "", model == ""),
                    }
                }
            }
        }
    }

    #[test]
    fn workflow_history_round_trip_caps_entries() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(workflow_history(dir.path(), 5), json!({"runs": []}));
        for index in 0..25 {
            record_workflow_history(
                dir.path(),
                json!({"id": format!("run-{index}"), "status": "completed"}),
            )
            .unwrap();
        }
        let all = workflow_history(dir.path(), 100);
        let runs = all["runs"].as_array().unwrap();
        assert_eq!(runs.len(), 20);
        assert_eq!(runs[0]["id"], "run-24");
        assert_eq!(runs[19]["id"], "run-5");
        assert_eq!(
            workflow_history(dir.path(), 3)["runs"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        fs::write(dir.path().join(HISTORY_FILE), "not json").unwrap();
        assert_eq!(workflow_history(dir.path(), 5), json!({"runs": []}));
    }

    #[test]
    fn workflow_run_summary_and_markdown_export() {
        let mut graph = Workflow::create(&json!({
            "name": "Review | QA",
            "nodes": [
                {"id": "step_1", "kind": "agent", "label": "Scan", "config": {"agent": "codex", "model": "m1"}},
                {"id": "step_2", "kind": "agent", "label": "Critique", "config": {"agent": "codex", "model": "m1"}},
                {"id": "step_3", "kind": "agent", "label": "Plan"},
            ],
            "edges": [{"source": "step_1", "target": "step_2"}, {"source": "step_2", "target": "step_3"}],
        }))
        .unwrap();
        graph.current.status = "failed".into();
        graph.current.total_tokens = 42;
        graph.current.executed_nodes.push("step_1".into());
        graph
            .current
            .node_outputs
            .insert("step_1".into(), json!("found ```code``` issue"));
        graph.current.node_meta.insert(
            "step_1".into(),
            json!({"agent": "codex", "model": "m1", "tokens": 42, "duration_ms": 1500}),
        );
        graph
            .current
            .node_meta
            .insert("step_2".into(), json!({"duration_ms": 20, "error": "boom"}));

        let entry = graph.history_entry(Duration::from_millis(1600));
        assert_eq!(entry["workflow_id"], json!(graph.id));
        assert_eq!(entry["name"], "Review | QA");
        assert_eq!(entry["status"], "failed");
        assert_eq!(entry["total_tokens"], 42);
        assert_eq!(entry["wall_ms"], 1600);
        assert!(entry["finished_at_ms"].as_u64().unwrap() > 0);
        assert_eq!(entry["steps_count"], 2);
        assert_eq!(entry["steps"][0]["status"], "completed");
        assert_eq!(entry["steps"][1]["error"], "boom");

        let dir = tempfile::tempdir().unwrap();
        record_workflow_history(dir.path(), entry.clone()).unwrap();
        assert_eq!(workflow_history(dir.path(), 20)["runs"][0], entry);

        let markdown = export_workflow_markdown(&serde_json::to_value(&graph).unwrap());
        assert!(
            markdown.starts_with("# Review | QA\n\n- **Status:** failed\n- **Total tokens:** 42\n")
        );
        assert!(markdown.contains("## 1. Scan (`step_1`)"));
        assert!(markdown.contains("| codex | m1 | 1.5 s | 42 |"));
        assert!(markdown.contains("````text\nfound ```code``` issue\n````\n"));
        assert!(markdown.contains("## 2. Critique (`step_2`)"));
        assert!(markdown.contains("| codex | m1 | 20 ms | — |"));
        assert!(markdown.contains("**Error:**\n\n```text\nboom\n```\n"));
        assert!(markdown.contains("## 3. Plan (`step_3`)"));
        assert!(markdown.contains("| — | — | — | — |\n\n_Not run._\n"));
        assert_eq!(
            export_workflow_markdown(&json!({})),
            "# Untitled workflow\n\n- **Status:** idle\n- **Total tokens:** 0\n- **Steps:** 0\n"
        );
    }

    #[test]
    fn headless_history_stays_in_data_dir() {
        fn dir_for(home_root: &Path) -> Option<PathBuf> {
            let (keys, client, catalog) = (BTreeMap::new(), reqwest::Client::new(), json!({}));
            history_dir(&AgentContext {
                home_root,
                headless: true,
                catalog: &catalog,
                client: &client,
                keys: &keys,
            })
        }
        let data = tempfile::tempdir().unwrap();
        assert_eq!(
            dir_for(&data.path().join("ide-config")),
            Some(data.path().to_owned())
        );
        assert_eq!(dir_for(data.path()), None);
    }
}
