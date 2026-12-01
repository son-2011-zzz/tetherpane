use std::{collections::HashMap, future::Future, pin::Pin, sync::Arc};

use axum::{
    extract::{DefaultBodyLimit, OriginalUri, Path, Query, Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
    Extension, Json, Router,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tetherpane_host::state::{HostState, PairedDeviceRecord};

use crate::{
    assistant::{text, timestamp, Assistant, MOBILE_CHUNK_SIZE},
    voice, AppResult,
};

type Reply = Result<Json<Value>, (StatusCode, Json<Value>)>;

pub fn router(host: Arc<HostState>, assistant: Arc<Assistant>) -> Router {
    router_with_v2(host, assistant, MobileV2Handlers::default())
}

/// The legacy `/local/v1/*` routes plus the v2 bridge with the given hooks.
pub fn router_with_v2(
    host: Arc<HostState>,
    assistant: Arc<Assistant>,
    handlers: MobileV2Handlers,
) -> Router {
    legacy_router(host.clone(), assistant).merge(v2_router(host, handlers))
}

fn legacy_router(host: Arc<HostState>, assistant: Arc<Assistant>) -> Router {
    // The voice engine accepts up to 48 MiB of decoded WAV data.
    const WAV_JSON_LIMIT: usize = 64 * 1024 * 1024 + 4096;
    let wav = post(voice_post).layer(DefaultBodyLimit::max(WAV_JSON_LIMIT));
    Router::new()
        .route("/local/v1/voice/catalog", get(catalog))
        .route("/local/v1/voice/speak", post(voice_post))
        .route("/local/v1/voice/stop", post(stop))
        .route("/local/v1/voice/transcribe", wav.clone())
        .route("/local/v1/voice/clone", wav)
        .route(
            "/local/v1/conversations",
            get(conversations).post(mutate_conversation),
        )
        .route("/local/v1/conversations/:id/messages", post(send_message))
        .route("/local/v1/media/init", post(media))
        .route("/local/v1/media/chunk", post(media))
        .route("/local/v1/media/complete", post(media))
        .route("/local/v1/media/abort", post(media))
        .route_layer(middleware::from_fn_with_state(host, require_ticket))
        .with_state(assistant)
}

async fn require_ticket(
    State(host): State<Arc<HostState>>,
    mut request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let ticket = request
        .headers()
        .get("X-Peer-Ticket")
        .ok_or(StatusCode::UNAUTHORIZED)?
        .to_str()
        .map_err(|_| StatusCode::FORBIDDEN)?;
    let device = host
        .verify_peer_ticket(ticket)
        .map_err(|_| StatusCode::FORBIDDEN)?;
    request.extensions_mut().insert(device);
    Ok(next.run(request).await)
}

fn reply(result: AppResult<Value>) -> Reply {
    result.map(Json).map_err(|error| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": error.to_string()})),
        )
    })
}

async fn catalog(State(assistant): State<Arc<Assistant>>) -> Reply {
    reply(
        async {
            let catalog = assistant.dispatch("voice.catalog", &Value::Null).await?;
            let personal = assistant.dispatch("voice.clone.list", &Value::Null).await?;
            let voices: Vec<_> = catalog["voices"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| json!({
                "voice_id": item["voice_id"], "lang": item["lang"], "display_name": item["name"],
                "style": item["style"], "gender": item["gender"],
            }))
            .chain(personal["slots"].as_array().into_iter().flatten().map(|slot| json!({
                "voice_id": slot["id"], "lang": slot["lang"], "display_name": slot["name"],
                "style": "personal", "gender": "neutral",
            })))
            .collect();
            Ok(json!({"languages": voice::LANGUAGES.map(|item| item.0), "voices": voices}))
        }
        .await,
    )
}

async fn voice_post(
    State(assistant): State<Arc<Assistant>>,
    OriginalUri(uri): OriginalUri,
    Json(p): Json<Value>,
) -> Reply {
    reply(async {
        match uri.path() {
            "/local/v1/voice/speak" => {
                let result = assistant.dispatch("voice.speak", &json!({
                    "text": text(&p, "text")?, "lang": text(&p, "lang")?,
                    "voice_id": text(&p, "voice_id")?, "voice_slot_id": p["voice_slot_id"],
                    "play": !assistant.headless,
                })).await?;
                Ok(json!({
                    "audio_wav_b64": result["wav_b64"],
                    "redacted_text": result["transcript_card"]["display_text"],
                    "duration_ms": result["duration_ms"],
                }))
            }
            "/local/v1/voice/transcribe" => {
                let result = assistant.dispatch("voice.stt", &json!({
                    "audio_wav_b64": text(&p, "audio_wav_b64")?, "lang": text(&p, "lang")?,
                })).await?;
                Ok(json!({"text": result["text"], "lang": result["lang"], "duration_ms": result["duration_ms"]}))
            }
            "/local/v1/voice/clone" => {
                let slot = assistant.dispatch("voice.clone.create", &json!({
                    "name": text(&p, "slot_name")?, "lang": text(&p, "lang")?,
                    "audio_wav_b64": text(&p, "reference_wav_b64")?,
                })).await?;
                let embedding = serde_json::to_vec(&slot["embedding"])?;
                Ok(json!({
                    "slot_id": slot["id"], "slot_name": slot["name"], "lang": slot["lang"],
                    "embedding_sha256": hex::encode(Sha256::digest(embedding)),
                    "raw_audio_deleted": slot["raw_audio_deleted"],
                }))
            }
            _ => unreachable!("voice routes are registered explicitly"),
        }
    }.await)
}

