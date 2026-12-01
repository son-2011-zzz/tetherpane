use std::{collections::BTreeSet, fs, io::Cursor};

use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::{json, Value};
use tetherpane_protocol::{EntitlementClaims, SignedEntitlementTicket, Tier};

use crate::{
    assistant::Assistant,
    automation, desktop, host,
    ipc::{self, App},
    mcp,
    smoke::{exercise_mobile_bridge, BridgeClient},
    viewer, voice, AppResult,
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
            ("hud_palette.js", "text/javascript"),
            ("arena_radar.js", "text/javascript"),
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
    for marker in [
        "Tether",
        "app.css",
        "app.js",
        "hud_palette.js",
        "arena_radar.js",
        r#"id="lab""#,
    ] {
        assert!(ipc::HTML.contains(marker));
    }
    Ok(())
}

#[tokio::test]
async fn model_catalog_reports_configured_providers_without_exposing_keys() -> AppResult<()> {
    let dir = tempfile::tempdir()?;
    let assistant = Assistant::open(dir.path().to_owned(), true)?;
    let key = "fixture-key-should-never-appear";
    assistant
        .dispatch(
            "brain.configure",
            &json!({
                "source":"byok","provider":"openai","model":"gpt-fixture","api_key":key
            }),
        )
        .await?;
    let catalog = assistant.dispatch("model.catalog", &Value::Null).await?;
    assert_eq!(
        catalog["groups"]["openai"],
        json!([{"id":"gpt-fixture","label":"gpt-fixture","provider":"openai","agent":"",
            "is_default":true,"reachable":true}])
    );
    assert!(catalog["groups"].get("auto").is_none());
    assert!(catalog["groups"].get("local").is_none());
    assert!(catalog["configured_providers"]
        .as_array()
        .unwrap()
        .contains(&json!("openai")));
    let status = assistant.status().await?;
    assert_eq!(status["model_catalog"], catalog);
    assert_eq!(
        status["configured_providers"],
        catalog["configured_providers"]
    );
    assert!(!status.to_string().contains(key));
    assert!(!fs::read_to_string(dir.path().join("state.json"))?.contains(key));
    Ok(())
}

#[test]
fn reg_no_hardcoded_fake_models_in_empty_catalog() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let home = temp.path().join("ide-config");
    fs::create_dir(&home)?;
    let catalog = automation::discover_model_catalog(
        &home,
        true,
        &[],
        &automation::BrainConfig::default(),
        &home,
        false,
    );
    assert_eq!(catalog, json!({"groups":{},"configured_providers":[]}));
    Ok(())
}

#[tokio::test]
async fn reg_uninstalled_ide_config_files_do_not_fake_installed_or_linked() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let assistant = Assistant::open(temp.path().to_owned(), true)?;
    let home = temp.path().join("ide-config");
    let fixtures = [
        (
            "cursor",
            ".cursor/mcp.json",
            r#"{"mcpServers":{"tetherpane":{"command":"TetherPane.exe"}}}"#,
        ),
        (
            "gemini_cli",
            ".gemini/settings.json",
            r#"{"model":"fixture-model"}"#,
        ),
    ];
    for (_, relative, contents) in fixtures {
        let file = home.join(relative);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(file, contents)?;
    }
    let scan = assistant.dispatch("ide.scan", &Value::Null).await?;
    assert_eq!(
        assistant.dispatch("ide.link", &json!({})).await?["targets"],
        json!([])
    );
    for (id, relative, contents) in fixtures {
        let target = scan["targets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|target| target["id"] == id)
            .unwrap();
        for key in ["installed", "detected", "linked", "running"] {
            assert_eq!(target[key], false, "{id} {key}");
        }
        assert_eq!(target["status_badge"], "Not installed");
        assert_eq!(fs::read_to_string(home.join(relative))?, contents);
    }
    assert!(!home.join(".codex/config.toml").exists());
    Ok(())
}

#[test]
fn reg_model_id_with_slash_and_colon_validates() -> AppResult<()> {
    let mut brain = automation::BrainConfig::default();
    for model in ["token/deepseek-v4.1-flash:free", "vip/claude-haiku-5.5"] {
        brain.model = model.into();
        brain.validate()?;
    }
    brain.model = "../bad".into();
    assert!(brain.validate().is_err());
    Ok(())
}

#[cfg(windows)]
#[tokio::test]
async fn reg_real_cli_subprocess_codex_and_agy_json_parsing_and_closed_stdin() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let assistant = Assistant::open(temp.path().to_owned(), true)?;
    let home = temp.path().join("ide-config");
    let bin = home.join("bin");
    let project = temp.path().join("project folder");
    fs::create_dir_all(&bin)?;
    fs::create_dir(&project)?;
    fs::write(project.join("workflow-project.marker"), [])?;
    fs::create_dir(home.join(".codex"))?;
    fs::write(home.join(".codex/config.toml"), "model = 'test-codex'\n")?;
    fs::write(
        home.join(".codex/models_cache.json"),
        r#"{"models":[
        {"slug":"test-codex","display_name":"Codex Fixture","visibility":"hide"},
        {"slug":"internal","visibility":"hide"},
        {"slug":"visible","visibility":"list"}
    ]}"#,
    )?;
    fs::write(
        bin.join("codex.cmd"),
        r#"@echo off
setlocal
set /p "input="
if not errorlevel 1 exit /b 10
if "%~1" neq "exec" exit /b 11
if not exist workflow-project.marker exit /b 12
:args
if "%~1"=="" exit /b 13
if "%~1"=="-o" goto output
shift
goto args
:output
> "%~2" echo Codex file answer
echo {"type":"item.completed","item":{"type":"agent_message","text":"Codex event answer"}}
echo {"type":"turn.completed","usage":{"input_tokens":13,"output_tokens":7}}
"#
        .replace('\n', "\r\n"),
    )?;
    fs::write(
        bin.join("agy.cmd"),
        r#"@echo off
setlocal
set /p "input="
if not errorlevel 1 exit /b 20
if "%~1"=="models" goto models
if "%~1" neq "--output-format" exit /b 21
if "%~2" neq "json" exit /b 22
:args
if "%~1"=="" exit /b 23
if "%~1"=="-p" goto prompt
shift
goto args
:prompt
set "prompt=%~2"
if "%prompt%"=="Chat check" goto answer
if not exist workflow-project.marker exit /b 24
if "%prompt:Codex file answer=%"=="%prompt%" exit /b 25
:answer
echo {"response":"Antigravity answer","usage":{"total_tokens":31}}
exit /b 0
:models
echo Fetching available models...
echo test-agy	Antigravity Fixture
"#
        .replace('\n', "\r\n"),
    )?;
    let catalog = assistant.dispatch("model.catalog", &Value::Null).await?;
    assert_eq!(
        catalog["groups"]["codex"],
        json!([
            {"id":"test-codex","label":"Codex Fixture","provider":"codex","agent":"codex","is_default":true,"reachable":true},
            {"id":"visible","label":"visible","provider":"codex","agent":"codex","is_default":false,"reachable":true},
        ])
    );
    assert_eq!(
        catalog["groups"]["agy_cli"][0],
        json!(
            {"id":"test-agy","label":"Antigravity Fixture","provider":"antigravity","agent":"agy_cli","is_default":false,"reachable":true}
        )
    );
    let graph = assistant.dispatch("workflow.create", &json!({
        "name":"Run provider scripts",
        "nodes":[
            {"id":"first","kind":"agent","config":{"agent":"auto","model":"test-codex","prompt":"Read"}},
            {"id":"second","kind":"agent","requires_gate":true,"config":{"agent":"auto","model":"test-agy","prompt":"Summarize"}}
        ],
        "edges":[{"source":"first","target":"second"}]
    })).await?;
    let id = &graph["id"];
    let paused = assistant
        .dispatch(
            "workflow.run",
            &json!({"id":id,"project":project,"prompt":"Task"}),
        )
        .await?;
    assert_eq!(paused["node_outputs"]["first"], "Codex file answer");
    let mut first_meta = paused["node_meta"]["first"].clone();
    assert!(first_meta
        .as_object_mut()
        .unwrap()
        .remove("duration_ms")
        .unwrap()
        .is_u64());
    assert_eq!(
        first_meta,
        json!({
            "agent":"codex","model":"test-codex","provider":"codex","source":"local","tokens":20
        })
    );
    let complete = assistant
        .dispatch(
            "workflow.approve_gate",
            &json!({"id":id,"node_id":"second"}),
        )
        .await?;
    assert_eq!(complete["node_outputs"]["second"], "Antigravity answer");
    let mut second_meta = complete["node_meta"]["second"].clone();
    assert!(second_meta
        .as_object_mut()
        .unwrap()
        .remove("duration_ms")
        .unwrap()
        .is_u64());
    assert_eq!(
        second_meta,
        json!({
            "agent":"agy_cli","model":"test-agy","provider":"antigravity","source":"local","tokens":31
        })
    );
    assert_eq!(complete["total_tokens"], 51);
    let chat = assistant
        .dispatch(
            "brain.reply",
            &json!({"prompt":"Chat check","active_ide":"antigravity"}),
        )
        .await?;
    assert_eq!(chat["reply_text"], "Antigravity answer");
    assert_eq!(chat["agent"], "agy_cli");
    fs::write(home.join("workflow-project.marker"), [])?;
    for (params, agent, model, provider) in [
        (
            json!({"model":"test-codex","active_ide":"agy_cli"}),
            "codex",
            "test-codex",
            "codex",
        ),
        (
            json!({"model":"test-agy","active_ide":"codex"}),
            "agy_cli",
            "test-agy",
            "antigravity",
        ),
        (
            json!({"model":"test-agy","provider":"antigravity","active_ide":"codex"}),
            "agy_cli",
            "test-agy",
            "antigravity",
        ),
        (
            json!({"model":"test-agy","agent":"agy_cli","active_ide":"codex"}),
            "agy_cli",
            "test-agy",
            "antigravity",
        ),
    ] {
        let mut params = params;
        params["prompt"] = json!("Chat check");
        let reply = assistant.dispatch("brain.reply", &params).await?;
        assert_eq!(reply["agent"], agent);
        assert_eq!(reply["model"], model);
        assert_eq!(reply["provider"], provider);
    }
    Ok(())
}

