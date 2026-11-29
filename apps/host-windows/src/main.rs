use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use ed25519_dalek::VerifyingKey;
use std::net::SocketAddr;
use tetherpane_host::{
    build_router,
    capture::CaptureMode,
    state::{HostConfig, HostState},
};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_ansi(false)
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

    let entitlement_verifying_key = std::env::var("ENTITLEMENT_ED25519_PUBLIC_KEY_B64")
        .ok()
        .filter(|key| !key.trim().is_empty())
        .map(|key| {
            let bytes: [u8; 32] = B64_STD
                .decode(key.trim())
                .expect("ENTITLEMENT_ED25519_PUBLIC_KEY_B64 must be valid base64")
                .try_into()
                .expect("ENTITLEMENT_ED25519_PUBLIC_KEY_B64 must decode to 32 bytes");
            VerifyingKey::from_bytes(&bytes).expect("valid Ed25519 entitlement verifying key")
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
        input_dry_run: synthetic,
        entitlement_verifying_key,
        ..HostConfig::default()
    };

    let state = HostState::new(config);

    let addr: SocketAddr = bind_addr
        .parse()
        .expect("TETHERPANE_BIND must be a valid host:port socket address");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TetherPane Host listener");
    let addr = listener.local_addr().expect("bound Host socket address");
    *state.bind_addr.write().unwrap() = addr.to_string();
    let app = build_router(state);

    tracing::info!(
        addr = %addr,
        ui = %format!("http://127.0.0.1:{}/", addr.port()),
        "TetherPane Windows Host daemon listening"
    );

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .expect("TetherPane Host server exited unexpectedly");
}