async fn stop(State(assistant): State<Arc<Assistant>>) -> Reply {
    reply(
        assistant
            .dispatch("voice.stop", &Value::Null)
            .await
            .map(|_| json!({"stopped": true})),
    )
}

fn summary(chat: &Value) -> Value {
    json!({
        "id": chat["id"], "title": chat["title"], "pinned": chat["pinned"],
        "starred": chat["starred"], "archived": chat["archived"],
        "updated_at": chat["updated_at"].to_string(),
        "message_count": chat["messages"].as_array().map_or(0, Vec::len),
    })
}

async fn conversations(State(assistant): State<Arc<Assistant>>) -> Reply {
    reply(assistant.dispatch("chat.list", &Value::Null).await.map(|chats| {
        json!({"conversations": chats.as_array().into_iter().flatten().map(summary).collect::<Vec<_>>()})
    }))
}

async fn mutate_conversation(
    State(assistant): State<Arc<Assistant>>,
    Json(p): Json<Value>,
) -> Reply {
    reply(
        async {
            let action = text(&p, "action")?;
            let method = match action {
                "create" => "chat.create",
                "rename" => "chat.rename",
                "pin" => "chat.pin",
                "star" => "chat.star",
                "archive" => "chat.archive",
                "delete" => "chat.delete",
                _ => return Err("Unknown conversation action".into()),
            };
            let result = assistant
                .dispatch(
                    method,
                    &json!({"id": p["conversation_id"], "title": p["title"]}),
                )
                .await?;
            Ok(if action == "delete" {
                json!({"conversation": null, "deleted": result["deleted"]})
            } else {
                json!({"conversation": summary(&result), "deleted": false})
            })
        }
        .await,
    )
}

fn message(chat_id: &str, stored: &Value, lang: &str, source: &str, played: bool) -> Value {
    let content = stored["content"].as_str().unwrap_or_default();
    let redacted = voice::redact_credentials_for_speech(content);
    json!({
        "id": stored["id"], "conversation_id": chat_id, "role": stored["role"],
        "text": content, "lang": lang, "brain_source": source,
        "redacted_text": (redacted != content).then_some(redacted),
        "tts_played": played, "action_summary": null, "created_at": stored["created_at"].to_string(),
    })
}

async fn send_message(
    State(assistant): State<Arc<Assistant>>,
    Path(chat_id): Path<String>,
    Json(p): Json<Value>,
) -> Reply {
    reply(
        async {
            let prompt = text(&p, "text")?.trim();
            let lang = p["lang"].as_str().unwrap_or("en");
            let source = p["brain_source"].as_str().unwrap_or("local_agent");
            let chat = assistant
                .dispatch(
                    "chat.message",
                    &json!({
                        "id": chat_id, "content": prompt, "role": "user",
                    }),
                )
                .await?;
            let (user, history) = chat["messages"]
                .as_array()
                .and_then(|messages| messages.split_last())
                .ok_or("User message was not saved")?;
            let response = assistant
                .brain_reply(&json!({"prompt": prompt, "history": history}), Some(source))
                .await?;
            let content = text(&response, "reply_text")?;
            let chat = assistant
                .dispatch(
                    "chat.message",
                    &json!({
                        "id": chat_id, "content": content, "role": "assistant",
                    }),
                )
                .await?;
            let answer = chat["messages"]
                .as_array()
                .and_then(|messages| messages.last())
                .ok_or("Assistant message was not saved")?;
            let played = if !assistant.headless && p["speak_reply"].as_bool().unwrap_or(true) {
                assistant
                    .dispatch(
                        "voice.speak",
                        &json!({"text": content, "lang": lang, "play": true}),
                    )
                    .await
                    .is_ok_and(|speech| speech["played"] == true)
            } else {
                false
            };
            Ok(json!({
                "user_msg": message(&chat_id, user, lang, source, false),
                "assistant_msg": message(&chat_id, answer, lang, source, played),
            }))
        }
        .await,
    )
}

