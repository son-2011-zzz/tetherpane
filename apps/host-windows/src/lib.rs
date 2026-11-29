pub mod api;
pub mod audio;
pub mod capture;
pub mod discovery;
pub mod displays;
pub mod input;
pub mod kvm;
pub mod privacy;
pub mod relay_client;
pub mod state;
pub mod ui;

use axum::{
    extract::{ConnectInfo, Path, Request, State},
    http::{header, uri::Authority, StatusCode, Uri},
    middleware::{self, Next},
    response::Response,
    routing::{delete, get, on, post, MethodFilter},
    Router,
};
use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
};

use crate::state::{HostState, PairedDeviceRecord};

/// Construct the complete Axum router for the TetherPane Windows Host daemon and embedded UI.
pub fn build_router(state: Arc<HostState>) -> Router {
    let bridge_methods = MethodFilter::GET
        .or(MethodFilter::POST)
        .or(MethodFilter::PUT)
        .or(MethodFilter::DELETE);
    let admin = Router::new()
        // Embedded clean-room local Web UI (S01-S06)
        .route("/", get(ui::serve_host_ui))
        .route("/onboarding", get(ui::serve_host_ui))
        .route("/pairing", get(ui::serve_host_ui))
        .route("/displays", get(ui::serve_host_ui))
        .route("/kvm", get(ui::serve_host_ui))
        .route("/settings", get(ui::serve_host_ui))
        // Verbatim Shared Clean-Room Wire Protocol Contract endpoints
        .route("/local/v1/pairing/invite", post(api::create_pairing_invite))
        // Local UI management endpoints (S01-S06)
        .route("/local/v1/status", get(api::get_status))
        .route("/local/v1/relay/attach", post(api::attach_relay))
        .route("/local/v1/relay/detach", post(api::detach_relay))
        .route("/local/v1/relay/status", get(api::relay_status))
        .route("/local/v1/discovery", get(api::discovery_status))
        .route("/local/v1/bridge/status", get(api::bridge_status))
        .route("/bridge", on(bridge_methods, api::bridge_proxy))
        .route("/bridge/", on(bridge_methods, api::bridge_proxy))
        .route("/bridge/*path", on(bridge_methods, api::bridge_proxy))
        .route("/local/v1/devices", get(api::list_devices))
        .route(
            "/local/v1/devices/:deviceId/lock",
            post(api::toggle_device_lock),
        )
        .route(
            "/local/v1/displays/active",
            post(api::switch_active_display),
        )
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
        .route_layer(middleware::from_fn(require_local_admin));

    let paired_controls = Router::new()
        .route("/local/v1/displays", get(api::get_displays))
        .route(
            "/local/v1/displays/virtual",
            post(api::configure_virtual_display),
        )
        .route("/local/v1/privacy-curtain", post(api::set_privacy_curtain))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_local_or_paired,
        ));
    let device_revocation = Router::new()
        .route("/local/v1/devices/:deviceId", delete(api::revoke_device))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_local_or_device_owner,
        ));

    Router::new()
        .merge(admin)
        .merge(paired_controls)
        .merge(device_revocation)
        .route("/local/v1/pairing/redeem", post(api::redeem_pairing_invite))
        .route("/local/v1/stream", get(api::ws_stream_handler))
        .with_state(state)
}

fn is_local_admin(request: &Request) -> bool {
    let is_loopback = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|ConnectInfo(address)| address.ip().is_loopback());
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    let is_local_host = host
        .and_then(|value| value.parse::<Authority>().ok())
        .is_some_and(|host| {
            let hostname = host.host().trim_matches(['[', ']']);
            hostname.eq_ignore_ascii_case("localhost")
                || hostname
                    .parse::<IpAddr>()
                    .is_ok_and(|address| address.is_loopback())
        });
    let is_same_origin = request.headers().get(header::ORIGIN).is_none_or(|origin| {
        origin
            .to_str()
            .ok()
            .and_then(|value| value.parse::<Uri>().ok())
            .is_some_and(|origin| {
                origin.authority().map(Authority::as_str) == host
                    && origin.scheme_str() == Some("http")
            })
    });
    is_loopback && is_local_host && is_same_origin
}

async fn require_local_admin(request: Request, next: Next) -> Result<Response, StatusCode> {
    if !is_local_admin(&request) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(next.run(request).await)
}

async fn require_local_or_paired(
    State(state): State<Arc<HostState>>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if !is_local_admin(&request) {
        paired_device(&state, &request)?;
    }
    Ok(next.run(request).await)
}

async fn require_local_or_device_owner(
    State(state): State<Arc<HostState>>,
    Path(device_id): Path<String>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if !is_local_admin(&request) && paired_device(&state, &request)?.device_id != device_id {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(next.run(request).await)
}

fn paired_device(state: &HostState, request: &Request) -> Result<PairedDeviceRecord, StatusCode> {
    let ticket = request
        .headers()
        .get("X-Peer-Ticket")
        .and_then(|value| value.to_str().ok())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    state
        .verify_peer_ticket(ticket)
        .map_err(|(status, _)| StatusCode::from_u16(status).unwrap_or(StatusCode::UNAUTHORIZED))
}
