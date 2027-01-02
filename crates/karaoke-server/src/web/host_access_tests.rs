use std::collections::BTreeSet;

use axum::{
    body::{Bytes, to_bytes},
    extract::{ConnectInfo, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
};
use karaoke_protocol::WireRole;
use serde_json::Value;
use tokio::{sync::mpsc, task::JoinSet};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use super::{Listener, host_access::host_access, tests::admitted_header};
use crate::{actor, config::Endpoint, host_pin::HostPin};

struct Server {
    listener: Listener,
    shutdown: CancellationToken,
    workers: JoinSet<()>,
}

impl Server {
    fn start(pin: Option<&str>) -> Self {
        let (sender, mailbox) = mpsc::channel(8);
        let shutdown = CancellationToken::new();
        let stop = shutdown.clone();
        let mut workers = JoinSet::new();
        workers.spawn(async move { actor::run(mailbox, stop, BTreeSet::new()).await });
        let listener = Listener {
            endpoint: Endpoint {
                bind: "127.0.0.1:8787".parse().expect("valid address"),
                authority: "127.0.0.1:8787".to_owned(),
                origin: "http://127.0.0.1:8787".to_owned(),
                gateway: None,
            },
            role: WireRole::Guest,
            invitation: super::TEST_INVITATION,
            actor: sender,
            shutdown: shutdown.clone(),
            connections: TaskTracker::new(),
            debug_state: false,
            host_pin: pin.map(|pin| HostPin::parse(pin).expect("a valid test PIN")),
        };
        Self {
            listener,
            shutdown,
            workers,
        }
    }

    async fn headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:8787"),
        );
        headers.insert(
            header::AUTHORIZATION,
            admitted_header(&self.listener.actor).await,
        );
        headers
    }

    async fn ask(&self, headers: &HeaderMap, body: &'static str) -> (StatusCode, Option<Value>) {
        let peer = ConnectInfo("192.168.1.30:44000".parse().expect("valid peer"));
        let response = host_access(
            State(self.listener.clone()),
            peer,
            headers.clone(),
            Bytes::from_static(body.as_bytes()),
        )
        .await;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024)
            .await
            .expect("small response");
        (status, serde_json::from_slice(&bytes).ok())
    }

    async fn stop(self) {
        self.shutdown.cancel();
        self.workers.join_all().await;
    }
}

fn access(answer: &(StatusCode, Option<Value>)) -> Option<&str> {
    answer.1.as_ref()?.get("access")?.as_str()
}

#[tokio::test]
async fn without_a_pin_every_admitted_participant_may_open_host_controls() {
    let server = Server::start(None);
    let headers = server.headers().await;
    for body in ["{}", r#"{"pin":"1234"}"#] {
        let answer = server.ask(&headers, body).await;
        assert_eq!(
            answer.0,
            StatusCode::OK,
            "admitted participants are answered"
        );
        assert_eq!(access(&answer), Some("open"), "no PIN is asked for");
    }
    let mut stranger = headers.clone();
    stranger.remove(header::AUTHORIZATION);
    assert_eq!(
        server.ask(&stranger, "{}").await.0,
        StatusCode::UNAUTHORIZED,
        "a browser that never joined is refused"
    );
    server.stop().await;
}

#[tokio::test]
async fn with_a_pin_the_phone_must_enter_it_once_per_session() {
    let server = Server::start(Some("2580"));
    let headers = server.headers().await;
    let asked = server.ask(&headers, "{}").await;
    assert_eq!(
        access(&asked),
        Some("pin_needed"),
        "the phone is asked for the PIN"
    );
    let wrong = server.ask(&headers, r#"{"pin":"2581"}"#).await;
    assert_eq!(
        wrong.0,
        StatusCode::OK,
        "a wrong PIN is an answer, not an error"
    );
    assert_eq!(access(&wrong), Some("wrong_pin"), "a wrong PIN is refused");
    let right = server.ask(&headers, r#"{"pin":"2580"}"#).await;
    assert_eq!(
        access(&right),
        Some("open"),
        "the right PIN opens Host controls"
    );
    let again = server.ask(&headers, "{}").await;
    assert_eq!(
        access(&again),
        Some("open"),
        "this phone is not asked again"
    );
    let other = server.headers().await;
    assert_eq!(
        access(&server.ask(&other, "{}").await),
        Some("pin_needed"),
        "another participant still needs the PIN"
    );
    server.stop().await;
}

#[tokio::test]
async fn five_wrong_pins_in_a_row_pause_entry_for_a_minute() {
    let server = Server::start(Some("2580"));
    let headers = server.headers().await;
    for _ in 1..actor::host_gate::WRONG_TRIES {
        let answer = server.ask(&headers, r#"{"pin":"0000"}"#).await;
        assert_eq!(access(&answer), Some("wrong_pin"), "a free try");
    }
    let paused = server.ask(&headers, r#"{"pin":"0000"}"#).await;
    assert_eq!(
        access(&paused),
        Some("paused"),
        "the fifth wrong try pauses entry"
    );
    assert_eq!(
        paused
            .1
            .as_ref()
            .and_then(|body| body.get("retry_after_secs"))
            .and_then(Value::as_u64),
        Some(60),
        "the phone says how long to wait"
    );
    let right = server.ask(&headers, r#"{"pin":"2580"}"#).await;
    assert_eq!(access(&right), Some("paused"), "even the right PIN waits");
    server.stop().await;
}

#[tokio::test]
async fn foreign_pages_strangers_and_malformed_requests_are_refused() {
    let server = Server::start(Some("2580"));
    let headers = server.headers().await;
    let mut foreign = headers.clone();
    foreign.insert(
        header::ORIGIN,
        HeaderValue::from_static("http://evil.invalid"),
    );
    assert_eq!(
        server.ask(&foreign, r#"{"pin":"2580"}"#).await.0,
        StatusCode::FORBIDDEN,
        "another site cannot try PINs through a visitor's browser"
    );
    let mut unknown = headers.clone();
    unknown.insert(
        header::AUTHORIZATION,
        HeaderValue::from_static("Bearer 09090909090909090909090909090909"),
    );
    assert_eq!(
        server.ask(&unknown, r#"{"pin":"2580"}"#).await.0,
        StatusCode::UNAUTHORIZED,
        "a token this session never issued cannot try the PIN"
    );
    for body in [
        "",
        "[]",
        r#"{"pin":2580}"#,
        r#"{"pin":"2580","role":"host"}"#,
        "{\"pin\":\"11111111111111111111111111111111111111111111111111111111111111111\"}",
    ] {
        assert_eq!(
            server.ask(&headers, body).await.0,
            StatusCode::BAD_REQUEST,
            "{body:?} is not a host access request"
        );
    }
    assert_eq!(
        access(&server.ask(&headers, "{}").await),
        Some("pin_needed"),
        "refused requests counted as no tries and unlocked nothing"
    );
    server.stop().await;
}
