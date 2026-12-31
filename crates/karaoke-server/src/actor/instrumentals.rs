use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

use karaoke_core::SongId;
use karaoke_protocol::{ServerMessage, VERSION, WireInstrumentalStatus, WireRejection};
use tokio::sync::{mpsc, watch};
use tracing::{debug, warn};

use super::Session;
use crate::separator_worker::{CatalogUpdate, Preparation, Reconciled};

#[derive(Default)]
pub(super) struct Instrumentals {
    worker: Option<mpsc::Sender<SongId>>,
    running: Option<Running>,
    statuses: BTreeMap<SongId, WireInstrumentalStatus>,
    background: Option<Background>,
    /// Preparation stopped because the cache budget is used up.
    full: bool,
    /// Where to tell the worker which ready instrumentals it may remove for the next job.
    room: Option<watch::Sender<Arc<[SongId]>>>,
}

struct Background {
    catalog: watch::Sender<Option<CatalogUpdate>>,
    remaining: VecDeque<SongId>,
    available: bool,
    retry: u64,
}

struct Running {
    song: SongId,
    removed: bool,
    /// The song is current or queued, so the worker may remove others to make room for it.
    requested: bool,
}

impl Instrumentals {
    /// Whether no instrumental is being prepared or waiting for background
    /// preparation.
    pub(super) fn idle(&self) -> bool {
        self.running.is_none()
            && self
                .background
                .as_ref()
                .is_none_or(|background| background.remaining.is_empty())
    }

    pub(super) fn ready(&self, song: &SongId) -> bool {
        self.statuses.get(song) == Some(&WireInstrumentalStatus::Ready)
    }

    pub(super) const fn configured(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn status(&self, song: &SongId) -> Option<WireInstrumentalStatus> {
        self.statuses.get(song).copied()
    }

    pub(super) fn snapshot(&self) -> Option<ServerMessage> {
        self.worker.as_ref()?;
        Some(ServerMessage::Instrumentals {
            protocol_version: VERSION,
            songs: self
                .statuses
                .iter()
                .map(|(song, &status)| (song.as_str().to_owned(), status))
                .collect(),
        })
    }

    /// The statuses for a new connection, then whether preparation has stopped for lack of
    /// space. Nothing is said about space while there is room, which is what clients assume.
    pub(super) fn connection_frames(&self) -> impl Iterator<Item = ServerMessage> {
        let full =
            (self.worker.is_some() && self.full).then_some(ServerMessage::InstrumentalCacheFull {
                protocol_version: VERSION,
                full: true,
            });
        self.snapshot().into_iter().chain(full)
    }
}

impl Session {
    pub(super) fn configure_separator(&mut self, worker: mpsc::Sender<SongId>) {
        self.instrumentals.worker = Some(worker);
    }

    pub(super) fn configure_room(&mut self, room: watch::Sender<Arc<[SongId]>>) {
        self.instrumentals.room = Some(room);
    }

    pub(super) fn enable_background_preparation(
        &mut self,
        catalog: watch::Sender<Option<CatalogUpdate>>,
    ) {
        self.instrumentals.background = Some(Background {
            catalog,
            remaining: VecDeque::new(),
            available: false,
            retry: 0,
        });
    }

    pub(super) const fn retry_instrumentals_on_scan(&mut self) {
        if let Some(background) = &mut self.instrumentals.background {
            background.retry = background.retry.saturating_add(1);
        }
    }

    /// The host's Try again on a song whose instrumental failed: forget the failure and
    /// put the song at the front of background preparation.
    pub(super) fn retry_instrumental(&mut self, song_id: &str) -> Result<(), WireRejection> {
        let song = SongId::new(song_id.to_owned()).ok_or(WireRejection::InvalidCommand)?;
        if !self.instrumentals.configured() {
            return Err(WireRejection::AudioUnavailable);
        }
        if !self.state.has_song(&song) {
            return Err(WireRejection::UnknownSong);
        }
        if self.instrumentals.status(&song) != Some(WireInstrumentalStatus::Failed) {
            return Err(WireRejection::InvalidCommand);
        }
        self.instrumentals.statuses.remove(&song);
        if let Some(background) = &mut self.instrumentals.background {
            background.remaining.retain(|waiting| *waiting != song);
            background.remaining.push_front(song);
        }
        self.broadcast_instrumental_snapshot();
        self.schedule_instrumental();
        Ok(())
    }

