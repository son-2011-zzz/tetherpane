pub mod api;
pub mod audio;
pub mod capture;
pub mod displays;
pub mod input;
pub mod kvm;
pub mod privacy;
pub mod state;
pub mod ui;

use axum::{
    routing::{delete, get, post},
    Router,
};
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};

use crate::state::HostState;

/// Construct the complete Axum router for the TetherPane Windows Host daemon and embedded UI.
pub fn build_router(state: Arc<HostState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        // Embedded clean-room local Web UI (S01-S06)
        .route("/", get(ui::serve_host_ui))
        .route("/onboarding", get(ui::serve_host_ui))
        .route("/pairing", get(ui::serve_host_ui))
        .route("/displays", get(ui::serve_host_ui))
        .route("/kvm", get(ui::serve_host_ui))
        .route("/settings", get(ui::serve_host_ui))
        // Verbatim Shared Clean-Room Wire Protocol Contract endpoints
        .route("/local/v1/pairing/invite", post(api::create_pairing_invite))
        .route("/local/v1/pairing/redeem", post(api::redeem_pairing_invite))
        .route("/local/v1/devices/:deviceId", delete(api::revoke_device))
        .route("/local/v1/displays", get(api::get_displays))
        .route(
            "/local/v1/displays/virtual",
            post(api::configure_virtual_display),
        )
        .route("/local/v1/privacy-curtain", post(api::set_privacy_curtain))
        .route("/local/v1/stream", get(api::ws_stream_handler))
        // Local UI management endpoints (S01-S06)
        .route("/local/v1/status", get(api::get_status))
        .route("/local/v1/devices", get(api::list_devices))
        .route(
            "/local/v1/devices/:deviceId/lock",
            post(api::toggle_device_lock),
        )
        .route("/local/v1/displays/active", post(api::switch_active_display))
        .route(
            "/local/v1/sessions/:sessionId/disconnect",
            post(api::disconnect_session),
        )
        .route("/local/v1/kvm", get(api::get_kvm).put(api::update_kvm))
        .route(
            "/local/v1/kvm/clipboard",
            get(api::get_kvm_clipboard)
                .post(api::set_kvm_clipboard)
                .delete(api::clear_kvm_clipboard),
        )
        .route(
            "/local/v1/settings",
            get(api::get_settings).put(api::update_settings),
        )
        .route("/local/v1/entitlement", post(api::install_entitlement))
        .layer(cors)
        .with_state(state)
}
