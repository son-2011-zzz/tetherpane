use std::{collections::BTreeSet, io::Cursor};

use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::{json, Value};

use crate::{
    assistant::Assistant,
    automation, desktop,
    ipc::{self, App},
    mcp, voice, AppResult,
};

#[test]
fn embedded_assets_and_exact_origin() -> AppResult<()> {
    for url in ["tetherpane://localhost/", "http://tetherpane.localhost/"] {
        let (code, mime, body) = ipc::asset(&url.parse()?);
        assert_eq!((code, mime), (200, "text/html; charset=utf-8"));
        assert_eq!(body, ipc::HTML.as_bytes());
        for (path, mime) in [
            ("app.css", "text/css"),
            ("app.js", "text/javascript"),
            ("mark.svg", "image/svg+xml"),
            ("manifest.json", "application/json"),
        ] {
            let (code, content_type, body) = ipc::asset(&format!("{url}{path}").parse()?);
            assert_eq!(code, 200);
            assert!(content_type.starts_with(mime));
            assert!(!body.is_empty());
        }
    }
    for url in [
        "http://127.0.0.1:19420/",
        "https://tetherpane.localhost/",
        "http://tetherpane.localhost.example/",
        "http://tetherpane.localhost:80/",
        "tetherpane://remote/",
        "tetherpane://localhost/missing",
    ] {
        assert_eq!(ipc::asset(&url.parse()?).0, 404);
    }
    for title in [
        "Home",
        "Remote Control",
        "This PC &amp; Displays",
        "Voice &amp; Chat",
        "AI Tools &amp; Automation",
        "Account &amp; Settings",
    ] {
        assert!(ipc::HTML.contains(title));
    }
    Ok(())
}

#[tokio::test]
async fn ipc_returns_id_and_error() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let app = App::new(temp.path().to_owned(), true, true)?;
    let id = "\"><script>bad();</script>\u{2028}";
    let (reply_id, result) = app
        .handle(&json!({"id":id,"method":"voice.catalog"}).to_string())
        .await;
    assert_eq!(id, reply_id);
    assert_eq!(result["result"]["voices"].as_array().unwrap().len(), 56);
    let (reply_id, result) = app
        .handle(
            &json!({"id":"x","method":"viewer.input","params":{"kind":"text","text":"こんにちは"}})
                .to_string(),
        )
        .await;
    assert_eq!(reply_id, "x");
    assert_eq!(result["ok"], false);
    assert_eq!(
        app.handle(r#"{"id":25,"method":"home"}"#).await.1["ok"],
        false
    );
    Ok(())
}

#[test]
fn wav_validation_and_deterministic_language_metrics() -> AppResult<()> {
    let wav = voice::pcm_wav(&[8192; 800], 8000);
    let pcm = voice::Pcm::parse(&wav)?;
    assert_eq!(pcm.duration_ms(), 100);
    assert_eq!(pcm.rms(), 0.25);
    assert_eq!(pcm.embedding(), voice::Pcm::parse(&wav)?.embedding());
    assert!(voice::Pcm::parse(&wav[..wav.len() - 1]).is_err());
    let mut invalid = wav.clone();
    invalid[20] = 3;
    assert!(voice::Pcm::parse(&invalid).is_err());
    for (lang, _, _, phrase) in voice::LANGUAGES {
        let params = json!({"audio_wav_b64":STANDARD.encode(&wav),"lang":lang});
        assert_eq!(
            voice::transcribe(&params)?["text"],
            format!("{phrase} (100ms)")
        );
    }
    let silent = voice::pcm_wav(&[0; 800], 8000);
    assert_eq!(
        voice::transcribe(&json!({"audio_wav_b64":STANDARD.encode(silent)}))?["text"],
        ""
    );
    Ok(())
}

#[test]
fn synthesis_never_uses_unredacted_credentials() -> AppResult<()> {
    let text = r#"password="a b" sk-abc123 Bearer abcdefghijkl github_pat_123456789
-----BEGIN OPENSSH PRIVATE KEY-----
contents
-----END OPENSSH PRIVATE KEY-----"#;
    let first = voice::speak(&json!({"text":text,"voice_id":"ja_noah"}), true, None)?;
    let spoken = first["transcript_card"]["spoken_text"].as_str().unwrap();
    for secret in ["a b", "abc123", "abcdefghijkl", "123456789", "contents"] {
        assert!(!spoken.contains(secret));
    }
    assert_eq!(first["transcript_card"]["display_text"], spoken);
    assert_eq!(first["transcript_card"]["redacted"], true);
    let second = voice::speak(&json!({"text":spoken,"voice_id":"ja_noah"}), true, None)?;
    assert_eq!(first["wav_b64"], second["wav_b64"]);
    Ok(())
}

#[tokio::test]
async fn clone_and_chat_state_is_shared_across_engine_instances() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let gui = Assistant::open(temp.path().to_owned(), true)?;
    let mcp = Assistant::open(temp.path().to_owned(), true)?;
    let pcm = voice::pcm_wav(&[200; 800], 8000);
    let input = json!({"name":"Example","audio_wav_b64":STANDARD.encode(&pcm)});
    let cloned = gui.dispatch("voice.clone.create", &input).await?;
    assert_eq!(cloned["raw_audio_deleted"], true);
    assert!(mcp.dispatch("voice.clone.create", &input).await.is_err());
    assert!(!std::fs::read_to_string(temp.path().join("state.json"))?
        .contains(input["audio_wav_b64"].as_str().unwrap()));
    for (tier, cap) in [
        ("free", Some(1)),
        ("pro", Some(2)),
        ("premium", Some(5)),
        ("ultra", None),
    ] {
        assert_eq!(
            gui.dispatch("account.tier", &json!({"tier":tier})).await?["voice_slot_cap"],
            json!(cap)
        );
    }
    let chat = mcp.dispatch("chat.create", &json!({"title":"One"})).await?;
    let updated = gui
        .dispatch("chat.rename", &json!({"id":chat["id"],"title":"Two"}))
        .await?;
    assert_eq!(
        mcp.dispatch("chat.get", &json!({"id":chat["id"]})).await?,
        updated
    );
    Ok(())
}

