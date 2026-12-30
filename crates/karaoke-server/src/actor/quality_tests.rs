use std::collections::BTreeSet;

use karaoke_core::SongId;
use karaoke_jobs::{AudioQuality, MediaQuality, VideoQuality};
use karaoke_library::{ScanReport, Song};
use karaoke_protocol::{
    LibraryQuery, ServerMessage, WireAudioQuality, WireMediaQuality, WireRole, WireVideoQuality,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{LoudnessMessage, Session};
use crate::library_worker::Scanned;

fn join(session: &mut Session, role: WireRole) -> mpsc::Receiver<ServerMessage> {
    let (outbound, frames) = mpsc::channel(64);
    session
        .join(role, None, outbound, CancellationToken::new())
        .unwrap();
    frames
}

fn changes(receiver: &mut mpsc::Receiver<ServerMessage>) -> Vec<ServerMessage> {
    std::iter::from_fn(|| receiver.try_recv().ok())
        .filter(|frame| matches!(frame, ServerMessage::MediaQualityChanged { .. }))
        .collect()
}

fn scan(session: &mut Session, songs: &[&str]) {
    session.library_scanned(Ok(Scanned::from(ScanReport {
        songs: songs
            .iter()
            .map(|song| Song {
                id: SongId::new((*song).to_owned()).unwrap(),
                title: (*song).to_owned(),
            })
            .collect(),
        warnings: Vec::new(),
    })));
}

fn song(id: &str) -> SongId {
    SongId::new(id.to_owned()).unwrap()
}

fn probed(width: u32, height: u32) -> MediaQuality {
    MediaQuality {
        video: Some(VideoQuality {
            codec: "h264".into(),
            width,
            height,
        }),
        audio: Some(AudioQuality {
            codec: "opus".into(),
            kbps: Some(135),
        }),
    }
}

fn wire(width: u32, height: u32) -> WireMediaQuality {
    WireMediaQuality {
        video: Some(WireVideoQuality {
            codec: "h264".into(),
            width,
            height,
        }),
        audio: Some(WireAudioQuality {
            codec: "opus".into(),
            kbps: Some(135),
        }),
    }
}

fn page_quality(session: &Session, id: &str) -> Option<WireMediaQuality> {
    session
        .library_page(&LibraryQuery::default())
        .songs
        .into_iter()
        .find(|entry| entry.song_id == id)
        .and_then(|entry| entry.quality)
}

#[test]
fn a_probed_song_reaches_hosts_and_the_library_page() {
    let mut session = Session::new(BTreeSet::new());
    scan(&mut session, &["a.mp4", "b.mp4"]);
    let mut host = join(&mut session, WireRole::Host);
    let mut guest = join(&mut session, WireRole::Guest);
    assert_eq!(page_quality(&session, "a.mp4"), None, "unknown at first");

    session.loudness_message(LoudnessMessage::Probed(song("a.mp4"), probed(854, 480)));

    assert_eq!(
        changes(&mut host),
        vec![ServerMessage::MediaQualityChanged {
            protocol_version: karaoke_protocol::VERSION,
            song_id: "a.mp4".into(),
            quality: wire(854, 480),
        }],
        "hosts hear about it"
    );
    assert!(changes(&mut guest).is_empty(), "guests do not");
    assert_eq!(
        page_quality(&session, "a.mp4"),
        Some(wire(854, 480)),
        "page"
    );
    assert_eq!(page_quality(&session, "b.mp4"), None, "other songs");
}

#[test]
fn an_unchanged_read_is_quiet_and_a_new_one_replaces_it() {
    let mut session = Session::new(BTreeSet::new());
    scan(&mut session, &["a.mp4"]);
    let mut host = join(&mut session, WireRole::Host);
    session.loudness_message(LoudnessMessage::Probed(song("a.mp4"), probed(640, 360)));
    assert_eq!(changes(&mut host).len(), 1, "first read");
    session.loudness_message(LoudnessMessage::Probed(song("a.mp4"), probed(640, 360)));
    assert!(changes(&mut host).is_empty(), "same details after a rescan");
    session.loudness_message(LoudnessMessage::Probed(song("a.mp4"), probed(1920, 1080)));
    assert_eq!(changes(&mut host).len(), 1, "replaced file");
    assert_eq!(
        page_quality(&session, "a.mp4"),
        Some(wire(1920, 1080)),
        "newest"
    );
}

#[test]
fn details_follow_the_catalog() {
    let mut session = Session::new(BTreeSet::new());
    scan(&mut session, &["a.mp4", "b.mp4"]);
    let mut host = join(&mut session, WireRole::Host);
    session.loudness_message(LoudnessMessage::Probed(song("gone.mp4"), probed(854, 480)));
    assert!(changes(&mut host).is_empty(), "not in the catalog");

    session.loudness_message(LoudnessMessage::Probed(song("a.mp4"), probed(854, 480)));
    session.loudness_message(LoudnessMessage::Probed(song("b.mp4"), probed(854, 480)));
    scan(&mut session, &["a.mp4"]);
    assert_eq!(
        page_quality(&session, "a.mp4"),
        Some(wire(854, 480)),
        "kept across a rescan"
    );
    scan(&mut session, &["a.mp4", "b.mp4"]);
    assert_eq!(
        page_quality(&session, "b.mp4"),
        None,
        "a removed song's details are dropped"
    );
}
