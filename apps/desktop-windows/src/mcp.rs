use std::{
    io::{BufRead, Read, Write},
    path::Path,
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

pub fn tools() -> Value {
    let list: Vec<_> = TOOLS
        .iter()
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

async fn call(assistant: &Assistant, name: &str, p: &Value) -> AppResult<Value> {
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
        "tools/list" => tools(),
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
            match call(assistant, name, &args).await {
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