async fn media(
    State(assistant): State<Arc<Assistant>>,
    Extension(device): Extension<PairedDeviceRecord>,
    OriginalUri(uri): OriginalUri,
    Json(p): Json<Value>,
) -> Reply {
    reply(
        tokio::task::spawn_blocking(move || {
            let owner = Some(device.device_id.as_str());
            match uri.path() {
            "/local/v1/media/init" => {
                let upload = assistant.media_begin(&json!({
                    "chat_id": p["conversation_id"], "filename": text(&p, "file_name")?,
                    "size": p["total_bytes"], "sha256": text(&p, "sha256_hex")?,
                }), owner)?;
                Ok(json!({"upload_id": upload["upload_id"], "chunk_size": MOBILE_CHUNK_SIZE}))
            }
            "/local/v1/media/chunk" => assistant.media_chunk(&json!({
                "upload_id": p["upload_id"], "index": p["index"], "data_b64": p["chunk_b64"],
            }), owner),
            "/local/v1/media/complete" => {
                let attachment = assistant.media_finish(&p, owner)?;
                Ok(json!({
                    "media_id": attachment["sha256"], "sha256_hex": attachment["sha256"],
                    "size_bytes": attachment["size"],
                }))
            }
            "/local/v1/media/abort" => {
                assistant.media_cancel(&p, owner)?;
                Ok(json!({"aborted": true}))
            }
            _ => unreachable!("media routes are registered explicitly"),
        }
        })
        .await
        .unwrap_or_else(|error| Err(error.into())),
    )
}

// ---------------------------------------------------------------------------
// PC <-> phone bridge v2 (`/api/mobile/v2/*`).
//
// Every v2 route sits behind the same `require_ticket` middleware as the
// `/local/v1/*` routes above. Feature work (telemetry, arena, git radar, ACP
// automation) is reached only through the optional hooks in
// `MobileV2Handlers`, so this module stays independent of those modules; an
// unset hook answers `503`.
// ---------------------------------------------------------------------------

/// Future returned by a v2 hook.
pub type MobileV2Future = Pin<Box<dyn Future<Output = AppResult<Value>> + Send>>;

/// A v2 hook receives validated request parameters (always a JSON object that
/// includes the authenticated `device_id`) and returns the feature payload.
pub type MobileV2Hook = Arc<dyn Fn(Value) -> MobileV2Future + Send + Sync>;

/// Wraps an async closure as a [`MobileV2Hook`].
#[cfg_attr(not(test), allow(dead_code))] // Used by the Wave 21 wiring in main.rs/ui_server.rs.
pub fn mobile_v2_hook<F, Fut>(hook: F) -> MobileV2Hook
where
    F: Fn(Value) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = AppResult<Value>> + Send + 'static,
{
    Arc::new(move |params| Box::pin(hook(params)))
}

/// Optional feature callbacks for the v2 bridge. All default to `None`.
#[derive(Clone, Default)]
pub struct MobileV2Handlers {
    /// `GET /api/mobile/v2/catalog` -> object with `installed_ides` and `models`.
    pub on_catalog: Option<MobileV2Hook>,
    /// `GET /api/mobile/v2/telemetry` -> telemetry snapshot.
    pub on_telemetry: Option<MobileV2Hook>,
    /// `GET /api/mobile/v2/git-radar?workdir=` -> radar report; params carry `workdir`.
    pub on_git_radar: Option<MobileV2Hook>,
    /// `GET /api/mobile/v2/acp/templates` -> object with `templates` and `history`.
    pub on_templates: Option<MobileV2Hook>,
    /// `POST /api/mobile/v2/acp/run` -> run result.
    pub on_acp_run: Option<MobileV2Hook>,
    /// `POST /api/mobile/v2/arena/run` -> arena result.
    pub on_arena_run: Option<MobileV2Hook>,
    /// `POST /api/mobile/v2/quick-action` -> action result; `action` is allowlisted.
    pub on_quick_action: Option<MobileV2Hook>,
}

impl std::fmt::Debug for MobileV2Handlers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MobileV2Handlers")
            .field("on_catalog", &self.on_catalog.is_some())
            .field("on_telemetry", &self.on_telemetry.is_some())
            .field("on_git_radar", &self.on_git_radar.is_some())
            .field("on_templates", &self.on_templates.is_some())
            .field("on_acp_run", &self.on_acp_run.is_some())
            .field("on_arena_run", &self.on_arena_run.is_some())
            .field("on_quick_action", &self.on_quick_action.is_some())
            .finish()
    }
}

/// Quick actions a paired phone may request.
pub const QUICK_ACTIONS: &[&str] = &[
    "focus_window",
    "lock_input",
    "unlock_input",
    "refresh_models",
    "stop_speaking",
    "capture_snapshot",
];

