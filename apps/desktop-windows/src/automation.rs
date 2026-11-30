use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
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
    let (env, default_model) = match cfg.provider.as_str() {
        "gemini" => ("GEMINI_API_KEY", "gemini-2.5-flash"),
        "openai" => ("OPENAI_API_KEY", "gpt-4o-mini"),
        _ => ("ANTHROPIC_API_KEY", "claude-sonnet-4-6"),
    };
    let env_key = std::env::var(env).ok().map(zeroize::Zeroizing::new);
    let key = key
        .or(env_key.as_deref().map(String::as_str))
        .filter(|key| !key.trim().is_empty())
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

const IDES: [(&str, &str, &str, &str); 7] = [
    ("claude_code", "Claude Code", ".claude.json", "mcpServers"),
    ("cursor", "Cursor", ".cursor/mcp.json", "mcpServers"),
    (
        "windsurf",
        "Windsurf",
        ".codeium/windsurf/mcp_config.json",
        "mcpServers",
    ),
    ("codex", "Codex", ".codex/config.toml", "mcp_servers"),
    (
        "antigravity",
        "Antigravity",
        ".gemini/antigravity/mcp_config.json",
        "mcpServers",
    ),
    (
        "gemini_cli",
        "Gemini CLI",
        ".gemini/settings.json",
        "mcpServers",
    ),
    (
        "opencode",
        "OpenCode",
        ".config/opencode/opencode.json",
        "mcp",
    ),
];

pub fn link_ides(root: &Path, exe: &Path, p: &Value, write: bool) -> AppResult<Value> {
    let requested = p["targets"].as_array();
    let mut results = Vec::new();
    for (id, name, file, table) in IDES {
        let path = root.join(file);
        let detected = path.exists()
            || path
                .parent()
                .filter(|parent| *parent != root)
                .is_some_and(Path::exists);
        if write && requested.is_some_and(|ids| !ids.iter().any(|value| value == id)) {
            continue;
        }
        let result = write.then(|| write_ide(&path, id, table, exe));
        let error = result
            .as_ref()
            .and_then(|v| v.as_ref().err())
            .map(ToString::to_string);
        results.push(
            json!({"id": id, "name": name, "detected": detected, "config": path,
            "linked": result.is_some_and(|v| v.is_ok()), "error": error}),
        );
    }
    Ok(json!({"targets": results, "command": exe, "args": ["--mcp"]}))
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

#[derive(Deserialize, Serialize)]
struct Node {
    id: String,
    kind: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    config: Value,
    #[serde(default)]
    requires_gate: bool,
}

#[derive(Deserialize, Serialize)]
struct Edge {
    source: String,
    target: String,
}

#[derive(Clone, Default, Deserialize, Serialize)]
struct Run {
    status: String,
    paused_node_id: Option<String>,
    executed_nodes: Vec<String>,
    node_outputs: BTreeMap<String, Value>,
}

#[derive(Deserialize, Serialize)]
pub struct Workflow {
    pub id: String,
    name: String,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    #[serde(flatten)]
    current: Run,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    snapshot: Option<Run>,
}

impl Workflow {
    pub fn create(p: &Value) -> AppResult<Self> {
        let name = text(p, "name")?.trim();
        if name.is_empty() {
            return Err("Workflow name is required".into());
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
        };
        if graph.nodes.len() > 100 || graph.edges.len() > 1000 {
            return Err("Workflow graph is too large".into());
        }
        if graph.nodes.iter().any(|node| {
            node.id.trim().is_empty()
                || !matches!(node.kind.as_str(), "text" | "redact" | "gate" | "output")
        }) {
            return Err("Expected unique IDs and text, redact, gate, or output nodes".into());
        }
        graph.order()?;
        Ok(graph)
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
            if outgoing[from].insert(to) {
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
        if self.current.paused_node_id.is_some() {
            return Ok(());
        }
        self.snapshot = Some(std::mem::take(&mut self.current));
        self.execute(None)
    }

    pub fn approve(&mut self, id: &str) -> AppResult<()> {
        if self.current.paused_node_id.as_deref() != Some(id) {
            return Err("This node is not waiting for approval".into());
        }
        self.execute(Some(id))
    }

    fn execute(&mut self, approved: Option<&str>) -> AppResult<()> {
        self.current.paused_node_id = None;
        for index in self.order()? {
            let node = &self.nodes[index];
            if self.current.node_outputs.contains_key(&node.id) {
                continue;
            }
            if (node.kind == "gate" || node.requires_gate) && approved != Some(&node.id) {
                self.current.status = "paused_gate".into();
                self.current.paused_node_id = Some(node.id.clone());
                return Ok(());
            }
            let inputs: Vec<_> = self
                .edges
                .iter()
                .filter(|edge| edge.target == node.id)
                .filter_map(|edge| {
                    self.current
                        .node_outputs
                        .get(&edge.source)
                        .and_then(Value::as_str)
                })
                .collect();
            let joined = inputs.join("\n");
            let content = node.config["text"].as_str().unwrap_or(&joined);
            let output = if node.kind == "redact" {
                redact_credentials_for_speech(content)
            } else {
                content.to_owned()
            };
            self.current
                .node_outputs
                .insert(node.id.clone(), json!(output));
            self.current.executed_nodes.push(node.id.clone());
        }
        self.current.status = "completed".into();
        Ok(())
    }

    pub fn rollback(&mut self) -> AppResult<()> {
        self.current = self
            .snapshot
            .take()
            .ok_or("No workflow run is available to roll back")?;
        Ok(())
    }
}
