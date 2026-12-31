//! Feeds the optional local title parser one title at a time and keeps the
//! splits it finds.
//!
//! Only titles the rules could not settle are asked about, and only while no
//! download runs or waits and no instrumental is being made, so the model
//! never competes with the room for the GPU or the network. A host's name and
//! `YouTube`'s own artist and track both win over the parser's split.

use std::{collections::VecDeque, sync::Arc};

use karaoke_core::SongId;
use karaoke_library::{GivenName, Song, checked_split, title_parts};
use karaoke_protocol::{Intent, WireRejection, WireTitleParser};
use tokio::sync::{Notify, watch};
use tracing::{debug, info};

use super::song_details::parsed_key;
use super::{Outcome, Session, TitleAsk, TitleMessage, TitleParserSetup};

/// What the host sees and steers of the local title parser.
#[derive(Debug, Default)]
pub(super) struct TitleParser {
    model: Option<String>,
    paused: bool,
    persistence: Option<watch::Sender<bool>>,
    wake: Option<Arc<Notify>>,
    /// When the parser tries Ollama again after a failure.
    retry_at: Option<i64>,
    /// Songs a host asked about again, first in line.
    again: VecDeque<SongId>,
}

impl TitleParser {
    pub(super) fn configure(&mut self, setup: Option<TitleParserSetup>) {
        let Some(setup) = setup else {
            return;
        };
        self.model = Some(setup.model);
        self.paused = setup.paused.0;
        self.persistence = Some(setup.paused.1);
        self.wake = Some(setup.wake);
    }

    fn wake(&self) {
        if let Some(wake) = &self.wake {
            wake.notify_one();
        }
    }
}

impl Session {
    pub(super) fn title_message(&mut self, message: TitleMessage) {
        match message {
            TitleMessage::Next(reply) => {
                if reply.send(self.next_title()).is_err() {
                    debug!("title parser stopped");
                }
            }
            TitleMessage::Answered(ask, split) => {
                self.title_parser.retry_at = None;
                self.title_answered(&ask, split);
            }
            TitleMessage::Unreachable(retry_at) => self.title_parser.retry_at = retry_at,
        }
    }

    /// Where the parser stands, for the host's Library, once it is on.
    pub(super) fn title_parser_status(&self) -> Option<WireTitleParser> {
        self.names.parsed_persistence.as_ref()?;
        let mut status = WireTitleParser {
            model: self.title_parser.model.clone().unwrap_or_default(),
            paused: self.title_parser.paused,
            split: 0,
            unsplit: 0,
            waiting: 0,
            retry_at: self.title_parser.retry_at,
        };
        for song in self.library.songs() {
            if self.names.parsed(song).is_some() {
                status.split = status.split.saturating_add(1);
            } else if self.names.parsed.contains_key(&parsed_key(song)) {
                status.unsplit = status.unsplit.saturating_add(1);
            } else if self.needs_parsing(song) {
                status.waiting = status.waiting.saturating_add(1);
            }
        }
        Some(status)
    }

    /// The host's Pause and Ask again; other intents go on as before.
    pub(super) fn title_parser_intent(&mut self, intent: &Intent) -> Option<Outcome> {
        let result = if let Intent::PauseTitleParser { paused } = intent {
            self.pause_title_parser(*paused)
        } else if let Intent::ReparseTitle { song_id } = intent {
            self.reparse_title(song_id)
        } else {
            return None;
        };
        Some(match result {
            Ok(()) => Outcome::Accepted(self.state.revision().get()),
            Err(reason) => Outcome::Rejected(reason),
        })
    }

    fn pause_title_parser(&mut self, paused: bool) -> Result<(), WireRejection> {
        let persistence = self
            .title_parser
            .persistence
            .as_ref()
            .ok_or(WireRejection::InvalidCommand)?;
        self.title_parser.paused = paused;
        persistence.send_replace(paused);
        info!(paused, "local title parser paused or resumed");
        if !paused {
            self.title_parser.wake();
        }
        Ok(())
    }

    /// Forgets the parser's answer for one song and puts it first in line.
    fn reparse_title(&mut self, song_id: &str) -> Result<(), WireRejection> {
        if self.title_parser.persistence.is_none() {
            return Err(WireRejection::InvalidCommand);
        }
        let id = SongId::new(song_id.to_owned()).ok_or(WireRejection::InvalidCommand)?;
        let song = self.library.song(&id).ok_or(WireRejection::UnknownSong)?;
        let key = parsed_key(song);
        if self.names.parsed.remove(&key).is_some()
            && let Some(persistence) = &self.names.parsed_persistence
        {
            persistence.send_replace(self.names.parsed.clone());
        }
        self.library.reorder(&self.names);
        self.title_parser.again.retain(|waiting| waiting != &id);
        self.title_parser.again.push_front(id);
        self.title_parser.wake();
        Ok(())
    }

    /// A song a host asked about again, else the next title the rules left
    /// unsure that the parser has not seen.
    fn next_title(&mut self) -> Option<TitleAsk> {
        if self.names.parsed_persistence.is_none()
            || self.title_parser.paused
            || !self.downloads.idle()
            || !self.instrumentals.idle()
        {
            return None;
        }
        while let Some(id) = self.title_parser.again.pop_front() {
            if let Some(song) = self.library.song(&id) {
                return Some(TitleAsk {
                    song: song.id.clone(),
                    title: song.title.clone(),
                });
            }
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