#[test]
fn reg_agy_catalog_reuses_cache_and_invalidates_on_binary_change() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("agy-models.json");
    let bin = temp.path().join("agy.exe");
    let other = temp.path().join("other-agy.exe");
    fs::write(&bin, [])?;
    fs::write(&other, [])?;
    let original = vec![("agy-fixture".to_owned(), "Fixture model".to_owned())];
    let updated = vec![("agy-updated".to_owned(), "Updated model".to_owned())];
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let discover = || {
        calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Some(original.clone())
    };
    std::thread::scope(|scope| {
        let first = scope.spawn(|| automation::cached_agy_models(&path, &bin, false, discover));
        let second = scope.spawn(|| automation::cached_agy_models(&path, &bin, false, discover));
        assert_eq!(first.join().unwrap(), original);
        assert_eq!(second.join().unwrap(), original);
    });
    assert_eq!(calls.into_inner(), 1);
    automation::forget_agy_models(&bin);
    assert_eq!(
        automation::cached_agy_models(&path, &bin, false, || panic!("expected a disk cache hit")),
        original
    );
    assert!(automation::cached_agy_models(&path, &other, false, || None).is_empty());
    fs::OpenOptions::new()
        .write(true)
        .open(&bin)?
        .set_modified(fs::metadata(&bin)?.modified()? + std::time::Duration::from_secs(5))?;
    assert!(automation::cached_agy_models(&path, &bin, false, || None).is_empty());
    assert_eq!(
        automation::cached_agy_models(&path, &bin, false, || Some(updated.clone())),
        updated
    );
    fs::remove_file(&bin)?;
    assert!(
        automation::cached_agy_models(&path, &bin, false, || panic!("missing binary")).is_empty()
    );
    Ok(())
}

#[tokio::test]
async fn reg_claude_offline_localhost_proxy_fails_fast() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let assistant = Assistant::open(temp.path().to_owned(), true)?;
    let home = temp.path().join("ide-config");
    fs::create_dir_all(home.join("bin"))?;
    fs::write(home.join("bin/claude.exe"), [])?;
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/v1", listener.local_addr()?);
    drop(listener);
    fs::create_dir(home.join(".claude"))?;
    fs::write(home.join(".claude/settings.json"), json!({
        "model":"sonnet",
        "env":{"ANTHROPIC_BASE_URL":url, "ANTHROPIC_DEFAULT_SONNET_MODEL":"token/deepseek-v4.1-flash:free"},
    }).to_string())?;
    let scan = assistant.dispatch("ide.scan", &Value::Null).await?;
    let claude = scan["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|target| target["id"] == "claude_code")
        .unwrap();
    assert_eq!(claude["installed"], true);
    assert_eq!(claude["endpoint_reachable"], false);
    assert_eq!(claude["endpoint_url"], url);
    let catalog = assistant.dispatch("model.catalog", &Value::Null).await?;
    let aliases = catalog["groups"]["claude_code"].as_array().unwrap();
    assert!(aliases.contains(&json!({
        "id":"sonnet","label":"token/deepseek-v4.1-flash:free (sonnet)","provider":"claude_code",
        "agent":"claude_code","is_default":true,"reachable":false
    })));
    let error = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        assistant.dispatch(
            "brain.reply",
            &json!({"agent":"claude_code","prompt":"Check proxy"}),
        ),
    )
    .await?
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("Claude Code local proxy ({url}) is not running")
    );
    Ok(())
}

fn claude_target(scan: &Value) -> &Value {
    scan["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|target| target["id"] == "claude_code")
        .unwrap()
}

fn claude_entries(catalog: &Value) -> Vec<(&str, &str, bool)> {
    catalog["groups"]["claude_code"]
        .as_array()
        .unwrap()
        .iter()
        .map(|model| {
            (
                model["id"].as_str().unwrap(),
                model["label"].as_str().unwrap(),
                model["is_default"] == true,
            )
        })
        .collect()
}

#[tokio::test]
async fn reg_claude_model_settings_and_remote_endpoint_are_discovered_without_secrets(
) -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let assistant = Assistant::open(temp.path().to_owned(), true)?;
    let home = temp.path().join("ide-config");
    fs::create_dir_all(home.join("bin"))?;
    fs::write(home.join("bin/claude.exe"), [])?;
    fs::create_dir(home.join(".claude"))?;
    let settings = home.join(".claude/settings.json");
    let secret = "fixture-auth-token-must-never-appear";
    // The live host layout: a remote proxy, a token, and modelSettings without a model.
    fs::write(
        &settings,
        json!({
            "env": {
                "ANTHROPIC_BASE_URL": "https://api.xingchiapi.com",
                "ANTHROPIC_AUTH_TOKEN": secret,
                "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"
            },
            "modelSettings": {"claude-opus-5-5": {"effortLevel": "xhigh"}},
            "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "orca-agent-hook.exe"}]}]}
        })
        .to_string(),
    )?;
    let catalog = assistant.dispatch("model.catalog", &Value::Null).await?;
    assert_eq!(
        catalog["groups"]["claude_code"][0],
        json!({"id":"claude-opus-5-5","label":"claude-opus-5-5 (xhigh effort)",
            "provider":"claude_code","agent":"claude_code","is_default":false,"reachable":true})
    );
    assert_eq!(
        claude_entries(&catalog),
        [
            ("claude-opus-5-5", "claude-opus-5-5 (xhigh effort)", false),
            ("sonnet", "sonnet", false),
            ("opus", "opus", false),
            ("haiku", "haiku", false),
        ]
    );
    assert!(catalog["groups"]["claude_code"]
        .as_array()
        .unwrap()
        .iter()
        .all(|model| model["reachable"] == true));
    let scan = assistant.dispatch("ide.scan", &Value::Null).await?;
    let claude = claude_target(&scan);
    assert_eq!(claude["installed"], true);
    assert_eq!(claude["endpoint_reachable"], true);
    assert_eq!(claude["endpoint_url"], "https://api.xingchiapi.com/");
    assert!(claude["configured_model"].is_null());
    let status = assistant.status().await?;
    for output in [&catalog, &scan, &status] {
        let output = output.to_string();
        assert!(!output.contains(secret) && !output.contains("ANTHROPIC_AUTH_TOKEN"));
    }

    // ANTHROPIC_MODEL outranks the settings model, and repeated IDs are listed once.
    fs::write(
        &settings,
        json!({
            "model": "sonnet",
            "env": {
                "ANTHROPIC_BASE_URL": "https://api.xingchiapi.com",
                "ANTHROPIC_AUTH_TOKEN": secret,
                "ANTHROPIC_MODEL": "claude-opus-5-5",
                "ANTHROPIC_DEFAULT_OPUS_MODEL": "claude-opus-5-5",
                "ANTHROPIC_DEFAULT_FABLE_MODEL": "claude-fable-5-2"
            },
            "modelSettings": {"claude-opus-5-5": {"effortLevel": "xhigh"}, "claude-sonnet-5-5": {}}
        })
        .to_string(),
    )?;
    let catalog = assistant.dispatch("model.catalog", &Value::Null).await?;
    assert_eq!(
        claude_entries(&catalog),
        [
            ("claude-opus-5-5", "claude-opus-5-5 (xhigh effort)", true),
            ("sonnet", "sonnet", false),
            ("claude-sonnet-5-5", "claude-sonnet-5-5", false),
            ("opus", "claude-opus-5-5 (opus)", false),
            ("haiku", "haiku", false),
            ("fable", "claude-fable-5-2 (fable)", false),
            ("claude-fable-5-2", "claude-fable-5-2", false),
        ]
    );
    let scan = assistant.dispatch("ide.scan", &Value::Null).await?;
    assert_eq!(claude_target(&scan)["configured_model"], "claude-opus-5-5");
    assert!(!catalog.to_string().contains(secret) && !scan.to_string().contains(secret));
    Ok(())
}

