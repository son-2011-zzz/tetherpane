use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use ed25519_dalek::VerifyingKey;
use std::net::SocketAddr;
use tetherpane_relay::{build_router, RelayConfig, RelayState};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_ansi(false)
        .init();

    let addr: SocketAddr = std::env::var("RELAY_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8080".to_string())
        .parse()
        .expect("RELAY_BIND must be a valid socket address");
    let region = std::env::var("FLY_REGION").unwrap_or_else(|_| "local".to_string());
    let internal_hmac_secret = std::env::var("RELAY_INTERNAL_HMAC_SECRET")
        .ok()
        .filter(|secret| !secret.trim().is_empty())
        .expect("RELAY_INTERNAL_HMAC_SECRET is required")
        .into_bytes();

    let public_key = std::env::var("RELAY_ED25519_PUBLIC_KEY_B64")
        .expect("RELAY_ED25519_PUBLIC_KEY_B64 is required");
    let public_key: [u8; 32] = B64_STD
        .decode(public_key.trim())
        .expect("RELAY_ED25519_PUBLIC_KEY_B64 must be valid base64")
        .try_into()
        .expect("RELAY_ED25519_PUBLIC_KEY_B64 must decode to 32 bytes");
    let ticket_verifying_key =
        VerifyingKey::from_bytes(&public_key).expect("valid Ed25519 verifying key");

    let state = RelayState::new(RelayConfig {
        region: region.clone(),
        ticket_verifying_key,
        internal_hmac_secret,
    });
    let app = build_router(state);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TetherPane Relay listener");
    let addr = listener.local_addr().expect("bound Relay socket address");

    tracing::info!(addr = %addr, region = %region, "TetherPane E2EE Cloud Relay listening");
    axum::serve(listener, app)
        .await
        .expect("TetherPane Relay server exited unexpectedly");
}