    pub(super) fn instrumentals_reconciled(&mut self, result: Reconciled) {
        if self.state.catalog_revision() != Some(result.revision) {
            return;
        }
        let Some(background) = &mut self.instrumentals.background else {
            return;
        };
        let mut statuses: BTreeMap<_, _> = result
            .ready
            .into_iter()
            .map(|song| (song, WireInstrumentalStatus::Ready))
            .chain(
                result
                    .failed
                    .into_iter()
                    .map(|song| (song, WireInstrumentalStatus::Failed)),
            )
            .collect();
        // A job claimed before this check is still being prepared.
        if let Some(job) = self
            .instrumentals
            .running
            .as_ref()
            .filter(|job| !job.removed)
        {
            statuses
                .entry(job.song.clone())
                .or_insert(WireInstrumentalStatus::Preparing);
        }
        self.instrumentals.statuses = statuses;
        background.available = result.available;
        self.broadcast_instrumental_snapshot();
        self.set_cache_full(result.full);
        self.switch_to_preferred_audio();
        self.schedule_instrumental();
        self.schedule_loudness();
    }

    pub(super) fn schedule_instrumental(&mut self) {
        if self.instrumentals.worker.is_none() || self.instrumentals.running.is_some() {
            return;
        }
        let no_space = self
            .instrumentals
            .background
            .as_ref()
            .is_some_and(|background| !background.available);
        // Derive priority from the latest state every time the slot opens.
        let waiting = self.requested_without_status();
        let requested = waiting.first().cloned();
        // A song the room asked for may take the place of instrumentals sung longest ago.
        // The library sweep only uses free space, so it never removes anything.
        let spare: Arc<[SongId]> = requested.as_ref().map_or_else(
            || Arc::from([]),
            |song| self.spare_instrumentals(song).into(),
        );
        let is_requested = requested.is_some();
        let next = if !no_space {
            requested.or_else(|| {
                let remaining = &mut self.instrumentals.background.as_mut()?.remaining;
                let statuses = &self.instrumentals.statuses;
                remaining
                    .iter()
                    .find(|song| !statuses.contains_key(*song))
                    .cloned()
            })
        } else if !self.instrumentals.full {
            // Until the cache has been checked, nothing is known about space.
            None
        } else if spare.is_empty() {
            // Every ready instrumental belongs to a song the room is waiting for.
            if self.instrumentals.room.is_some() {
                for song in waiting {
                    self.set_instrumental_status(song, WireInstrumentalStatus::NoRoom);
                }
            }
            None
        } else {
            requested
        };
        let Some(song) = next else { return };
        if let Some(room) = &self.instrumentals.room {
            room.send_replace(if is_requested { spare } else { Arc::from([]) });
        }
        let Some(worker) = &self.instrumentals.worker else {
            return;
        };
        if let Err(error) = worker.try_send(song.clone()) {
            warn!(song_id = song.as_str(), %error, "separator dispatch failed");
            return;
        }
        self.instrumentals.running = Some(Running {
            song: song.clone(),
            removed: false,
            requested: is_requested,
        });
        self.set_instrumental_status(song, WireInstrumentalStatus::Preparing);
    }

    /// The current song, then queued songs in playback order, that have no status yet.
    fn requested_without_status(&self) -> Vec<SongId> {
        let mut seen = BTreeSet::new();
        self.state
            .current()
            .map(|current| &current.entry.song)
            .into_iter()
            .chain(
                self.state
                    .pending()
                    .iter()
                    .filter_map(|entry| entry.song.as_ref()),
            )
            .filter(|song| {
                self.state.has_song(song)
                    && !self.instrumentals.statuses.contains_key(*song)
                    && seen.insert(*song)
            })
            .cloned()
            .collect()
    }

    /// Ready instrumentals of songs that are neither playing nor queued, sung longest ago
    /// first, then never sung, in library order. Empty unless the worker can remove files.
    fn spare_instrumentals(&self, target: &SongId) -> Vec<SongId> {
        if self.instrumentals.room.is_none() {
            return Vec::new();
        }
        let requested: BTreeSet<&SongId> = self
            .state
            .current()
            .map(|current| &current.entry.song)
            .into_iter()
            .chain(
                self.state
                    .pending()
                    .iter()
                    .filter_map(|entry| entry.song.as_ref()),
            )
            .collect();
        let mut spare: Vec<_> = self
            .instrumentals
            .statuses
            .iter()
            .filter(|(song, status)| {
                **status == WireInstrumentalStatus::Ready
                    && *song != target
                    && !requested.contains(song)
            })
            .map(|(song, _)| (self.plays.last_sung(song).unwrap_or(i64::MIN), song.clone()))
            .collect();
        spare.sort();
        spare.into_iter().map(|(_, song)| song).collect()
    }