#[test]
fn reg_claude_preflight_probes_only_loopback_endpoints() -> AppResult<()> {
    use std::time::{Duration, Instant};

    let open = std::net::TcpListener::bind("127.0.0.1:0")?;
    let open_port = open.local_addr()?.port();
    let closed_port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    for url in [
        format!("http://localhost:{closed_port}/v1"),
        format!("http://127.0.0.1:{closed_port}"),
        format!("http://[::1]:{closed_port}/v1"),
    ] {
        let started = Instant::now();
        let endpoint = automation::claude_endpoint(&url).unwrap();
        assert!(!endpoint.reachable, "{url} has no listener");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "{url} probe was slow"
        );
        assert_eq!(endpoint.url.trim_end_matches('/'), url);
    }
    for url in [
        format!("http://127.0.0.1:{open_port}/v1"),
        format!("http://localhost:{open_port}"),
    ] {
        assert!(
            automation::claude_endpoint(&url).unwrap().reachable,
            "{url}"
        );
    }
    // A probe of these hosts would fail or time out, so passing quickly shows none ran.
    let started = Instant::now();
    for url in [
        "https://api.xingchiapi.com",
        "http://192.0.2.1:9/v1",
        "https://proxy.invalid/v1",
    ] {
        assert!(automation::claude_endpoint(url).unwrap().reachable, "{url}");
    }
    assert!(started.elapsed() < Duration::from_millis(90));
    let endpoint = automation::claude_endpoint(
        "https://user:fixture-secret@proxy.example.com/v1?key=fixture-secret#fixture-secret",
    )
    .unwrap();
    assert_eq!(endpoint.url, "https://proxy.example.com/v1");
    assert!(automation::claude_endpoint("not a url").is_none());
    Ok(())
}

#[test]
fn reg_claude_cli_argv_environment_and_window_flags() -> AppResult<()> {
    use std::{ffi::OsStr, path::Path};

    let args = |model, dir| {
        automation::claude_args(model, dir)
            .into_iter()
            .map(|arg| arg.into_string().unwrap())
            .collect::<Vec<_>>()
    };
    let base = [
        "-p",
        "--output-format",
        "json",
        "--no-session-persistence",
        "--safe-mode",
        "--permission-mode",
        "acceptEdits",
    ];
    let project = Path::new(r"C:\work\project folder");
    let mut expected = base.to_vec();
    expected.extend([
        "--model",
        "claude-opus-5-5",
        "--add-dir",
        r"C:\work\project folder",
        "--",
    ]);
    assert_eq!(args(Some("claude-opus-5-5"), Some(project)), expected);
    let mut expected = base.to_vec();
    expected.push("--");
    assert_eq!(args(None, None), expected);

    let root = tempfile::tempdir()?;
    let command = automation::agent_command(Path::new("claude.exe"), root.path());
    let command = command.as_std();
    let removed: Vec<_> = command
        .get_envs()
        .filter(|(_, value)| value.is_none())
        .map(|(key, _)| key)
        .collect();
    for name in ["CLAUDECODE", "ORCA_TERMINAL_HANDLE"] {
        assert!(
            removed.contains(&OsStr::new(name)),
            "{name} reached the CLI"
        );
    }
    assert_eq!(command.get_current_dir(), Some(root.path()));
    #[cfg(windows)]
    assert_eq!(automation::CREATE_NO_WINDOW, 0x0800_0000);
    Ok(())
}

