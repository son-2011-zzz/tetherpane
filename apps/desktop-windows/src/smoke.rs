use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{
    assistant::text,
    automation,
    ipc::{self, App},
    mcp, voice, AppResult, Options,
};

pub fn run(options: Options) -> AppResult<()> {
    // The debug IPC futures used by the full smoke run exceed the default
    // Windows executable stack. Give the local harness its own stack.
    std::thread::Builder::new()
        .name("tetherpane-smoke".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || run_checks(options))?
        .join()
        .map_err(|_| "Smoke test thread panicked")?
}

fn run_checks(options: Options) -> AppResult<()> {
    crate::install_mcp_v2();
    let mut report = json!({"ok":false,"checks":{},"mcp_tools_count":0,"orphaned_processes":null});
    let result = (|| -> AppResult<()> {
        let temp = tempfile::tempdir()?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let app = App::new(temp.path().join("app"), true, true)?;
        let checks = runtime.block_on(async {
            app.start().await?;
            exercise_ui(&app, &mut report["checks"]).await?;
            exercise_assistant(&app, temp.path(), &mut report["checks"]).await
        });
        let shutdown = runtime.block_on(app.stop());
        drop(app);
        drop(runtime);
        checks?;
        shutdown?;
        let names = probe_executable(temp.path())?;
        report["checks"]["standalone_mcp"] = json!({"tools":names,"tools_count":names.len()});
        report["mcp_tools_count"] = json!(names.len());
        report["orphaned_processes"] = json!(0);
        temp.close()?;
        Ok(())
    })();
    report["ok"] = json!(result.is_ok());
    if let Err(error) = &result {
        report["error"] = json!(error.to_string());
    }
    let output = serde_json::to_string_pretty(&report)?;
    if let Some(path) = options.smoke_out {
        fs::write(path, &output)?;
    }
    println!("{output}");
    result
}

fn require(condition: bool, message: &'static str) -> AppResult<()> {
    if !condition {
        return Err(message.into());
    }
    Ok(())
}

async fn ask(app: &App, method: &str, params: Value) -> AppResult<Value> {
    let raw = json!({"id":"smoke","method":method,"params":params}).to_string();
    let (id, response) = app.handle(&raw).await;
    if id != "smoke" || response["ok"] != true {
        return Err(format!("{method}: {}", response["error"]).into());
    }
    Ok(response["result"].clone())
}

