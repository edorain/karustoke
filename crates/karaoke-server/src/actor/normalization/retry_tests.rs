use super::*;
use crate::{
    actor::{ConnectionId, ReceiptRequest},
    library_worker::Scanned,
};
use karaoke_library::{ScanReport, Song};
use karaoke_protocol::Intent;
use tokio_util::sync::CancellationToken;

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(64);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
        .unwrap();
    (id, frames)
}

fn retry(session: &mut Session, connection: ConnectionId, id: u64, song: &str) {
    session.command(
        connection,
        ReceiptRequest {
            command_id: id,
            expected_revision: None,
            command: Intent::RetryLoudness {
                song_id: song.to_owned(),
            },
        },
    );
}

fn rejected(frames: &mut mpsc::Receiver<ServerMessage>, id: u64) -> Option<WireRejection> {
    std::iter::from_fn(|| frames.try_recv().ok()).find_map(|frame| {
        if let ServerMessage::Rejected {
            command_id, reason, ..
        } = frame
            && command_id == id
        {
            Some(reason)
        } else {
            None
        }
    })
}

#[test]
fn the_host_measures_a_failed_song_again() {
    let mut session = Session::new(std::collections::BTreeSet::new());
    let (worker, mut jobs) = mpsc::channel(1);
    session.normalization.worker = Some(worker);
    session.library_scanned(Ok(Scanned::from(ScanReport {
        songs: ["a.mp4", "b.mp4"]
            .into_iter()
            .map(|song| Song {
                id: SongId::new(song.to_owned()).unwrap(),
                title: song.to_owned(),
            })
            .collect(),
        warnings: Vec::new(),
    })));
    let a = jobs.try_recv().unwrap();
    session.loudness_finished(&a, None);
    let b = jobs.try_recv().unwrap();
    assert_eq!(b.song.as_str(), "b.mp4");
    session.loudness_finished(&b, None);
    assert!(
        jobs.try_recv().is_err(),
        "failed songs wait for the next scan"
    );

    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    retry(&mut session, guest, 1, "a.mp4");
    assert_eq!(
        rejected(&mut guest_frames, 1),
        Some(WireRejection::Forbidden)
    );
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    retry(&mut session, host, 2, "a.mp4");
    let again = jobs.try_recv().unwrap();
    assert_eq!(again.song.as_str(), "a.mp4");
    assert_eq!(rejected(&mut host_frames, 2), None);
    session.loudness_finished(&again, None);
    retry(&mut session, host, 3, "missing.mp4");
    assert_eq!(
        rejected(&mut host_frames, 3),
        Some(WireRejection::UnknownSong)
    );
}