#[test]
fn reg_claude_json_result_parsing_tokens_and_errors() -> AppResult<()> {
    // The shape `claude -p --output-format json` printed on the live host.
    let live = json!({
        "type":"result","subtype":"success","is_error":false,"num_turns":1,"result":"42",
        "session_id":"00000000-0000-0000-0000-000000000000","total_cost_usd":0.126127,
        "usage":{"input_tokens":14163,"cache_creation_input_tokens":13891,
            "cache_read_input_tokens":0,"output_tokens":1,
            "server_tool_use":{"web_search_requests":0},"service_tier":"standard"},
        "modelUsage":{"claude-opus-5-5":{"inputTokens":14163,"outputTokens":1,
            "cacheReadInputTokens":0,"cacheCreationInputTokens":13891,"costUSD":0.126127}},
        "permission_denials":[],"terminal_reason":"completed","api_error_status":null
    });
    let result = automation::claude_result(&format!("{live}\n")).unwrap();
    assert_eq!(
        automation::claude_turn(&result, "claude-opus-5-5")?,
        ("42".into(), "claude-opus-5-5".into(), Some(28_055))
    );
    // Aliases and automatic selection report the model that answered.
    assert_eq!(
        automation::claude_turn(&result, "opus")?.1,
        "claude-opus-5-5"
    );
    assert_eq!(automation::claude_turn(&result, "")?.1, "claude-opus-5-5");

    let mut fallback = live.clone();
    fallback["usage"] = json!({"input_tokens":0,"output_tokens":0});
    fallback["modelUsage"]["claude-haiku-fixture"] = json!({"inputTokens":10,"outputTokens":0});
    assert_eq!(
        automation::claude_turn(&fallback, "")?,
        ("42".into(), "claude-opus-5-5".into(), Some(28_065))
    );
    fallback.as_object_mut().unwrap().remove("usage");
    assert_eq!(automation::claude_turn(&fallback, "")?.2, Some(28_065));

    let verbose = json!([{"type":"system","subtype":"init"}, {"type":"assistant"}, live]);
    assert_eq!(
        automation::claude_result(&verbose.to_string()),
        Some(live.clone())
    );
    let logged = format!("Warning: fixture log line\n{live}\n");
    assert_eq!(automation::claude_result(&logged), Some(live));
    assert!(automation::claude_result("not json").is_none());
    assert!(automation::claude_result(r#"{"type":"assistant"}"#).is_none());

    let failure = json!({"type":"result","subtype":"success","is_error":true,
        "api_error_status":404,"usage":{"input_tokens":0,"output_tokens":0},"modelUsage":{},
        "result":"There's an issue with the selected model (missing). Key sk-fixture-secret failed."});
    assert_eq!(
        automation::claude_turn(&failure, "missing")
            .unwrap_err()
            .to_string(),
        "claude_code returned an error: There's an issue with the selected model (missing). Key [redacted] failed."
    );
    for (failure, detail) in [
        (
            json!({"type":"result","subtype":"error_during_execution","is_error":true,
                "errors":["Tool failed"]}),
            "Tool failed",
        ),
        (
            json!({"type":"result","subtype":"error_max_turns","is_error":false}),
            "error_max_turns",
        ),
    ] {
        assert_eq!(
            automation::claude_turn(&failure, "")
                .unwrap_err()
                .to_string(),
            format!("claude_code returned an error: {detail}")
        );
    }
    Ok(())
}

#[cfg(windows)]
#[tokio::test]
async fn reg_claude_cli_subprocess_closed_stdin_clean_env_and_json_result() -> AppResult<()> {
    // Nested CLIs must not inherit these even when TetherPane runs inside Claude or Orca.
    std::env::set_var("CLAUDECODE", "1");
    std::env::set_var("ORCA_TERMINAL_HANDLE", "fixture-terminal");
    let temp = tempfile::tempdir()?;
    let assistant = Assistant::open(temp.path().to_owned(), true)?;
    let home = temp.path().join("ide-config");
    let project = temp.path().join("claude project");
    fs::create_dir_all(home.join("bin"))?;
    fs::create_dir_all(home.join(".claude"))?;
    fs::create_dir(&project)?;
    fs::write(project.join("workflow-project.marker"), [])?;
    fs::write(
        home.join(".claude/settings.json"),
        json!({
            "env":{"ANTHROPIC_BASE_URL":"https://api.xingchiapi.com",
                "ANTHROPIC_AUTH_TOKEN":"fixture-auth-token"},
            "modelSettings":{"claude-opus-5-5":{"effortLevel":"xhigh"}}
        })
        .to_string(),
    )?;
    fs::write(
        home.join("bin/claude.cmd"),
        r#"@echo off
setlocal
set /p "input="
if not errorlevel 1 exit /b 30
if defined CLAUDECODE exit /b 31
if defined ORCA_TERMINAL_HANDLE exit /b 32
if "%~1" neq "-p" exit /b 33
if "%~2" neq "--output-format" exit /b 34
if "%~3" neq "json" exit /b 35
if "%~4" neq "--no-session-persistence" exit /b 36
if "%~5" neq "--safe-mode" exit /b 37
set "model="
set "dir="
:args
if "%~1"=="" exit /b 38
if "%~1"=="--model" set "model=%~2"
if "%~1"=="--add-dir" set "dir=%~2"
if "%~1"=="--" goto prompt
shift
goto args
:prompt
if "%~2"=="" exit /b 39
if defined dir if not exist "%dir%\workflow-project.marker" exit /b 40
if not defined model exit /b 41
if "%model%"=="tetherpane-missing-model" goto failure
echo {"type":"result","subtype":"success","is_error":false,"result":"42","usage":{"input_tokens":3,"cache_creation_input_tokens":5,"cache_read_input_tokens":7,"output_tokens":2},"modelUsage":{"claude-haiku-fixture":{"inputTokens":1,"outputTokens":0},"claude-opus-5-5":{"inputTokens":3,"outputTokens":2}}}
exit /b 0
:failure
echo {"type":"result","subtype":"success","is_error":true,"api_error_status":404,"result":"There's an issue with the selected model (tetherpane-missing-model).","usage":{"input_tokens":0,"output_tokens":0},"modelUsage":{}}
exit /b 1
"#
        .replace('\n', "\r\n"),
    )?;
    let meta = json!({"agent":"claude_code","model":"claude-opus-5-5","provider":"claude_code",
        "source":"local","tokens":17});
    for (configured, mut params) in [
        ("claude-opus-5-5", json!({"agent":"claude_code"})),
        (
            "tetherpane-missing-model",
            json!({"model":"claude-opus-5-5","active_ide":"codex"}),
        ),
        (
            "tetherpane-missing-model",
            json!({"model":"claude-opus-5-5","provider":"claude_code"}),
        ),
    ] {
        assistant
            .dispatch(
                "brain.configure",
                &json!({"source":"local","provider":"anthropic","model":configured}),
            )
            .await?;
        params["prompt"] = json!("Reply with only 42");
        let mut reply = assistant.dispatch("brain.reply", &params).await?;
        assert_eq!(
            reply.as_object_mut().unwrap().remove("reply_text"),
            Some(json!("42"))
        );
        assert_eq!(reply, meta);
    }

    let step = |model: &str| {
        json!({"name":"Claude step","nodes":[{"id":"answer","kind":"agent",
            "config":{"agent":"claude_code","model":model,"prompt":"Reply with only 42"}}],"edges":[]})
    };
    let graph = assistant
        .dispatch("workflow.create", &step("claude-opus-5-5"))
        .await?;
    let run = assistant
        .dispatch(
            "workflow.run",
            &json!({"id":graph["id"],"project":project,"prompt":"Reply with only 42"}),
        )
        .await?;
    assert_eq!(run["node_outputs"]["answer"], "42");
    let mut answer = run["node_meta"]["answer"].clone();
    assert!(answer
        .as_object_mut()
        .unwrap()
        .remove("duration_ms")
        .unwrap()
        .is_u64());
    assert_eq!(answer, meta);
    assert_eq!(run["total_tokens"], 17);
    for (model, error) in [
        (
            "tetherpane-missing-model",
            "claude_code returned an error: There's an issue with the selected model (tetherpane-missing-model).",
        ),
        ("--dangerously-skip-permissions", "Invalid model ID for claude_code"),
    ] {
        let graph = assistant.dispatch("workflow.create", &step(model)).await?;
        let failed = assistant
            .dispatch("workflow.run", &json!({"id":graph["id"]}))
            .await
            .unwrap_err();
        assert_eq!(failed.to_string(), error);
        let reopened = Assistant::open(temp.path().to_owned(), true)?;
        let workflows = reopened.dispatch("workflow.list", &Value::Null).await?;
        let persisted = workflows.as_array().unwrap().iter()
            .find(|item| item["id"] == graph["id"]).unwrap();
        assert_eq!(persisted["status"], "failed");
        assert_eq!(persisted["node_meta"]["answer"]["error"], error);
        assert!(persisted["node_meta"]["answer"]["duration_ms"].is_u64());
        assert!(persisted["executed_nodes"].as_array().unwrap().is_empty());
    }
    Ok(())
}

#[test]
fn ide_scan_extracts_only_valid_top_level_models() -> AppResult<()> {
    let dir = tempfile::tempdir()?;
    for (path, contents) in [
        (
            ".codex/config.toml",
            "model = ' gpt-fixture '\n[auth]\ntoken = 'fixture-secret'",
        ),
        (
            ".claude/settings.json",
            r#"{"model":"claude-fixture","api_key":"fixture-secret"}"#,
        ),
        (
            ".gemini/settings.json",
            r#"{"model":"gemini-fixture with spaces"}"#,
        ),
        (
            ".gemini/antigravity/mcp_config.json",
            r#"{"model":"models/gemini-2.5-flash"}"#,
        ),
        (
            ".cursor/mcp.json",
            r#"{"account":{"model":"fixture-secret"}}"#,
        ),
        (".augment/settings.json", r#"{"model":"malformed""#),
        (
            ".windsurf/mcp_config.json",
            r#"{"model":"sk-fixture-secret"}"#,
        ),
    ] {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, contents)?;
    }
    let result = automation::scan_ides(dir.path(), std::path::Path::new("TetherPane.exe"), true)?;
    let targets = result["targets"].as_array().unwrap();
    let model = |id| &targets.iter().find(|target| target["id"] == id).unwrap()["configured_model"];
    assert_eq!(model("codex"), "gpt-fixture");
    assert_eq!(model("claude_code"), "claude-fixture");
    assert_eq!(model("antigravity"), "models/gemini-2.5-flash");
    for id in ["gemini_cli", "cursor", "windsurf", "auggie_cli", "opencode"] {
        assert!(model(id).is_null());
    }
    assert!(!result.to_string().contains("fixture-secret"));
    Ok(())
}

#[tokio::test]
async fn workflow_save_and_create_update_in_place_and_run_node_models() -> AppResult<()> {
    let dir = tempfile::tempdir()?;
    let assistant = Assistant::open(dir.path().to_owned(), true)?;
    let mut definition = json!({
        "name":"Original", "nodes":[
            {"id":"draft","kind":"agent","config":{"agent":"codex","model":"gpt-fixture","prompt":"Original draft"}},
            {"id":"review","kind":"agent","requires_gate":true,"config":{"agent":"claude_code","model":"claude-fixture","prompt":"Review"}},
            {"id":"report","kind":"output","config":{"agent":"custom","model":"deepseek-r1","prompt":"Report"}}
        ],
        "edges":[{"source":"draft","target":"review"}],
        "extra_ui_value":"first"
    });
    let created = assistant.dispatch("workflow.create", &definition).await?;
    let id = &created["id"];
    definition["id"] = id.clone();
    definition["name"] = json!("Saved");
    definition["nodes"][0]["config"]["prompt"] = json!("Default draft");
    definition["edges"] =
        json!([{"source":"draft","target":"review"},{"source":"review","target":"report"}]);
    definition["extra_ui_value"] = json!("updated");
    let saved = assistant.dispatch("workflow.save", &definition).await?;
    assert_eq!(saved["id"], *id);
    assert_eq!(saved["name"], "Saved");
    assert_eq!(saved["nodes"][0]["config"]["prompt"], "Default draft");
    assert_eq!(saved["edges"], definition["edges"]);
    assert_eq!(saved["extra_ui_value"], "updated");
    let mut invalid = definition.clone();
    invalid["edges"]
        .as_array_mut()
        .unwrap()
        .push(json!({"source":"report","target":"draft"}));
    assert!(assistant.dispatch("workflow.save", &invalid).await.is_err());
    assert_eq!(
        assistant.dispatch("workflow.list", &Value::Null).await?,
        json!([saved])
    );
    definition["name"] = json!("Updated through create");
    assert_eq!(
        assistant.dispatch("workflow.create", &definition).await?["id"],
        *id
    );
    assert!(assistant
        .dispatch("workflow.save", &json!({"id":"missing"}))
        .await
        .is_err());

    let assistant = Assistant::open(dir.path().to_owned(), true)?;
    let listed = assistant.dispatch("workflow.list", &Value::Null).await?;
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["name"], "Updated through create");
    let paused = assistant
        .dispatch("workflow.run", &json!({"id":id,"prompt":"Transient draft"}))
        .await?;
    assert_eq!(paused["paused_node_id"], "review");
    assert_eq!(paused["node_outputs"]["draft"], "Transient draft");
    assert_eq!(paused["nodes"][0]["config"]["prompt"], "Default draft");
    let completed = assistant
        .dispatch(
            "workflow.approve_gate",
            &json!({"id":id,"node_id":"review"}),
        )
        .await?;
    assert_eq!(
        completed["node_outputs"]["report"],
        "Report\nReview\nTransient draft"
    );
    let total: u64 = [
        ("draft", "codex", "gpt-fixture", "openai"),
        ("review", "claude_code", "claude-fixture", "anthropic"),
        ("report", "custom", "deepseek-r1", "local"),
    ]
    .into_iter()
    .map(|(node, agent, model, provider)| {
        let meta = &completed["node_meta"][node];
        assert_eq!(meta["agent"], agent);
        assert_eq!(meta["model"], model);
        assert_eq!(meta["provider"], provider);
        assert_eq!(meta["source"], "local");
        meta["tokens"].as_u64().unwrap()
    })
    .sum();
    assert!(total > 0);
    assert_eq!(completed["total_tokens"], total);
    let next = assistant
        .dispatch("workflow.run", &json!({"id":id}))
        .await?;
    assert_eq!(next["node_outputs"]["draft"], "Default draft");
    Ok(())
}

#[tokio::test]
async fn voice_speak_defaults_to_a_localized_greeting() -> AppResult<()> {
    let dir = tempfile::tempdir()?;
    let assistant = Assistant::open(dir.path().to_owned(), true)?;
    let speech = assistant
        .dispatch("voice.speak", &json!({"lang":"vi","text":"  "}))
        .await?;
    assert_eq!(
        speech["transcript_card"]["spoken_text"],
        "Xin chào, TetherPane đã sẵn sàng hỗ trợ bạn."
    );
    let speech = assistant.dispatch("voice.speak", &Value::Null).await?;
    assert_eq!(
        speech["transcript_card"]["spoken_text"],
        "Hello, TetherPane is ready to assist you."
    );
    Ok(())
}

#[tokio::test]
async fn ui_server_requires_session_auth_and_shuts_down() -> AppResult<()> {
    use axum::http::{header, StatusCode};
    use std::time::Duration;
    use tokio::time::{sleep, timeout};

    let parse = |args: &[&str]| crate::Options::parse_args(args.iter().map(|arg| (*arg).into()));
    let options = parse(&[
        "--ui-server",
        "server.json",
        "--data-root",
        "isolated",
        "--synthetic",
    ])?;
    assert_eq!(options.ui_server.unwrap().to_str(), Some("server.json"));
    assert_eq!(options.data_root.unwrap().to_str(), Some("isolated"));
    assert!(options.synthetic);
    assert!(parse(&["--ui-server"]).is_err());
    assert!(parse(&["--ui-server", "--mcp"]).is_err());
    assert!(parse(&["--ui-server", "server.json", "--mcp"]).is_err());
    assert!(parse(&["--ui-server", "server.json", "--smoke-test"]).is_err());
    assert!(parse(&["--smoke-test", "--headless"])?.smoke);
    assert!(parse(&["--uninstall", "--silent"])?.uninstall);
    assert!(parse(&["--uninstall", "--silent", "--smoke-test"]).is_err());
    assert!(parse(&[])?.ui_server.is_none());

    let dir = tempfile::tempdir()?;
    let root = dir.path().join("data");
    Assistant::open(root.clone(), true)?.set_share_preference(false)?;
    let path = dir.path().join("server.json");
    let task_path = path.clone();
    let server = tokio::spawn(async move { crate::ui_server::run(&task_path, root, true).await });
    let info: Value = timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(bytes) = fs::read(&path) {
                break serde_json::from_slice(&bytes);
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await??;
    let url = info["url"].as_str().unwrap();
    let token = info["token"].as_str().unwrap();
    let origin = url.split_once("/?").unwrap().0;
    assert!(origin.starts_with("http://127.0.0.1:"));
    assert!(token.len() == 32 && token.bytes().all(|c| c.is_ascii_hexdigit()));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()?;
    for path in [
        "/",
        "/app.html",
        "/__ipc_bridge.js",
        "/app.js",
        "/hud_palette.js",
        "/arena_radar.js",
        "/app.css",
        "/mark.svg",
        "/manifest.json",
    ] {
        assert_eq!(
            client.get(format!("{origin}{path}")).send().await?.status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let entry = client.get(url).send().await?.error_for_status()?;
    let csp = entry.headers()[header::CONTENT_SECURITY_POLICY].to_str()?;
    assert!(csp.contains("script-src 'self';") && csp.contains("frame-ancestors 'none'"));
    let set_cookie = entry.headers()[header::SET_COOKIE].to_str()?;
    let cookie = format!("tp_ui_token={token}");
    assert_eq!(
        set_cookie,
        format!("{cookie}; HttpOnly; SameSite=Strict; Path=/")
    );
    let html = entry.text().await?;
    assert!(html.contains(
        r#"<script src="/__ipc_bridge.js"></script><script src="/app.js" defer></script>"#
    ));
    assert_eq!(
        client
            .get(format!("{origin}/app.html"))
            .header(header::COOKIE, &cookie)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?,
        html
    );
    assert!(client
        .get(format!("{origin}/__ipc_bridge.js"))
        .header(header::COOKIE, &cookie)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?
        .contains("window.__tetherpaneReply"));
    for path in [
        "/app.js",
        "/hud_palette.js",
        "/arena_radar.js",
        "/app.css",
        "/mark.svg",
        "/manifest.json",
    ] {
        let (_, mime, bytes) = ipc::asset(&format!("http://tetherpane.localhost{path}").parse()?);
        let response = client
            .get(format!("{origin}{path}"))
            .header(header::COOKIE, &cookie)
            .send()
            .await?
            .error_for_status()?;
        assert_eq!(response.headers()[header::CONTENT_TYPE], mime);
        assert_eq!(response.bytes().await?.as_ref(), bytes);
    }
    let ipc_url = format!("{origin}/__ipc");
    assert_eq!(
        client.post(&ipc_url).send().await?.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        client
            .post(&ipc_url)
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, "http://127.0.0.1:1")
            .send()
            .await?
            .status(),
        StatusCode::FORBIDDEN
    );
    // Keep the session test independent of installed CLIs and model discovery.
    for method in ["prefs.get", "workflow.history"] {
        let result: Value = client
            .post(&ipc_url)
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, origin)
            .json(&json!({"id":method,"method":method}))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        assert_eq!(result["id"], method);
        assert_eq!(result["reply"]["ok"], true, "{method}: {result}");
        assert!(result["reply"]["result"].is_object());
    }
    let shutdown = info["shutdown_url"].as_str().unwrap();
    assert_eq!(
        client.post(shutdown).send().await?.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        client
            .post(shutdown)
            .header("x-ui-token", token)
            .send()
            .await?
            .error_for_status()?
            .json::<Value>()
            .await?,
        json!({"stopping":true})
    );
    timeout(Duration::from_secs(5), server).await???;
    assert!(client.get(url).send().await.is_err());
    Ok(())
}

#[tokio::test]
async fn preferences_and_feedback_persist_and_reset() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    std::fs::write(temp.path().join("state.json"), "{}")?;
    let app = App::new(temp.path().to_owned(), true, true)?;
    let defaults = app.dispatch("prefs.get", &Value::Null).await?;
    assert_eq!(
        defaults,
        json!({
            "ui_theme":"dark", "ui_lang":"en", "talk_mode":"assistant", "brain_mode":"agent",
            "compute_mode":"auto", "vision_model":"auto", "active_ide":"antigravity",
            "auto_speak":true, "narrate_ide_tasks":true, "passive_hotword":true,
            "play_on_pc":true, "auto_dubbing":false
        })
    );
    for (brain, vision) in [
        ("agent", "auto"),
        ("byok", "auto_task"),
        ("agent_direct", "auto"),
        ("custom_key", "auto_task"),
    ] {
        let patched = app
            .dispatch(
                "prefs.set",
                &json!({"brain_mode":brain,"vision_model":vision}),
            )
            .await?;
        assert_eq!(patched["brain_mode"], brain);
        assert_eq!(patched["vision_model"], vision);
    }
    let updated = app
        .dispatch(
            "prefs.set",
            &json!({"ui_lang":"vi", "ui_theme":"light",
        "active_ide":"goose_cli", "auto_speak":false}),
        )
        .await?;
    assert_eq!(updated["ui_lang"], "vi");
    assert_eq!(updated["auto_speak"], false);
    assert_eq!(updated["play_on_pc"], true);
    for bad in [
        json!({"ui_theme":"dark","ui_lang":"invalid"}),
        json!({"brain_mode":"unsupported"}),
        json!({"vision_model":"unsupported"}),
        json!({"auto_speak":"true"}),
        json!({"active_ide":"unknown"}),
        json!({"unknown":true}),
        json!([]),
    ] {
        assert!(app.dispatch("prefs.set", &bad).await.is_err());
    }
    for bad in [
        json!({"message":" "}),
        json!({"message":"x".repeat(4001)}),
        json!({}),
    ] {
        assert!(app.dispatch("prefs.feedback", &bad).await.is_err());
    }
    for index in 0..101 {
        let response = app
            .dispatch(
                "prefs.feedback",
                &json!({"message":format!("Feedback {index}")}),
            )
            .await?;
        assert_eq!(response["saved"], true);
    }
    let reopened = Assistant::open(temp.path().to_owned(), true)?;
    assert_eq!(reopened.dispatch("prefs.get", &Value::Null).await?, updated);
    let persisted: Value = serde_json::from_slice(&std::fs::read(temp.path().join("state.json"))?)?;
    let entries = persisted["feedback"].as_array().unwrap();
    assert_eq!(entries.len(), 100);
    assert_eq!(entries.first().unwrap()["message"], "Feedback 1");
    assert_eq!(entries.last().unwrap()["message"], "Feedback 100");
    app.dispatch("account.clear", &Value::Null).await?;
    assert_eq!(
        reopened.dispatch("prefs.get", &Value::Null).await?,
        defaults
    );
    let persisted: Value = serde_json::from_slice(&std::fs::read(temp.path().join("state.json"))?)?;
    assert_eq!(persisted["feedback"], json!([]));
    Ok(())
}

#[tokio::test]
async fn ide_scan_link_and_sessions_use_local_fixtures() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let app = App::new(temp.path().to_owned(), true, true)?;
    let scan = app.dispatch("ide.scan", &Value::Null).await?;
    let ides = scan["ides"].as_array().unwrap();
    let ids: Vec<_> = ides.iter().map(|ide| ide["id"].as_str().unwrap()).collect();
    assert_eq!(
        ids,
        [
            "antigravity",
            "agy_cli",
            "claude_code",
            "codex",
            "cursor",
            "windsurf",
            "gemini_cli",
            "opencode",
            "goose_cli",
            "auggie_cli"
        ]
    );
    assert!(ides
        .iter()
        .all(|ide| ide["status_badge"] == "Not installed" && ide["running"] == false));
    let bin = temp.path().join("ide-config/bin");
    fs::create_dir_all(&bin)?;
    fs::write(bin.join("goose.exe"), [])?;
    let config = temp.path().join("ide-config/.config/goose/config.yaml");
    std::fs::create_dir_all(config.parent().unwrap())?;
    std::fs::write(&config, "extensions:\n  existing:\n    enabled: true\n")?;
    for _ in 0..2 {
        let result = app.dispatch("ide.link", &json!({})).await?;
        assert!(result["targets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|ide| ide["linked"] == true));
    }
    let yaml: serde_yaml::Value = serde_yaml::from_slice(&std::fs::read(config)?)?;
    assert_eq!(
        yaml["extensions"]["existing"]["enabled"].as_bool(),
        Some(true)
    );
    assert_eq!(
        yaml["extensions"]["tetherpane"]["args"][0].as_str(),
        Some("--mcp")
    );
    let scan = app.dispatch("ide.detect", &Value::Null).await?;
    assert!(scan["targets"]
        .as_array()
        .unwrap()
        .iter()
        .all(|ide| if ide["id"] == "goose_cli" {
            ide["status_badge"] == "Connected"
        } else {
            ide["status_badge"] == "Not installed"
        }));
    let external = temp
        .path()
        .join("ide-config/.gemini/antigravity-cli/brain/session-a");
    std::fs::create_dir_all(&external)?;
    std::fs::write(external.join("secret.json"), "must never be returned")?;
    let chat = app
        .dispatch("chat.create", &json!({"title":"Local conversation"}))
        .await?;
    let sessions = app.dispatch("ide.sessions", &Value::Null).await?;
    assert_eq!(sessions["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(sessions["sessions"][0]["source"], "local");
    assert_eq!(sessions["sessions"][0]["id"], chat["id"]);
    let external = automation::ide_sessions(&temp.path().join("ide-config"), &Value::Null, false)?;
    assert_eq!(external["sessions"][0]["id"], "session-a");
    assert!(!external.to_string().contains("secret"));
    Ok(())
}

#[tokio::test]
async fn dashboard_hardware_ocr_and_voice_fixtures() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let app = App::new(temp.path().to_owned(), true, true)?;
    let overview = app.dispatch("dashboard.overview", &Value::Null).await?;
    assert_eq!(
        overview["model_catalog"],
        app.dispatch("model.catalog", &Value::Null).await?
    );
    assert_eq!(
        overview["configured_providers"],
        overview["model_catalog"]["configured_providers"]
    );
    let code = overview["pc_code_9digit"].as_str().unwrap();
    assert!(regex::Regex::new(r"^[0-9]{3}-[0-9]{3}-[0-9]{3}$")?.is_match(code));
    let reopened = App::new(temp.path().to_owned(), true, true)?;
    assert_eq!(
        reopened
            .dispatch("dashboard.overview", &Value::Null)
            .await?["pc_code_9digit"],
        code
    );
    assert_eq!(
        overview["pc_id"],
        app.dispatch("home", &Value::Null).await?["pc_id"]
    );
    assert_eq!(overview["ides"].as_array().unwrap().len(), 10);
    assert_eq!(overview["prefs"]["ui_theme"], "dark");
    for address in overview["lan_addresses"].as_array().unwrap() {
        assert!(!address
            .as_str()
            .unwrap()
            .parse::<std::net::IpAddr>()?
            .is_loopback());
    }
    let hardware = app.dispatch("system.hardware", &Value::Null).await?;
    assert_eq!(overview["hardware"], hardware);
    assert_eq!(hardware["gpu_name"], "CPU only");
    assert_eq!(hardware["ram_total_gb"], 8.0);
    assert_eq!(hardware["vram_mb"].as_u64(), Some(0));
    assert_eq!(hardware["ram_mb"].as_u64(), Some(8192));
    assert_eq!(hardware["free_disk_gb"].as_f64(), Some(20.0));
    assert_eq!(hardware["ocr_languages"], json!(["en-US"]));
    assert_eq!(hardware["ocr_ready"], true);
    assert!(hardware.get("models").is_none());
    let ocr = app.dispatch("desktop.ocr", &Value::Null).await?;
    assert_eq!(
        ocr,
        json!({"text":"TetherPane sample OCR text","lines_count":1,"lang":"en-US","mock":true})
    );
    let voices = app.dispatch("voice.system_voices", &Value::Null).await?;
    assert_eq!(voices["system_voices"].as_array().unwrap().len(), 2);
    assert_eq!(
        voices["voices"].as_array(),
        voices["system_voices"].as_array()
    );
    assert_eq!(voices["mic_devices"], 0);
    Ok(())
}

#[tokio::test]
async fn workflow_keeps_visual_metadata_and_skips_visual_loop_edges() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let assistant = Assistant::open(temp.path().to_owned(), true)?;
    let graph = json!({"name":"Review & QA", "viewport":{"zoom":0.8}, "status":"forged",
        "nodes":[
            {"id":"draft", "kind":"text", "config":{"text":"Draft"}, "position":{"x":12,"y":36}},
            {"id":"review", "kind":"gate", "icon":"shield"},
            {"id":"reject", "kind":"output", "label":"Reject (Loop)"}
        ],
        "edges":[
            {"source":"draft", "target":"review"},
            {"source":"review", "target":"reject"},
            {"source":"reject", "target":"draft", "loop_edge":true, "label":"Revise"}
        ]
    });
    let created = assistant.dispatch("workflow.create", &graph).await?;
    assert_eq!(created["status"], "idle");
    let reopened = Assistant::open(temp.path().to_owned(), true)?;
    let persisted = reopened.dispatch("workflow.list", &Value::Null).await?;
    assert_eq!(persisted[0]["viewport"], graph["viewport"]);
    assert_eq!(
        persisted[0]["nodes"][0]["position"],
        graph["nodes"][0]["position"]
    );
    assert_eq!(persisted[0]["edges"][2], graph["edges"][2]);
    let args = json!({"id":created["id"],"node_id":"review"});
    assert_eq!(
        reopened.dispatch("workflow.run", &args).await?["status"],
        "paused_gate"
    );
    assert_eq!(
        reopened.dispatch("workflow.approve_gate", &args).await?["node_outputs"]["reject"],
        "Draft"
    );
    let mut cycle = graph;
    cycle["edges"][2]["loop_edge"] = json!(false);
    assert!(reopened.dispatch("workflow.create", &cycle).await.is_err());
    Ok(())
}

#[tokio::test]
async fn workflow_frontend_graph_can_run_rename_and_delete() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let app = App::new(temp.path().to_owned(), true, true)?;
    let kinds = [
        "text",
        "coordinator",
        "agent",
        "tool",
        "redact",
        "build",
        "gate",
        "output",
        "image",
        "api",
    ];
    let mut nodes: Vec<_> = kinds
        .iter()
        .map(|kind| json!({"id":kind,"kind":kind}))
        .collect();
    nodes[0]["config"] = json!({"text":"password=secret"});
    let mut edges: Vec<_> = kinds
        .windows(2)
        .map(|pair| json!({"source":pair[0],"target":pair[1]}))
        .collect();
    let visual = edges.len();
    edges.push(json!({"source":"gate","target":"agent","visualOnly":true}));
    let branch = edges.len();
    edges.push(json!({"source":"api","target":"text","branch":"reject"}));
    let graph = json!({"name":"Review & QA","nodes":nodes,"edges":edges});
    for (edge, key, value) in [
        (visual, "visualOnly", json!(false)),
        (branch, "branch", json!("approve")),
    ] {
        let mut cycle = graph.clone();
        cycle["edges"][edge][key] = value;
        let error = app.dispatch("workflow.create", &cycle).await.unwrap_err();
        assert_eq!(error.to_string(), "Workflow graph has a cycle");
    }

    let created = app.dispatch("workflow.create", &graph).await?;
    assert_eq!(created["edges"], graph["edges"]);
    let id = &created["id"];
    let args = json!({"id":id,"node_id":"gate"});
    assert_eq!(
        app.dispatch("workflow.run", &args).await?["status"],
        "paused_gate"
    );
    let completed = app.dispatch("workflow.approve_gate", &args).await?;
    assert_eq!(completed["executed_nodes"], json!(kinds));
    assert_eq!(completed["node_outputs"]["tool"], "password=secret");
    assert_eq!(completed["node_outputs"]["api"], "[redacted]");

    for name in [" ".to_owned(), "é".repeat(257)] {
        assert!(app
            .dispatch("workflow.rename", &json!({"id":id,"name":name}))
            .await
            .is_err());
    }
    assert!(app
        .dispatch("workflow.rename", &json!({"id":"absent","name":"Valid"}))
        .await
        .is_err());
    let renamed = app
        .dispatch("workflow.rename", &json!({"id":id,"name":"  Review 2  "}))
        .await?;
    assert_eq!(renamed["name"], "Review 2");
    assert_eq!(renamed["node_outputs"], completed["node_outputs"]);
    let reopened = App::new(temp.path().to_owned(), true, true)?;
    assert_eq!(
        reopened.dispatch("workflow.list", &Value::Null).await?,
        json!([renamed])
    );
    assert_eq!(
        reopened.dispatch("workflow.delete", &args).await?,
        json!({"deleted":true})
    );
    assert_eq!(
        app.dispatch("workflow.delete", &args).await?,
        json!({"deleted":false})
    );
    assert_eq!(
        app.dispatch("workflow.list", &Value::Null).await?,
        json!([])
    );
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
    let unknown =
        voice::speak(&json!({"text":"Hello","voice_id":"fixture-en"}), true, None).unwrap_err();
    assert_eq!(unknown.to_string(), "Unknown voice");
    Ok(())
}

#[tokio::test]
async fn clone_and_chat_state_is_shared_across_engine_instances() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let gui = Assistant::open(temp.path().to_owned(), true)?;
    let mcp = Assistant::open(temp.path().to_owned(), true)?;
    let capabilities = json!({"tier":"ultra","voice_slot_cap":null,"media_cap_bytes":null});
    let status = gui.status().await?;
    for (key, expected) in capabilities.as_object().unwrap() {
        assert_eq!(status.get(key), Some(expected));
    }
    let pcm = voice::pcm_wav(&[200; 800], 8000);
    let input = json!({"name":"Example","audio_wav_b64":STANDARD.encode(&pcm)});
    let cloned = gui.dispatch("voice.clone.create", &input).await?;
    assert_eq!(cloned["raw_audio_deleted"], true);
    let other = mcp.dispatch("voice.clone.create", &input).await?;
    assert_ne!(cloned["id"], other["id"]);
    let path = temp.path().join("state.json");
    let state = fs::read_to_string(&path)?;
    assert!(!state.contains(input["audio_wav_b64"].as_str().unwrap()));
    let mut legacy: Value = serde_json::from_str(&state)?;
    for tier in ["free", "pro", "premium"] {
        legacy["tier"] = json!(tier);
        fs::write(&path, serde_json::to_vec(&legacy)?)?;
        assert_eq!(
            gui.dispatch("account.tier", &json!({"tier":tier})).await?,
            capabilities
        );
        let voices = mcp.dispatch("voice.clone.list", &json!({})).await?;
        assert_eq!(voices.get("cap"), Some(&Value::Null));
        assert_eq!(voices["slots"].as_array().unwrap().len(), 2);
    }
    let chat = mcp.dispatch("chat.create", &json!({"title":"One"})).await?;
    let updated = gui
        .dispatch("chat.rename", &json!({"id":chat["id"],"title":"Two"}))
        .await?;
    assert_eq!(
        mcp.dispatch("chat.get", &json!({"id":chat["id"]})).await?,
        updated
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(path)?)?["tier"],
        "ultra"
    );
    Ok(())
}

