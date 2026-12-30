//! Host-visible stream details of library songs.

use std::collections::BTreeMap;

use karaoke_core::SongId;
use karaoke_jobs::MediaQuality;
use karaoke_protocol::{
    ServerMessage, VERSION, WireAudioQuality, WireMediaQuality, WireVideoQuality,
};

use super::Session;

/// The latest stream details read for each song in the catalog.
#[derive(Debug, Default)]
pub(super) struct Qualities(BTreeMap<SongId, WireMediaQuality>);

impl Qualities {
    pub(super) fn get(&self, song: &SongId) -> Option<WireMediaQuality> {
        self.0.get(song).cloned()
    }
}

impl Session {
    /// Keeps a song's stream details and tells hosts. A later read of the
    /// same song replaces them, so a replaced file shows its new details.
    pub(super) fn quality_probed(&mut self, song: SongId, quality: &MediaQuality) {
        if !self.state.has_song(&song) {
            return;
        }
        let quality = wire(quality);
        if self.qualities.0.get(&song) == Some(&quality) {
            return;
        }
        tracing::debug!(song_id = song.as_str(), "library song quality read");
        self.broadcast_host(&ServerMessage::MediaQualityChanged {
            protocol_version: VERSION,
            song_id: song.as_str().to_owned(),
            quality: quality.clone(),
        });
        self.qualities.0.insert(song, quality);
    }

    pub(super) fn retain_qualities(&mut self) {
        let state = &self.state;
        self.qualities.0.retain(|song, _| state.has_song(song));
    }
}

fn wire(quality: &MediaQuality) -> WireMediaQuality {
    WireMediaQuality {
        video: quality.video.as_ref().map(|video| WireVideoQuality {
            codec: video.codec.clone(),
            width: video.width,
            height: video.height,
        }),
        audio: quality.audio.as_ref().map(|audio| WireAudioQuality {
            codec: audio.codec.clone(),
            kbps: audio.kbps,
        }),
    }
}
