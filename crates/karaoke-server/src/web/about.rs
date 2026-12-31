//! The About screen's facts: the server's build for everyone, and its setup for a host's bug
//! report.

use std::{net::SocketAddr, sync::Arc};

use axum::{
    Router,
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use karaoke_protocol::{About, encode_about};
use tracing::debug;

use super::{Listener, authority_matches, header_matches, participant_authenticated};

#[derive(Clone)]
pub(super) struct AboutListener {
    pub(super) listener: Listener,
    pub(super) about: Arc<About>,
}

pub(super) fn router(state: AboutListener) -> Router {
    Router::new().route("/about", get(about)).with_state(state)
}

pub(super) async fn about(
    State(state): State<AboutListener>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let listener = &state.listener;
    if !authority_matches(listener, peer, &headers)
        || (headers.contains_key(header::ORIGIN)
            && !header_matches(&headers, header::ORIGIN, &listener.endpoint.origin))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !participant_authenticated(listener, &headers).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match encode_about(&state.about) {
        Ok(text) => (
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            text,
        )
            .into_response(),
        Err(error) => {
            debug!(%error, "about facts could not be serialized");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
