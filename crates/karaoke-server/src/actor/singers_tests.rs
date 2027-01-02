use std::collections::BTreeSet;

use karaoke_core::SongId;
use karaoke_protocol::{
    ErrorCode, Intent, ServerMessage, SessionToken, WireEvent, WireRejection, WireRole,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, ReceiptRequest, Session};

struct Phone {
    id: ConnectionId,
    frames: mpsc::Receiver<ServerMessage>,
    cancelled: CancellationToken,
    singer: u64,
    token: Option<SessionToken>,
}

fn session() -> Session {
    Session::with_token_source(
        BTreeSet::from([SongId::new("song.mp4".into()).unwrap()]),
        |id| Ok(SessionToken::new(u128::from(id).to_be_bytes())),
    )
}

fn join(session: &mut Session, role: WireRole) -> Phone {
    let (outbound, mut frames) = mpsc::channel(64);
    let cancelled = CancellationToken::new();
    let id = session
        .join(role, None, outbound, cancelled.clone())
        .unwrap();
    let ServerMessage::Welcome {
        client_id, token, ..
    } = frames.try_recv().unwrap()
    else {
        panic!("welcome")
    };
    Phone {
        id,
        frames,
        cancelled,
        singer: client_id,
        token,
    }
}

fn send(session: &mut Session, phone: &Phone, command_id: u64, command: Intent) {
    session.command(
        phone.id,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command,
        },
    );
}

fn frames(phone: &mut Phone) -> Vec<ServerMessage> {
    std::iter::from_fn(|| phone.frames.try_recv().ok()).collect()
}

fn add(session: &mut Session, phone: &Phone, command_id: u64) {
    send(
        session,
        phone,
        command_id,
        Intent::AddToQueue {
            song_id: "song.mp4".into(),
        },
    );
}

#[test]
fn host_queues_for_and_hands_songs_to_other_singers() {
    let mut session = session();
    let mut host = join(&mut session, WireRole::Host);
    let guest = join(&mut session, WireRole::Guest);
    add(&mut session, &host, 1);
    send(
        &mut session,
        &host,
        2,
        Intent::AddToQueueFor {
            song_id: "song.mp4".into(),
            singer: guest.singer,
        },
    );
    let entry = session.state.pending()[0].id;
    assert_eq!(session.state.pending()[0].singer.get(), guest.singer);
    send(
        &mut session,
        &host,
        3,
        Intent::SetEntrySinger {
            entry: entry.get(),
            singer: host.singer,
        },
    );
    assert_eq!(session.state.pending()[0].singer.get(), host.singer);
    assert!(frames(&mut host).iter().any(|frame| matches!(
        frame,
        ServerMessage::Event { events, .. }
            if events.contains(&WireEvent::EntrySingerChanged { entry_id: entry.get(), singer_id: host.singer })
    )));
}

#[test]
fn guests_cannot_use_host_singer_controls() {
    let mut session = session();
    let host = join(&mut session, WireRole::Host);
    let mut guest = join(&mut session, WireRole::Guest);
    frames(&mut guest);
    send(
        &mut session,
        &guest,
        1,
        Intent::RenameSinger {
            singer: host.singer,
            name: "Boss".into(),
        },
    );
    assert!(frames(&mut guest).iter().any(|frame| matches!(
        frame,
        ServerMessage::Rejected {
            reason: WireRejection::Forbidden,
            ..
        }
    )));
}

#[test]
fn a_removed_singer_loses_their_songs_token_and_connection() {
    let mut session = session();
    let host = join(&mut session, WireRole::Host);
    let mut guest = join(&mut session, WireRole::Guest);
    add(&mut session, &host, 1);
    add(&mut session, &guest, 1);
    add(&mut session, &guest, 2);
    send(
        &mut session,
        &host,
        2,
        Intent::RenameSinger {
            singer: guest.singer,
            name: "Mei".into(),
        },
    );
    assert_eq!(
        session
            .state
            .display_name(karaoke_core::ClientId::new(guest.singer))
            .map(karaoke_core::DisplayName::as_str),
        Some("Mei")
    );
    frames(&mut guest);
    send(
        &mut session,
        &host,
        3,
        Intent::RemoveSinger {
            singer: guest.singer,
        },
    );
    assert_eq!(session.state.pending(), []);
    assert!(guest.cancelled.is_cancelled());
    assert!(frames(&mut guest).iter().any(|frame| matches!(
        frame,
        ServerMessage::Error {
            code: ErrorCode::InvalidSession,
            ..
        }
    )));
    let (outbound, mut rejoined) = mpsc::channel(8);
    assert!(
        session
            .join(
                WireRole::Guest,
                guest.token,
                outbound,
                CancellationToken::new()
            )
            .is_none(),
        "the old token no longer works"
    );
    assert!(matches!(
        rejoined.try_recv(),
        Ok(ServerMessage::Error {
            code: ErrorCode::InvalidSession,
            ..
        })
    ));
}

