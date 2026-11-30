use std::sync::Arc;

use axum::{
    extract::{DefaultBodyLimit, OriginalUri, Path, Request, State},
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
    assistant::{text, Assistant, MOBILE_CHUNK_SIZE},
    voice, AppResult,
};

type Reply = Result<Json<Value>, (StatusCode, Json<Value>)>;

pub fn router(host: Arc<HostState>, assistant: Arc<Assistant>) -> Router {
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