const MAX_PROMPT_BYTES: usize = 64 * 1024;
const MAX_NAME_BYTES: usize = 256;
const MAX_WORKDIR_BYTES: usize = 4096;
const MAX_ARENA_CONTESTANTS: usize = 8;

type V2Reply = (StatusCode, Json<Value>);

/// Authenticated v2 routes; merged into [`router`].
pub fn v2_router(host: Arc<HostState>, handlers: MobileV2Handlers) -> Router {
    Router::new()
        .route("/api/mobile/v2/ping", get(v2_ping))
        .route("/api/mobile/v2/catalog", get(v2_catalog))
        .route("/api/mobile/v2/telemetry", get(v2_telemetry))
        .route("/api/mobile/v2/git-radar", get(v2_git_radar))
        .route("/api/mobile/v2/acp/templates", get(v2_templates))
        .route("/api/mobile/v2/acp/run", post(v2_acp_run))
        .route("/api/mobile/v2/arena/run", post(v2_arena_run))
        .route("/api/mobile/v2/quick-action", post(v2_quick_action))
        .route_layer(middleware::from_fn_with_state(host, require_ticket))
        .with_state(Arc::new(handlers))
}

fn v2_ok(fields: Value) -> V2Reply {
    let mut body = json!({"ok": true, "server_time_ms": timestamp()});
    if let (Some(body), Value::Object(fields)) = (body.as_object_mut(), fields) {
        body.extend(fields);
    }
    (StatusCode::OK, Json(body))
}

fn v2_error(status: StatusCode, message: impl Into<String>) -> V2Reply {
    (
        status,
        Json(json!({"ok": false, "server_time_ms": timestamp(), "error": message.into()})),
    )
}

fn bad_request(message: impl Into<String>) -> V2Reply {
    v2_error(StatusCode::BAD_REQUEST, message)
}

async fn call_hook(
    hook: &Option<MobileV2Hook>,
    feature: &str,
    device: &PairedDeviceRecord,
    mut params: Value,
) -> Result<Value, V2Reply> {
    let Some(hook) = hook else {
        return Err(v2_error(
            StatusCode::SERVICE_UNAVAILABLE,
            format!("{feature} is not available on this PC"),
        ));
    };
    if !params.is_object() {
        params = json!({});
    }
    params["device_id"] = json!(device.device_id);
    hook(params)
        .await
        .map_err(|error| v2_error(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))
}

/// Copies `keys` from a hook result, defaulting missing ones to `[]`.
fn pick_lists(result: &Value, keys: &[&str]) -> Value {
    Value::Object(
        keys.iter()
            .map(|key| {
                let value = result.get(*key).filter(|v| !v.is_null()).cloned();
                ((*key).to_owned(), value.unwrap_or_else(|| json!([])))
            })
            .collect(),
    )
}

/// Reads an optional string field; blank strings count as absent.
fn optional_text(p: &Value, key: &str, max: usize) -> Result<Option<String>, String> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => {
            let value = value.trim();
            if value.len() > max {
                Err(format!("`{key}` is longer than {max} bytes"))
            } else {
                Ok((!value.is_empty()).then(|| value.to_owned()))
            }
        }
        Some(_) => Err(format!("`{key}` must be a string")),
    }
}

fn validate_workdir(workdir: Option<String>) -> Result<Option<String>, String> {
    match workdir {
        Some(path) if path.len() > MAX_WORKDIR_BYTES => Err("`workdir` is too long".into()),
        Some(path) if path.chars().any(char::is_control) => {
            Err("`workdir` contains control characters".into())
        }
        other => Ok(other),
    }
}

fn require_object(p: &Value) -> Result<(), String> {
    p.is_object()
        .then_some(())
        .ok_or_else(|| "Request body must be a JSON object".to_owned())
}

/// Normalizes `{ prompt?, graph?, template_id?, agent?, model?, auto_approve? }`.
pub fn validate_acp_run(p: &Value) -> Result<Value, String> {
    require_object(p)?;
    let prompt = optional_text(p, "prompt", MAX_PROMPT_BYTES)?;
    let template_id = optional_text(p, "template_id", MAX_NAME_BYTES)?;
    let agent = optional_text(p, "agent", MAX_NAME_BYTES)?;
    let model = optional_text(p, "model", MAX_NAME_BYTES)?;
    let graph = match p.get("graph") {
        None | Some(Value::Null) => None,
        Some(graph @ (Value::Object(_) | Value::Array(_))) => Some(graph.clone()),
        Some(_) => return Err("`graph` must be an object or array".into()),
    };
    let auto_approve = match p.get("auto_approve") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => return Err("`auto_approve` must be a boolean".into()),
    };
    if prompt.is_none() && graph.is_none() && template_id.is_none() {
        return Err("Provide a `prompt`, `graph`, or `template_id`".into());
    }
    Ok(json!({
        "prompt": prompt, "graph": graph, "template_id": template_id,
        "agent": agent, "model": model, "auto_approve": auto_approve,
    }))
}