#[tokio::test]
async fn media_rejects_wrong_size_digest_and_offset() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let assistant = Assistant::open(temp.path().to_owned(), true)?;
    let hash = "0".repeat(64);
    assert!(assistant
        .dispatch(
            "media.begin",
            &json!({"filename":"a","sha256":hash,"size":5*1024*1024+1})
        )
        .await
        .is_err());
    let info = assistant
        .dispatch(
            "media.begin",
            &json!({"filename":"../a","sha256":hash,"size":2}),
        )
        .await?;
    assert!(assistant.dispatch("media.finish", &info).await.is_err());
    assert!(assistant
        .dispatch(
            "media.chunk",
            &json!({"upload_id":info["upload_id"],"offset":1,"data_b64":"YQ=="})
        )
        .await
        .is_err());
    assistant
        .dispatch(
            "media.chunk",
            &json!({"upload_id":info["upload_id"],"offset":0,"data_b64":"YWI="}),
        )
        .await?;
    assert!(assistant.dispatch("media.finish", &info).await.is_err());
    assert!(!temp.path().join("media").exists());
    Ok(())
}

#[test]
fn ed25519_rfc8032_vector_and_canonical_manifest() -> AppResult<()> {
    let public: [u8; 32] =
        hex::decode("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")?
            .try_into()
            .map_err(|_| "invalid test vector")?;
    let signature = Signature::from_slice(&hex::decode(concat!(
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155",
        "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    ))?)?;
    assert!(VerifyingKey::from_bytes(&public)?
        .verify_strict(b"", &signature)
        .is_ok());
    assert_eq!(
        automation::manifest_bytes(
            &json!({"z":"世界😀","a":{"b":7},"signature_b64":"ignored","verified":true})
        )?,
        br#"{"a":{"b":7},"z":"\u4e16\u754c\ud83d\ude00"}"#
    );
    assert!(automation::verify_manifest(&json!({"signature_alg":"ed25519"}), None).is_err());
    let clean = automation::scrub(
        &json!({"email":"test@example.org","phone":"+84 222 123 456", "value":"unstructured",
        "id":"bcd81721-d53b-4847-88f1-71bad57f6df7","uri":"file://C:/private.txt","token":"sensitive"}),
    );
    assert_eq!(
        clean,
        json!({"email":"[redacted]","phone":"[redacted]", "id":"[redacted]","uri":"[redacted]"})
    );
    Ok(())
}

#[test]
fn dag_rejects_cycles_and_enforces_each_gate() -> AppResult<()> {
    let definition = json!({"name":"Example","nodes":[{"id":"first","kind":"gate"},{"id":"second","kind":"gate"}],
        "edges":[{"source":"first","target":"second"}]});
    let mut graph = automation::Workflow::create(&definition)?;
    graph.run()?;
    assert!(graph.approve("second").is_err());
    graph.approve("first")?;
    assert_eq!(json!(graph)["paused_node_id"], "second");
    graph.approve("second")?;
    assert_eq!(json!(graph)["status"], "completed");
    graph.rollback()?;
    assert_eq!(json!(graph)["status"], "idle");
    let mut cyclic = definition;
    cyclic["edges"]
        .as_array_mut()
        .unwrap()
        .push(json!({"source":"second","target":"first"}));
    assert!(automation::Workflow::create(&cyclic).is_err());
    Ok(())
}

#[test]
fn mcp_handles_newline_and_content_length_with_notifications() -> AppResult<()> {
    let dir = tempfile::tempdir()?;
    let assistant = Assistant::open(dir.path().to_owned(), true)?;
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}});
    let list = json!({"jsonrpc":"2.0","id":"tools","method":"tools/list"}).to_string();
    let input = format!("{init}\n{{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}}\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{list}", list.len());
    let mut bytes = Vec::new();
    mcp::serve(&assistant, Cursor::new(input), &mut bytes)?;
    let reply = String::from_utf8(bytes)?;
    let (line, framed) = reply.split_once('\n').unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(line)?["result"]["protocolVersion"],
        "2024-11-05"
    );
    let (header, body) = framed.split_once("\r\n\r\n").unwrap();
    assert_eq!(header, format!("Content-Length: {}", body.len()));
    let result: Value = serde_json::from_str(body)?;
    let names: BTreeSet<_> = result["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 13);
    assert!(names.iter().all(|name| name.starts_with("bridge_")));
    Ok(())
}

#[test]
fn mock_desktop_uses_native_test_fixtures() -> AppResult<()> {
    assert_eq!(
        desktop::action(&json!({"op":"list_windows"}), true)?["windows"][0]["hwnd"],
        1
    );
    assert_eq!(
        desktop::action(&json!({"op":"uia_click"}), true)?["cursor_preserved"],
        true
    );
    let screenshot = desktop::action(&json!({"op":"capture_screen"}), true)?;
    let bytes = STANDARD.decode(screenshot["screenshot_b64"].as_str().unwrap())?;
    assert_eq!(image::load_from_memory(&bytes)?.width(), 320);
    Ok(())
}
