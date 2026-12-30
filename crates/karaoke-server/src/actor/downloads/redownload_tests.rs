use std::collections::BTreeMap;

use karaoke_core::SongId;
use karaoke_jobs::{DownloadQuality, JobStatus};
use karaoke_library::{Catalog, Song};
use karaoke_protocol::{Intent, ServerMessage, WireRejection, WireRole};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::super::{ConnectionId, OUTBOUND_CAPACITY, ReceiptRequest, Session};

const OLD: &str = "Old Song [abcdefghij0].mp4";
const LOCAL: &str = "Home Video.mp4";

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(OUTBOUND_CAPACITY);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
        .unwrap();
    (id, frames)
}

fn send(session: &mut Session, connection: ConnectionId, id: u64, command: Intent) {
    session.command(
        connection,
        ReceiptRequest {
            command_id: id,
            expected_revision: None,
            command,
        },
    );
}

fn again(song: &str) -> Intent {
    Intent::RedownloadSong {
        song_id: song.to_owned(),
    }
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

fn library() -> (
    Session,
    mpsc::Receiver<crate::download_worker::DownloadTask>,
) {
    let mut session = Session::new(std::collections::BTreeSet::new());
    let (work, worker) = mpsc::channel(1);
    session.downloads.configure(work);
    session.library_scanned(Ok(crate::library_worker::Scanned {
        catalog: Catalog::new(
            [OLD, LOCAL]
                .into_iter()
                .map(|name| Song {
                    id: SongId::new(name.to_owned()).unwrap(),
                    title: name.to_owned(),
                })
                .collect(),
        ),
        warnings: Vec::new(),
        youtube: karaoke_library::YoutubeRecord::new(),
        added: BTreeMap::new(),
    }));
    (session, worker)
}

#[test]
fn the_host_downloads_a_song_again_over_its_old_file() {
    let (mut session, mut worker) = library();
    let (host, mut frames) = join(&mut session, WireRole::Host);
    send(&mut session, host, 1, again(OLD));
    let job = worker.try_recv().expect("download dispatched");
    assert_eq!(job.request.options.quality, DownloadQuality::Best);
    assert_eq!(job.replace.as_ref().map(SongId::as_str), Some(OLD));
    assert_eq!(rejected(&mut frames, 1), None);
    send(&mut session, host, 2, again(OLD));
    assert_eq!(
        rejected(&mut frames, 2),
        Some(WireRejection::DownloadClientBusy),
        "one download again at a time"
    );
    session.download_finished(job.id, JobStatus::Blocked);
    send(&mut session, host, 3, again(OLD));
    assert_eq!(
        rejected(&mut frames, 3),
        Some(WireRejection::DownloadsBlocked),
        "no new try while YouTube is blocking"
    );
    assert!(worker.try_recv().is_err());
}

#[test]
fn only_a_host_downloads_again_and_only_a_downloaded_song() {
    let (mut session, mut worker) = library();
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    send(&mut session, guest, 1, again(OLD));
    assert_eq!(
        rejected(&mut guest_frames, 1),
        Some(WireRejection::Forbidden)
    );
    let (host, mut frames) = join(&mut session, WireRole::Host);
    send(&mut session, host, 2, again(LOCAL));
    assert_eq!(
        rejected(&mut frames, 2),
        Some(WireRejection::InvalidCommand)
    );
    send(
        &mut session,
        host,
        3,
        Intent::AddToQueue {
            song_id: OLD.to_owned(),
        },
    );
    send(&mut session, host, 4, again(OLD));
    assert_eq!(
        rejected(&mut frames, 4),
        Some(WireRejection::SongInUse),
        "the song on the TV is not replaced under it"
    );
    assert!(worker.try_recv().is_err());
}
