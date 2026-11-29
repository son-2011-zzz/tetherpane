use axum::response::Html;

const HOST_UI_HTML: &str = include_str!("../ui/index.html");

/// Serve the embedded clean-room TetherPane Windows Host UI (`S01`–`S06`).
pub async fn serve_host_ui() -> Html<&'static str> {
    Html(HOST_UI_HTML)
}
