use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use ed25519_dalek::{SigningKey, VerifyingKey};
use tetherpane_relay::{build_router, RelayConfig, RelayState};
use std::net::SocketAddr;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let bind_addr = std::env::var("RELAY_BIND").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
    let region = std::env::var("FLY_REGION").unwrap_or_else(|_| "local".to_string());
    let internal_hmac_secret = std::env::var("RELAY_INTERNAL_HMAC_SECRET")
        .unwrap_or_else(|_| "dev-relay-internal-hmac-secret".to_string())
        .into_bytes();

    let ticket_verifying_key = match std::env::var("RELAY_ED25519_PUBLIC_KEY_B64") {
        Ok(b64) if !b64.trim().is_empty() => {
            let bytes = B64_STD
                .decode(b64.trim())
                .expect("RELAY_ED25519_PUBLIC_KEY_B64 must be valid base64");
            let arr: [u8; 32] = bytes
                .try_into()
                .expect("RELAY_ED25519_PUBLIC_KEY_B64 must decode to 32 bytes");
            VerifyingKey::from_bytes(&arr).expect("valid Ed25519 verifying key")
        }
        _ => {
            tracing::warn!(
                "RELAY_ED25519_PUBLIC_KEY_B64 not set; generating ephemeral development key"
            );
            let dev_key = SigningKey::from_bytes(&[7u8; 32]);
            dev_key.verifying_key()
        }
    };

    let state = RelayState::new(RelayConfig {
        region: region.clone(),
        ticket_verifying_key,
        internal_hmac_secret,
    });
    let app = build_router(state);

    let addr: SocketAddr = bind_addr
        .parse()
        .expect("RELAY_BIND must be a valid socket address");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TetherPane Relay listener");

    tracing::info!(addr = %addr, region = %region, "TetherPane E2EE Cloud Relay listening");
    axum::serve(listener, app)
        .await
        .expect("TetherPane Relay server exited unexpectedly");
}