/// Normalizes `{ prompt, contestants, judge?, workdir? }`.
pub fn validate_arena_run(p: &Value) -> Result<Value, String> {
    require_object(p)?;
    let prompt = optional_text(p, "prompt", MAX_PROMPT_BYTES)?.ok_or("`prompt` is required")?;
    let contestants = p
        .get("contestants")
        .and_then(Value::as_array)
        .ok_or("`contestants` must be an array")?;
    if contestants.is_empty() || contestants.len() > MAX_ARENA_CONTESTANTS {
        return Err(format!(
            "`contestants` must list 1 to {MAX_ARENA_CONTESTANTS} entries"
        ));
    }
    let valid = |entry: &Value| match entry {
        Value::String(name) => !name.trim().is_empty() && name.len() <= MAX_NAME_BYTES,
        Value::Object(fields) => !fields.is_empty(),
        _ => false,
    };
    if !contestants.iter().all(valid) {
        return Err("Each contestant must be a non-empty string or object".into());
    }
    let judge = match p.get("judge") {
        None | Some(Value::Null) => Value::Null,
        Some(judge) if valid(judge) => judge.clone(),
        Some(_) => return Err("`judge` must be a non-empty string or object".into()),
    };
    let workdir = validate_workdir(optional_text(p, "workdir", MAX_WORKDIR_BYTES)?)?;
    Ok(json!({
        "prompt": prompt, "contestants": contestants, "judge": judge, "workdir": workdir,
    }))
}

/// Validates `{ action, payload? }` against [`QUICK_ACTIONS`].
pub fn validate_quick_action(p: &Value) -> Result<Value, String> {
    require_object(p)?;
    let action = optional_text(p, "action", MAX_NAME_BYTES)?.ok_or("`action` is required")?;
    if !QUICK_ACTIONS.contains(&action.as_str()) {
        return Err(format!("Unsupported quick action `{action}`"));
    }
    let payload = match p.get("payload") {
        None | Some(Value::Null) => json!({}),
        Some(payload @ Value::Object(_)) => payload.clone(),
        Some(_) => return Err("`payload` must be an object".into()),
    };
    Ok(json!({"action": action, "payload": payload}))
}

async fn v2_ping() -> V2Reply {
    v2_ok(json!({}))
}

async fn v2_catalog(
    State(handlers): State<Arc<MobileV2Handlers>>,
    Extension(device): Extension<PairedDeviceRecord>,
) -> V2Reply {
    match call_hook(&handlers.on_catalog, "Catalog", &device, json!({})).await {
        Ok(result) => v2_ok(pick_lists(&result, &["installed_ides", "models"])),
        Err(error) => error,
    }
}

async fn v2_telemetry(
    State(handlers): State<Arc<MobileV2Handlers>>,
    Extension(device): Extension<PairedDeviceRecord>,
) -> V2Reply {
    match call_hook(&handlers.on_telemetry, "Telemetry", &device, json!({})).await {
        Ok(telemetry) => v2_ok(json!({"telemetry": telemetry})),
        Err(error) => error,
    }
}

async fn v2_git_radar(
    State(handlers): State<Arc<MobileV2Handlers>>,
    Extension(device): Extension<PairedDeviceRecord>,
    Query(query): Query<HashMap<String, String>>,
) -> V2Reply {
    let workdir = match validate_workdir(
        query
            .get("workdir")
            .map(|dir| dir.trim().to_owned())
            .filter(|dir| !dir.is_empty()),
    ) {
        Ok(workdir) => workdir,
        Err(error) => return bad_request(error),
    };
    let params = json!({"workdir": workdir});
    match call_hook(&handlers.on_git_radar, "Git radar", &device, params).await {
        Ok(radar) => v2_ok(json!({"workdir": workdir, "radar": radar})),
        Err(error) => error,
    }
}

async fn v2_templates(
    State(handlers): State<Arc<MobileV2Handlers>>,
    Extension(device): Extension<PairedDeviceRecord>,
) -> V2Reply {
    match call_hook(&handlers.on_templates, "ACP templates", &device, json!({})).await {
        Ok(result) => v2_ok(pick_lists(&result, &["templates", "history"])),
        Err(error) => error,
    }
}

