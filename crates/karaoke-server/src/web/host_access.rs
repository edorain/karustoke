//! `POST /host/access`: a LAN phone asks to open Host controls, with the host PIN if it has
//! one to give.
//!
//! The body is `{}` to ask whether a PIN is needed, or `{"pin": "1234"}` to enter it. The
//! answer is `{"access": "open"}`, `"pin_needed"`, `"wrong_pin"` or `"paused"` with
//! `"retry_after_secs"`. The Host page's WebSocket makes the real decision: it grants the
//! host role only to a participant the actor has unlocked.

use std::net::SocketAddr;

use axum::{
    body::Bytes,
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use tokio::{sync::oneshot, time::Instant};
use tracing::debug;

use super::{Listener, authorized, bearer_token, participant_authenticated};
use crate::actor::{
    Message,
    host_gate::{HostAccess, PinAttempt},
};

/// The largest request body this route reads.
const MAX_BODY: usize = 256;
/// The longest PIN entry compared; anything longer is a mistake or an attack.
const MAX_ENTRY: usize = 64;

pub(super) async fn host_access(
    State(listener): State<Listener>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !authorized(&listener, peer, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(entry) = entry(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(pin) = listener.host_pin.as_ref() else {
        return if participant_authenticated(&listener, &headers).await {
            answer(HostAccess::Open)
        } else {
            StatusCode::UNAUTHORIZED.into_response()
        };
    };
    let Some(token) = bearer_token(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let attempt = match entry {
        Entry::Ask => PinAttempt::Ask,
        Entry::Pin(text) if pin.matches(&text) => PinAttempt::Right,
        Entry::Pin(_) => PinAttempt::Wrong,
    };
    let (reply, response) = oneshot::channel();
    let request = Message::HostAccess {
        token,
        attempt,
        now: Instant::now(),
        reply,
    };
    if listener.actor.try_send(request).is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    match response.await {
        Ok(HostAccess::Unknown) => StatusCode::UNAUTHORIZED.into_response(),
        Ok(access) => answer(access),
        Err(_closed) => {
            debug!("actor closed before answering a host access request");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

/// What a request body carries.
enum Entry {
    /// No PIN: only asks whether one is needed.
    Ask,
    /// A PIN to check.
    Pin(String),
}

/// What the body carries, or `None` for a body that is not a host access request.
fn entry(body: &[u8]) -> Option<Entry> {
    if body.len() > MAX_BODY {
        return None;
    }
    let Value::Object(mut fields) = serde_json::from_slice(body).ok()? else {
        return None;
    };
    let pin = fields.remove("pin");
    if !fields.is_empty() {
        return None;
    }
    match pin {
        None | Some(Value::Null) => Some(Entry::Ask),
        Some(Value::String(text)) if text.len() <= MAX_ENTRY => Some(Entry::Pin(text)),
        Some(_) => None,
    }
}

fn answer(access: HostAccess) -> Response {
    let body = match access {
        HostAccess::Open => json!({ "access": "open" }),
        HostAccess::PinNeeded => json!({ "access": "pin_needed" }),
        HostAccess::WrongPin => json!({ "access": "wrong_pin" }),
        HostAccess::Paused(wait) => json!({
            "access": "paused",
            // Round up, so a phone that waits this long finds entry open again.
            "retry_after_secs": wait.as_secs().saturating_add(u64::from(wait.subsec_nanos() > 0)),
        }),
        HostAccess::Unknown => return StatusCode::UNAUTHORIZED.into_response(),
    };
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}
