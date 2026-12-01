use std::{
    io::{BufRead, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{
    assistant::{text, Assistant},
    automation, desktop, AppResult,
};

pub const TOOLS: [(&str, &str, &[(&str, &str)], &[&str]); 13] = [
    (
        "bridge_speak",
        "Speak text after masking credentials",
        &[
            ("text", "string"),
            ("lang", "string"),
            ("voice_id", "string"),
            ("voice_slot_id", "string"),
            ("muted", "boolean"),
        ],
        &["text"],
    ),
    ("bridge_stop_speaking", "Stop current speech", &[], &[]),
    (
        "bridge_get_status",
        "Read assistant readiness and settings",
        &[],
        &[],
    ),
    (
        "bridge_capture_screen",
        "Capture a screenshot of the screen or a Windows HWND",
        &[("hwnd", "integer")],
        &[],
    ),
    (
        "bridge_get_interaction_playbook",
        "Match verified playbooks and list available windows",
        &[("task_hint", "string")],
        &["task_hint"],
    ),
    (
        "bridge_list_playbooks",
        "List signature-verified playbooks",
        &[("kind", "string"), ("query", "string")],
        &[],
    ),
    (
        "bridge_get_web_playbook",
        "Look up a verified playbook by its web domain",
        &[("domain_or_url", "string")],
        &["domain_or_url"],
    ),
    (
        "bridge_get_app_playbook",
        "Look up a verified playbook by its application name",
        &[("app_name", "string")],
        &["app_name"],
    ),
    (
        "bridge_contribute_playbook",
        "Scrub and stage structural UI anchors for review",
        &[
            ("kind", "string"),
            ("target", "string"),
            ("anchors", "object"),
        ],
        &["kind", "target", "anchors"],
    ),
    (
        "bridge_browser_action",
        "List, open or close tabs in an existing local CDP browser",
        &[
            ("op", "string"),
            ("url", "string"),
            ("tab_id", "string"),
            ("port", "integer"),
        ],
        &["op"],
    ),
    (
        "bridge_system_action",
        "Invoke controls or post input without moving the pointer",
        &[
            ("op", "string"),
            ("hwnd", "integer"),
            ("control_id", "string"),
            ("x", "integer"),
            ("y", "integer"),
            ("button", "string"),
            ("text", "string"),
            ("keys", "array"),
        ],
        &["op"],
    ),
    (
        "bridge_send_media",
        "Store a SHA-256 verified attachment and optionally add it to a conversation",
        &[
            ("file_name", "string"),
            ("file_path", "string"),
            ("content_b64", "string"),
            ("conversation_id", "string"),
        ],
        &[],
    ),
    (
        "bridge_setup_agent",
        "Detect or link the local executable in seven IDEs",
        &[
            ("mode", "string"),
            ("ide_ids", "array"),
            ("dry_run", "boolean"),
        ],
        &[],
    ),
];

/// v2 tools backed by runtime handlers. Each is advertised in `tools/list` only
/// when its handler is installed, so clients never see a tool that cannot run.
pub const V2_TOOLS: [(&str, &str, &[(&str, &str)], &[&str]); 2] = [
    (
        "bridge_get_telemetry",
        "Read live host hardware and AI process telemetry",
        &[],
        &[],
    ),
    (
        "bridge_git_radar",
        "Read the live diff and recent commit radar for a Git repository",
        &[("workdir", "string")],
        &[],
    ),
];

pub type TelemetryHandler = Arc<dyn Fn() -> AppResult<Value> + Send + Sync>;
pub type GitRadarHandler = Arc<dyn Fn(Option<&Path>) -> AppResult<Value> + Send + Sync>;

/// Runtime callbacks for the v2 tools. They keep this module independent of
/// the telemetry and Git radar implementations, which register at startup.
#[derive(Clone, Default)]
pub struct V2Handlers {
    pub telemetry: Option<TelemetryHandler>,
    pub git_radar: Option<GitRadarHandler>,
}

static V2_HANDLERS: OnceLock<V2Handlers> = OnceLock::new();
static NO_V2_HANDLERS: V2Handlers = V2Handlers {
    telemetry: None,
    git_radar: None,
};

/// Registers the process-wide v2 handlers used by `tools`, `request` and `serve`.
/// Call once during startup, before the MCP server or IPC bridge starts.
#[allow(dead_code)] // Registered from main.rs when telemetry and git_radar are integrated.
pub fn install_v2_handlers(handlers: V2Handlers) -> AppResult<()> {
    V2_HANDLERS
        .set(handlers)
        .map_err(|_| "MCP v2 handlers are already installed".into())
}

fn installed_v2_handlers() -> &'static V2Handlers {
    V2_HANDLERS.get().unwrap_or(&NO_V2_HANDLERS)
}

pub fn tools() -> Value {
    tools_with(installed_v2_handlers())
}

pub fn tools_with(handlers: &V2Handlers) -> Value {
    let v2 = V2_TOOLS.iter().filter(|(name, ..)| match *name {
        "bridge_get_telemetry" => handlers.telemetry.is_some(),
        "bridge_git_radar" => handlers.git_radar.is_some(),
        _ => false,
    });
    let list: Vec<_> = TOOLS
        .iter()
        .chain(v2)
        .map(|(name, description, fields, required)| {
            let properties: serde_json::Map<_, _> = fields
                .iter()
                .map(|(field, ty)| {
                    let schema = if *ty == "array" {
                        json!({"type": ty, "items": {"type": "string"}})
                    } else {
                        json!({"type": ty})
                    };
                    ((*field).to_owned(), schema)
                })
                .collect();
            json!({"name": name, "description": description,
            "inputSchema": {"type": "object", "properties": properties, "required": required}})
        })
        .collect();
    json!({"tools": list})
}

async fn call(
    assistant: &Assistant,
    handlers: &V2Handlers,
    name: &str,
    p: &Value,
) -> AppResult<Value> {
    match name {
        "bridge_speak" => assistant.dispatch("voice.speak", p).await,
        "bridge_stop_speaking" => assistant.dispatch("voice.stop", p).await,
        "bridge_get_status" => assistant.status().await,
        "bridge_capture_screen" => {
            let mut params = p.clone();
            params["op"] = json!("capture_screen");
            desktop::action(&params, assistant.headless)
        }
        "bridge_system_action" => desktop::action(p, assistant.headless),
        "bridge_browser_action" => desktop::browser(p, assistant.headless).await,
        "bridge_get_interaction_playbook" => {
            let hint = text(p, "task_hint")?.to_lowercase();
            let list = assistant.dispatch("playbook.list", &json!({})).await?;
            let playbooks: Vec<_> = list["playbooks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|entry| {
                    entry["target"]
                        .as_str()
                        .is_some_and(|name| hint.contains(&name.to_lowercase()))
                })
                .collect();
            let desktop = desktop::action(&json!({"op":"list_windows"}), assistant.headless)?;
            Ok(
                json!({"playbooks": playbooks, "windows": desktop["windows"], "hardware_mode": "native"}),
            )
        }
        "bridge_list_playbooks" => assistant.dispatch("playbook.list", p).await,
        "bridge_get_web_playbook" | "bridge_get_app_playbook" => {
            let (kind, field) = if name == "bridge_get_web_playbook" {
                ("web", "domain_or_url")
            } else {
                ("app", "app_name")
            };
            let query = automation::playbook_target(kind, text(p, field)?)?;
            assistant
                .dispatch("playbook.find", &json!({"kind": kind, "query": query}))
                .await
        }
        "bridge_contribute_playbook" => assistant.dispatch("playbook.contribute", p).await,
        "bridge_send_media" => send_media(assistant, p).await,
        "bridge_setup_agent" => {
            let link = p["mode"] == "link" && p["dry_run"] == false;
            assistant
                .dispatch(
                    if link { "ide.link" } else { "ide.detect" },
                    &json!({"targets": p["ide_ids"]}),
                )
                .await
        }
        "bridge_get_telemetry" => {
            let handler = handlers.telemetry.clone().ok_or(
                "bridge_get_telemetry is unavailable: no telemetry handler is registered in this TetherPane runtime",
            )?;
            tokio::task::spawn_blocking(move || handler()).await?
        }
        "bridge_git_radar" => {
            let handler = handlers.git_radar.clone().ok_or(
                "bridge_git_radar is unavailable: no Git radar handler is registered in this TetherPane runtime",
            )?;
            let workdir = match &p["workdir"] {
                Value::Null => None,
                Value::String(dir) if !dir.trim().is_empty() => Some(PathBuf::from(dir.trim())),
                _ => return Err("Expected a non-empty string for workdir".into()),
            };
            tokio::task::spawn_blocking(move || handler(workdir.as_deref())).await?
        }
        _ => Err("Unknown MCP tool".into()),
    }
}

