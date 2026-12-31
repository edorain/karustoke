//! Feeds the optional local title parser one title at a time and keeps the
//! splits it finds.
//!
//! Only titles the rules could not settle are asked about, and only while no
//! download runs or waits and no instrumental is being made, so the model
//! never competes with the room for the GPU or the network. A host's name and
//! `YouTube`'s own artist and track both win over the parser's split.

use karaoke_library::{GivenName, Song, checked_split, title_parts};
use tracing::{debug, info};

use super::song_details::parsed_key;
use super::{Session, TitleAsk, TitleMessage};

impl Session {
    pub(super) fn title_message(&mut self, message: TitleMessage) {
        match message {
            TitleMessage::Next(reply) => {
                if reply.send(self.next_title()).is_err() {
                    debug!("title parser stopped");
                }
            }
            TitleMessage::Answered(ask, split) => self.title_answered(&ask, split),
        }
    }

    /// The next title the rules left unsure that the parser has not seen.
    fn next_title(&self) -> Option<TitleAsk> {
        if self.names.parsed_persistence.is_none()
            || !self.downloads.idle()
            || !self.instrumentals.idle()
        {
            return None;
        }
        self.library
            .songs()
            .find(|song| self.needs_parsing(song))
            .map(|song| TitleAsk {
                song: song.id.clone(),
                title: song.title.clone(),
            })
    }

    fn needs_parsing(&self, song: &Song) -> bool {
        let youtube = self
            .library
            .youtube(song)
            .and_then(karaoke_library::YoutubeDetails::song);
        self.names.given(&song.id).is_none()
            && youtube.is_none()
            && !self.names.parsed.contains_key(&parsed_key(song))
            && !title_parts(&song.title).sure
    }

    /// Keeps a split whose artist and title are both written in the title,
    /// and remembers a title the parser could not split so it is not asked again.
    fn title_answered(&mut self, ask: &TitleAsk, split: Option<(Option<String>, String)>) {
        let Some(song) = self
            .library
            .song(&ask.song)
            .filter(|song| song.title == ask.title)
        else {
            return;
        };
        let checked =
            split.and_then(|(artist, title)| checked_split(&ask.title, artist.as_deref(), &title));
        let key = parsed_key(song);
        let name = checked.map_or_else(
            || GivenName {
                title: String::new(),
                artist: None,
            },
            |parts| GivenName {
                title: parts.title,
                artist: parts.artist,
            },
        );
        info!(
            song_id = ask.song.as_str(),
            split = !name.title.is_empty(),
            "local title parser answered"
        );
        self.names.parsed.insert(key, name);
        if let Some(persistence) = &self.names.parsed_persistence {
            persistence.send_replace(self.names.parsed.clone());
        }
        self.library.reorder(&self.names);
    }
}