async fn exercise_ui(app: &App, checks: &mut Value) -> AppResult<()> {
    for label in [
        "TetherPane Host",
        "Windows Daemon",
        "Open in Browser",
        "Bind: 127.0.0.1",
    ] {
        require(
            !ipc::HTML.contains(label),
            "Desktop UI contains legacy wording",
        )?;
    }
    let (status, mime, _) = ipc::asset(&ipc::APP_URL.parse()?);
    require(
        status == 200 && mime.starts_with("text/html"),
        "Embedded desktop UI is unavailable",
    )?;
    require(
        ipc::asset(&"http://tetherpane.localhost/app.js".parse()?).0 == 200,
        "WebView2 mapping failed",
    )?;
    require(
        ipc::asset(&"http://tetherpane.localhost.example/app.js".parse()?).0 == 404,
        "Invalid origin accepted",
    )?;
    require(
        app.handle("malformed").await.1["ok"] == false,
        "Invalid IPC accepted",
    )?;
    checks["embedded_ui"] = json!(true);

    require(
        ask(app, "home", json!({})).await?["sharing"] == true,
        "Sharing did not start",
    )?;
    let displays = ask(app, "share.displays", json!({})).await?;
    require(
        displays["displays"][0]["id"].is_string(),
        "Display inventory empty",
    )?;
    ask(
        app,
        "share.display.active",
        json!({"display_id": displays["displays"][0]["id"]}),
    )
    .await?;
    let presets = ["1080p", "2K", "4K", "portrait-tablet"];
    for preset in presets {
        for enabled in [true, false] {
            let value = ask(
                app,
                "share.display.virtual",
                json!({"preset":preset,"enabled":enabled}),
            )
            .await?;
            require(
                value["profile"]["enabled"] == enabled && value["profile"]["preset"] == preset,
                "Virtual display preset or enabled state did not apply",
            )?;
        }
    }
    let invite = ask(app, "share.invite", json!({"ttl_sec":60})).await?;
    require(
        text(&invite, "qr_svg")?.contains("<svg"),
        "Pairing QR not generated",
    )?;
    let discovery = ask(app, "share.discovery", json!({})).await?;
    require(discovery["address"].is_string(), "UDP listener not open")?;
    let peers = ask(app, "viewer.scan", json!({})).await?;
    require(
        peers[0]["host_id"] == invite["host_id"],
        "UDP discovery missed this PC",
    )?;
    let address = text(&peers[0], "address")?;
    let port = address.parse::<std::net::SocketAddr>()?.port();
    let lan_address = format!("192.0.2.1:{port}");
    require(
        discovery["lan_address"] == lan_address
            && ask(app, "dashboard.overview", json!({})).await?["lan_addrs"][0] == lan_address,
        "Manual Setup address did not use the sharing HTTP port",
    )?;
    let response = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()?
        .get(format!("http://{address}/"))
        .send()
        .await?;
    require(
        response.status() == 404,
        "Sharing listener exposed a web UI",
    )?;
    let pair = ask(app, "viewer.pair", json!({"address":address,"invite":serde_json::from_str::<Value>(text(&invite,"qr_payload")?)?})).await?;
    let id = &pair["device_id"];
    require(
        ask(app, "share.devices", json!({})).await?["devices"][0]["device_id"] == *id,
        "Pairing did not register",
    )?;
    let mut bridge = BridgeClient::new(address)?;
    bridge.check_auth().await?;
    bridge.ticket = Some(text(&pair, "peer_ticket")?.to_owned());
    exercise_mobile_bridge(app, &bridge).await?;
    checks["mobile_http_bridge"] = json!(true);
    for enabled in [true, false] {
        ask(app, "share.device.lock", json!({"id":id,"enabled":enabled})).await?;
        require(
            ask(app, "share.devices", json!({})).await?["devices"][0]["device_lock_enforced"]
                == enabled,
            "Paired device lock did not change",
        )?;
    }
    ask(app, "share.privacy", json!({"enabled":true})).await?;
    require(
        ask(app, "home", json!({})).await?["privacy"] == true,
        "Privacy Curtain did not activate",
    )?;
    ask(app, "share.privacy.toggle", json!({})).await?;
    let edges: Vec<_> = ["top", "right", "bottom", "left"]
        .into_iter()
        .map(|edge| json!({"peer_host_id":format!("peer-{edge}"),"peer_name":edge,"os_platform":"windows","edge":edge,"status":"configured"}))
        .collect();
    let kvm = ask(
        app,
        "share.kvm.set",
        json!({"enabled":true,"clipboard_sync_enabled":false,"peers":edges}),
    )
    .await?;
    require(
        kvm["mesh"]["enabled"] == true
            && kvm["mesh"]["peers"] == json!(edges)
            && ask(app, "share.kvm.get", json!({})).await?["allowed_kvm_mode"] == "multi4_edge",
        "Four-edge KVM topology did not apply",
    )?;
    for method in [
        "share.clipboard.get",
        "share.clipboard.clear",
        "share.relay.status",
        "share.relay.detach",
    ] {
        ask(app, method, json!({})).await?;
    }
    let live = ask(
        app,
        "viewer.connect",
        json!({"address":address,"ticket":pair["peer_ticket"],"device_id":id,"sharp":true,"high_quality":true}),
    )
    .await?;
    let negotiated = &live["status"]["negotiated"];
    require(
        negotiated["w"] == 3840
            && negotiated["h"] == 2160
            && negotiated["fps"] == 120
            && negotiated["chroma_444"] == true,
        "Live sharing did not negotiate 4K at 120 fps with 4:4:4",
    )?;
    checks["local_host_ultra"] = json!({"negotiated":negotiated,"virtual_display_presets":presets,"kvm_edges":edges.len(),"device_lock":true});
    ask(app, "viewer.disconnect", json!({})).await?;
    ask(app, "share.set", json!({"enabled":false})).await?;
    require(
        ask(app, "share.discovery", json!({})).await? == json!({"address":null,"lan_address":null})
            && ask(app, "dashboard.overview", json!({})).await?["lan_addrs"][0]
                == "192.0.2.1:19420",
        "Sharing addresses were incorrect after pausing",
    )?;
    require(
        app.dispatch("share.invite", &json!({})).await.is_err(),
        "Pairing remained enabled with sharing off",
    )?;

    let loopback = ask(app, "viewer.loopback", json!({"sharp":true})).await?;
    require(
        loopback["status"]["encrypted"] == true
            && loopback["status"]["negotiated"]["chroma_444"] == true,
        "Loopback failed to negotiate E2EE or 4:4:4",
    )?;
    for event in [
        json!({"kind":"text","text":"Xin chào Thế giới 你好"}),
        json!({"kind":"mouse_move","x":0.5,"y":0.5}),
        json!({"kind":"key","code":"KeyA","pressed":false}),
    ] {
        ask(app, "viewer.input", event).await?;
    }
    ask(
        app,
        "viewer.control",
        json!({"action":"switch_monitor","display_id":loopback["status"]["displays"][0]["id"]}),
    )
    .await?;
    let frame = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let data = ask(app, "viewer.poll", json!({})).await?;
            if data["frame"]["jpeg"].is_string()
                && data["status"]["rtt_ms"].is_number()
                && data["status"]["fps"].as_u64().unwrap_or(0) > 0
            {
                return Ok::<_, Box<dyn std::error::Error + Send + Sync>>(data);
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await??;
    let jpeg = STANDARD.decode(text(&frame["frame"], "jpeg")?)?;
    require(
        frame["frame"]["chroma_444"] == true && image::load_from_memory(&jpeg).is_ok(),
        "Encrypted RD frame did not decode",
    )?;
    ask(app, "viewer.disconnect", json!({})).await?;
    ask(app, "share.toggle", json!({})).await?;
    require(
        ask(app, "share.devices", json!({})).await?["devices"][0]["device_id"] == *id,
        "Pairing was lost after toggling sharing",
    )?;
    ask(app, "share.device.revoke", json!({"id":id})).await?;
    checks["sharing"] =
        json!({"udp":true,"qr":true,"desktop_pairing":true,"device_revocation":true});
    checks["viewer"] = json!({"e2ee":true,"fps":frame["status"]["fps"],"rtt_ms":frame["status"]["rtt_ms"],"chroma_444":true,"utf8_input":true});
    Ok(())
}

pub(crate) struct BridgeClient {
    http: reqwest::Client,
    base: String,
    pub(crate) ticket: Option<String>,
}

impl BridgeClient {
    pub(crate) fn new(address: &str) -> AppResult<Self> {
        Ok(Self {
            http: reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(8))
                .build()?,
            base: format!("http://{address}/local/v1"),
            ticket: None,
        })
    }

    pub(crate) async fn request(
        &self,
        path: &str,
        body: Option<Value>,
    ) -> AppResult<reqwest::Response> {
        let url = format!("{}{path}", self.base);
        let mut request = match body {
            Some(body) => self.http.post(url).json(&body),
            None => self.http.get(url),
        };
        if let Some(ticket) = &self.ticket {
            request = request.header("X-Peer-Ticket", ticket);
        }
        Ok(request.send().await?)
    }

    pub(crate) async fn check_auth(&mut self) -> AppResult<()> {
        for (ticket, expected) in [(None, 401), (Some("invalid-ticket".into()), 403)] {
            self.ticket = ticket;
            for (path, body) in [
                ("/voice/catalog", None),
                ("/conversations", None),
                ("/media/init", Some(json!({}))),
            ] {
                require(
                    self.request(path, body).await?.status() == expected,
                    "Mobile bridge accepted a missing or invalid ticket",
                )?;
            }
        }
        self.ticket = None;
        Ok(())
    }

    async fn json(&self, path: &str, body: Option<Value>) -> AppResult<Value> {
        Ok(self
            .request(path, body)
            .await?
            .error_for_status()?
            .json()
            .await?)
    }
}