async fn send_media(assistant: &Assistant, p: &Value) -> AppResult<Value> {
    let path = p["file_path"].as_str().map(Path::new);
    let filename = p["file_name"]
        .as_str()
        .or_else(|| {
            path.and_then(Path::file_name)
                .and_then(|name| name.to_str())
        })
        .ok_or("Expected attachment name")?;
    let (mut reader, size, digest): (Box<dyn Read + Send>, u64, Option<String>) =
        if let Some(content) = p["content_b64"].as_str() {
            let bytes = STANDARD.decode(content)?;
            let digest = hex::encode(Sha256::digest(&bytes));
            let size = bytes.len() as u64;
            (Box::new(std::io::Cursor::new(bytes)), size, Some(digest))
        } else {
            let file =
                std::fs::File::open(path.ok_or("Expected attachment content or file path")?)?;
            let metadata = file.metadata()?;
            if !metadata.is_file() {
                return Err("Expected a regular attachment file".into());
            }
            (Box::new(file), metadata.len(), None)
        };
    let upload = assistant
        .dispatch(
            "media.begin",
            &json!({"filename": filename, "size": size,
        "sha256": digest, "chat_id": p["conversation_id"]}),
        )
        .await?;
    let result = async {
        let mut buffer = vec![0; 1024 * 1024];
        let mut offset = 0;
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            assistant
                .dispatch(
                    "media.chunk",
                    &json!({"upload_id": upload["upload_id"],
                "offset": offset, "data_b64": STANDARD.encode(&buffer[..read])}),
                )
                .await?;
            offset += read as u64;
        }
        assistant.dispatch("media.finish", &upload).await
    }
    .await;
    if result.is_err() {
        let _ = assistant.dispatch("media.cancel", &upload).await;
    }
    result
}

