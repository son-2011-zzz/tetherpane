use tetherpane_host::{
    build_router,
    capture::CaptureMode,
    state::{HostConfig, HostState},
};
use std::net::SocketAddr;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    let lan_bind = args.iter().any(|a| a == "--lan");
    let synthetic = args.iter().any(|a| a == "--synthetic");

    let bind_addr = std::env::var("TETHERPANE_BIND").unwrap_or_else(|_| {
        if lan_bind {
            "0.0.0.0:19420".to_string()
        } else {
            "127.0.0.1:19420".to_string()
        }
    });

    let config = HostConfig {
        bind_addr: bind_addr.clone(),
        capture_mode: if synthetic {
            CaptureMode::SyntheticOnly
        } else {
            CaptureMode::LiveDxgiWithFallback
        },
        privacy_software_only: synthetic,
        audio_synthetic_only: synthetic,
        ..HostConfig::default()
    };

    let state = HostState::new(config);
    let app = build_router(state);

    let addr: SocketAddr = bind_addr
        .parse()
        .expect("TETHERPANE_BIND must be a valid host:port socket address");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TetherPane Host listener");

    tracing::info!(
        addr = %addr,
        ui = %format!("http://127.0.0.1:{}/", addr.port()),
        "TetherPane Windows Host daemon listening"
    );

    axum::serve(listener, app)
        .await
        .expect("TetherPane Host server exited unexpectedly");
}
