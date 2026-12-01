use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use axum::{
    extract::{DefaultBodyLimit, Request, State},
    http::{header, HeaderValue, Method, StatusCode, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use tokio::{net::TcpListener, sync::oneshot};

use crate::{assistant, ipc, AppResult};

const APP_SCRIPT: &str = r#"<script src="/app.js" defer></script>"#;
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob: data:; connect-src 'self'; font-src 'self' data:; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";
// A maximum-size base64 WAV and its IPC envelope.
const IPC_BODY_LIMIT: usize = 64 * 1024 * 1024 + 4096;
const BRIDGE: &str = r#"window.ipc = {
  postMessage(raw) {
    fetch('/__ipc', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: raw
    })
    .then(r => r.json())
    .then(d => {
      if (window.__tetherpaneReply) {
        window.__tetherpaneReply(d.id, d.reply);
      }
    })
    .catch(err => console.error('ipc bridge error', err));
  }
};
"#;

struct Session {
    app: Arc<ipc::App>,
    html: String,
    origin: String,
    token: String,
    stop: Mutex<Option<oneshot::Sender<()>>>,
}

pub async fn run(path: &Path, root: PathBuf, synthetic: bool) -> AppResult<()> {
    if !ipc::HTML.contains(APP_SCRIPT) {
        return Err("Missing app script in the embedded UI".into());
    }
    let html = ipc::HTML.replacen(
        APP_SCRIPT,
        &format!(r#"<script src="/__ipc_bridge.js"></script>{APP_SCRIPT}"#),
        1,
    );
    let (stop, stopped) = oneshot::channel();
    let app = ipc::App::new(root, false, synthetic)?;
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let origin = format!("http://{}", listener.local_addr()?);
    let session = Arc::new(Session {
        app: app.clone(),
        html,
        origin: origin.clone(),
        token: assistant::id(),
        stop: Mutex::new(Some(stop)),
    });
    let router = Router::new()
        .route("/", get(index))
        .route("/app.html", get(index))
        .route("/__ipc_bridge.js", get(bridge))
        .route("/app.css", get(asset))
        .route("/app.js", get(asset))
        .route("/hud_palette.js", get(asset))
        .route("/arena_radar.js", get(asset))
        .route("/mark.svg", get(asset))
        .route("/manifest.json", get(asset))
        .route(
            "/__ipc",
            post(handle).layer(DefaultBodyLimit::max(IPC_BODY_LIMIT)),
        )
        .route("/__shutdown", post(shutdown))
        .route_layer(middleware::from_fn_with_state(session.clone(), authorize))
        .with_state(session.clone());
    let info = json!({
        "url": format!("{origin}/?token={}", session.token),
        "shutdown_url": format!("{origin}/__shutdown"),
        "token": session.token,
    });
    let bytes = serde_json::to_vec(&info)?;
    let path = std::path::absolute(path)?;
    app.start().await?;
    let result = match assistant::atomic_write(&path, &bytes) {
        Ok(()) => axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
            .map_err(Into::into),
        Err(error) => Err(error),
    };
    let cleanup = app.stop().await;
    result.and(cleanup)
}

async fn authorize(State(session): State<Arc<Session>>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let index = matches!(path, "/" | "/app.html");
    let headers = req.headers();
    let valid_query = index
        && req.uri().query().is_some_and(|query| {
            query
                .split('&')
                .any(|pair| pair.split_once('=') == Some(("token", &session.token)))
        });
    let valid_cookie = headers.get_all(header::COOKIE).iter().any(|header| {
        header.to_str().is_ok_and(|cookies| {
            cookies
                .split(';')
                .any(|pair| pair.trim().split_once('=') == Some(("tp_ui_token", &session.token)))
        })
    });
    let valid_shutdown_header = path == "/__shutdown"
        && headers
            .get("x-ui-token")
            .is_some_and(|value| value == &session.token);
    if !(valid_query || valid_cookie || valid_shutdown_header) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    // Loopback ports share cookies. Accept browser writes from this server's origin.
    if !valid_shutdown_header
        && req.method() == Method::POST
        && headers
            .get(header::ORIGIN)
            .is_some_and(|origin| origin != &session.origin)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(req).await;
    let headers = response.headers_mut();
    if valid_query {
        let mut cookie = HeaderValue::from_str(&format!(
            "tp_ui_token={}; HttpOnly; SameSite=Strict; Path=/",
            session.token
        ))
        .expect("hex token is a valid cookie value");
        cookie.set_sensitive(true);
        headers.insert(header::SET_COOKIE, cookie);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

async fn index(State(session): State<Arc<Session>>) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CONTENT_SECURITY_POLICY, CSP),
        ],
        session.html.clone(),
    )
}

async fn bridge() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        BRIDGE,
    )
}

async fn asset(uri: Uri) -> Response {
    let uri = Uri::builder()
        .scheme("http")
        .authority("tetherpane.localhost")
        .path_and_query(uri.path())
        .build()
        .expect("the router matches a static asset path");
    let (code, mime, bytes) = ipc::asset(&uri);
    (
        StatusCode::from_u16(code).expect("valid asset status"),
        [(header::CONTENT_TYPE, mime)],
        bytes,
    )
        .into_response()
}

async fn handle(State(session): State<Arc<Session>>, raw: String) -> Json<Value> {
    let (id, reply) = session.app.handle(&raw).await;
    Json(json!({"id": id, "reply": reply}))
}

async fn shutdown(State(session): State<Arc<Session>>) -> Json<Value> {
    if let Some(stop) = session.stop.lock().unwrap().take() {
        let _ = stop.send(());
    }
    Json(json!({"stopping": true}))
}
