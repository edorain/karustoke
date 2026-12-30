use std::{collections::BTreeSet, sync::Arc};

use karaoke_core::SongId;
use karaoke_library::{ScanReport, Song};
use karaoke_protocol::{Intent, LibraryQuery, ServerMessage, WireRejection, WireRole};
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, DetailsMessage, DetailsTurn, ReceiptRequest, Session};
use crate::library_worker::Scanned;

const DOWNLOAD: &str = "Dust and Ashes 林俊杰 JJ Lin [abcdefghij0].mp4";

fn room() -> (Session, watch::Receiver<crate::song_names::Names>) {
    let (requests, _rx) = mpsc::channel(1);
    let mut session = Session::new(BTreeSet::new());
    session.library.configure(requests);
    let (saved, names) = watch::channel(crate::song_names::Names::new());
    session
        .names
        .configure(crate::song_names::Names::new(), saved);
    let songs = [DOWNLOAD, "Alpha.mp4", "Beta.mp4"]
        .into_iter()
        .map(|name| Song::from_id(SongId::new(name.into()).unwrap()).unwrap())
        .collect();
    session.library_scanned(Ok(Scanned::from(ScanReport {
        songs,
        warnings: Vec::new(),
    })));
    (session, names)
}

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, mut frames) = mpsc::channel(64);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
        .expect("joins");
    while frames.try_recv().is_ok() {}
    (id, frames)
}

fn send(session: &mut Session, id: ConnectionId, command_id: u64, command: Intent) {
    session.command(
        id,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command,
        },
    );
}

fn rejection(frames: &mut mpsc::Receiver<ServerMessage>) -> Option<WireRejection> {
    std::iter::from_fn(|| frames.try_recv().ok()).find_map(|frame| {
        if let ServerMessage::Rejected { reason, .. } = frame {
            Some(reason)
        } else {
            None
        }
    })
}

fn edit(title: &str, artist: &str, song: &str) -> Intent {
    Intent::EditSongDetails {
        song_id: song.to_owned(),
        title: title.to_owned(),
        artist: artist.to_owned(),
    }
}

#[test]
fn a_host_names_a_song_and_the_page_shows_and_sorts_by_it() {
    let (mut session, saved) = room();
    let (host, _frames) = join(&mut session, WireRole::Host);
    send(
        &mut session,
        host,
        1,
        edit(" Aardvark ", "Someone", "Beta.mp4"),
    );
    let page = session.library_page(&LibraryQuery::default());
    let beta = page
        .songs
        .iter()
        .find(|song| song.song_id == "Beta.mp4")
        .unwrap();
    assert_eq!(beta.parsed.title, "Aardvark");
    assert_eq!(beta.parsed.artist.as_deref(), Some("Someone"));
    assert!(beta.parsed.sure);
    assert_eq!(page.songs[0].song_id, "Beta.mp4", "it now files under A");
    assert_eq!(saved.borrow().len(), 1, "the name is saved");

    send(&mut session, host, 2, edit("", "", "Beta.mp4"));
    let page = session.library_page(&LibraryQuery::default());
    let beta = page
        .songs
        .iter()
        .find(|song| song.song_id == "Beta.mp4")
        .unwrap();
    assert_eq!(
        beta.parsed.title, "Beta",
        "an empty name goes back to the automatic one"
    );
    assert!(saved.borrow().is_empty());
}

#[test]
fn guests_and_unknown_songs_cannot_be_edited() {
    let (mut session, saved) = room();
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    send(&mut session, guest, 1, edit("Mine", "", "Beta.mp4"));
    assert_eq!(rejection(&mut guest_frames), Some(WireRejection::Forbidden));
    let (host, mut frames) = join(&mut session, WireRole::Host);
    send(&mut session, host, 2, edit("Gone", "", "Missing.mp4"));
    assert_eq!(rejection(&mut frames), Some(WireRejection::UnknownSong));
    send(
        &mut session,
        host,
        3,
        edit(&"x".repeat(201), "", "Beta.mp4"),
    );
    assert_eq!(rejection(&mut frames), Some(WireRejection::InvalidCommand));
    assert!(saved.borrow().is_empty());
}

#[test]
fn a_host_refresh_goes_first_and_waits_only_for_downloads() {
    let (mut session, _saved) = room();
    let wake = Arc::new(Notify::new());
    session.library.details_wake = Some(Arc::clone(&wake));
    let (host, mut frames) = join(&mut session, WireRole::Host);
    send(
        &mut session,
        host,
        1,
        Intent::RefreshSongDetails {
            song_id: "Alpha.mp4".into(),
        },
    );
    assert_eq!(
        rejection(&mut frames),
        Some(WireRejection::InvalidCommand),
        "only downloads have a video"
    );
    send(
        &mut session,
        host,
        2,
        Intent::RefreshSongDetails {
            song_id: DOWNLOAD.into(),
        },
    );
    send(
        &mut session,
        host,
        3,
        Intent::RefreshSongDetails {
            song_id: DOWNLOAD.into(),
        },
    );
    let ask = |session: &mut Session| {
        let (reply, mut answer) = oneshot::channel();
        session.details_message(DetailsMessage::Next(reply));
        answer.try_recv().unwrap()
    };
    let turn = ask(&mut session);
    assert!(
        matches!(&turn, DetailsTurn::Fetch(video) if video.as_str() == "abcdefghij0"),
        "the refresh goes first, got {turn:?}"
    );
    assert_eq!(
        session.library.details_refresh.len(),
        0,
        "asked twice, fetched once"
    );
}