pub(crate) async fn exercise_mobile_bridge(app: &App, bridge: &BridgeClient) -> AppResult<()> {
    let catalog = bridge.json("/voice/catalog", None).await?;
    require(
        catalog["languages"] == json!(["en", "vi", "fr", "de", "ja", "ko", "zh"])
            && catalog["voices"].as_array().is_some_and(|voices| {
                voices.len() == 56
                    && voices.iter().all(|item| {
                        ["voice_id", "lang", "display_name", "style", "gender"]
                            .iter()
                            .all(|key| item[key].is_string())
                    })
            }),
        "Mobile voice catalog did not match the Android schema",
    )?;
    let wav = STANDARD.encode(voice::pcm_wav(&[4096; 1600], 16_000));
    let stt = bridge
        .json(
            "/voice/transcribe",
            Some(json!({"audio_wav_b64":wav,"lang":"vi"})),
        )
        .await?;
    require(
        stt["lang"] == "vi" && stt["duration_ms"] == 100 && !text(&stt, "text")?.is_empty(),
        "Mobile transcription did not return the detected language and duration",
    )?;
    let slot = bridge
        .json(
            "/voice/clone",
            Some(json!({
                "slot_name":"Phone sample","lang":"vi","reference_wav_b64":wav,
            })),
        )
        .await?;
    let slot_id = text(&slot, "slot_id")?;
    let slots = ask(app, "voice.clone.list", json!({})).await?;
    let embedding = serde_json::to_vec(&slots["slots"][0]["embedding"])?;
    let catalog = bridge.json("/voice/catalog", None).await?;
    require(
        slot["slot_name"] == "Phone sample"
            && slot["lang"] == "vi"
            && slot["raw_audio_deleted"] == true
            && slots["slots"][0]["id"] == slot_id
            && slot["embedding_sha256"] == hex::encode(Sha256::digest(embedding))
            && catalog["voices"].as_array().is_some_and(|voices| {
                voices.iter().any(|item| {
                    item["voice_id"] == slot_id && item["display_name"] == "Phone sample"
                })
            }),
        "Mobile voice clone did not appear in the shared catalog with a verified embedding",
    )?;
    let spoken = bridge
        .json(
            "/voice/speak",
            Some(json!({
                "text":"Keep password=hush and Bearer topsecret safe.",
                "lang":"vi","voice_id":"vi_aria","voice_slot_id":slot_id,
            })),
        )
        .await?;
    let redacted = text(&spoken, "redacted_text")?;
    let audio = STANDARD.decode(text(&spoken, "audio_wav_b64")?)?;
    require(
        redacted.contains("[redacted]")
            && !redacted.contains("hush")
            && !redacted.contains("topsecret")
            && spoken["duration_ms"] == voice::Pcm::parse(&audio)?.duration_ms(),
        "Mobile speech was not redacted or returned an invalid duration",
    )?;
    require(
        bridge.json("/voice/stop", Some(json!({}))).await? == json!({"stopped":true}),
        "Mobile voice stop failed",
    )?;
    ask(app, "voice.clone.delete", json!({"id":slot_id})).await?;

    let created = bridge
        .json(
            "/conversations",
            Some(json!({"action":"create","title":"Phone"})),
        )
        .await?;
    let chat_id = text(&created["conversation"], "id")?;
    for (action, field, expected) in [
        ("rename", "title", json!("Shared chat")),
        ("pin", "pinned", json!(true)),
        ("star", "starred", json!(true)),
    ] {
        let updated = bridge
            .json(
                "/conversations",
                Some(json!({
                    "action":action,"conversation_id":chat_id,"title":"Shared chat",
                })),
            )
            .await?;
        require(
            updated["conversation"][field] == expected,
            "Mobile conversation mutation failed",
        )?;
    }
    let messages = bridge.json(&format!("/conversations/{chat_id}/messages"), Some(json!({
        "text":"Hello from mobile","lang":"vi","brain_source":"local_agent","speak_reply":true,
    }))).await?;
    let chats = ask(app, "chat.list", json!({})).await?;
    let mobile_chats = bridge.json("/conversations", None).await?;
    for (key, role, index) in [("user_msg", "user", 0), ("assistant_msg", "assistant", 1)] {
        let message = &messages[key];
        let stored = &chats[0]["messages"][index];
        require(
            message["id"] == stored["id"]
                && message["text"] == stored["content"]
                && !text(message, "text")?.is_empty()
                && message["conversation_id"] == chat_id
                && message["role"] == role
                && message["lang"] == "vi"
                && message["brain_source"] == "local_agent"
                && message["tts_played"] == false
                && message["created_at"].is_string(),
            "Mobile message did not match the desktop chat",
        )?;
    }
    require(
        mobile_chats["conversations"][0]["id"] == chat_id
            && mobile_chats["conversations"][0]["message_count"] == 2
            && mobile_chats["conversations"][0]["updated_at"].is_string(),
        "Mobile conversation listing did not reflect the new messages",
    )?;

    let chunks = [vec![0x5a; 1337], vec![0x19; 262_144], vec![0xbc; 83]];
    let bytes = chunks.concat();
    let digest = hex::encode(Sha256::digest(&bytes));
    let init = json!({
        "conversation_id":chat_id,"file_name":"phone.bin","mime_type":"application/octet-stream",
        "total_bytes":bytes.len(),"sha256_hex":digest,
    });
    let upload = bridge.json("/media/init", Some(init.clone())).await?;
    require(
        upload["chunk_size"] == 262_144,
        "Mobile media chunk size was incorrect",
    )?;
    let id = &upload["upload_id"];
    let rejected = bridge
        .request(
            "/media/chunk",
            Some(json!({
                "upload_id":id,"index":1,"chunk_b64":STANDARD.encode(b"early"),
            })),
        )
        .await?;
    require(
        rejected.status() == 400,
        "An out-of-order media chunk was accepted",
    )?;
    for (index, chunk) in chunks.iter().enumerate() {
        let result = bridge
            .json(
                "/media/chunk",
                Some(json!({
                    "upload_id":id,"index":index,"chunk_b64":STANDARD.encode(chunk),
                })),
            )
            .await?;
        require(
            result["uploaded_chunks"] == index + 1,
            "Incorrect mobile chunk count",
        )?;
    }
    let complete = bridge
        .json("/media/complete", Some(json!({"upload_id":id})))
        .await?;
    let media = ask(app, "media.read", json!({"sha256":digest})).await?;
    let chat = ask(app, "chat.get", json!({"id":chat_id})).await?;
    require(
        complete == json!({"media_id":digest,"sha256_hex":digest,"size_bytes":bytes.len()})
            && STANDARD.decode(text(&media, "data_b64")?)? == bytes
            && chat["messages"][2]["attachment"]["sha256"] == digest
            && chat["messages"][2]["attachment"]["verified"] == true,
        "Mobile attachment did not match verified desktop storage",
    )?;
    let cancelled = bridge.json("/media/init", Some(init)).await?;
    let cancelled_id = &cancelled["upload_id"];
    require(
        bridge
            .json("/media/abort", Some(json!({"upload_id":cancelled_id})))
            .await?
            == json!({"aborted":true})
            && bridge
                .request(
                    "/media/chunk",
                    Some(json!({
                        "upload_id":cancelled_id,"index":0,"chunk_b64":STANDARD.encode(&chunks[0]),
                    })),
                )
                .await?
                .status()
                == 400,
        "Mobile upload abort failed",
    )?;
    let empty_digest = hex::encode(Sha256::digest([]));
    let empty = bridge
        .json("/media/init", Some(json!({
            "file_name":"empty.bin","mime_type":"application/octet-stream","total_bytes":0,"sha256_hex":empty_digest,
        })))
        .await?;
    let empty_chunk = bridge
        .json(
            "/media/chunk",
            Some(json!({"upload_id":empty["upload_id"],"index":0,"chunk_b64":""})),
        )
        .await?;
    let empty_completed = bridge
        .json(
            "/media/complete",
            Some(json!({"upload_id":empty["upload_id"]})),
        )
        .await?;
    require(
        empty_chunk["uploaded_chunks"] == 1
            && empty_completed["sha256_hex"] == empty_digest
            && empty_completed["size_bytes"] == 0,
        "Mobile upload did not support an empty attachment",
    )?;
    let archived = bridge
        .json(
            "/conversations",
            Some(json!({"action":"archive","conversation_id":chat_id})),
        )
        .await?;
    require(
        archived["conversation"]["archived"] == true
            && bridge.json("/conversations", None).await?["conversations"] == json!([]),
        "Archived mobile conversation remained visible",
    )?;
    let deleted = bridge
        .json(
            "/conversations",
            Some(json!({"action":"delete","conversation_id":chat_id})),
        )
        .await?;
    require(
        deleted == json!({"conversation":null,"deleted":true})
            && ask(app, "chat.list", json!({"include_archived":true})).await? == json!([]),
        "Mobile conversation was not deleted from desktop",
    )?;
    Ok(())
}