    /// The worker removed these songs' instrumentals to make room. They wait to be queued.
    pub(super) fn instrumentals_removed(&mut self, songs: &[SongId]) {
        let mut changed = false;
        for song in songs {
            if self.instrumentals.statuses.get(song) == Some(&WireInstrumentalStatus::Ready) {
                self.instrumentals.statuses.remove(song);
                changed = true;
            }
        }
        if changed {
            self.broadcast_instrumental_snapshot();
        }
    }

    pub(super) fn instrumental_finished(&mut self, song: SongId, outcome: Preparation) {
        let Some(running) = self
            .instrumentals
            .running
            .as_ref()
            .filter(|job| job.song == song)
        else {
            warn!(song_id = song.as_str(), "unexpected separator result");
            return;
        };
        let publish = !running.removed;
        let requested = running.requested;
        self.instrumentals.running = None;
        if publish {
            match outcome {
                Preparation::Ready => {
                    self.set_instrumental_status(song, WireInstrumentalStatus::Ready);
                }
                Preparation::Failed => {
                    self.set_instrumental_status(song, WireInstrumentalStatus::Failed);
                }
                Preparation::WaitingForSpace => {
                    if let Some(background) = &mut self.instrumentals.background {
                        background.available = false;
                    }
                    if requested {
                        // Nothing could be removed to fit it: say so on the song itself.
                        self.set_instrumental_status(song, WireInstrumentalStatus::NoRoom);
                    } else {
                        self.instrumentals.statuses.remove(&song);
                        self.broadcast_instrumental_snapshot();
                    }
                    self.set_cache_full(true);
                }
            }
            if let Some(background) = &mut self.instrumentals.background {
                let statuses = &self.instrumentals.statuses;
                while background
                    .remaining
                    .front()
                    .is_some_and(|song| statuses.contains_key(song))
                {
                    background.remaining.pop_front();
                }
            }
        }
        self.schedule_instrumental();
        self.schedule_loudness();
    }

    pub(super) fn reconcile_instrumentals(&mut self) {
        if let Some(job) = &mut self.instrumentals.running
            && !self.state.has_song(&job.song)
        {
            job.removed = true;
        }
        if let Some(background) = &mut self.instrumentals.background
            && let Some(revision) = self.state.catalog_revision()
        {
            let songs: Vec<_> = self.library.song_ids().cloned().collect();
            background.remaining = songs.iter().cloned().collect();
            background.available = false;
            background.catalog.send_replace(Some(CatalogUpdate {
                revision,
                songs: Arc::from(songs),
                retry: background.retry,
            }));
            // The separator re-checks its cache only after the job it is running. Until then,
            // songs still in the catalog keep their status and the running job stays published.
        }
        let previous_count = self.instrumentals.statuses.len();
        self.instrumentals
            .statuses
            .retain(|song, _| self.state.has_song(song));
        if previous_count != self.instrumentals.statuses.len() {
            self.broadcast_instrumental_snapshot();
        }
    }

    fn set_cache_full(&mut self, full: bool) {
        if self.instrumentals.full == full {
            return;
        }
        self.instrumentals.full = full;
        if full {
            warn!("instrumental preparation stopped because the cache is full");
        }
        self.broadcast_feature(&ServerMessage::InstrumentalCacheFull {
            protocol_version: VERSION,
            full,
        });
    }

    fn broadcast_instrumental_snapshot(&mut self) {
        if let Some(frame) = self.instrumentals.snapshot() {
            self.broadcast_feature(&frame);
        }
    }

    fn set_instrumental_status(&mut self, song: SongId, status: WireInstrumentalStatus) {
        debug!(
            song_id = song.as_str(),
            ?status,
            revision = self.state.revision().get(),
            "instrumental status changed"
        );
        let frame = ServerMessage::InstrumentalChanged {
            protocol_version: VERSION,
            song_id: song.as_str().to_owned(),
            status,
        };
        self.instrumentals.statuses.insert(song, status);
        self.broadcast_feature(&frame);
        if status == WireInstrumentalStatus::Ready {
            self.switch_to_preferred_audio();
        }
    }

    pub(super) fn broadcast_feature(&mut self, frame: &ServerMessage) {
        let dropped: Vec<_> = self
            .connections
            .iter()
            .filter(|(_, client)| client.outbound.try_send(frame.clone()).is_err())
            .map(|(&id, _)| id)
            .collect();
        for id in dropped {
            self.disconnect(id);
        }
    }
}
