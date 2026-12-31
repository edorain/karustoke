//! Runs local vocal preparation independently of the playback worker.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, Metadata},
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use karaoke_core::{Revision, SongId};
use karaoke_jobs::Separator;
use karaoke_library::FileMediaStore;
use tokio::{
    runtime::Handle,
    sync::{mpsc, watch},
    task::JoinSet,
};
use tokio_util::sync::CancellationToken;

use crate::{
    actor::{Message, SeparatorChannels},
    player_worker::AudioInput,
};

#[derive(Clone, Copy)]
pub(crate) enum Preparation {
    Ready,
    Failed,
    WaitingForSpace,
}

#[derive(Clone)]
pub(crate) struct CatalogUpdate {
    pub(crate) revision: Revision,
    pub(crate) songs: Arc<[SongId]>,
    pub(crate) retry: u64,
}

pub(crate) struct Reconciled {
    pub(crate) revision: Revision,
    pub(crate) ready: BTreeSet<SongId>,
    pub(crate) failed: BTreeSet<SongId>,
    pub(crate) available: bool,
    /// The cache was read, has no room left and some songs still have no instrumental.
    pub(crate) full: bool,
}

pub(crate) fn start(
    workers: &mut JoinSet<io::Result<()>>,
    separator: Separator,
    store: FileMediaStore,
    actor: mpsc::Sender<Message>,
    shutdown: CancellationToken,
) -> (SeparatorChannels, AudioInput) {
    let separator = Arc::new(separator);
    let (prepare, work) = mpsc::channel(1);
    let (room, spare) = watch::channel(Arc::from([]));
    let (catalog, updates) = watch::channel(None);
    let (audio, requests) = mpsc::channel(1);
    let player = AudioInput::new(Arc::clone(&separator), requests);
    workers.spawn_blocking(move || {
        Worker {
            separator: &separator,
            store: &store,
            actor: &actor,
            shutdown: &shutdown,
            spare: &spare,
            available: 0,
            failed: BTreeSet::new(),
            retry: 0,
        }
        .run(work, updates);
        Ok(())
    });
    (
        SeparatorChannels {
            prepare,
            room,
            catalog,
            audio,
        },
        player,
    )
}

struct Worker<'a> {
    separator: &'a Separator,
    store: &'a FileMediaStore,
    actor: &'a mpsc::Sender<Message>,
    shutdown: &'a CancellationToken,
    spare: &'a watch::Receiver<Arc<[SongId]>>,
    available: u64,
    failed: BTreeSet<PathBuf>,
    retry: u64,
}

enum Work {
    Reconcile(CatalogUpdate),
    Prepare(SongId),
}

