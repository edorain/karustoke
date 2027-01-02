//! HTTP routes and WebSocket connection handling.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{
        ConnectInfo, Query, State, WebSocketUpgrade,
        ws::{Message as Frame, WebSocket},
    },
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use karaoke_core::SongId;
use karaoke_library::FileMediaStore;
use karaoke_protocol::{
    ClientMessage, DecodeError, ErrorCode, LibraryQuery, MAX_INBOUND_BYTES, ServerMessage,
    SessionToken, VERSION, WireRejection, WireRole, decode_client, encode_diagnostics,
    encode_library, encode_server,
};
use tokio::{
    sync::{Semaphore, mpsc, oneshot},
    time::{Instant, timeout},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::debug;

use crate::{
    actor::{ConnectionId, JoinRequest, Message, OUTBOUND_CAPACITY, ReceiptRequest},
    config::Endpoint,
};

mod about;
mod art;
mod host_access;
#[cfg(test)]
mod host_access_tests;
mod phone;
#[cfg(test)]
mod tests;
mod tv;
#[cfg(test)]
mod tv_tests;
mod youtube;
#[cfg(test)]
mod youtube_tests;

#[derive(Clone)]
pub(crate) struct Listener {
    pub(crate) endpoint: Endpoint,
    pub(crate) role: WireRole,
    pub(crate) invitation: SessionToken,
    pub(crate) actor: mpsc::Sender<Message>,
    pub(crate) shutdown: CancellationToken,
    pub(crate) connections: TaskTracker,
    pub(crate) debug_state: bool,
    /// The PIN the LAN Host page asks for (`KARAOKE_HOST_PIN`), when the host set one.
    pub(crate) host_pin: Option<crate::host_pin::HostPin>,
}

#[cfg(test)]
pub(crate) const TEST_INVITATION: SessionToken = SessionToken::new([42; 16]);

const HELLO_LIMIT: Duration = Duration::from_secs(10);

pub(crate) fn router(listener: Listener) -> Router {
    let mut router = Router::new();
    for (path, source) in phone::PHONE_MODULES {
        router = router.route(
            path,
            get(move || async move { phone::module_script(source) }),
        );
    }
    for (path, content_type, body) in phone::BRAND_FILES {
        router = router.route(
            path,
            get(move || async move { phone::brand_file(content_type, body) }),
        );
    }
    let router = router
        .route("/assets/phone.mjs", get(|| async { phone::script() }))
        .route(
            "/assets/session.mjs",
            get(|| async { phone::session_script() }),
        )
        .route(
            "/assets/localization.mjs",
            get(|| async { phone::localization_script() }),
        )
        .route(
            "/assets/layers.mjs",
            get(|| async { phone::layers_script() }),
        )
        .route(
            "/assets/settings.mjs",
            get(|| async { phone::settings_script() }),
        )
        .route(
            "/assets/wording.mjs",
            get(|| async { phone::wording_script() }),
        )
        .route("/health", get(|| async { StatusCode::NO_CONTENT }))
        .route("/library", get(browse_library))
        .route("/ws", get(upgrade));
    let router = match listener.role {
        WireRole::Guest => router
            .route("/", get(|| async { phone::page() }))
            .route("/host", get(|| async { phone::lan_host_page() }))
            .route(
                "/host/assets/host.css",
                get(|| async { phone::host_stylesheet() }),
            )
            .route("/host/ws", get(upgrade))
            .route("/host/access", post(host_access::host_access))
            .route(
                "/assets/karaoke.css",
                get(|| async { phone::guest_stylesheet() }),
            )
            .route("/preview", get(|| async { phone::page() })),
        WireRole::Host => local_host_routes(router, listener.debug_state),
    };
    router.with_state(listener)
}

fn local_host_routes(router: Router<Listener>, debug: bool) -> Router<Listener> {
    let router = router
        .route("/", get(|| async { phone::host_page() }))
        .route(
            "/assets/host.css",
            get(|| async { phone::host_stylesheet() }),
        )
        .route("/admin-preview", get(|| async { Redirect::permanent("/") }))
        .route(
            "/tv/exit",
            post(
                |State(listener): State<Listener>,
                 ConnectInfo(peer): ConnectInfo<SocketAddr>,
                 headers: HeaderMap| async move {
                    exit_session(&listener, peer, &headers)
                },
            ),
        );
    if debug {
        router.route("/debug/state", get(debug_state))
    } else {
        router
    }
}

pub(crate) fn router_with_youtube(
    listener: Listener,
    downloader: Option<&Arc<karaoke_jobs::YtDlp>>,
    permits: &Arc<Semaphore>,
) -> Router {
    let Some(downloader) = downloader else {
        return router(listener);
    };
    router(listener.clone()).merge(youtube::router(youtube::SearchListener {
        listener,
        downloader: Arc::clone(downloader),
        permits: Arc::clone(permits),
    }))
}

/// Serves the cover pictures that downloads kept in the library.
/// The About screen's facts, on both listeners.
pub(crate) fn about_router(listener: Listener, about: Arc<karaoke_protocol::About>) -> Router {
    about::router(about::AboutListener { listener, about })
}

pub(crate) fn art_router(listener: Listener, store: FileMediaStore) -> Router {
    art::router(art::ArtListener { listener, store })
}

pub(crate) fn tv_routes(
    join_url: &str,
    host: &Endpoint,
    startup_host_origin: Option<&str>,
) -> Result<(Router, Option<String>), qrcode::types::QrError> {
    let display = tv::Display::new(join_url)?;
    let banner = startup_host_origin.and_then(|origin| display.startup_banner(origin));
    let host = host.clone();
    let router = display.router().layer(axum::middleware::from_fn(
        move |ConnectInfo(peer): ConnectInfo<SocketAddr>,
              request: axum::extract::Request,
              next: axum::middleware::Next| {
            let host = host.clone();
            async move {
                if host.local_peer(peer.ip())
                    && header_matches(request.headers(), header::HOST, &host.authority)
                {
                    next.run(request).await
                } else {
                    StatusCode::FORBIDDEN.into_response()
                }
            }
        },
    ));
    Ok((router, banner))
}

pub(crate) fn join_qr_overlay(join_url: &str) -> Result<Option<String>, qrcode::types::QrError> {
    Ok(tv::Display::new(join_url)?.overlay())
}

pub(crate) fn idle_qr_overlay(join_url: &str) -> Result<Option<String>, qrcode::types::QrError> {
    Ok(tv::Display::new(join_url)?.idle_overlay())
}

async fn browse_library(
    State(listener): State<Listener>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<LibraryQuery>,
) -> Response {
    if !authority_matches(&listener, peer, &headers)
        || (headers.contains_key(header::ORIGIN)
            && !header_matches(&headers, header::ORIGIN, &listener.endpoint.origin))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !participant_authenticated(&listener, &headers).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if query
        .q
        .as_ref()
        .is_some_and(|text| text.chars().take(129).count() > 128)
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if query.folder.as_ref().is_some_and(|folder| {
        !folder.is_empty() && (folder.len() > 4096 || SongId::new(folder.clone()).is_none())
    }) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let (reply, response) = oneshot::channel();
    if listener
        .actor
        .try_send(Message::BrowseLibrary { query, reply })
        .is_err()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let Ok(page) = response.await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    match encode_library(&page) {
        Ok(text) => (
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            text,
        )
            .into_response(),
        Err(error) => {
            debug!(%error, "library page could not be serialized");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn participant_authenticated(listener: &Listener, headers: &HeaderMap) -> bool {
    if listener.role == WireRole::Host {
        return true;
    }
    let Some(token) = bearer_token(headers) else {
        return false;
    };
    let (reply, response) = oneshot::channel();
    listener
        .actor
        .try_send(Message::Authenticate(token, reply))
        .is_ok()
        && response.await.unwrap_or(false)
}

/// The one participant token in an `Authorization: Bearer` header.
fn bearer_token(headers: &HeaderMap) -> Option<SessionToken> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let token = values
        .next()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .and_then(|value| SessionToken::try_from(value.to_owned()).ok());
    token.filter(|_| values.next().is_none())
}

async fn debug_state(
    State(listener): State<Listener>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&listener, peer, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (reply, response) = oneshot::channel();
    if listener.actor.try_send(Message::Inspect(reply)).is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let Ok(diagnostics) = response.await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    match encode_diagnostics(&diagnostics) {
        Ok(text) => ([(header::CONTENT_TYPE, "application/json")], text).into_response(),
        Err(error) => {
            debug!(%error, "diagnostics could not be serialized");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn upgrade(
    State(listener): State<Listener>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    uri: Uri,
    ws: WebSocketUpgrade,
) -> Response {
    if !authorized(&listener, peer, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let requested_role = if uri.path() == "/host/ws" {
        WireRole::Host
    } else {
        listener.role
    };
    let tracked = listener.connections.token();
    ws.max_frame_size(MAX_INBOUND_BYTES)
        .max_message_size(MAX_INBOUND_BYTES)
        .on_upgrade(move |socket| async move {
            let _tracked = tracked;
            serve_connection(socket, listener, requested_role).await;
        })
}

fn exit_session(listener: &Listener, peer: SocketAddr, headers: &HeaderMap) -> StatusCode {
    if listener.role != WireRole::Host || !authorized(listener, peer, headers) {
        return StatusCode::FORBIDDEN;
    }
    tracing::info!("host requested session shutdown from the local TV page");
    listener.shutdown.cancel();
    StatusCode::NO_CONTENT
}

fn authorized(listener: &Listener, peer: SocketAddr, headers: &HeaderMap) -> bool {
    authority_matches(listener, peer, headers)
        && header_matches(headers, header::ORIGIN, &listener.endpoint.origin)
}

fn authority_matches(listener: &Listener, peer: SocketAddr, headers: &HeaderMap) -> bool {
    if listener.role == WireRole::Host && !listener.endpoint.local_peer(peer.ip()) {
        return false;
    }
    header_matches(headers, header::HOST, &listener.endpoint.authority)
}

fn header_matches(headers: &HeaderMap, name: header::HeaderName, expected: &str) -> bool {
    let mut values = headers.get_all(name).iter();
    values.next().is_some_and(|value| value == expected) && values.next().is_none()
}

/// New LAN participants begin as guests. The actor validates the existing participant
/// token, and any host PIN gate, before granting the requested role.
async fn serve_connection(mut socket: WebSocket, listener: Listener, requested_role: WireRole) {
    let cancelled = listener.shutdown.child_token();
    let hello = tokio::select! {
        () = cancelled.cancelled() => return,
        hello = timeout(HELLO_LIMIT, read_hello(&mut socket)) => hello.ok().and_then(Result::ok),
    };
    let Some((token, invitation)) = hello else {
        send_connection_error(&mut socket, ErrorCode::InvalidMessage, &cancelled).await;
        return;
    };
    if !admitted(&listener, token, invitation) {
        debug!("session admission rejected");
        send_connection_error(&mut socket, ErrorCode::InvalidSession, &cancelled).await;
        return;
    }
    let (outbound, mut incoming) = mpsc::channel(OUTBOUND_CAPACITY);
    let (response, joined) = oneshot::channel();
    let join = Message::Join(JoinRequest {
        role: token.map_or(listener.role, |_| requested_role),
        token,
        pin_gated: pin_gated(&listener, requested_role),
        outbound: outbound.clone(),
        cancelled: cancelled.clone(),
        response,
    });
    if listener.actor.try_send(join).is_err() {
        send_connection_error(&mut socket, ErrorCode::Unavailable, &cancelled).await;
        return;
    }
    let id = tokio::select! {
        () = cancelled.cancelled() => return,
        response = joined => response.ok().flatten(),
    };
    let Some(id) = id else {
        if let Ok(error) = incoming.try_recv() {
            send_frame(&mut socket, &error, &cancelled).await;
        }
        return;
    };
    let mut connection = LiveConnection {
        id,
        outbound,
        budget: CommandBudget::new(Instant::now()),
    };
    exchange(
        &mut socket,
        &listener.actor,
        &cancelled,
        &mut incoming,
        &mut connection,
    )
    .await;
    if !listener.shutdown.is_cancelled()
        && listener.actor.send(Message::Disconnect(id)).await.is_err()
    {
        debug!(?id, "actor closed before disconnect");
    }
}

/// Whether the hello carries a participant token, or the invitation a new LAN participant
/// needs. The actor checks the token itself.
fn admitted(
    listener: &Listener,
    token: Option<SessionToken>,
    invitation: Option<SessionToken>,
) -> bool {
    listener.role != WireRole::Guest || token.is_some() || invitation == Some(listener.invitation)
}

/// Whether a connection asks for Host on the LAN while the host set a PIN. The actor then
/// grants Host only to a participant who entered the PIN this session.
fn pin_gated(listener: &Listener, requested_role: WireRole) -> bool {
    listener.role == WireRole::Guest
        && requested_role == WireRole::Host
        && listener.host_pin.is_some()
}

async fn read_hello(
    socket: &mut WebSocket,
) -> Result<(Option<SessionToken>, Option<SessionToken>), ErrorCode> {
    loop {
        let frame = socket
            .recv()
            .await
            .and_then(Result::ok)
            .ok_or(ErrorCode::InvalidMessage)?;
        match frame {
            Frame::Text(text) => {
                match decode_client(text.as_str()).map_err(|_error| ErrorCode::InvalidMessage)? {
                    ClientMessage::Hello {
                        token, invitation, ..
                    } => return Ok((token, invitation)),
                    ClientMessage::Command { .. } | ClientMessage::Ping { .. } => {
                        return Err(ErrorCode::InvalidMessage);
                    }
                }
            }
            Frame::Ping(_) | Frame::Pong(_) => {}
            Frame::Binary(_) | Frame::Close(_) => return Err(ErrorCode::InvalidMessage),
        }
    }
}

struct LiveConnection {
    id: ConnectionId,
    outbound: mpsc::Sender<ServerMessage>,
    budget: CommandBudget,
}

async fn exchange(
    socket: &mut WebSocket,
    actor: &mpsc::Sender<Message>,
    cancelled: &CancellationToken,
    incoming: &mut mpsc::Receiver<ServerMessage>,
    connection: &mut LiveConnection,
) {
    // WebSocket::recv and channel receive are cancel safe. A partially sent
    // frame is never retried because the connection exits on send failure.
    loop {
        tokio::select! {
            biased;
            () = cancelled.cancelled() => {
                pass_on_goodbye(socket, incoming).await;
                break;
            }
            next = incoming.recv() => {
                let Some(next) = next else { break; };
                if !send_frame(socket, &next, cancelled).await {
                    break;
                }
            }
            received = socket.recv() => {
                let Some(Ok(received)) = received else { break; };
                match connection.input(actor, received) {
                    Input::Continue => {}
                    Input::Close => break,
                    Input::Invalid => {
                        send_connection_error(socket, ErrorCode::InvalidMessage, cancelled).await;
                        break;
                    }
                }
            }
        }
    }
}

enum Input {
    Continue,
    Close,
    Invalid,
}

impl LiveConnection {
    fn input(&mut self, actor: &mpsc::Sender<Message>, frame: Frame) -> Input {
        match frame {
            Frame::Text(text) => match decode_client(text.as_str()) {
                Ok(ClientMessage::Ping { .. }) => self.queue(ServerMessage::Pong {
                    protocol_version: VERSION,
                }),
                Ok(ClientMessage::Command {
                    command_id,
                    expected_revision,
                    command,
                    ..
                }) => self.command(
                    actor,
                    ReceiptRequest {
                        command_id,
                        expected_revision,
                        command,
                    },
                ),
                Err(DecodeError::Invalid {
                    command_id: Some(id),
                }) => self.reject(id, WireRejection::InvalidCommand),
                Ok(ClientMessage::Hello { .. })
                | Err(DecodeError::Oversized | DecodeError::Invalid { command_id: None }) => {
                    Input::Invalid
                }
            },
            Frame::Ping(_) | Frame::Pong(_) => Input::Continue,
            Frame::Close(_) => Input::Close,
            Frame::Binary(_) => Input::Invalid,
        }
    }

    fn command(&mut self, actor: &mpsc::Sender<Message>, request: ReceiptRequest) -> Input {
        let id = request.command_id;
        if !self.budget.take(Instant::now()) {
            return self.reject(id, WireRejection::Busy);
        }
        match actor.try_send(Message::Command {
            connection: self.id,
            request,
        }) {
            Ok(()) => Input::Continue,
            Err(mpsc::error::TrySendError::Full(_)) => self.reject(id, WireRejection::Busy),
            Err(mpsc::error::TrySendError::Closed(_)) => Input::Close,
        }
    }

    fn reject(&self, command_id: u64, reason: WireRejection) -> Input {
        self.queue(ServerMessage::Rejected {
            protocol_version: VERSION,
            command_id,
            reason,
        })
    }

    fn queue(&self, frame: ServerMessage) -> Input {
        if self.outbound.try_send(frame).is_ok() {
            Input::Continue
        } else {
            Input::Close
        }
    }
}

struct CommandBudget {
    last: Instant,
    credit: u128,
}

impl CommandBudget {
    const INTERVAL: u128 = 50_000_000;
    const CAPACITY: u128 = 2_000_000_000;

    const fn new(now: Instant) -> Self {
        Self {
            last: now,
            credit: Self::CAPACITY,
        }
    }

    fn take(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.last).as_nanos();
        self.last = now;
        let credit = self.credit.saturating_add(elapsed).min(Self::CAPACITY);
        let next = credit.checked_sub(Self::INTERVAL);
        self.credit = next.unwrap_or(credit);
        next.is_some()
    }
}

async fn send_connection_error(
    socket: &mut WebSocket,
    code: ErrorCode,
    cancelled: &CancellationToken,
) {
    send_frame(
        socket,
        &ServerMessage::Error {
            protocol_version: VERSION,
            code,
        },
        cancelled,
    )
    .await;
}

/// How long a closing connection waits for the actor's goodbye.
const GOODBYE_LIMIT: Duration = Duration::from_secs(1);

/// Sends the phone the night's goodbye, when the actor queues it in time, before the socket
/// closes for shutdown. Anything queued before it no longer matters.
async fn pass_on_goodbye(socket: &mut WebSocket, incoming: &mut mpsc::Receiver<ServerMessage>) {
    let goodbye = async {
        while let Some(message) = incoming.recv().await {
            if !matches!(message, ServerMessage::SessionEnded { .. }) {
                continue;
            }
            match encode_server(&message) {
                Ok(text) => {
                    if socket.send(Frame::Text(text.into())).await.is_err() {
                        debug!("goodbye could not be sent");
                    }
                }
                Err(error) => debug!(%error, "goodbye could not be serialized"),
            }
            return;
        }
    };
    if timeout(GOODBYE_LIMIT, goodbye).await.is_err() {
        debug!("no goodbye before shutdown");
    }
}

async fn send_frame(
    socket: &mut WebSocket,
    message: &ServerMessage,
    cancelled: &CancellationToken,
) -> bool {
    let text = match encode_server(message) {
        Ok(text) => text,
        Err(error) => {
            debug!(%error, "server frame could not be serialized");
            return false;
        }
    };
    tokio::select! {
        () = cancelled.cancelled() => false,
        result = socket.send(Frame::Text(text.into())) => result.is_ok(),
    }
}
