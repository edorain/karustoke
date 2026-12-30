//! Cover pictures that downloads kept, for the Songs page.

use std::{io::Read as _, net::SocketAddr};

use axum::{
    Router,
    extract::{ConnectInfo, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use karaoke_library::FileMediaStore;
use karaoke_protocol::CoverQuery;

use super::{Listener, authority_matches, header_matches, participant_authenticated};

const COVER_LIMIT: u64 = 2 << 20_u32;

#[derive(Clone)]
pub(super) struct ArtListener {
    pub(super) listener: Listener,
    pub(super) store: FileMediaStore,
}

pub(super) fn router(state: ArtListener) -> Router {
    Router::new()
        .route("/art/cover", get(cover))
        .with_state(state)
}

pub(super) async fn cover(
    State(state): State<ArtListener>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<CoverQuery>,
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
    let store = state.store.clone();
    let video = query.video;
    let read = tokio::task::spawn_blocking(move || {
        let file = store.open_youtube_cover(&video)?;
        let mut bytes = Vec::new();
        file.take(COVER_LIMIT).read_to_end(&mut bytes)?;
        Ok::<_, std::io::Error>(bytes)
    })
    .await;
    match read {
        Ok(Ok(bytes)) if bytes.starts_with(&[0xff, 0xd8]) => (
            [
                (header::CONTENT_TYPE, "image/jpeg"),
                (header::CACHE_CONTROL, "private, max-age=86400"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            bytes,
        )
            .into_response(),
        Ok(Ok(_)) => StatusCode::NOT_FOUND.into_response(),
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            StatusCode::NOT_FOUND.into_response()
        }
        Ok(Err(error)) => {
            tracing::debug!(%error, "cover unavailable");
            StatusCode::NOT_FOUND.into_response()
        }
        Err(error) => {
            tracing::warn!(%error, "cover read did not finish");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
