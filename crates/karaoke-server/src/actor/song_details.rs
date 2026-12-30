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
    names: song_names::Names,
    persistence: Option<watch::Sender<song_names::Names>>,
}

impl Names {
    pub(super) fn configure(
        &mut self,
        names: song_names::Names,
        persistence: watch::Sender<song_names::Names>,
    ) {
        self.names = names;
        self.persistence = Some(persistence);
    }

    pub(super) fn given(&self, song: &SongId) -> Option<&GivenName> {
        self.names.get(&key(song))
    }

    fn set(&mut self, song: &SongId, name: Option<GivenName>) {
        match name {
            Some(name) => self.names.insert(key(song), name),
            None => self.names.remove(&key(song)),
        };
        if let Some(persistence) = &self.persistence {
            persistence.send_replace(self.names.clone());
        }
    }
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
