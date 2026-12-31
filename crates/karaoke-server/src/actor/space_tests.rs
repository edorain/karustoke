use std::collections::{BTreeMap, BTreeSet};

use karaoke_core::SongId;
use karaoke_protocol::{ServerMessage, SessionToken, WireRole};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, OUTBOUND_CAPACITY, Session};

fn song(name: &str) -> SongId {
    SongId::new(name.to_owned()).expect("fixture")
}

fn join(
    session: &mut Session,
    role: WireRole,
    token: Option<SessionToken>,
) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (sender, receiver) = mpsc::channel(OUTBOUND_CAPACITY);
    let id = session
        .join(role, token, sender, CancellationToken::new())
        .expect("connect");
    (id, receiver)
}

fn space_frames(frames: &mut mpsc::Receiver<ServerMessage>) -> Vec<(u64, Vec<String>)> {
    let mut seen = Vec::new();
    while let Ok(frame) = frames.try_recv() {
        if let ServerMessage::LibrarySpace {
            used_bytes, songs, ..
        } = frame
        {
            seen.push((
                used_bytes,
                songs.into_iter().map(|song| song.song_id).collect(),
            ));
        }
    }
    seen
}

fn library(names: &[&str], sizes: &[u64], last_sung: &[(&str, i64)]) -> Session {
    let mut session = Session::new(BTreeSet::new());
    session.space.limit = Some(100);
    let times = last_sung
        .iter()
        .map(|(name, time)| (crate::play_counts::key(&song(name)), *time))
        .collect();
    session
        .plays
        .configure_last_sung((times, watch::channel(BTreeMap::new()).0), || None);
    for name in names {
        assert!(session.publish_download_song(song(name)));
    }
    session.library_sizes(
        names
            .iter()
            .zip(sizes)
            .map(|(name, size)| (song(name), *size))
            .collect(),
    );
    session
}

#[test]
fn hosts_alone_see_the_least_sung_songs_once_the_library_passes_its_limit() {
    let mut session = library(&["A.mp4", "B.mp4", "C.mp4"], &[30, 30, 30], &[]);
    let (_, mut guest) = join(&mut session, WireRole::Guest, None);
    let (_, mut host) = join(&mut session, WireRole::Host, None);
    assert_eq!(space_frames(&mut host), [(90, vec![])], "under the limit");

    let mut session = library(
        &["A.mp4", "B.mp4", "C.mp4", "D.mp4"],
        &[30, 30, 30, 40],
        &[("A.mp4", 300), ("B.mp4", 100)],
    );
    let (_, mut guest_frames) = join(&mut session, WireRole::Guest, None);
    let (_, mut host_frames) = join(&mut session, WireRole::Host, None);
    assert_eq!(
        space_frames(&mut host_frames),
        [(
            130,
            ["D.mp4", "C.mp4", "B.mp4", "A.mp4"]
                .map(str::to_owned)
                .to_vec()
        )],
        "never sung first, larger first between them, then sung longest ago"
    );
    assert!(
        space_frames(&mut guest_frames).is_empty(),
        "guests get none"
    );
    assert!(space_frames(&mut guest).is_empty(), "guests get none");

    // Deleting songs brings it back under, and hosts hear so once.
    assert!(session.publish_library_change(Some(&song("D.mp4")), None));
    assert_eq!(space_frames(&mut host_frames), [(90, vec![])]);
    session.library_sizes(
        [("A.mp4", 30), ("B.mp4", 30), ("C.mp4", 30)]
            .map(|(name, size)| (song(name), size))
            .into(),
    );
    assert!(space_frames(&mut host_frames).is_empty(), "nothing changed");
}

#[test]
fn no_limit_sends_nothing() {
    let mut session = library(&["A.mp4"], &[500], &[]);
    session.space.limit = None;
    let (_, mut host) = join(&mut session, WireRole::Host, None);
    assert!(space_frames(&mut host).is_empty(), "no limit");
}