async fn v2_acp_run(
    State(handlers): State<Arc<MobileV2Handlers>>,
    Extension(device): Extension<PairedDeviceRecord>,
    Json(p): Json<Value>,
) -> V2Reply {
    let params = match validate_acp_run(&p) {
        Ok(params) => params,
        Err(error) => return bad_request(error),
    };
    match call_hook(&handlers.on_acp_run, "ACP run", &device, params).await {
        Ok(result) => v2_ok(json!({"result": result})),
        Err(error) => error,
    }
}

async fn v2_arena_run(
    State(handlers): State<Arc<MobileV2Handlers>>,
    Extension(device): Extension<PairedDeviceRecord>,
    Json(p): Json<Value>,
) -> V2Reply {
    let params = match validate_arena_run(&p) {
        Ok(params) => params,
        Err(error) => return bad_request(error),
    };
    match call_hook(&handlers.on_arena_run, "Arena", &device, params).await {
        Ok(arena) => v2_ok(json!({"arena": arena})),
        Err(error) => error,
    }
}

async fn v2_quick_action(
    State(handlers): State<Arc<MobileV2Handlers>>,
    Extension(device): Extension<PairedDeviceRecord>,
    Json(p): Json<Value>,
) -> V2Reply {
    let params = match validate_quick_action(&p) {
        Ok(params) => params,
        Err(error) => return bad_request(error),
    };
    let action = params["action"].clone();
    match call_hook(&handlers.on_quick_action, "Quick actions", &device, params).await {
        Ok(result) => v2_ok(json!({"action": action, "result": result})),
        Err(error) => error,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    };

    use axum::{body::Body, http::Request as HttpRequest};
    use tetherpane_host::{capture::CaptureMode, state::HostConfig};
    use tower::ServiceExt;

    use super::*;

    const DEVICE_ID: &str = "dev-mobile-v2-test";
    const DEVICE_FP: &str = "fp-mobile-v2-test";

    fn host() -> Arc<HostState> {
        let host = HostState::new(HostConfig {
            host_name: "TetherPane-MobileV2Test".into(),
            bind_addr: "127.0.0.1:0".into(),
            capture_mode: CaptureMode::SyntheticOnly,
            input_dry_run: true,
            privacy_software_only: true,
            audio_synthetic_only: true,
            entitlement_verifying_key: None,
        });
        let device: PairedDeviceRecord = serde_json::from_value(json!({
            "device_id": DEVICE_ID, "device_name": "Test Phone", "platform": "android",
            "public_key_fp": DEVICE_FP, "device_lock_enforced": false, "status": "active",
            "paired_at": "2025-01-01T00:00:00Z", "revoked_at": null, "last_seen_at": null,
        }))
        .unwrap();
        host.devices
            .write()
            .unwrap()
            .insert(DEVICE_ID.into(), device);
        host
    }

    fn ticket(host: &HostState) -> String {
        host.issue_peer_ticket(DEVICE_ID, DEVICE_FP).unwrap()
    }

    /// Returns a hook that records its params and how often it ran.
    fn recording(reply: Value) -> (MobileV2Hook, Arc<AtomicUsize>, Arc<Mutex<Value>>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(Mutex::new(Value::Null));
        let (c, s) = (calls.clone(), seen.clone());
        let hook = mobile_v2_hook(move |params| {
            c.fetch_add(1, Ordering::SeqCst);
            *s.lock().unwrap() = params;
            let reply = reply.clone();
            async move { Ok(reply) }
        });
        (hook, calls, seen)
    }

    async fn send(
        app: &Router,
        method: &str,
        uri: &str,
        ticket: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = HttpRequest::builder().method(method).uri(uri);
        if let Some(ticket) = ticket {
            request = request.header("X-Peer-Ticket", ticket);
        }
        let body = match body {
            Some(body) => {
                request = request.header("content-type", "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = app
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    const ROUTES: &[(&str, &str)] = &[
        ("GET", "/api/mobile/v2/ping"),
        ("GET", "/api/mobile/v2/catalog"),
        ("GET", "/api/mobile/v2/telemetry"),
        ("GET", "/api/mobile/v2/git-radar?workdir=C%3A%5Crepo"),
        ("GET", "/api/mobile/v2/acp/templates"),
        ("POST", "/api/mobile/v2/acp/run"),
        ("POST", "/api/mobile/v2/arena/run"),
        ("POST", "/api/mobile/v2/quick-action"),
    ];

    #[tokio::test]
    async fn v2_routes_reject_missing_invalid_and_revoked_tickets() {
        let host = host();
        let (hook, calls, _) = recording(json!({"secret": true}));
        let handlers = MobileV2Handlers {
            on_catalog: Some(hook.clone()),
            on_telemetry: Some(hook.clone()),
            on_git_radar: Some(hook.clone()),
            on_templates: Some(hook.clone()),
            on_acp_run: Some(hook.clone()),
            on_arena_run: Some(hook.clone()),
            on_quick_action: Some(hook),
        };
        let app = v2_router(host.clone(), handlers);
        let body = json!({"prompt": "hi", "contestants": ["a"], "action": "focus_window"});
        let good = ticket(&host);
        for (method, uri) in ROUTES {
            let body = (*method == "POST").then(|| body.clone());
            let (status, _) = send(&app, method, uri, None, body.clone()).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri} without ticket");
            let (status, _) = send(&app, method, uri, Some("forged.ticket"), body.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri} with forged ticket");
            let (status, reply) = send(&app, method, uri, Some(&good), body).await;
            assert_eq!(status, StatusCode::OK, "{uri} with valid ticket: {reply}");
            assert_eq!(reply["ok"], true);
        }
        assert_eq!(calls.load(Ordering::SeqCst), ROUTES.len() - 1);
        host.revoke_device(DEVICE_ID).unwrap();
        for (method, uri) in ROUTES {
            let body = (*method == "POST").then(|| body.clone());
            let (status, _) = send(&app, method, uri, Some(&good), body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri} after revoke");
        }
        assert_eq!(calls.load(Ordering::SeqCst), ROUTES.len() - 1);
    }

    #[tokio::test]
    async fn ping_reports_server_time() {
        let host = host();
        let app = router_v2_default(&host);
        let before = timestamp();
        let (status, reply) = send(
            &app,
            "GET",
            "/api/mobile/v2/ping",
            Some(&ticket(&host)),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reply["ok"], true);
        let server_time = reply["server_time_ms"].as_u64().unwrap();
        assert!(server_time >= before && server_time <= timestamp());
        assert_eq!(reply.as_object().unwrap().len(), 2);
    }

    fn router_v2_default(host: &Arc<HostState>) -> Router {
        v2_router(host.clone(), MobileV2Handlers::default())
    }

    #[tokio::test]
    async fn unwired_hooks_answer_service_unavailable() {
        let host = host();
        let app = router_v2_default(&host);
        let (status, reply) = send(
            &app,
            "GET",
            "/api/mobile/v2/telemetry",
            Some(&ticket(&host)),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(reply["ok"], false);
        assert!(reply["error"].as_str().unwrap().contains("Telemetry"));
    }

    #[tokio::test]
    async fn telemetry_catalog_templates_and_git_radar_route_through_hooks() {
        let host = host();
        let (telemetry, _, telemetry_seen) = recording(json!({"cpu": 12.5}));
        let (catalog, _, _) = recording(json!({"installed_ides": ["vscode"], "extra": 1}));
        let (templates, _, _) = recording(json!({"templates": [{"id": "t1"}], "history": null}));
        let (radar, _, radar_seen) = recording(json!({"dirty": 2}));
        let handlers = MobileV2Handlers {
            on_telemetry: Some(telemetry),
            on_catalog: Some(catalog),
            on_templates: Some(templates),
            on_git_radar: Some(radar),
            ..MobileV2Handlers::default()
        };
        let app = v2_router(host.clone(), handlers);
        let good = ticket(&host);

        let (status, reply) =
            send(&app, "GET", "/api/mobile/v2/telemetry", Some(&good), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reply["telemetry"], json!({"cpu": 12.5}));
        assert!(reply["server_time_ms"].as_u64().unwrap() > 0);
        assert_eq!(telemetry_seen.lock().unwrap()["device_id"], DEVICE_ID);

        let (_, reply) = send(&app, "GET", "/api/mobile/v2/catalog", Some(&good), None).await;
        assert_eq!(reply["installed_ides"], json!(["vscode"]));
        assert_eq!(reply["models"], json!([]));
        assert!(reply.get("extra").is_none());

        let (_, reply) = send(
            &app,
            "GET",
            "/api/mobile/v2/acp/templates",
            Some(&good),
            None,
        )
        .await;
        assert_eq!(reply["templates"], json!([{"id": "t1"}]));
        assert_eq!(reply["history"], json!([]));

        let uri = "/api/mobile/v2/git-radar?workdir=C%3A%5Cwork%5Crepo";
        let (status, reply) = send(&app, "GET", uri, Some(&good), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reply["radar"], json!({"dirty": 2}));
        assert_eq!(reply["workdir"], "C:\\work\\repo");
        assert_eq!(radar_seen.lock().unwrap()["workdir"], "C:\\work\\repo");

        let (_, reply) = send(&app, "GET", "/api/mobile/v2/git-radar", Some(&good), None).await;
        assert_eq!(reply["workdir"], Value::Null);
        let (status, _) = send(
            &app,
            "GET",
            "/api/mobile/v2/git-radar?workdir=a%00b",
            Some(&good),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn arena_and_acp_runs_validate_before_calling_hooks() {
        let host = host();
        let (arena, arena_calls, arena_seen) = recording(json!({"winner": "a"}));
        let (acp, acp_calls, acp_seen) = recording(json!({"status": "done"}));
        let handlers = MobileV2Handlers {
            on_arena_run: Some(arena),
            on_acp_run: Some(acp),
            ..MobileV2Handlers::default()
        };
        let app = v2_router(host.clone(), handlers);
        let good = ticket(&host);
        let uri = "/api/mobile/v2/arena/run";
        for bad in [
            json!({"contestants": ["a"]}),
            json!({"prompt": "  ", "contestants": ["a"]}),
            json!({"prompt": "go"}),
            json!({"prompt": "go", "contestants": []}),
            json!({"prompt": "go", "contestants": [""]}),
            json!({"prompt": "go", "contestants": [1]}),
            json!({"prompt": "go", "contestants": vec!["a"; 9]}),
            json!({"prompt": "go", "contestants": ["a"], "judge": 5}),
            json!({"prompt": "go", "contestants": ["a"], "workdir": "x\u{0007}"}),
            json!(["not", "an", "object"]),
        ] {
            let (status, reply) = send(&app, "POST", uri, Some(&good), Some(bad.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
            assert_eq!(reply["ok"], false);
        }
        assert_eq!(arena_calls.load(Ordering::SeqCst), 0);
        let body = json!({"prompt": " go ", "contestants": ["a", {"agent": "b"}], "judge": "c"});
        let (status, reply) = send(&app, "POST", uri, Some(&good), Some(body)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reply["arena"], json!({"winner": "a"}));
        let seen = arena_seen.lock().unwrap().clone();
        assert_eq!(seen["prompt"], "go");
        assert_eq!(seen["contestants"], json!(["a", {"agent": "b"}]));
        assert_eq!(seen["device_id"], DEVICE_ID);

        let uri = "/api/mobile/v2/acp/run";
        for bad in [
            json!({}),
            json!({"prompt": ""}),
            json!({"prompt": "x", "auto_approve": "yes"}),
            json!({"graph": "nodes"}),
            json!({"template_id": 4}),
        ] {
            let (status, _) = send(&app, "POST", uri, Some(&good), Some(bad.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
        }
        assert_eq!(acp_calls.load(Ordering::SeqCst), 0);
        let body = json!({"template_id": "review", "model": "m", "auto_approve": true});
        let (status, reply) = send(&app, "POST", uri, Some(&good), Some(body)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reply["result"], json!({"status": "done"}));
        let seen = acp_seen.lock().unwrap().clone();
        assert_eq!(
            (seen["template_id"].as_str(), seen["auto_approve"].as_bool()),
            (Some("review"), Some(true))
        );
        assert_eq!(seen["prompt"], Value::Null);
    }

    #[tokio::test]
    async fn quick_action_rejects_empty_and_disallowed_actions() {
        let host = host();
        let (hook, calls, seen) = recording(json!({"focused": true}));
        let handlers = MobileV2Handlers {
            on_quick_action: Some(hook),
            ..MobileV2Handlers::default()
        };
        let app = v2_router(host.clone(), handlers);
        let good = ticket(&host);
        let uri = "/api/mobile/v2/quick-action";
        for bad in [
            json!({}),
            json!({"action": ""}),
            json!({"action": "   "}),
            json!({"action": null}),
            json!({"action": 7}),
            json!({"action": "format_disk"}),
            json!({"action": "FOCUS_WINDOW"}),
            json!({"action": "focus_window", "payload": "x"}),
        ] {
            let (status, reply) = send(&app, "POST", uri, Some(&good), Some(bad.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
            assert_eq!(reply["ok"], false);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        for action in QUICK_ACTIONS {
            let body = json!({"action": action, "payload": {"window": "main"}});
            let (status, reply) = send(&app, "POST", uri, Some(&good), Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{action}");
            assert_eq!(reply["action"], *action);
            assert_eq!(reply["result"], json!({"focused": true}));
        }
        assert_eq!(seen.lock().unwrap()["payload"], json!({"window": "main"}));
        assert_eq!(calls.load(Ordering::SeqCst), QUICK_ACTIONS.len());
    }

    #[tokio::test]
    async fn hook_errors_surface_as_server_errors() {
        let host = host();
        let failing = mobile_v2_hook(|_| async { Err::<Value, _>("telemetry offline".into()) });
        let handlers = MobileV2Handlers {
            on_telemetry: Some(failing),
            ..MobileV2Handlers::default()
        };
        let app = v2_router(host.clone(), handlers);
        let (status, reply) = send(
            &app,
            "GET",
            "/api/mobile/v2/telemetry",
            Some(&ticket(&host)),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(reply["error"], "telemetry offline");
    }
}