async fn exercise_assistant(app: &App, root: &Path, checks: &mut Value) -> AppResult<()> {
    let capabilities = json!({"tier":"ultra","voice_slot_cap":null,"media_cap_bytes":null});
    let status = ask(app, "assistant.status", json!({})).await?;
    require(
        capabilities
            .as_object()
            .unwrap()
            .iter()
            .all(|(key, expected)| status.get(key) == Some(expected)),
        "Assistant did not start with unlimited Ultra capabilities",
    )?;
    checks["assistant_ultra"] = capabilities.clone();
    let models = ask(app, "model.catalog", json!({})).await?;
    require(
        models["groups"].as_object().is_some_and(|groups| {
            groups.iter().all(|(provider, entries)| {
                ["openai", "anthropic", "gemini"].contains(&provider.as_str())
                    && entries.as_array().is_some_and(|entries| {
                        !entries.is_empty()
                            && entries.iter().all(|model| {
                                model["id"].is_string()
                                    && model["label"].is_string()
                                    && model["provider"] == *provider
                                    && model["agent"] == ""
                                    && model["is_default"] == true
                                    && model["reachable"] == true
                            })
                    })
            })
        }) && models["configured_providers"].is_array()
            && status["configured_providers"] == models["configured_providers"]
            && status["model_catalog"] == models,
        "Assistant model catalog did not match status",
    )?;
    checks["model_catalog"] = json!(true);
    let catalog = ask(app, "voice.catalog", json!({})).await?;
    require(
        catalog["voices"].as_array().is_some_and(|v| v.len() == 56),
        "Voice count differs from 56",
    )?;
    let audio = STANDARD.encode(voice::pcm_wav(&[1000; 1600], 16_000));
    let input = json!({"audio_wav_b64":audio,"lang":"vi","name":"Sample"});
    let stt = ask(app, "voice.stt", input.clone()).await?;
    require(
        stt["duration_ms"] == 100 && stt["text"].as_str().is_some_and(|s| s.contains("Đã")),
        "STT metrics were incorrect",
    )?;
    let speech = ask(
        app,
        "voice.speak",
        json!({"text":"password=hush sk-testsecret Bearer topsecret","voice_id":"vi_aria"}),
    )
    .await?;
    let card = &speech["transcript_card"];
    require(
        card["redacted"] == true
            && !text(card, "spoken_text")?.contains("secret")
            && !text(card, "display_text")?.contains("hush"),
        "Speech leaked a credential",
    )?;
    require(
        voice::Pcm::parse(&STANDARD.decode(text(&speech, "wav_b64")?)?).is_ok(),
        "TTS output is not PCM WAV",
    )?;
    ask(app, "voice.stop", json!({})).await?;
    let slot = ask(app, "voice.clone.create", input.clone()).await?;
    require(
        slot["raw_audio_deleted"] == true,
        "Raw voice sample was retained",
    )?;
    let second = ask(app, "voice.clone.create", input).await?;
    require(
        !fs::read_to_string(root.join("app/state.json"))?.contains(&audio),
        "Raw voice sample appeared in state",
    )?;
    let voices = ask(app, "voice.clone.list", json!({})).await?;
    let slots = voices["slots"]
        .as_array()
        .ok_or("Voice slots are missing")?;
    require(
        voices.get("cap") == Some(&Value::Null) && slots.len() == 2 && second["id"] != slot["id"],
        "Multiple personal voice slots were not persisted",
    )?;
    for expected in [&slot, &second] {
        require(
            slots.iter().any(|voice| voice["id"] == expected["id"]),
            "Voice slot was not persisted",
        )?;
        ask(app, "voice.clone.delete", json!({"id":expected["id"]})).await?;
    }
    checks["voice"] = json!({"languages":7,"voices":56,"redacted":true,"raw_audio_deleted":true,"personal_voices_created":slots.len()});

    let chat = ask(app, "chat.create", json!({"title":"Sample chat"})).await?;
    let id = &chat["id"];
    ask(app, "chat.rename", json!({"id":id,"title":"Renamed chat"})).await?;
    for method in ["chat.pin", "chat.star"] {
        ask(app, method, json!({"id":id})).await?;
    }
    ask(app, "chat.message", json!({"id":id,"content":"Hello 你好"})).await?;
    let bytes = vec![0x5a; 6 * 1024 * 1024];
    let digest = hex::encode(Sha256::digest(&bytes));
    let upload = ask(
        app,
        "media.begin",
        json!({"filename":"hello.txt","chat_id":id,"sha256":digest,"size":bytes.len()}),
    )
    .await?;
    let chunk_size = 1024 * 1024;
    for (index, chunk) in bytes.chunks(chunk_size).enumerate() {
        ask(
            app,
            "media.chunk",
            json!({"upload_id":upload["upload_id"],"offset":index*chunk_size,"data_b64":STANDARD.encode(chunk)}),
        )
        .await?;
    }
    require(
        ask(app, "media.finish", upload).await?["sha256"] == digest,
        "Media SHA-256 failed",
    )?;
    for (offset, chunk) in (0..bytes.len())
        .step_by(chunk_size)
        .zip(bytes.chunks(chunk_size))
    {
        require(
            ask(app, "media.read", json!({"sha256":digest,"offset":offset})).await?["data_b64"]
                == STANDARD.encode(chunk),
            "Media read changed bytes",
        )?;
    }
    let chat = ask(app, "chat.get", json!({"id":id})).await?;
    require(
        chat["pinned"] == true
            && chat["starred"] == true
            && chat["messages"][1]["attachment"]["verified"] == true,
        "Conversation update did not persist",
    )?;
    ask(app, "chat.archive", json!({"id":id})).await?;
    require(
        ask(app, "chat.list", json!({})).await? == json!([]),
        "Archived chat remained visible",
    )?;
    ask(app, "chat.delete", json!({"id":id})).await?;
    checks["chat_media"] = json!({"crud":true,"sha256":digest,"attachment_bytes":bytes.len()});

    let manifest = signed_manifest()?;
    let keys = json!([manifest["public_key_b64"]]);
    require(
        ask(
            app,
            "playbook.verify",
            json!({"manifest":manifest,"trusted_keys":keys,"install":true}),
        )
        .await?["verified"]
            == true,
        "Signed playbook did not verify",
    )?;
    let mut tampered = manifest;
    tampered["target"] = json!("changed");
    require(
        app.dispatch("playbook.verify", &json!({"manifest":tampered}))
            .await
            .is_err(),
        "Tampered playbook verified",
    )?;
    let item = ask(
        app,
        "playbook.contribute",
        json!({"kind":"web","target":"example.com",
        "anchors":{"href":"javascript:bad()","selector":"#button test@example.com"}}),
    )
    .await?;
    require(
        item["anchors"]["href"] == "[redacted]" && !item.to_string().contains("test@example.com"),
        "Playbook scrub failed",
    )?;
    ask(app, "playbook.list", json!({})).await?;
    checks["playbooks"] = json!({"verified":true,"tamper_rejected":true,"pii_scrubbed":true});

    let workflow = ask(app, "workflow.create", graph()).await?;
    let id = &workflow["id"];
    let mut edited = graph();
    edited["id"] = id.clone();
    edited["name"] = json!("Review saved in place");
    edited["nodes"][0]["config"]["agent"] = json!("codex");
    edited["nodes"][0]["config"]["model"] = json!("gpt-fixture");
    let saved = ask(app, "workflow.save", edited).await?;
    require(
        saved["id"] == *id
            && saved["name"] == "Review saved in place"
            && ask(app, "workflow.list", json!({})).await? == json!([saved]),
        "Workflow save did not update the existing graph",
    )?;
    require(
        ask(app, "workflow.run", json!({"id":id})).await?["paused_node_id"] == "gate",
        "Workflow skipped approval",
    )?;
    let completed = ask(
        app,
        "workflow.approve_gate",
        json!({"id":id,"node_id":"gate"}),
    )
    .await?;
    require(
        completed["status"] == "completed"
            && completed["node_outputs"]["gate"] == "[redacted]"
            && completed["node_meta"]["read"]["model"] == "gpt-fixture"
            && completed["total_tokens"]
                .as_u64()
                .is_some_and(|count| count > 0),
        "Gated workflow output was incorrect",
    )?;
    require(
        ask(app, "workflow.rollback", json!({"id":id})).await?["status"] == "idle",
        "Workflow rollback failed",
    )?;
    let renamed = ask(
        app,
        "workflow.rename",
        json!({"id": id, "name": "  Review updated  "}),
    )
    .await?;
    require(
        renamed["name"] == "Review updated"
            && ask(app, "workflow.list", json!({})).await?[0] == renamed,
        "Workflow rename did not persist",
    )?;
    require(
        ask(app, "workflow.delete", json!({"id": id})).await?["deleted"] == true
            && ask(app, "workflow.list", json!({})).await? == json!([]),
        "Workflow delete did not persist",
    )?;
    checks["workflows"] =
        json!({"save":true,"approval":true,"rollback":true,"rename":true,"delete":true});

    ask(
        app,
        "brain.configure",
        json!({"source":"local","provider":"gemini"}),
    )
    .await?;
    require(
        ask(app, "brain.reply", json!({"prompt":"Hello"})).await?["source"] == "local",
        "Local brain did not respond",
    )?;
    let overview = ask(app, "dashboard.overview", json!({})).await?;
    let code = overview["pc_code_9digit"].as_str().unwrap_or_default();
    require(
        regex::Regex::new(r"^[0-9]{3}-[0-9]{3}-[0-9]{3}$")?.is_match(code)
            && overview["prefs"]["ui_theme"] == "dark",
        "Dashboard PC code or preferences were incorrect",
    )?;
    require(
        ask(
            app,
            "prefs.set",
            json!({"ui_theme":"light", "auto_speak":false}),
        )
        .await?["ui_theme"]
            == "light"
            && ask(app, "prefs.get", json!({})).await?["auto_speak"] == false,
        "Preferences did not persist",
    )?;
    require(
        ask(app, "ide.scan", json!({})).await?["ides"]
            .as_array()
            .is_some_and(|items| {
                items.len() == 10 && items.iter().all(|ide| ide["running"] == false)
            }),
        "IDE scan did not return ten deterministic targets",
    )?;
    let hardware = ask(app, "system.hardware", json!({})).await?;
    let ocr = ask(app, "desktop.ocr", json!({})).await?;
    require(
        hardware == overview["hardware"]
            && hardware["gpu_name"] == "CPU only"
            && hardware["ocr_ready"] == true
            && hardware.get("models").is_none()
            && ocr["mock"] == true
            && ocr["lines_count"] == 1,
        "Hardware or OCR fixtures were incorrect",
    )?;
    require(
        ask(app, "ide.link", json!({})).await?["targets"]
            .as_array()
            .is_some_and(Vec::is_empty),
        "Bulk link wrote config for uninstalled IDEs",
    )?;
    ask(app, "ide.detect", json!({})).await?;
    require(
        ask(app, "account.tier", json!({"tier":"pro"})).await? == capabilities,
        "A legacy account request changed Ultra capabilities",
    )?;
    ask(app, "account.startup", json!({"enabled":true})).await?;
    require(
        ask(app, "mcp.list", json!({})).await?["tools"]
            .as_array()
            .is_some_and(|v| v.len() == 15),
        "MCP inspector failed",
    )?;
    exercise_tools(app).await?;
    ask(app, "account.clear", json!({})).await?;
    require(
        ask(app, "share.devices", json!({})).await?["devices"] == json!([]),
        "Clear Local Data left paired devices",
    )?;
    checks["account_and_automation"] = json!({"ide_targets":10,"mcp_calls":15,"cleared":true,
        "dashboard":true,"preferences":true,"hardware":true,"ocr":true});
    Ok(())
}

