use std::collections::{BTreeMap, BTreeSet};

use karaoke_core::SongId;
use karaoke_library::{Catalog, Song};
use karaoke_protocol::{Intent, ServerMessage, WireInstrumentalStatus, WireRejection, WireRole};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, OUTBOUND_CAPACITY, ReceiptRequest, Session};
use crate::separator_worker::{Preparation, Reconciled};

fn song(name: &str) -> SongId {
    SongId::new(name.to_owned()).unwrap()
}

fn connect(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (sender, receiver) = mpsc::channel(OUTBOUND_CAPACITY);
    let id = session
        .join(role, None, sender, CancellationToken::new())
        .unwrap();
    (id, receiver)
}

fn retry(session: &mut Session, client: ConnectionId, command_id: u64, name: &str) {
    session.command(
        client,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command: Intent::RetryInstrumental {
                song_id: name.to_owned(),
            },
        },
    );
}

fn rejection(frames: &mut mpsc::Receiver<ServerMessage>, command: u64) -> Option<WireRejection> {
    std::iter::from_fn(|| frames.try_recv().ok()).find_map(|frame| {
        if let ServerMessage::Rejected {
            command_id, reason, ..
        } = frame
            && command_id == command
        {
            Some(reason)
        } else {
            None
        }
    })
}

/// A library of A and B prepared in the background: A failed and B is ready.
fn failed_a() -> (Session, mpsc::Receiver<SongId>) {
    let (work, mut jobs) = mpsc::channel(1);
    let mut session = Session::new(BTreeSet::new());
    session.configure_separator(work);
    let (catalog, mut updates) = watch::channel(None);
    session.enable_background_preparation(catalog);
    session.library_scanned(Ok(crate::library_worker::Scanned {
        catalog: Catalog::new(
            ["A.mp4", "B.mp4"]
                .into_iter()
                .map(|name| Song {
                    id: song(name),
                    title: name.to_owned(),
                })
                .collect(),
        ),
        warnings: Vec::new(),
        youtube: karaoke_library::YoutubeRecord::new(),
        added: BTreeMap::new(),
    }));
    let revision = updates.borrow_and_update().as_ref().unwrap().revision;
    session.instrumentals_reconciled(Reconciled {
        revision,
        ready: BTreeSet::new(),
        failed: BTreeSet::new(),
        available: true,
        full: false,
    });
    assert_eq!(jobs.try_recv().unwrap(), song("A.mp4"));
    session.instrumental_finished(song("A.mp4"), Preparation::Failed);
    assert_eq!(jobs.try_recv().unwrap(), song("B.mp4"));
    session.instrumental_finished(song("B.mp4"), Preparation::Ready);
    assert!(jobs.try_recv().is_err());
    (session, jobs)
}

#[test]
fn the_host_retries_a_failed_instrumental() {
    let (mut session, mut jobs) = failed_a();
    let (host, mut frames) = connect(&mut session, WireRole::Host);
    retry(&mut session, host, 1, "A.mp4");
    assert_eq!(
        jobs.try_recv().unwrap(),
        song("A.mp4"),
        "A is prepared again"
    );
    assert_eq!(
        session.instrumentals.status(&song("A.mp4")),
        Some(WireInstrumentalStatus::Preparing)
    );
    assert!(
        std::iter::from_fn(|| frames.try_recv().ok())
            .any(|frame| matches!(frame, ServerMessage::Accepted { command_id: 1, .. }))
    );
    session.instrumental_finished(song("A.mp4"), Preparation::Ready);
    assert!(session.instrumentals.ready(&song("A.mp4")));
}

#[test]
fn only_a_host_retries_and_only_a_failed_song() {
    let (mut session, mut jobs) = failed_a();
    let (guest, mut guest_frames) = connect(&mut session, WireRole::Guest);
    retry(&mut session, guest, 1, "A.mp4");
    assert_eq!(
        rejection(&mut guest_frames, 1),
        Some(WireRejection::Forbidden)
    );
    let (host, mut frames) = connect(&mut session, WireRole::Host);
    retry(&mut session, host, 2, "B.mp4");
    assert_eq!(
        rejection(&mut frames, 2),
        Some(WireRejection::InvalidCommand)
    );
    retry(&mut session, host, 3, "Missing.mp4");
    assert_eq!(rejection(&mut frames, 3), Some(WireRejection::UnknownSong));
    assert!(jobs.try_recv().is_err(), "nothing was prepared again");
}