#[tokio::test]
async fn local_host_restores_four_edge_kvm_from_a_legacy_identity() -> AppResult<()> {
    use axum::http::Method;

    let temp = tempfile::tempdir()?;
    let path = host::identity_path(temp.path());
    let open = || host::LocalHost::new(host::offline_address(), true, false, Some(path.clone()));
    let local = open()?;
    let peers: Vec<_> = ["top", "right", "bottom", "left"]
        .into_iter()
        .map(|edge| json!({"peer_host_id":edge,"peer_name":edge,"os_platform":"windows","edge":edge,"status":"configured"}))
        .collect();
    local
        .api(
            Method::PUT,
            "/local/v1/kvm",
            &json!({"enabled":true,"clipboard_sync_enabled":true,"peers":peers}),
        )
        .await?;
    let active = local.state.entitlement.read().unwrap().clone();
    let legacy = EntitlementClaims::for_tier(
        "old-ticket",
        &active.user_id,
        &active.host_id,
        &active.hardware_fp_hash,
        Tier::Free,
        active.issued_at_unix,
        active.expires_at_unix,
    );
    let token = SignedEntitlementTicket::sign(&local.state.host_signing_key, &legacy)?;
    let mut identity: Value = serde_json::from_slice(&fs::read(&path)?)?;
    identity["entitlement"] = json!(token.encode_compact());
    fs::write(&path, serde_json::to_vec(&identity)?)?;
    drop(local);

    let reopened = open()?;
    assert_eq!(reopened.state.host_id, active.host_id);
    assert_eq!(reopened.state.tier_caps(), Tier::Ultra.capabilities());
    let kvm = reopened
        .api(Method::GET, "/local/v1/kvm", &json!({}))
        .await?;
    assert_eq!(kvm["mesh"]["enabled"], true);
    assert_eq!(kvm["mesh"]["clipboard_sync_enabled"], true);
    assert_eq!(kvm["mesh"]["peers"], json!(peers));
    Ok(())
}

