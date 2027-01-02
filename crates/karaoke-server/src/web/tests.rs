use std::time::Duration;

use axum::http::{HeaderMap, HeaderValue, header};
use karaoke_protocol::WireRole;
use tokio::{sync::mpsc, time::Instant};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::config::Endpoint;

use super::{CommandBudget, Listener, authorized};

#[tokio::test]
async fn phone_page_and_assets_are_embedded_and_same_origin() {
    use axum::body::to_bytes;

    let response = super::phone::page();
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/html; charset=utf-8",
        "root serves HTML"
    );
    let page = to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("embedded HTML");
    let html = std::str::from_utf8(&page).expect("UTF-8 HTML");
    assert!(
        html.contains(r#"href="/assets/karaoke.css""#),
        "style is bundled at the same origin"
    );
    assert!(
        html.contains(r#"src="/assets/phone.mjs""#),
        "script is bundled at the same origin"
    );
    assert!(
        !html.contains("https://"),
        "the phone page has no external asset dependency"
    );
    assert_eq!(
        super::phone::session_script().headers()[header::CONTENT_TYPE],
        "text/javascript; charset=utf-8",
        "the wire client is a JavaScript module"
    );
}

#[test]
fn every_module_that_the_phone_script_imports_is_served() {
    let script = include_str!("../../assets/phone.mjs");
    let imported: Vec<_> = script
        .lines()
        .filter_map(|line| line.strip_prefix("import "))
        .filter_map(|line| line.split('"').nth(1))
        .filter_map(|path| path.strip_prefix("./"))
        .collect();
    for module in imported {
        let path = format!("/assets/{module}");
        let served = [
            "/assets/session.mjs",
            "/assets/localization.mjs",
            "/assets/settings.mjs",
        ]
        .contains(&path.as_str())
            || super::phone::PHONE_MODULES
                .iter()
                .any(|(served, _)| *served == path);
        assert!(served, "{path} is imported by phone.mjs but not served");
    }
}

#[test]
fn host_checks_loopback_host_and_origin_without_trusting_forwarded_headers() {
    let (actor, _mailbox) = mpsc::channel(1);
    let listener = Listener {
        endpoint: Endpoint {
            bind: "127.0.0.1:8788".parse().expect("valid address"),
            authority: "127.0.0.1:8788".to_owned(),
            origin: "http://127.0.0.1:8788".to_owned(),
            gateway: None,
        },
        role: WireRole::Host,
        invitation: crate::web::TEST_INVITATION,
        actor,
        shutdown: CancellationToken::new(),
        connections: TaskTracker::new(),
        debug_state: false,
        host_pin: None,
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8788"));
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("http://127.0.0.1:8788"),
    );
    headers.insert("x-forwarded-for", HeaderValue::from_static("127.0.0.1"));
    let peer = "127.0.0.1:40000".parse().expect("loopback peer");
    assert!(
        authorized(&listener, peer, &headers),
        "allowed host and origin can upgrade"
    );
    let remote = "192.0.2.1:40000".parse().expect("non-loopback peer");
    assert!(
        !authorized(&listener, remote, &headers),
        "a forwarded header cannot grant local authority"
    );
    headers.append(
        header::ORIGIN,
        HeaderValue::from_static("http://other.invalid"),
    );
    assert!(
        !authorized(&listener, peer, &headers),
        "duplicate origin headers fail closed"
    );
}

#[test]
fn host_behind_a_published_port_trusts_only_loopback_and_the_named_gateway() {
    let (actor, _mailbox) = mpsc::channel(1);
    let listener = Listener {
        endpoint: Endpoint {
            bind: "0.0.0.0:8788".parse().expect("valid address"),
            authority: "127.0.0.1:8788".to_owned(),
            origin: "http://127.0.0.1:8788".to_owned(),
            gateway: Some("10.187.87.1".parse().expect("valid gateway")),
        },
        role: WireRole::Host,
        invitation: crate::web::TEST_INVITATION,
        actor,
        shutdown: CancellationToken::new(),
        connections: TaskTracker::new(),
        debug_state: false,
        host_pin: None,
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8788"));
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("http://127.0.0.1:8788"),
    );
    for (peer, local, why) in [
        (
            "10.187.87.1:40000",
            true,
            "Docker relays the published local port from the gateway",
        ),
        (
            "[::ffff:10.187.87.1]:40000",
            true,
            "a mapped gateway address is the same machine",
        ),
        (
            "127.0.0.1:40000",
            true,
            "a player in the container itself stays local",
        ),
        (
            "10.187.87.3:40000",
            false,
            "another container on the network is not this machine",
        ),
        (
            "192.168.1.30:40000",
            false,
            "a LAN device routed to the container keeps its address",
        ),
    ] {
        let peer = peer.parse().expect("valid peer");
        assert_eq!(authorized(&listener, peer, &headers), local, "{why}");
    }
    assert!(
        !listener
            .endpoint
            .local_peer("10.187.87.2".parse().expect("valid address")),
        "only the one named address is trusted"
    );
}

#[test]
fn command_budget_allows_a_burst_then_refills_at_twenty_per_second() {
    let initial = Instant::now();
    let mut budget = CommandBudget::new(initial);
    for _ in 0_u8..40 {
        assert!(budget.take(initial), "the initial burst is admitted");
    }
    assert!(
        !budget.take(initial),
        "a command over the burst returns busy"
    );
    let early = initial
        .checked_add(Duration::from_millis(49))
        .expect("small interval");
    assert!(!budget.take(early), "the next slot is not ready");
    let ready = initial
        .checked_add(Duration::from_millis(50))
        .expect("small interval");
    assert!(
        budget.take(ready),
        "one additional command is admitted every 50ms"
    );
    assert!(!budget.take(ready), "the credit was spent");
}

#[tokio::test]
async fn library_handler_returns_search_results_from_the_actor() {
    use std::collections::BTreeSet;

    use axum::{
        body::to_bytes,
        extract::{ConnectInfo, Query, State},
        http::StatusCode,
    };
    use karaoke_core::SongId;
    use karaoke_library::{ScanReport, Song};
    use karaoke_protocol::LibraryQuery;
    use tokio::task::JoinSet;

    use crate::{
        actor::{self, Message},
        library_worker::Scanned,
    };

    let (actor, mailbox) = mpsc::channel(3);
    let shutdown = CancellationToken::new();
    let stop = shutdown.clone();
    let mut workers = JoinSet::new();
    workers.spawn(async move { actor::run(mailbox, stop, BTreeSet::new()).await });
    let listener = guest_listener(actor.clone(), shutdown.clone());
    let report = ScanReport {
        songs: vec![Song {
            id: SongId::new("Étoile.MP4".to_owned()).expect("valid song ID"),
            title: "Étoile".to_owned(),
        }],
        warnings: Vec::new(),
    };
    actor
        .send(Message::LibraryScanned(Ok(Scanned::from(report))))
        .await
        .expect("post catalog");
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
    headers.insert(header::AUTHORIZATION, admitted_header(&actor).await);
    let peer = ConnectInfo("127.0.0.1:44000".parse().expect("valid peer"));
    let query = Query(LibraryQuery {
        q: Some("e\u{301}TO".to_owned()),
        ..LibraryQuery::default()
    });
    let response = super::browse_library(State(listener), peer, headers, query).await;
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "browse returns a JSON page"
    );
    let bytes = to_bytes(response.into_body(), 4096)
        .await
        .expect("small response");
    let json = std::str::from_utf8(&bytes).expect("UTF-8 response");
    assert!(
        json.contains(r#""song_id":"Étoile.MP4","title":"Étoile""#),
        "the page exposes the original ID and title"
    );
    shutdown.cancel();
    workers.join_all().await;
}

fn guest_listener(
    actor: mpsc::Sender<crate::actor::Message>,
    shutdown: CancellationToken,
) -> Listener {
    Listener {
        endpoint: Endpoint {
            bind: "127.0.0.1:8787".parse().expect("valid address"),
            authority: "127.0.0.1:8787".to_owned(),
            origin: "http://127.0.0.1:8787".to_owned(),
            gateway: None,
        },
        role: WireRole::Guest,
        invitation: crate::web::TEST_INVITATION,
        actor,
        shutdown,
        connections: TaskTracker::new(),
        debug_state: false,
        host_pin: None,
    }
}

#[tokio::test]
async fn guest_catalog_requires_an_admitted_participant() {
    use axum::{
        extract::{ConnectInfo, Query, State},
        http::StatusCode,
    };
    use karaoke_protocol::LibraryQuery;

    let (actor, mut mailbox) = mpsc::channel(1);
    let listener = guest_listener(actor, CancellationToken::new());
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
    let peer = ConnectInfo("127.0.0.1:44000".parse().unwrap());
    let response = tokio::select! {
        response = super::browse_library(State(listener), peer, headers, Query(LibraryQuery::default())) => response,
        message = mailbox.recv() => panic!("unauthenticated request reached the actor: {}", message.is_some()),
    };
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

pub(super) async fn admitted_header(actor: &mpsc::Sender<crate::actor::Message>) -> HeaderValue {
    use crate::actor::Message;
    use karaoke_protocol::ServerMessage;
    use tokio::sync::oneshot;
    let (outbound, mut incoming) = mpsc::channel(64);
    let (response, joined) = oneshot::channel();
    actor
        .send(Message::Join(crate::actor::JoinRequest {
            role: WireRole::Guest,
            token: None,
            pin_gated: false,
            outbound,
            cancelled: CancellationToken::new(),
            response,
        }))
        .await
        .unwrap();
    joined.await.unwrap().unwrap();
    let ServerMessage::Welcome {
        token: Some(token), ..
    } = incoming.recv().await.unwrap()
    else {
        panic!("actor must issue a participant token");
    };
    format!("Bearer {}", String::from(token)).parse().unwrap()
}

#[test]
fn exit_requires_local_host_with_matching_origin() {
    use axum::http::StatusCode;

    let (actor, _mailbox) = mpsc::channel(1);
    let shutdown = CancellationToken::new();
    let mut listener = guest_listener(actor, shutdown.clone());
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("http://127.0.0.1:8787"),
    );
    let local = "127.0.0.1:40000".parse().unwrap();
    let remote = "192.0.2.1:40000".parse().unwrap();

    assert_eq!(
        super::exit_session(&listener, local, &headers),
        StatusCode::FORBIDDEN
    );
    listener.role = WireRole::Host;
    assert_eq!(
        super::exit_session(&listener, remote, &headers),
        StatusCode::FORBIDDEN
    );
    let mut wrong = headers.clone();
    wrong.insert(
        header::ORIGIN,
        HeaderValue::from_static("http://other.invalid"),
    );
    assert_eq!(
        super::exit_session(&listener, local, &wrong),
        StatusCode::FORBIDDEN
    );
    assert!(!shutdown.is_cancelled());
    assert_eq!(
        super::exit_session(&listener, local, &headers),
        StatusCode::NO_CONTENT
    );
    assert!(shutdown.is_cancelled());
}

struct CoverFixture {
    _library: tempfile::TempDir,
    state: super::art::ArtListener,
    actor: mpsc::Sender<crate::actor::Message>,
    shutdown: CancellationToken,
    workers: tokio::task::JoinSet<()>,
}

fn cover_fixture() -> CoverFixture {
    use std::collections::BTreeSet;

    use karaoke_library::FileMediaStore;

    let library = tempfile::tempdir().expect("library");
    let folder = library.path().join(karaoke_library::DETAILS_FOLDER);
    std::fs::create_dir(&folder).expect("details folder");
    std::fs::write(folder.join("abcdefghij0.jpg"), b"\xff\xd8 cover").expect("cover");
    std::fs::write(folder.join("abcdefghij1.jpg"), b"<svg/>").expect("not a jpeg");
    let store = FileMediaStore::new(library.path().to_str().expect("UTF-8").into());
    let (actor, mailbox) = mpsc::channel(3);
    let shutdown = CancellationToken::new();
    let stop = shutdown.clone();
    let mut workers = tokio::task::JoinSet::new();
    workers.spawn(async move { crate::actor::run(mailbox, stop, BTreeSet::new()).await });
    let state = super::art::ArtListener {
        listener: guest_listener(actor.clone(), shutdown.clone()),
        store,
    };
    CoverFixture {
        _library: library,
        state,
        actor,
        shutdown,
        workers,
    }
}

async fn cover_status(
    fixture: &CoverFixture,
    admitted: bool,
    video: &str,
) -> axum::response::Response {
    use axum::extract::{ConnectInfo, Query, State};
    use karaoke_protocol::CoverQuery;

    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
    if admitted {
        headers.insert(header::AUTHORIZATION, admitted_header(&fixture.actor).await);
    }
    super::art::cover(
        State(fixture.state.clone()),
        ConnectInfo("127.0.0.1:44000".parse().expect("valid peer")),
        headers,
        Query(CoverQuery {
            video: video.to_owned(),
        }),
    )
    .await
}

#[tokio::test]
async fn covers_need_a_session_and_a_kept_jpeg() {
    use axum::http::StatusCode;

    let fixture = cover_fixture();
    let refused = cover_status(&fixture, false, "abcdefghij0").await;
    assert_eq!(
        refused.status(),
        StatusCode::UNAUTHORIZED,
        "guests need a session"
    );
    for video in ["abcdefghij1", "abcdefghij2", "../../etc"] {
        let missing = cover_status(&fixture, true, video).await;
        assert_eq!(
            missing.status(),
            StatusCode::NOT_FOUND,
            "{video} has no JPEG cover"
        );
    }
    fixture.shutdown.cancel();
    fixture.workers.join_all().await;
}

#[tokio::test]
async fn covers_are_served_to_admitted_participants() {
    use axum::{body::to_bytes, http::StatusCode};

    let fixture = cover_fixture();
    let served = cover_status(&fixture, true, "abcdefghij0").await;
    assert_eq!(
        served.status(),
        StatusCode::OK,
        "an admitted guest gets the cover"
    );
    assert_eq!(
        served.headers()[header::CONTENT_TYPE],
        "image/jpeg",
        "served as JPEG"
    );
    let bytes = to_bytes(served.into_body(), 4096)
        .await
        .expect("small cover");
    assert_eq!(&bytes[..], b"\xff\xd8 cover", "the kept picture");
    fixture.shutdown.cancel();
    fixture.workers.join_all().await;
}

// The logo, tab icon and home-screen icons are files the pages link by path, so each linked path
// must be one the server serves, and each served file must say what it is.
#[test]
fn every_brand_file_that_a_page_links_is_served_with_its_type() {
    let pages = [
        include_str!("../../assets/karaoke.html"),
        include_str!("../../assets/karaoke.css"),
        include_str!("../../assets/tv.html"),
        include_str!("../../assets/brand/manifest.webmanifest"),
    ];
    let linked: Vec<_> = pages
        .iter()
        .flat_map(|page| {
            page.split('"')
                .filter(|part| part.starts_with("/assets/brand/"))
        })
        .collect();
    assert!(!linked.is_empty(), "the pages link the brand files");
    for path in linked {
        let served = super::phone::BRAND_FILES
            .iter()
            .find(|(served, _, _)| *served == path);
        let Some((_, content_type, body)) = served else {
            panic!("{path} is linked but not served");
        };
        assert!(!body.is_empty(), "{path} has content");
        let expected = match path.rsplit('.').next() {
            Some("svg") => "image/svg+xml",
            Some("png") => "image/png",
            Some("webp") => "image/webp",
            Some("webmanifest") => "application/manifest+json",
            other => panic!("{path} has an unexpected kind {other:?}"),
        };
        assert_eq!(*content_type, expected, "{path}");
    }
}

#[test]
fn both_pages_name_their_tab_icon_and_the_phone_page_its_home_screen_icons() {
    let phone = include_str!("../../assets/karaoke.html");
    let tv = include_str!("../../assets/tv.html");
    for page in [phone, tv] {
        assert!(page.contains(
            r#"<link rel="icon" href="/assets/brand/favicon.svg" type="image/svg+xml">"#
        ));
    }
    assert!(phone.contains(r#"<link rel="apple-touch-icon" href="/assets/brand/icon-180.png">"#));
    assert!(phone.contains(r#"<link rel="manifest" href="/assets/brand/manifest.webmanifest">"#));
}

#[tokio::test]
async fn about_names_the_build_only_to_an_admitted_participant() {
    use std::{collections::BTreeSet, sync::Arc};

    use axum::{
        body::to_bytes,
        extract::{ConnectInfo, State},
        http::StatusCode,
    };
    use tokio::task::JoinSet;

    use super::about::{AboutListener, about};

    let (actor, mailbox) = mpsc::channel(3);
    let shutdown = CancellationToken::new();
    let stop = shutdown.clone();
    let mut workers = JoinSet::new();
    workers.spawn(async move { crate::actor::run(mailbox, stop, BTreeSet::new()).await });
    let facts = karaoke_protocol::About {
        version: "0.1.0+87".to_owned(),
        commit: Some("15f4519".to_owned()),
        ..karaoke_protocol::About::default()
    };
    let state = AboutListener {
        listener: guest_listener(actor.clone(), shutdown.clone()),
        about: Arc::new(facts),
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
    let peer = || ConnectInfo("127.0.0.1:44000".parse().expect("valid peer"));
    let response = about(State(state.clone()), peer(), headers.clone()).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "no token");
    headers.insert(header::AUTHORIZATION, admitted_header(&actor).await);
    let response = about(State(state), peer(), headers).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let bytes = to_bytes(response.into_body(), 4096)
        .await
        .expect("small response");
    let json = std::str::from_utf8(&bytes).expect("UTF-8 response");
    assert!(
        json.contains(r#""version":"0.1.0+87","commit":"15f4519""#),
        "{json}"
    );
    shutdown.cancel();
    workers.join_all().await;
}
