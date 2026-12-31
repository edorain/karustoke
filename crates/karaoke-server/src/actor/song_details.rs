//! Host controls for how a song shows on the Songs page: its name and artist,
//! and a fresh look at `YouTube` for its details and cover.

use karaoke_core::SongId;
use karaoke_library::{GivenName, Song};
use karaoke_protocol::{Intent, WireRejection};
use tokio::sync::watch;

use super::{Outcome, Session};
use crate::play_counts::key;
use crate::song_names;

#[derive(Debug, Default)]
pub(super) struct Names {
    host: song_names::Names,
    persistence: Option<watch::Sender<song_names::Names>>,
    /// Splits the local title parser found, by song and the title it split,
    /// so a rename asks again. An empty title records a title it could not split.
    pub(super) parsed: song_names::Names,
    pub(super) parsed_persistence: Option<watch::Sender<song_names::Names>>,
}

impl Names {
    pub(super) fn configure(
        &mut self,
        names: song_names::Names,
        persistence: watch::Sender<song_names::Names>,
    ) {
        self.host = names;
        self.persistence = Some(persistence);
    }

    /// Takes the splits the local title parser found, when it is on.
    pub(super) fn configure_parsed(&mut self, parsed: Option<song_names::Persistence>) {
        if let Some((names, persistence)) = parsed {
            self.parsed = names;
            self.parsed_persistence = Some(persistence);
        }
    }

    pub(super) fn given(&self, song: &SongId) -> Option<&GivenName> {
        self.host.get(&key(song))
    }

    /// The local title parser's split of the song's current title, when it found one.
    pub(super) fn parsed(&self, song: &Song) -> Option<&GivenName> {
        self.parsed
            .get(&parsed_key(song))
            .filter(|name| !name.title.is_empty())
    }

    /// The name the Songs page orders and searches by: a host's, else the
    /// local title parser's.
    pub(super) fn shown(&self, song: &Song) -> Option<&GivenName> {
        self.given(&song.id).or_else(|| self.parsed(song))
    }

    fn set(&mut self, song: &SongId, name: Option<GivenName>) {
        match name {
            Some(name) => self.host.insert(key(song), name),
            None => self.host.remove(&key(song)),
        };
        if let Some(persistence) = &self.persistence {
            persistence.send_replace(self.host.clone());
        }
    }
}

/// Where the local title parser's split of a song's current title is kept.
pub(super) fn parsed_key(song: &Song) -> String {
    format!("{}\u{0}{}", key(&song.id), song.title)
}

impl Session {
    /// Handles the host's song detail controls; other intents go on as before.
    pub(super) fn song_details_intent(&mut self, intent: &Intent) -> Option<Outcome> {
        let result = if let Intent::EditSongDetails {
            song_id,
            title,
            artist,
        } = intent
        {
            self.edit_song_details(song_id, title, artist)
        } else if let Intent::RefreshSongDetails { song_id } = intent {
            self.refresh_song_details(song_id)
        } else {
            return None;
        };
        Some(match result {
            Ok(()) => Outcome::Accepted(self.state.revision().get()),
            Err(reason) => Outcome::Rejected(reason),
        })
    }

    fn catalogued(&self, song_id: &str) -> Result<SongId, WireRejection> {
        let song = SongId::new(song_id.to_owned()).ok_or(WireRejection::InvalidCommand)?;
        if self.state.has_song(&song) {
            Ok(song)
        } else {
            Err(WireRejection::UnknownSong)
        }
    }

    fn edit_song_details(
        &mut self,
        song_id: &str,
        title: &str,
        artist: &str,
    ) -> Result<(), WireRejection> {
        let song = self.catalogued(song_id)?;
        let name = match song_names::given(title, artist).ok_or(WireRejection::InvalidCommand)? {
            song_names::Edit::Name(name) => Some(name),
            song_names::Edit::Reset => None,
        };
        tracing::info!(
            song_id = song.as_str(),
            reset = name.is_none(),
            "song details edited"
        );
        self.names.set(&song, name);
        self.library.reorder(&self.names);
        Ok(())
    }

    fn refresh_song_details(&mut self, song_id: &str) -> Result<(), WireRejection> {
        let song = self.catalogued(song_id)?;
        let wake = self
            .library
            .details_wake
            .as_ref()
            .ok_or(WireRejection::DownloadUnavailable)?;
        let video = Song::from_id(song)
            .and_then(|song| song.video_id().map(str::to_owned))
            .and_then(|video| karaoke_jobs::VideoId::from_url(&format!("https://youtu.be/{video}")))
            .ok_or(WireRejection::InvalidCommand)?;
        if !self
            .library
            .details_refresh
            .iter()
            .any(|queued| queued == &video)
        {
            self.library.details_refresh.push_back(video);
        }
        wake.notify_one();
        Ok(())
    }
}