#[tokio::test]
async fn mobile_http_bridge_requires_live_peer_tickets_and_shares_assistant_state() -> AppResult<()>
{
    let root = tempfile::tempdir()?;
    let app = App::new(root.path().to_owned(), true, true)?;
    app.start().await?;
    let result = async {
        let discovery = app.dispatch("share.discovery", &Value::Null).await?;
        let lan: std::net::SocketAddr =
            crate::assistant::text(&discovery, "lan_address")?.parse()?;
        let address = format!("127.0.0.1:{}", lan.port());
        let mut bridge = BridgeClient::new(&address)?;
        bridge.check_auth().await?;

        let invite = app.dispatch("share.invite", &json!({"ttl_sec":60})).await?;
        let code = serde_json::from_str(crate::assistant::text(&invite, "qr_payload")?)?;
        let pairing = viewer::redeem(&address, &code).await?;
        bridge.ticket = pairing["peer_ticket"].as_str().map(str::to_owned);
        exercise_mobile_bridge(&app, &bridge).await?;
        let ticket = bridge.ticket.clone().unwrap();
        exercise_mobile_v2(&address, &ticket).await?;

        app.dispatch("share.device.revoke", &json!({"id":pairing["device_id"]}))
            .await?;
        assert_eq!(bridge.request("/voice/catalog", None).await?.status(), 403);
        Ok(())
    }
    .await;
    let stopped = app.stop().await;
    result.and(stopped)
}