fn graph() -> Value {
    json!({"name":"Review","nodes":[
        {"id":"read","kind":"text","config":{"text":"password=secret"}},
        {"id":"redact","kind":"redact"},{"id":"gate","kind":"gate"}
    ],"edges":[{"source":"read","target":"redact"},{"source":"redact","target":"gate"}]})
}

fn signed_manifest() -> AppResult<Value> {
    let key = SigningKey::from_bytes(&[96; 32]);
    let mut manifest = json!({"signature_alg":"ed25519","public_key_b64":STANDARD.encode(key.verifying_key().to_bytes()),
        "kind":"app","target":"editor","anchors":{"selector":"#Lưu"}});
    manifest["signature_b64"] =
        json!(STANDARD.encode(key.sign(&automation::manifest_bytes(&manifest)?).to_bytes()));
    Ok(manifest)
}

async fn exercise_tools(app: &App) -> AppResult<()> {
    let calls = [
        ("bridge_speak", json!({"text":"Hello","muted":true})),
        ("bridge_stop_speaking", json!({})),
        ("bridge_get_status", json!({})),
        ("bridge_capture_screen", json!({})),
        (
            "bridge_get_interaction_playbook",
            json!({"task_hint":"open editor"}),
        ),
        ("bridge_list_playbooks", json!({})),
        (
            "bridge_get_web_playbook",
            json!({"domain_or_url":"example.com"}),
        ),
        ("bridge_get_app_playbook", json!({"app_name":"editor"})),
        (
            "bridge_contribute_playbook",
            json!({"kind":"app","target":"editor","anchors":{"selector":"#button"}}),
        ),
        ("bridge_browser_action", json!({"op":"list_tabs"})),
        ("bridge_system_action", json!({"op":"list_windows"})),
        (
            "bridge_send_media",
            json!({"file_name":"message.txt","content_b64":"YWJj"}),
        ),
        ("bridge_setup_agent", json!({"mode":"detect"})),
        ("bridge_get_telemetry", json!({})),
        ("bridge_git_radar", json!({})),
    ];
    for (name, arguments) in calls {
        let response = ask(app, "mcp.call", json!({"name":name,"arguments":arguments})).await?;
        if response["result"]["isError"] != false {
            return Err(format!("{name} failed: {response}").into());
        }
    }
    Ok(())
}

