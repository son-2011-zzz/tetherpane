use std::{net::SocketAddr, time::Duration};

use reqwest::Client;
use serde_json::{json, Value};
use tokio::{net::UdpSocket, time};

use crate::{start_bridge, AppResult, Host, Options};

pub fn run(options: Options) -> AppResult<()> {
    let mut report =
        json!({ "ok": false, "checks": {}, "bridge_pid": null, "orphaned_processes": 0 });
    let result = exercise_system(options.synthetic, &mut report);
    report["ok"] = json!(result.is_ok());
    if let Err(error) = &result {
        report["error"] = json!(error.to_string());
    }
    let output = serde_json::to_string_pretty(&report)?;
    if let Some(path) = options.smoke_out {
        std::fs::write(path, &output)?;
    }
    println!("{output}");
    result
}

fn exercise_system(synthetic: bool, report: &mut Value) -> AppResult<()> {
    let dir = tempfile::Builder::new()
        .prefix(&format!("tetherpane-smoke-bridge-{}-", std::process::id()))
        .tempdir()?;
    let runtime = tokio::runtime::Runtime::new()?;
    let host = runtime.block_on(Host::start(true, synthetic))?;
    let mut bridge = start_bridge(&host, dir.path(), true);
    if let Some(bridge) = &bridge {
        report["bridge_pid"] = json!(bridge.pid());
    }
    let checks = runtime.block_on(check_services(&host.url, &mut report["checks"]));
    let bridge_shutdown = if let Some(bridge) = &mut bridge {
        report["orphaned_processes"] = Value::Null;
        bridge.stop().map(|remaining| {
            report["orphaned_processes"] = json!(remaining);
            remaining
        })
    } else {
        Ok(0)
    };
    drop(bridge);
    let host_shutdown = runtime.block_on(host.stop());
    let cleanup = dir.close();
    checks?;
    if bridge_shutdown? != 0 {
        return Err("Bridge subprocesses remained after shutdown".into());
    }
    host_shutdown?;
    cleanup?;
    Ok(())
}

async fn check_services(url: &str, checks: &mut Value) -> AppResult<()> {
    let http = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(4))
        .build()?;
    let main = http.get(url).send().await?.error_for_status()?;
    let main_status = main.status();
    if main_status != reqwest::StatusCode::OK || !main.text().await?.contains("AI Bridge") {
        return Err("GET / did not return the desktop dashboard".into());
    }
    checks["GET /"] = json!({ "status": main_status.as_u16() });

    let displays = get_json(&http, url, "local/v1/displays").await?;
    let inventory = displays["displays"]
        .as_array()
        .ok_or("Missing display inventory")?;
    checks["GET /local/v1/displays"] = json!({ "status": 200, "display_count": inventory.len() });

    let invite = http
        .post(format!("{url}local/v1/pairing/invite"))
        .json(&json!({ "ttl_sec": 60 }))
        .send()
        .await?
        .error_for_status()?;
    let invite_status = invite.status().as_u16();
    let invite: Value = invite.json().await?;
    if !invite["invite_id"].is_string() || !invite["qr_payload"].is_string() {
        return Err("The Host did not issue a pairing invite".into());
    }
    checks["POST /local/v1/pairing/invite"] = json!({ "status": invite_status });

    let discovery = get_json(&http, url, "local/v1/discovery").await?;
    let discovery_addr: SocketAddr = discovery["bind_addr"]
        .as_str()
        .ok_or("Missing discovery listener")?
        .parse()?;
    let probe = UdpSocket::bind("127.0.0.1:0").await?;
    probe
        .send_to(b"TETHERPANE_DISCOVER_V1", discovery_addr)
        .await?;
    let mut payload = [0; 2048];
    let (length, _) =
        time::timeout(Duration::from_secs(2), probe.recv_from(&mut payload)).await??;
    let reply: Value = serde_json::from_slice(&payload[..length])?;
    if reply["host_id"] != invite["host_id"] || reply["service"] != "_tetherpane._tcp.local" {
        return Err("LAN discovery returned an unexpected host".into());
    }
    checks["GET /local/v1/discovery"] = json!({ "status": 200, "udp_reply": true });

    let deadline = time::Instant::now() + Duration::from_secs(10);
    loop {
        let status = get_json(&http, url, "local/v1/bridge/status").await?;
        if status["running"] == true && status["mcp_tools_count"] == 13 {
            checks["GET /local/v1/bridge/status"] = status;
            break;
        }
        if status["reason"] != "bridge_unreachable" || time::Instant::now() >= deadline {
            checks["GET /local/v1/bridge/status"] = status.clone();
            return Err(format!("Bridge did not become ready: {status}").into());
        }
        time::sleep(Duration::from_millis(100)).await;
    }

    let mcp_url = format!("{url}bridge/local/v1/mcp");
    let mcp = http
        .post(&mcp_url)
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/list",
        }))
        .send()
        .await?
        .error_for_status()?;
    let mcp_status = mcp.status().as_u16();
    let mcp: Value = mcp.json().await?;
    let tools = mcp["result"]["tools"]
        .as_array()
        .ok_or("No tools returned through the Bridge proxy")?;
    let names: Vec<_> = tools
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    if tools.len() != 13
        || names.len() != 13
        || names.iter().any(|name| !name.starts_with("bridge_"))
    {
        return Err("Expected exactly 13 bridge_* MCP tools".into());
    }
    checks["POST /bridge/local/v1/mcp"] =
        json!({ "status": mcp_status, "tools_count": 13, "tools": names });

    for screen in ["S17", "S18", "S19", "S20"] {
        let path = format!("bridge/?screen={screen}");
        let page = http
            .get(format!("{url}{path}"))
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        if !page.contains(&format!("data-screen=\"{screen}\""))
            || !page.contains("href=\"/bridge/?screen=S17\"")
            || (matches!(screen, "S17" | "S18") && !page.contains("action=\"/bridge/local/v1/"))
        {
            return Err(
                format!("Bridge screen {screen} failed to render through the proxy").into(),
            );
        }
        checks[format!("GET /{path}")] = json!({ "status": 200, "screen": screen });
    }

    let denied = http
        .post(mcp_url)
        .header(reqwest::header::ORIGIN, "https://example.invalid")
        .send()
        .await?;
    if denied.status() != reqwest::StatusCode::FORBIDDEN {
        return Err("Bridge proxy accepted a cross-origin admin request".into());
    }
    checks["bridge_cross_origin_denied"] = json!(true);
    Ok(())
}

async fn get_json(http: &Client, url: &str, path: &str) -> AppResult<Value> {
    Ok(http
        .get(format!("{url}{path}"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}