fn add_singer(session: &mut Session, phone: &Phone, command_id: u64, name: &str, picture: u8) {
    let name = name.into();
    send(
        session,
        phone,
        command_id,
        Intent::AddSinger { name, picture },
    );
}

fn rejected(phone: &mut Phone, expected: WireRejection) -> bool {
    frames(phone)
        .iter()
        .any(|frame| matches!(frame, ServerMessage::Rejected { reason, .. } if *reason == expected))
}

#[test]
fn only_the_host_adds_singers_without_a_phone_and_names_are_checked() {
    let mut session = session();
    let mut host = join(&mut session, WireRole::Host);
    let mut guest = join(&mut session, WireRole::Guest);
    frames(&mut host);
    frames(&mut guest);
    add_singer(&mut session, &guest, 1, "Grandma", 4);
    assert!(rejected(&mut guest, WireRejection::Forbidden));
    add_singer(&mut session, &host, 1, " ", 0);
    assert!(rejected(&mut host, WireRejection::InvalidCommand));
    assert_eq!(session.state.singers().count(), 2, "nobody was added");
}

#[test]
fn the_host_adds_a_singer_without_a_phone_and_queues_for_them() {
    let mut session = session();
    let host = join(&mut session, WireRole::Host);
    let mut guest = join(&mut session, WireRole::Guest);
    frames(&mut guest);
    add_singer(&mut session, &host, 1, "Grandma", 4);
    let grandma = karaoke_core::ClientId::new(guest.singer + 1);
    assert_eq!(
        session
            .state
            .display_name(grandma)
            .map(karaoke_core::DisplayName::as_str),
        Some("Grandma"),
        "she takes the next singer number"
    );
    assert!(session.state.is_phoneless(grandma));
    assert!(frames(&mut guest).iter().any(|frame| matches!(
        frame,
        ServerMessage::Event { events, .. } if events.iter().any(|event| matches!(
            event,
            WireEvent::SingerChanged { singer } if singer.name == "Grandma" && singer.no_phone
        ))
    )));
    send(
        &mut session,
        &host,
        2,
        Intent::AddToQueueFor {
            song_id: "song.mp4".into(),
            singer: grandma.get(),
        },
    );
    assert_eq!(
        session.state.current().map(|current| current.entry.singer),
        Some(grandma),
        "the host queued her song"
    );
    let next = join(&mut session, WireRole::Guest);
    assert_eq!(
        next.singer,
        grandma.get() + 1,
        "the next phone gets a new number"
    );
}

#[test]
fn a_guest_who_leaves_loses_their_songs_token_and_connection() {
    let mut session = session();
    let host = join(&mut session, WireRole::Host);
    let mut guest = join(&mut session, WireRole::Guest);
    add(&mut session, &host, 1);
    add(&mut session, &guest, 1);
    frames(&mut guest);
    send(&mut session, &guest, 2, Intent::LeaveSession);
    assert_eq!(session.state.pending(), [], "their waiting song goes");
    assert_eq!(
        session
            .state
            .display_name(karaoke_core::ClientId::new(guest.singer)),
        None
    );
    assert!(guest.cancelled.is_cancelled());
    assert!(frames(&mut guest).iter().any(|frame| matches!(
        frame,
        ServerMessage::Error {
            code: ErrorCode::InvalidSession,
            ..
        }
    )));
    let (outbound, _rejoined) = mpsc::channel(8);
    assert!(
        session
            .join(
                WireRole::Guest,
                guest.token,
                outbound,
                CancellationToken::new()
            )
            .is_none(),
        "the old token no longer works"
    );
}