async fn mobile_v2(
    address: &str,
    ticket: Option<&str>,
    path: &str,
    body: Option<Value>,
) -> AppResult<(u16, Value)> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(90))
        .build()?;
    let url = format!("http://{address}/api/mobile/v2/{path}");
    let mut request = match body {
        Some(body) => client.post(url).json(&body),
        None => client.get(url),
    };
    if let Some(ticket) = ticket {
        request = request.header("X-Peer-Ticket", ticket);
    }
    let response = request.send().await?;
    let status = response.status().as_u16();
    Ok((status, response.json().await.unwrap_or(Value::Null)))
}

fn v2_ok((status, body): (u16, Value)) -> Value {
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["ok"], true, "{body}");
    assert!(body["server_time_ms"].as_u64().is_some_and(|ms| ms > 0));
    body
}

async fn exercise_mobile_v2(address: &str, ticket: &str) -> AppResult<()> {
    assert_eq!(mobile_v2(address, None, "ping", None).await?.0, 401);
    let auth = Some(ticket);
    v2_ok(mobile_v2(address, auth, "ping", None).await?);
    let catalog = v2_ok(mobile_v2(address, auth, "catalog", None).await?);
    assert!(catalog["installed_ides"].is_array() && catalog["models"].is_array());
    let telemetry = v2_ok(mobile_v2(address, auth, "telemetry", None).await?);
    assert!(telemetry["telemetry"].is_object());
    let radar = v2_ok(mobile_v2(address, auth, "git-radar", None).await?);
    assert!(radar["radar"].is_object());
    let templates = v2_ok(mobile_v2(address, auth, "acp/templates", None).await?);
    assert_eq!(templates["templates"].as_array().map(Vec::len), Some(4));
    assert!(templates["history"].is_array());

    let arena = json!({"prompt": "Say hi", "judge": null,
        "contestants": [{"agent": "codex", "model": "gpt-test"}]});
    let arena = v2_ok(mobile_v2(address, auth, "arena/run", Some(arena)).await?);
    assert_eq!(arena["arena"]["results"][0]["model"], "gpt-test", "{arena}");
    for action in ["stop_speaking", "refresh_models", "capture_snapshot"] {
        let body = json!({"action": action});
        let reply = v2_ok(mobile_v2(address, auth, "quick-action", Some(body)).await?);
        assert_eq!(reply["action"], action);
    }
    let bad = json!({"action": "format_disk"});
    assert_eq!(mobile_v2(address, auth, "quick-action", Some(bad)).await?.0, 400);
    assert_eq!(mobile_v2(address, auth, "acp/run", Some(json!({}))).await?.0, 400);
    Ok(())
}

