//! Counts a song once per load when playback passes its halfway point.

use karaoke_core::{PlayToken, SongId};
use tokio::sync::watch;

use super::Session;
use crate::play_counts::{Counts, key};

const TONIGHT_LIMIT: usize = 50;

#[derive(Debug, Default)]
pub(super) struct Plays {
    counts: Counts,
    /// Songs sung since the server started, latest first.
    tonight: Vec<SongId>,
    /// The load already counted, so seeking back does not count it again.
    counted: Option<PlayToken>,
    persistence: Option<watch::Sender<Counts>>,
}

impl Plays {
    pub(super) fn configure(&mut self, counts: Counts, persistence: watch::Sender<Counts>) {
        self.counts = counts;
        self.persistence = Some(persistence);
    }

    pub(super) fn count(&self, song: &SongId) -> Option<u32> {
        self.counts
            .get(&key(song))
            .copied()
            .filter(|count| *count > 0)
    }

    pub(super) fn tonight(&self) -> &[SongId] {
        &self.tonight
    }

    fn record(&mut self, token: PlayToken, song: &SongId) {
        self.counted = Some(token);
        let count = self.counts.entry(key(song)).or_default();
        *count = count.saturating_add(1);
        self.tonight.retain(|sung| sung != song);
        self.tonight.insert(0, song.clone());
        self.tonight.truncate(TONIGHT_LIMIT);
        if let Some(persistence) = &self.persistence {
            persistence.send_replace(self.counts.clone());
        }
    }
}

impl Session {
    /// Counts the current song once playback passes half of its length.
    pub(super) fn note_progress(&mut self, token: PlayToken, elapsed: std::time::Duration) {
        if self.plays.counted == Some(token) {
            return;
        }
        let Some(current) = self.state.current() else {
            return;
        };
        let Some(length) = self.seek.length(token) else {
            return;
        };
        if current.play_token != token || elapsed.saturating_mul(2) < length {
            return;
        }
        let song = current.entry.song.clone();
        tracing::debug!(song_id = song.as_str(), "song counted as sung");
        self.plays.record(token, &song);
    }
}
