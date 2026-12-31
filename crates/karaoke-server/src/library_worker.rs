//! Blocking local library scan and edit worker.

use std::{collections::BTreeMap, io, os::unix::fs::MetadataExt as _};

use karaoke_core::SongId;
use karaoke_library::{
    Catalog, FileMediaStore, ScanReport, ScanWarning, SongRename, YoutubeRecord,
};
use tokio::{
    runtime::Handle,
    sync::{mpsc, watch},
};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use crate::actor::Message;

#[cfg(test)]
mod tests;

pub(crate) struct Scanned {
    pub(crate) catalog: Catalog,
    pub(crate) warnings: Vec<ScanWarning>,
    /// What downloads kept from `YouTube`, by video ID.
    pub(crate) youtube: YoutubeRecord,
    /// When each song file last changed, in seconds since the Unix epoch.
    /// Downloads keep their arrival time, since yt-dlp runs with --no-mtime.
    pub(crate) added: BTreeMap<SongId, i64>,
}

impl From<ScanReport> for Scanned {
    fn from(report: ScanReport) -> Self {
        Self {
            catalog: Catalog::new(report.songs),
            warnings: report.warnings,
            youtube: YoutubeRecord::new(),
            added: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
pub(crate) fn run(
    store: &FileMediaStore,
    mut requests: mpsc::Receiver<()>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) {
    work_loop(store, actor, shutdown, None, || {
        requests.blocking_recv().map(|()| Work::Scan)
    });
}

pub(crate) struct Requests {
    pub(crate) scans: mpsc::Receiver<()>,
    pub(crate) renames: mpsc::Receiver<SongRename>,
    pub(crate) deletes: mpsc::Receiver<SongId>,
    pub(crate) runtime: Handle,
}

enum Work {
    Scan,
    Rename(SongRename),
    Delete(SongId),
}

pub(crate) fn run_versioned(
    store: &FileMediaStore,
    mut requests: Requests,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
    generation: &watch::Receiver<u64>,
) {
    work_loop(store, actor, shutdown, Some(generation), || {
        requests.runtime.block_on(async {
            // Channel receives and cancellation are cancel safe.
            tokio::select! {
                () = shutdown.cancelled() => None,
                scan = requests.scans.recv() => scan.map(|()| Work::Scan),
                rename = requests.renames.recv() => rename.map(Work::Rename),
                delete = requests.deletes.recv() => delete.map(Work::Delete),
            }
        })
    });
}

fn work_loop(
    store: &FileMediaStore,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
    generation: Option<&watch::Receiver<u64>>,
    mut next: impl FnMut() -> Option<Work>,
) {
    let mut work = Work::Scan;
    while !shutdown.is_cancelled() {
        // Blocking sends are confined to this worker. Dropping the actor's
        // mailbox during shutdown releases a worker waiting for capacity.
        match work {
            Work::Scan => {
                if !send_scan(store, actor, shutdown, generation) {
                    break;
                }
            }
            Work::Delete(song) => {
                let result = store.delete_song(&song).map(|cleanup| {
                    if let Some(error) = cleanup {
                        warn!(song_id = song.as_str(), %error, "library deletion cleanup failed");
                    }
                });
                let refresh = result
                    .as_ref()
                    .is_err_and(|error| error.kind() == io::ErrorKind::Other);
                if actor
                    .blocking_send(Message::DeleteFinished(result))
                    .is_err()
                    || (refresh && !send_scan(store, actor, shutdown, generation))
                {
                    break;
                }
            }
            Work::Rename(rename) => {
                let result = store.rename_song(&rename);
                let refresh = result
                    .as_ref()
                    .is_err_and(|error| error.kind() == io::ErrorKind::Other);
                if actor
                    .blocking_send(Message::RenameFinished(result))
                    .is_err()
                    || (refresh && !send_scan(store, actor, shutdown, generation))
                {
                    break;
                }
            }
        }
        let Some(requested) = next() else {
            break;
        };
        work = requested;
    }
}

fn send_scan(
    store: &FileMediaStore,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
    generation: Option<&watch::Receiver<u64>>,
) -> bool {
    let current = generation.map_or(0, |generation| *generation.borrow());
    let report = store.scan_until(&|| shutdown.is_cancelled());
    if shutdown.is_cancelled() {
        return false;
    }
    trace_scan(&report);
    let sizes = report
        .as_ref()
        .ok()
        .filter(|_| generation.is_some())
        .map(|report| song_sizes(store, report));
    let scan = report.map(|report| Scanned {
        youtube: youtube_details(store),
        added: added_times(store, &report),
        ..Scanned::from(report)
    });
    #[cfg(test)]
    let message = if generation.is_none() {
        Message::LibraryScanned(scan)
    } else {
        Message::LibraryScannedAt(current, scan)
    };
    #[cfg(not(test))]
    let message = Message::LibraryScannedAt(current, scan);
    if actor.blocking_send(message).is_err() {
        return false;
    }
    // Sizes follow the scan, so the actor checks them against the new catalog.
    sizes.is_none_or(|sizes| actor.blocking_send(Message::LibrarySizes(sizes)).is_ok())
}

/// Each song file's size in bytes. A song whose file cannot be read now is left out.
fn song_sizes(store: &FileMediaStore, report: &ScanReport) -> BTreeMap<SongId, u64> {
    report
        .songs
        .iter()
        .filter_map(|song| {
            let metadata = store
                .open_song(&song.id)
                .and_then(|file| file.metadata())
                .ok()?;
            Some((song.id.clone(), metadata.len()))
        })
        .collect()
}

/// A song whose file cannot be read now only loses its time.
fn added_times(store: &FileMediaStore, report: &ScanReport) -> BTreeMap<SongId, i64> {
    report
        .songs
        .iter()
        .filter_map(|song| {
            let metadata = store
                .open_song(&song.id)
                .and_then(|file| file.metadata())
                .ok()?;
            Some((song.id.clone(), metadata.mtime()))
        })
        .collect()
}

/// Details only enrich the catalog, so a failed read leaves them out.
fn youtube_details(store: &FileMediaStore) -> YoutubeRecord {
    match store.read_youtube_details() {
        Ok((details, skipped)) => {
            if skipped > 0 {
                warn!(skipped, "unreadable download details skipped");
            }
            details
        }
        Err(error) => {
            warn!(%error, "download details unavailable");
            YoutubeRecord::new()
        }
    }
}

fn trace_scan(report: &io::Result<ScanReport>) {
    match report {
        Ok(report) => {
            info!(
                songs = report.songs.len(),
                warnings = report.warnings.len(),
                "library scanned"
            );
            for warning in report.warnings.iter().take(20) {
                warn!(path = %warning.path.display(), reason = ?warning.reason, "library path skipped");
            }
        }
        Err(error) => warn!(%error, "library root scan failed; retaining previous catalog"),
    }
}