impl Worker<'_> {
    fn run(
        mut self,
        mut work: mpsc::Receiver<SongId>,
        mut updates: watch::Receiver<Option<CatalogUpdate>>,
    ) {
        let runtime = Handle::current();
        while let Some(next) = runtime.block_on(async {
            // A catalog refresh takes precedence over a queued preparation.
            tokio::select! {
                biased;
                () = self.shutdown.cancelled() => None,
                update = updates.changed() => {
                    update.ok().and_then(|()| updates.borrow_and_update().clone()).map(Work::Reconcile)
                }
                song = work.recv() => song.map(Work::Prepare),
            }
        }) {
            let message = match next {
                Work::Reconcile(update) => Message::InstrumentalsReconciled(self.reconcile(&update)),
                Work::Prepare(song) => {
                    let status = self.prepare(&runtime, &song);
                    Message::InstrumentalFinished(song, status)
                }
            };
            if self.actor.blocking_send(message).is_err() {
                break;
            }
        }
    }

    fn reconcile(&mut self, update: &CatalogUpdate) -> Reconciled {
        if self.retry != update.retry {
            self.retry = update.retry;
            self.failed.clear();
        }
        let paths: BTreeMap<_, _> = update
            .songs
            .iter()
            .filter_map(|song| {
                match self.store.open_song(song).and_then(|source| source.metadata()) {
                    Ok(version) => Some((song, self.separator.prepared_path(&version))),
                    Err(error) => {
                        tracing::debug!(song_id = song.as_str(), %error, "instrumental source unavailable during reconciliation");
                        None
                    }
                }
            })
            .collect();
        let expected = paths.values().collect();
        let (cached, read) = match self.separator.reconcile(&expected) {
            Ok((cached, available)) => {
                self.available = available;
                (cached, true)
            }
            Err(error) => {
                tracing::warn!(%error, "instrumental cache reconciliation failed");
                self.available = 0;
                (BTreeSet::new(), false)
            }
        };
        self.failed.retain(|path| expected.contains(path));
        let unprepared = paths
            .values()
            .filter(|path| !cached.contains(*path) && !self.failed.contains(*path))
            .count();
        let full = read && self.available == 0 && unprepared > 0;
        if full {
            self.warn_full(unprepared);
        }
        tracing::debug!(
            revision = update.revision.get(),
            sources = paths.len(),
            cached = cached.len(),
            available_bytes = self.available,
            "instrumental cache reconciled"
        );
        Reconciled {
            revision: update.revision,
            ready: paths
                .iter()
                .filter(|(_, path)| cached.contains(*path))
                .map(|(song, _)| (*song).clone())
                .collect(),
            failed: paths
                .iter()
                .filter(|(_, path)| self.failed.contains(*path))
                .map(|(song, _)| (*song).clone())
                .collect(),
            available: self.available > 0,
            full,
        }
    }

    fn warn_full(&self, unprepared: usize) {
        tracing::warn!(
            budget_bytes = self.separator.budget(),
            available_bytes = self.available,
            unprepared,
            "instrumental cache is full, so new songs get no instrumental; raise \
             KARAOKE_SEPARATOR_CACHE_BYTES and restart, or delete songs and Rescan"
        );
    }

    fn prepare(&mut self, runtime: &Handle, song: &SongId) -> Preparation {
        let version = match self
            .store
            .open_song(song)
            .and_then(|source| source.metadata())
        {
            Ok(version) => version,
            Err(error) => {
                tracing::warn!(song_id = song.as_str(), %error, "instrumental source unavailable");
                return Preparation::Failed;
            }
        };
        let path = self.separator.prepared_path(&version);
        // Read once per job: the actor sets it just before handing over the song.
        let spare = self.spare.borrow().clone();
        let result = runtime.block_on(self.prepare_with_retry(song, &version, &path, &spare));
        match result {
            Ok(available) => {
                self.available = available;
                // A retried song that now succeeds must not report its old failure.
                self.failed.remove(&path);
                Preparation::Ready
            }
            Err(error) if error.kind() == io::ErrorKind::StorageFull => {
                tracing::warn!(song_id = song.as_str(), %error, "instrumental did not fit in the cache");
                self.warn_full(1);
                Preparation::WaitingForSpace
            }
            Err(error) => {
                tracing::warn!(song_id = song.as_str(), %error, "instrumental preparation failed");
                self.failed.insert(path);
                Preparation::Failed
            }
        }
    }

    async fn prepare_with_retry(
        &self,
        song: &SongId,
        version: &Metadata,
        path: &Path,
        spare: &[SongId],
    ) -> io::Result<u64> {
        match self.prepare_once(song, version, path, spare).await {
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                tracing::debug!(song_id = song.as_str(), %error, "retrying transient separator failure");
                tokio::select! {
                    () = self.shutdown.cancelled() => Err(io::ErrorKind::Interrupted.into()),
                    () = tokio::time::sleep(Duration::from_secs(2)) => self.prepare_once(song, version, path, spare).await,
                }
            }
            result => result,
        }
    }

    /// Prepares and publishes one song. Returns the cache bytes still free afterwards.
    async fn prepare_once(
        &self,
        song: &SongId,
        version: &Metadata,
        path: &Path,
        spare: &[SongId],
    ) -> io::Result<u64> {
        let source = self.store.open_song(song)?;
        if !Separator::same_source(version, &source.metadata()?) {
            return Err(io::Error::other("source changed before preparation"));
        }
        if path.try_exists()? {
            return Ok(self.available);
        }
        let spare = self.spare_files(spare, path);
        let removable = spare
            .iter()
            .fold(0_u64, |total, (_, _, size)| total.saturating_add(*size));
        let budget = self.available.saturating_add(removable);
        if budget == 0 {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let audio = self
            .separator
            .prepare(source, budget, self.shutdown)
            .await?;
        let current = self.store.open_song(song)?.metadata()?;
        if !Separator::same_source(version, &current) {
            return Err(io::Error::other("source changed during preparation"));
        }
        let available = self.make_room(song, spare, audio.size()).await;
        if available < audio.size() {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let size = audio.publish(path)?;
        Ok(available.saturating_sub(size))
    }

    /// The cached instrumentals of the given songs, with their sizes, leaving out the target.
    fn spare_files(&self, songs: &[SongId], target: &Path) -> Vec<(SongId, PathBuf, u64)> {
        songs
            .iter()
            .filter_map(|song| {
                let version = self
                    .store
                    .open_song(song)
                    .and_then(|source| source.metadata())
                    .ok()?;
                let path = self.separator.prepared_path(&version);
                let metadata = fs::symlink_metadata(&path).ok()?;
                (path != target && metadata.is_file()).then(|| (song.clone(), path, metadata.len()))
            })
            .collect()
    }

    /// Removes spare instrumentals, sung longest ago first, until `needed` bytes are free.
    /// Tells the actor which songs lost theirs. Returns the bytes free afterwards.
    async fn make_room(
        &self,
        song: &SongId,
        spare: Vec<(SongId, PathBuf, u64)>,
        needed: u64,
    ) -> u64 {
        let mut available = self.available;
        let mut removed = Vec::new();
        for (spare_song, path, size) in spare {
            if available >= needed {
                break;
            }
            match fs::remove_file(&path) {
                Ok(()) => {
                    available = available.saturating_add(size);
                    removed.push(spare_song);
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    tracing::warn!(song_id = spare_song.as_str(), %error, "could not remove an instrumental to make room");
                }
            }
        }
        if !removed.is_empty() {
            tracing::info!(
                song_id = song.as_str(),
                removed = removed.len(),
                available_bytes = available,
                "removed the instrumentals sung longest ago to make room"
            );
            if self
                .actor
                .send(Message::InstrumentalsRemoved(removed))
                .await
                .is_err()
            {
                tracing::debug!("actor stopped before hearing about removed instrumentals");
            }
        }
        available
    }
}