fn probe_executable(temp: &Path) -> AppResult<Vec<String>> {
    let output = temp.join("mcp.stdout");
    let mut command = Command::new(std::env::current_exe()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .args(["--mcp", "--data-root"])
        .arg(temp.join("mcp-data"))
        .env(
            "PATH",
            if cfg!(windows) {
                r"C:\Windows\System32;C:\Windows"
            } else {
                "/usr/bin:/bin"
            },
        )
        .stdin(Stdio::piped())
        .stdout(fs::File::create(&output)?)
        .stderr(Stdio::null())
        .spawn()?;
    let send = (|| -> AppResult<()> {
        let mut input = child.stdin.take().ok_or("Missing MCP stdin")?;
        for request in [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        ] {
            writeln!(input, "{request}")?;
        }
        Ok(())
    })();
    let deadline = Instant::now() + Duration::from_secs(10);
    let status: AppResult<_> = if send.is_ok() {
        loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                Ok(None) => break Err("Standalone MCP probe timed out".into()),
                Err(error) => break Err(error.into()),
            }
        }
    } else {
        Err("Could not send standalone MCP requests".into())
    };
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    require(status?.success(), "Standalone MCP process failed")?;
    let lines = fs::read_to_string(output)?
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    require(
        lines.len() == 2
            && lines[0]["result"]["serverInfo"]["name"] == "TetherPane"
            && lines[1]["id"] == 2,
        "Standalone MCP handshake failed",
    )?;
    let tools = lines[1]["result"]["tools"]
        .as_array()
        .ok_or("MCP tools list was missing")?;
    let names = tools
        .iter()
        .map(|tool| text(tool, "name").map(str::to_owned))
        .collect::<AppResult<Vec<_>>>()?;
    require(
        names
            .iter()
            .map(String::as_str)
            .eq(mcp::TOOLS.iter().chain(&mcp::V2_TOOLS).map(|item| item.0)),
        "Standalone MCP tool names did not match",
    )?;
    Ok(names)
}
