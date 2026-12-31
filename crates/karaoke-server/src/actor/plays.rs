//! Counts a song once per load when playback passes its halfway point.

use std::collections::BTreeMap;

use karaoke_core::{ClientId, PlayToken, SongId};
use tokio::sync::watch;

use super::Session;
use crate::play_counts::{Counts, LastSung, key};

const TONIGHT_LIMIT: usize = 50;

#[derive(Debug, Default)]
pub(super) struct Plays {
    counts: Counts,
    /// Songs sung since the server started, latest first.
    tonight: Vec<SongId>,
    /// The load already counted, so seeking back does not count it again.
    counted: Option<PlayToken>,
    persistence: Option<watch::Sender<Counts>>,
    last_sung: LastSung,
    last_sung_persistence: Option<watch::Sender<LastSung>>,
    /// Today's time in seconds since the Unix epoch, when the server has one.
    clock: Option<crate::play_counts::WallClock>,
    /// Songs sung since the server started, each time it counted, for the goodbye screen.
    sung: u32,
    /// The same, for each singer whose song it was.
    sung_by: BTreeMap<ClientId, u32>,
}

impl Plays {
    pub(super) fn configure(&mut self, counts: Counts, persistence: watch::Sender<Counts>) {
        self.counts = counts;
        self.persistence = Some(persistence);
    }

    pub(super) fn configure_last_sung(
        &mut self,
        (times, persistence): crate::play_counts::LastSungPersistence,
        clock: crate::play_counts::WallClock,
    ) {
        self.last_sung = times;
        self.last_sung_persistence = Some(persistence);
        self.clock = Some(clock);
    }

    /// When the room last sang the song, in seconds since the Unix epoch.
    pub(super) fn last_sung(&self, song: &SongId) -> Option<i64> {
        self.last_sung.get(&key(song)).copied()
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

    /// Songs sung since the server started, in all and by one singer.
    pub(super) fn sung(&self, singer: ClientId) -> (u32, u32) {
        (self.sung, self.sung_by.get(&singer).copied().unwrap_or(0))
    }

    fn record_singer(&mut self, singer: ClientId) {
        self.sung = self.sung.saturating_add(1);
        let count = self.sung_by.entry(singer).or_default();
        *count = count.saturating_add(1);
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
        if let Some(now) = self.clock.and_then(|clock| clock()) {
            self.last_sung.insert(key(song), now);
            if let Some(persistence) = &self.last_sung_persistence {
                persistence.send_replace(self.last_sung.clone());
            }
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
        let (song, entry, singer) = (
            current.entry.song.clone(),
            current.entry.id,
            current.entry.singer,
        );
        tracing::debug!(song_id = song.as_str(), "song counted as sung");
        self.plays.record(token, &song);
        self.plays.record_singer(singer);
        self.refresh_library_space();
        self.count_streak(entry, singer);
    }
}

#[cfg(test)]
mod tests {
    use karaoke_core::{PlayToken, SongId};
    use tokio::sync::watch;

    use super::Plays;
    use crate::play_counts::LastSung;

    #[test]
    fn a_counted_song_keeps_when_it_was_sung() {
        let song = SongId::new("Song [abcdefghij0].mp4".to_owned()).expect("valid library path");
        let mut plays = Plays::default();
        let (saved, times) = watch::channel(LastSung::new());
        plays.configure_last_sung((LastSung::new(), saved), || Some(1_767_139_200));
        assert_eq!(plays.last_sung(&song), None, "never sung");
        plays.record(PlayToken::new(1), &song);
        assert_eq!(
            plays.last_sung(&song),
            Some(1_767_139_200),
            "the clock's time"
        );
        assert_eq!(
            times.borrow().get("v:abcdefghij0"),
            Some(&1_767_139_200),
            "saved by video ID"
        );
    }
}
