use std::{collections::BTreeSet, sync::Arc};

use futures_util::FutureExt as _;
use karaoke_core::SongId;
use karaoke_library::{ScanReport, Song};
use karaoke_protocol::{Intent, LibraryQuery, ServerMessage, WireRejection, WireRole};
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, ReceiptRequest, Session, TitleAsk, TitleMessage, TitleParserSetup};
use crate::library_worker::Scanned;

const UNSPLIT: &str = "周杰伦 晴天 KTV伴奏";
const OTHER: &str = "Alpha";
const SPLIT: &str = "Adele - Hello";

struct Room {
    session: Session,
    paused: watch::Receiver<bool>,
    wake: Arc<Notify>,
}

fn room() -> Room {
    let (requests, _rx) = mpsc::channel(1);
    let mut session = Session::new(BTreeSet::new());
    session.library.configure(requests);
    let (saved, _parsed) = watch::channel(crate::song_names::Names::new());
    session
        .names
        .configure_parsed(Some((crate::song_names::Names::new(), saved)));
    let (pause, paused) = watch::channel(false);
    let wake = Arc::new(Notify::new());
    session.title_parser.configure(Some(TitleParserSetup {
        model: "qwen3:8b".to_owned(),
        paused: (false, pause),
        wake: Arc::clone(&wake),
    }));
    let songs = [UNSPLIT, OTHER, SPLIT]
        .into_iter()
        .map(|name| Song::from_id(SongId::new(format!("{name}.mp4")).unwrap()).unwrap())
        .collect();
    session.library_scanned(Ok(Scanned::from(ScanReport {
        songs,
        warnings: Vec::new(),
    })));
    Room {
        session,
        paused,
        wake,
    }
}

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, mut frames) = mpsc::channel(64);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
        .expect("joins");
    while frames.try_recv().is_ok() {}
    (id, frames)
}

fn send(session: &mut Session, id: ConnectionId, command: Intent) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    session.command(
        id,
        ReceiptRequest {
            command_id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            expected_revision: None,
            command,
        },
    );
}

fn rejected(frames: &mut mpsc::Receiver<ServerMessage>) -> Option<WireRejection> {
    std::iter::from_fn(|| frames.try_recv().ok()).find_map(|frame| {
        if let ServerMessage::Rejected { reason, .. } = frame {
            Some(reason)
        } else {
            None
        }
    })
}

fn next(session: &mut Session) -> Option<TitleAsk> {
    let (reply, mut answer) = oneshot::channel();
    session.title_message(TitleMessage::Next(reply));
    answer.try_recv().expect("answered at once")
}

/// Answers like a model that splits the Chinese title and invents for the rest.
fn answer(session: &mut Session, ask: TitleAsk) {
    let split = if ask.title == UNSPLIT {
        ("周杰伦", "晴天")
    } else {
        ("Nobody", "Nothing")
    };
    session.title_message(TitleMessage::Answered(
        ask,
        Some((Some(split.0.to_owned()), split.1.to_owned())),
    ));
}

#[test]
fn the_host_sees_what_the_parser_did_and_which_names_are_its_guesses() {
    let Room { mut session, .. } = room();
    let status = session
        .library_page(&LibraryQuery::default())
        .title_parser
        .expect("on");
    assert_eq!((status.model.as_str(), status.paused), ("qwen3:8b", false));
    assert_eq!(
        (status.split, status.unsplit, status.waiting),
        (0, 0, 2),
        "two unsure titles wait"
    );
    for _ in 0_u8..2 {
        let ask = next(&mut session).expect("a title waits");
        answer(&mut session, ask);
    }
    session.title_message(TitleMessage::Unreachable(Some(1_767_139_200)));
    let page = session.library_page(&LibraryQuery::default());
    let status = page.title_parser.expect("on");
    assert_eq!((status.split, status.unsplit, status.waiting), (1, 1, 0));
    assert_eq!(
        status.retry_at,
        Some(1_767_139_200),
        "when it tries Ollama again"
    );
    let guesses: Vec<_> = page
        .songs
        .iter()
        .filter(|song| song.ai_guess)
        .map(|song| song.title.as_str())
        .collect();
    assert_eq!(guesses, [UNSPLIT], "only the split song is marked");
}

#[test]
fn a_paused_parser_asks_nothing_and_remembers_it() {
    let Room {
        mut session,
        paused,
        wake,
    } = room();
    let (host, _frames) = join(&mut session, WireRole::Host);
    send(
        &mut session,
        host,
        Intent::PauseTitleParser { paused: true },
    );
    assert!(*paused.borrow(), "saved for later sessions");
    assert_eq!(next(&mut session), None, "paused");
    assert!(
        session
            .library_page(&LibraryQuery::default())
            .title_parser
            .is_some_and(|status| status.paused)
    );
    send(
        &mut session,
        host,
        Intent::PauseTitleParser { paused: false },
    );
    assert!(!*paused.borrow());
    assert!(
        wake.notified().now_or_never().is_some(),
        "resuming wakes the parser"
    );
    assert!(next(&mut session).is_some(), "asks again");
}

#[test]
fn ask_again_forgets_one_answer_and_puts_that_song_first() {
    let Room { mut session, .. } = room();
    let (host, _frames) = join(&mut session, WireRole::Host);
    while let Some(ask) = next(&mut session) {
        answer(&mut session, ask);
    }
    let song = SongId::new(format!("{UNSPLIT}.mp4")).unwrap();
    let split = SongId::new(format!("{SPLIT}.mp4")).unwrap();
    send(
        &mut session,
        host,
        Intent::ReparseTitle {
            song_id: split.as_str().to_owned(),
        },
    );
    assert_eq!(
        next(&mut session).map(|ask| ask.song),
        Some(split),
        "a song the rules split can still be asked about"
    );
    send(
        &mut session,
        host,
        Intent::ReparseTitle {
            song_id: song.as_str().to_owned(),
        },
    );
    let page = session.library_page(&LibraryQuery::default());
    assert!(
        !page.songs.iter().any(|entry| entry.ai_guess),
        "the old guess is gone"
    );
    assert_eq!(next(&mut session).map(|ask| ask.song), Some(song));
}

#[test]
fn guests_cannot_steer_the_parser_and_unknown_songs_are_refused() {
    let Room { mut session, .. } = room();
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    send(
        &mut session,
        guest,
        Intent::PauseTitleParser { paused: true },
    );
    assert_eq!(rejected(&mut guest_frames), Some(WireRejection::Forbidden));
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    send(
        &mut session,
        host,
        Intent::ReparseTitle {
            song_id: "Gone.mp4".to_owned(),
        },
    );
    assert_eq!(rejected(&mut host_frames), Some(WireRejection::UnknownSong));
}