#[tokio::test]
async fn desktop_v2_ipc_routes_return_live_payloads() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let app = App::new(temp.path().to_owned(), true, true)?;
    assert!(app.dispatch("system.telemetry", &json!({})).await?.is_object());
    let radar = json!({"workdir": temp.path(), "include_diff": true});
    let radar = app.dispatch("git.radar", &radar).await?;
    assert!(radar["diff_context"].is_object(), "{radar}");
    let templates = app.dispatch("workflow.templates", &json!({})).await?;
    assert_eq!(templates["templates"].as_array().map(Vec::len), Some(4));
    let graph = json!({"graph": templates["templates"][0]["graph"]});
    let markdown = app.dispatch("workflow.export_markdown", &graph).await?;
    assert!(markdown["markdown"]
        .as_str()
        .is_some_and(|text| text.starts_with("# ")));
    let history = app.dispatch("workflow.history", &json!({"limit": 5})).await?;
    assert!(history["runs"].is_array());

    let contestants = json!([{"agent": "codex", "model": "a"}, {"agent": "claude_code", "model": "b"}]);
    for judge in [
        Value::Null,
        json!("auto"),
        json!({"agent": "codex", "model": "a"}),
    ] {
        let req = json!({"prompt": "Compare", "contestants": contestants, "judge": judge});
        let run = app.dispatch("arena.run", &req).await?;
        assert_eq!(run["results"].as_array().map(Vec::len), Some(2), "{run}");
    }
    let history = app.dispatch("arena.list", &json!({"limit": 10})).await?;
    assert_eq!(history["runs"].as_array().map(Vec::len), Some(3));
    let latest = app.dispatch("arena.history", &json!({"limit": 1})).await?;
    assert_eq!(latest["runs"].as_array().map(Vec::len), Some(1));
    app.dispatch("arena.clear", &json!({})).await?;
    assert_eq!(app.dispatch("arena.list", &json!({})).await?["runs"], json!([]));
    let unknown = json!({"prompt": "x", "contestants": ["missing-model"]});
    assert!(app.dispatch("arena.run", &unknown).await.is_err());
    Ok(())
}

#[test]
fn arena_auto_judge_resolves_to_first_reachable_model() {
    let catalog = json!({"groups": {
        "codex": [{"id": "dead", "reachable": false}, {"id": "auto"}, {"id": "live", "provider": "openai"}],
        "claude_code": [{"id": "opus", "is_default": true}],
    }});
    let models = crate::assistant::catalog_models(&catalog);
    assert_eq!(models.len(), 2);
    assert_eq!(models[0]["model"], "opus");
    assert_eq!(models[1]["agent"], "codex");
    assert!(crate::assistant::catalog_models(&json!({})).is_empty());
}

#[tokio::test]
async fn media_rejects_wrong_size_digest_and_offset() -> AppResult<()> {
    let temp = tempfile::tempdir()?;
    let assistant = Assistant::open(temp.path().to_owned(), true)?;
    let hash = "0".repeat(64);
    let large_upload = assistant
        .dispatch(
            "media.begin",
            &json!({"filename":"large.mp4","size":100_u64*1024*1024*1024}),
        )
        .await?;
    assert_eq!(
        assistant.dispatch("media.cancel", &large_upload).await?["cancelled"],
        true
    );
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

#[tokio::test]
async fn dag_rejects_cycles_and_enforces_each_gate() -> AppResult<()> {
    let definition = json!({"name":"Example","nodes":[{"id":"first","kind":"gate"},{"id":"second","kind":"gate"}],
        "edges":[{"source":"first","target":"second"}]});
    let temp = tempfile::tempdir()?;
    let assistant = Assistant::open(temp.path().to_owned(), true)?;
    let graph = assistant.dispatch("workflow.create", &definition).await?;
    let id = &graph["id"];
    let paused = assistant
        .dispatch("workflow.run", &json!({"id":id}))
        .await?;
    assert_eq!(paused["paused_node_id"], "first");
    assert!(assistant
        .dispatch(
            "workflow.approve_gate",
            &json!({"id":id,"node_id":"second"})
        )
        .await
        .is_err());
    let paused = assistant
        .dispatch("workflow.approve_gate", &json!({"id":id,"node_id":"first"}))
        .await?;
    assert_eq!(paused["paused_node_id"], "second");
    let complete = assistant
        .dispatch(
            "workflow.approve_gate",
            &json!({"id":id,"node_id":"second"}),
        )
        .await?;
    assert_eq!(complete["status"], "completed");
    let rolled_back = assistant
        .dispatch("workflow.rollback", &json!({"id":id}))
        .await?;
    assert_eq!(rolled_back["status"], "idle");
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
    crate::install_mcp_v2();
    let dir = tempfile::tempdir()?;
    let assistant = Assistant::open(dir.path().to_owned(), true)?;
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}});
    let list = json!({"jsonrpc":"2.0","id":"tools","method":"tools/list"}).to_string();
    let input = format!(
        "{init}\n{{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}}\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{list}",
        list.len()
    );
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
    assert_eq!(names.len(), 15);
    assert!(names.contains("bridge_get_telemetry") && names.contains("bridge_git_radar"));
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