pub async fn request(assistant: &Assistant, req: &Value) -> Option<Value> {
    request_with(assistant, req, installed_v2_handlers()).await
}

pub async fn request_with(
    assistant: &Assistant,
    req: &Value,
    handlers: &V2Handlers,
) -> Option<Value> {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    if req["jsonrpc"] != "2.0"
        || !req["method"].is_string()
        || !(id.is_null() || id.is_number() || id.is_string())
    {
        return Some(rpc_error(Value::Null, -32600, "Invalid JSON-RPC request"));
    }
    let method = req["method"].as_str().unwrap();
    if req.get("id").is_none() {
        return None;
    }
    let p = &req["params"];
    if !p.is_null() && !p.is_object() {
        return Some(rpc_error(id, -32602, "Expected an object for params"));
    }
    let result = match method {
        "initialize" => {
            let protocol = match p["protocolVersion"].as_str() {
                Some(version @ ("2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25")) => {
                    version
                }
                _ => "2025-06-18",
            };
            json!({"protocolVersion": protocol, "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "TetherPane", "version": env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => tools_with(handlers),
        "tools/call" => {
            let Some(name) = p["name"].as_str() else {
                return Some(rpc_error(id, -32602, "Expected tool name"));
            };
            let args = match &p["arguments"] {
                Value::Null => json!({}),
                args @ Value::Object(_) => args.clone(),
                _ => {
                    return Some(rpc_error(
                        id,
                        -32602,
                        "Expected an object for tool arguments",
                    ))
                }
            };
            match call(assistant, handlers, name, &args).await {
                Ok(data) => {
                    let content =
                        match (data["screenshot_b64"].as_str(), data["mime_type"].as_str()) {
                            (Some(image), Some(mime)) => {
                                json!([{"type": "image", "data": image, "mimeType": mime}])
                            }
                            _ => json!([{"type": "text", "text": data.to_string()}]),
                        };
                    json!({"content": content, "structuredContent": data, "isError": false})
                }
                Err(error) => {
                    json!({"content": [{"type": "text", "text": error.to_string()}], "isError": true})
                }
            }
        }
        _ => return Some(rpc_error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn rpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

const MAX_FRAME: usize = 16 * 1024 * 1024;

fn read_message(input: &mut impl BufRead) -> AppResult<Option<(Vec<u8>, bool)>> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if input
            .take(MAX_FRAME as u64 + 1)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(None);
        }
        if line.len() > MAX_FRAME {
            return Err("MCP frame exceeds 16 MiB".into());
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let first = String::from_utf8_lossy(&line);
        let Some((header, value)) = first.split_once(':') else {
            return Ok(Some((line, false)));
        };
        if !header.eq_ignore_ascii_case("content-length") {
            return Ok(Some((line, false)));
        }
        let length: usize = value.trim().parse()?;
        if length > MAX_FRAME {
            return Err("MCP frame exceeds 16 MiB".into());
        }
        for _ in 0..32 {
            line.clear();
            if input.take(8193).read_until(b'\n', &mut line)? == 0 {
                return Err("Incomplete MCP header".into());
            }
            if line == b"\r\n" || line == b"\n" {
                let mut bytes = vec![0; length];
                input.read_exact(&mut bytes)?;
                return Ok(Some((bytes, true)));
            }
            if line.len() > 8192 {
                return Err("MCP header line is too long".into());
            }
        }
        return Err("Too many MCP headers".into());
    }
}

pub fn serve(
    assistant: &Assistant,
    mut input: impl BufRead,
    mut output: impl Write,
) -> AppResult<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    while let Some((bytes, framed)) = read_message(&mut input)? {
        let response = match serde_json::from_slice(&bytes) {
            Ok(value) => runtime.block_on(request(assistant, &value)),
            Err(_) => Some(rpc_error(Value::Null, -32700, "Invalid JSON")),
        };
        if let Some(response) = response {
            let bytes = serde_json::to_vec(&response)?;
            if framed {
                write!(output, "Content-Length: {}\r\n\r\n", bytes.len())?;
            }
            output.write_all(&bytes)?;
            if !framed {
                output.write_all(b"\n")?;
            }
            output.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn handlers(seen: Arc<Mutex<Vec<Option<PathBuf>>>>) -> V2Handlers {
        V2Handlers {
            telemetry: Some(Arc::new(|| {
                Ok(json!({"cpu_percent": 12.5, "ai_processes": [{"name": "claude.exe"}]}))
            })),
            git_radar: Some(Arc::new(move |workdir: Option<&Path>| {
                seen.lock().unwrap().push(workdir.map(Path::to_path_buf));
                Ok(json!({"branch": "main", "workdir": workdir.map(|dir| dir.display().to_string())}))
            })),
        }
    }

    fn names(list: &Value) -> Vec<String> {
        list["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect()
    }

    async fn call_tool(
        assistant: &Assistant,
        handlers: &V2Handlers,
        name: &str,
        arguments: Value,
    ) -> Value {
        let req = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}});
        request_with(assistant, &req, handlers).await.unwrap()["result"].clone()
    }

    #[test]
    fn v2_tools_are_listed_alongside_the_original_tools_when_handlers_exist() {
        let full = names(&tools_with(&handlers(Arc::default())));
        assert!(full.len() >= 15);
        for (name, ..) in TOOLS.iter().chain(V2_TOOLS.iter()) {
            assert!(full.iter().any(|listed| listed == name), "{name} missing");
        }
        let radar = tools_with(&handlers(Arc::default()))["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == "bridge_git_radar")
            .cloned()
            .unwrap();
        assert_eq!(
            radar["inputSchema"]["properties"]["workdir"]["type"],
            "string"
        );
        assert_eq!(radar["inputSchema"]["required"], json!([]));

        let base = names(&tools_with(&V2Handlers::default()));
        assert_eq!(base.len(), TOOLS.len());
        assert!(base.iter().all(|name| !V2_TOOLS.iter().any(|v2| v2.0 == name)));
    }

    #[tokio::test]
    async fn v2_tool_calls_route_through_the_handlers() -> AppResult<()> {
        let dir = tempfile::tempdir()?;
        let assistant = Assistant::open(dir.path().to_owned(), true)?;
        let seen = Arc::new(Mutex::new(Vec::new()));
        let handlers = handlers(seen.clone());

        let list = request_with(
            &assistant,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
            &handlers,
        )
        .await
        .unwrap();
        assert!(names(&list["result"]).len() >= 15);

        let telemetry = call_tool(&assistant, &handlers, "bridge_get_telemetry", json!({})).await;
        assert_eq!(telemetry["isError"], false);
        assert_eq!(telemetry["structuredContent"]["cpu_percent"], 12.5);
        assert_eq!(
            telemetry["structuredContent"]["ai_processes"][0]["name"],
            "claude.exe"
        );

        let radar = call_tool(
            &assistant,
            &handlers,
            "bridge_git_radar",
            json!({"workdir": " repo "}),
        )
        .await;
        assert_eq!(radar["isError"], false);
        assert_eq!(radar["structuredContent"]["workdir"], "repo");
        let default = call_tool(&assistant, &handlers, "bridge_git_radar", json!({})).await;
        assert_eq!(default["structuredContent"]["branch"], "main");
        assert_eq!(
            *seen.lock().unwrap(),
            vec![Some(PathBuf::from("repo")), None]
        );

        let invalid = call_tool(
            &assistant,
            &handlers,
            "bridge_git_radar",
            json!({"workdir": 3}),
        )
        .await;
        assert_eq!(invalid["isError"], true);
        assert_eq!(seen.lock().unwrap().len(), 2);
        Ok(())
    }

    #[tokio::test]
    async fn v2_tool_calls_explain_missing_handlers() -> AppResult<()> {
        let dir = tempfile::tempdir()?;
        let assistant = Assistant::open(dir.path().to_owned(), true)?;
        let none = V2Handlers::default();
        for name in ["bridge_get_telemetry", "bridge_git_radar"] {
            let result = call_tool(&assistant, &none, name, json!({})).await;
            assert_eq!(result["isError"], true);
            let message = result["content"][0]["text"].as_str().unwrap();
            assert!(message.starts_with(name), "{message}");
            assert!(message.contains("no ") && message.contains("handler is registered"));
        }
        let failing = V2Handlers {
            telemetry: Some(Arc::new(|| Err("sensor offline".into()))),
            git_radar: None,
        };
        let result = call_tool(&assistant, &failing, "bridge_get_telemetry", json!({})).await;
        assert_eq!(result["isError"], true);
        assert_eq!(result["content"][0]["text"], "sensor offline");
        Ok(())
    }
}
