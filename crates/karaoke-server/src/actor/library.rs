use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

use karaoke_core::{EntryId, Revision, SongId, install_download, replace_catalog};
use karaoke_library::{
    Catalog, ScanWarningReason, Script, Song, TitleParts, YoutubeDetails, YoutubeRecord,
    title_parts,
};
use karaoke_protocol::{
    LibraryPage, LibraryQuery, LibrarySong, LibrarySort, LibraryStatus, LibraryWarning,
    LibraryWarningReason, WireRejection, WireScript, WireTitleParts, WireYoutubeDetails,
};
use tokio::sync::mpsc;
use tracing::warn;

use crate::library_worker::Scanned;

use super::{Session, quality::Qualities};

#[cfg(test)]
mod tests;

const PAGE_SIZE: usize = 100;
const WARNING_PREVIEW: usize = 20;

#[derive(Default)]
pub(super) struct Library {
    requests: Option<mpsc::Sender<()>>,
    catalog: Catalog,
    status: LibraryStatus,
    warnings: Vec<LibraryWarning>,
    warning_count: usize,
    youtube: YoutubeRecord,
    added: BTreeMap<SongId, i64>,
    /// Videos the details worker was given in this run, so each is tried once.
    details_tried: BTreeSet<String>,
    /// Downloads a host asked to refresh, first asked first.
    pub(super) details_refresh: std::collections::VecDeque<karaoke_jobs::VideoId>,
    pub(super) details_wake: Option<std::sync::Arc<tokio::sync::Notify>>,
}

impl Library {
    pub(super) fn configure(&mut self, requests: mpsc::Sender<()>) {
        self.requests = Some(requests);
        self.status = LibraryStatus::Starting;
    }

    /// Orders the catalog by the names a host gave, where given.
    pub(super) fn reorder(&mut self, names: &super::song_details::Names) {
        self.catalog.reorder(|song| names.shown(song).cloned());
    }

    /// The catalogued song with this ID, if any.
    pub(super) fn song(&self, id: &SongId) -> Option<&Song> {
        self.catalog.search("").find(|song| &song.id == id)
    }

    /// Every catalogued song, in title order.
    pub(super) fn songs(&self) -> impl Iterator<Item = &Song> {
        self.catalog.search("")
    }

    /// What `YouTube` reported for the song, when it is a download with details.
    pub(super) fn youtube(&self, song: &Song) -> Option<&YoutubeDetails> {
        song.video_id().and_then(|video| self.youtube.get(video))
    }

    pub(super) fn song_ids(&self) -> impl Iterator<Item = &SongId> {
        self.catalog.search("").map(|song| &song.id)
    }

    pub(super) fn request(&self) -> Result<(), WireRejection> {
        self.requests
            .as_ref()
            .ok_or(WireRejection::LibraryUnavailable)?
            .try_send(())
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(()) => WireRejection::Busy,
                mpsc::error::TrySendError::Closed(()) => WireRejection::LibraryUnavailable,
            })
    }

    fn install(&mut self, scan: Scanned) {
        self.status = LibraryStatus::Ready;
        self.catalog = scan.catalog;
        self.youtube = scan.youtube;
        self.added = scan.added;
        self.warning_count = scan.warnings.len();
        self.warnings = scan
            .warnings
            .into_iter()
            .take(WARNING_PREVIEW)
            .map(|warning| LibraryWarning {
                path: warning.path.to_string_lossy().into_owned(),
                reason: match warning.reason {
                    ScanWarningReason::Unreadable(_) => LibraryWarningReason::Unreadable,
                    ScanWarningReason::NonUtf8 => LibraryWarningReason::NonUtf8,
                    ScanWarningReason::Symlink => LibraryWarningReason::Symlink,
                },
            })
            .collect();
    }
}

impl Session {
    pub(super) fn library_scanned(&mut self, scan: io::Result<Scanned>) {
        let Ok(scan) = scan else {
            self.library.status = LibraryStatus::Failed;
            return;
        };
        let titles = scan
            .catalog
            .search("")
            .map(|song| (song.id.clone(), song.title.clone()))
            .collect();
        match replace_catalog(&self.state, titles) {
            Ok(applied) => {
                self.library.install(scan);
                self.library.reorder(&self.names);
                self.publish(applied);
                // An initially empty scan may not emit a catalog change.
                self.prune_tuning();
            }
            Err(reason) => {
                self.library.status = LibraryStatus::Failed;
                warn!(%reason, revision = self.state.revision().get(), "library publication rejected");
            }
        }
    }

    pub(super) fn publish_download_song(&mut self, id: SongId) -> bool {
        self.publish_queued_download_song(id, &BTreeSet::new())
    }

    pub(super) fn publish_queued_download_song(
        &mut self,
        id: SongId,
        entries: &BTreeSet<EntryId>,
    ) -> bool {
        let Some(song) = Song::from_id(id) else {
            return false;
        };
        self.update_library(None, Some(song), Some(entries))
    }

    pub(super) fn publish_library_change(
        &mut self,
        previous: Option<&SongId>,
        song: Option<Song>,
    ) -> bool {
        self.update_library(previous, song, None)
    }

    fn update_library(
        &mut self,
        previous: Option<&SongId>,
        song: Option<Song>,
        download: Option<&BTreeSet<EntryId>>,
    ) -> bool {
        let mut songs: Vec<_> = self
            .library
            .catalog
            .search("")
            .filter(|entry| {
                Some(&entry.id) != previous && song.as_ref().is_none_or(|new| entry.id != new.id)
            })
            .cloned()
            .collect();
        let queued_download =
            download.and_then(|entries| song.as_ref().map(|song| (entries, song.id.clone())));
        let next_id = song.as_ref().map(|song| song.id.clone());
        songs.extend(song);
        let titles = songs
            .iter()
            .map(|song| (song.id.clone(), song.title.clone()))
            .collect();
        let applied = if let Some((entries, song)) = queued_download {
            install_download(&self.state, titles, &song, entries)
        } else {
            replace_catalog(&self.state, titles)
        };
        match applied {
            Ok(applied) => {
                if let Some(previous) = previous {
                    self.migrate_tuning(previous, next_id.as_ref());
                    self.migrate_subtitles(previous, next_id.as_ref());
                }
                self.library.catalog = Catalog::new(songs);
                self.library.status = LibraryStatus::Ready;
                self.publish(applied);
                true
            }
            Err(reason) => {
                warn!(%reason, "library song publication rejected");
                false
            }
        }
    }

    pub(super) fn details_message(&mut self, message: super::DetailsMessage) {
        match message {
            super::DetailsMessage::Next(reply) => self.next_details(reply),
            super::DetailsMessage::Fetched(fetched) => self.details_fetched(fetched),
        }
    }

    /// Gives the details worker one older download to fill in, but only
    /// while downloads and vocal separation have nothing to do.
    fn next_details(&mut self, reply: tokio::sync::oneshot::Sender<super::DetailsTurn>) {
        if self.downloads.take_blocked() {
            tracing::debug!("a download was blocked; details worker backs off");
            if reply.send(super::DetailsTurn::BackOff).is_err() {
                tracing::debug!("details worker stopped");
            }
            return;
        }
        // A host's refresh comes first and waits only for downloads, which
        // share the address with `YouTube`; an older song waits for both.
        if !self.library.details_refresh.is_empty() {
            let turn = if self.downloads.idle() {
                self.library
                    .details_refresh
                    .pop_front()
                    .map_or(super::DetailsTurn::Wait, super::DetailsTurn::Fetch)
            } else {
                super::DetailsTurn::Soon
            };
            if reply.send(turn).is_err() {
                tracing::debug!("details worker stopped");
            }
            return;
        }
        let video = if self.downloads.idle() && self.instrumentals.idle() {
            let library = &self.library;
            crate::details_worker::candidate(
                library.catalog.search("").filter_map(Song::video_id),
                |video| library.youtube.contains_key(video),
                &library.details_tried,
            )
        } else {
            None
        };
        if let Some(video) = &video {
            self.library.details_tried.insert(video.as_str().to_owned());
            tracing::debug!(video = video.as_str(), "details fetch started");
        }
        let turn = video.map_or(super::DetailsTurn::Wait, super::DetailsTurn::Fetch);
        if reply.send(turn).is_err() {
            tracing::debug!("details worker stopped");
        }
    }

    /// A finished fetch left new details on disk; a scan reads them.
    fn details_fetched(&self, fetched: bool) {
        if fetched
            && let Err(reason) = self.library.request()
            && reason != WireRejection::Busy
        {
            warn!(%reason, "details refresh unavailable");
        }
    }

    pub(super) fn browse_reply(
        &self,
        query: &LibraryQuery,
        reply: tokio::sync::oneshot::Sender<LibraryPage>,
    ) {
        if reply.send(self.library_page(query)).is_err() {
            tracing::debug!("library requester disconnected");
        }
    }

    pub(super) fn library_page(&self, query: &LibraryQuery) -> LibraryPage {
        let offset = query.offset.unwrap_or(0);
        let catalog = &self.library.catalog;
        let text = query.q.as_deref().unwrap_or("");
        let folder = query.folder.as_deref();
        let known = Known {
            qualities: &self.qualities,
            youtube: &self.library.youtube,
            added: &self.library.added,
            plays: &self.plays,
            names: &self.names,
        };
        let mut songs = match query.sort {
            LibrarySort::TitleAsc => page_songs(catalog.search(text), folder, offset, &known),
            LibrarySort::TitleDesc => {
                page_songs(catalog.search_descending(text), folder, offset, &known)
            }
        };
        let next_offset = if songs.len() > PAGE_SIZE {
            songs.truncate(PAGE_SIZE);
            offset.checked_add(PAGE_SIZE)
        } else {
            None
        };
        LibraryPage {
            catalog_revision: self.state.catalog_revision().map(Revision::get),
            status: self.library.status,
            songs,
            next_offset,
            warning_count: self.library.warning_count,
            warnings: self.library.warnings.clone(),
            folders: catalog.folders().to_vec(),
            sung_tonight: self
                .plays
                .tonight()
                .iter()
                .filter(|song| self.state.has_song(song))
                .map(|song| song.as_str().to_owned())
                .collect(),
            title_parser: self.title_parser_status(),
        }
    }
}

/// What the server has learned about songs beyond their files.
struct Known<'a> {
    qualities: &'a Qualities,
    youtube: &'a YoutubeRecord,
    added: &'a BTreeMap<SongId, i64>,
    plays: &'a super::plays::Plays,
    names: &'a super::song_details::Names,
}

fn page_songs<'a>(
    songs: impl Iterator<Item = &'a Song>,
    folder: Option<&str>,
    offset: usize,
    known: &Known<'_>,
) -> Vec<LibrarySong> {
    songs
        .filter(|song| folder.is_none_or(|folder| song.folder() == folder))
        .skip(offset)
        .take(PAGE_SIZE.saturating_add(1))
        .map(|song| {
            let youtube = song.video_id().and_then(|video| known.youtube.get(video));
            LibrarySong {
                song_id: song.id.as_str().to_owned(),
                title: song.title.clone(),
                parsed: parsed_title(
                    &song.title,
                    youtube,
                    (known.names.given(&song.id), known.names.parsed(song)),
                ),
                youtube: youtube.map(wire_youtube),
                added: known.added.get(&song.id).copied(),
                plays: known.plays.count(&song.id),
                last_sung: known.plays.last_sung(&song.id),
                ai_guess: known.names.given(&song.id).is_none()
                    && youtube.and_then(YoutubeDetails::song).is_none()
                    && known.names.parsed(song).is_some(),
                letter: karaoke_library::title_letter(
                    &song.title,
                    known.names.shown(song).map(|name| name.title.as_str()),
                ),
                quality: known.qualities.get(&song.id),
            }
        })
        .collect()
}

/// A host's name first, then `YouTube`'s own artist and track when it lists
/// both, then the local title parser's split, otherwise the rules' guess.
/// Cheap enough to run for each page, so it needs no cache and always
/// follows a rename.
fn parsed_title(
    title: &str,
    youtube: Option<&YoutubeDetails>,
    (given, parsed): (
        Option<&karaoke_library::GivenName>,
        Option<&karaoke_library::GivenName>,
    ),
) -> WireTitleParts {
    let found = given
        .map(|name| (name.artist.as_deref(), name.title.as_str()))
        .or_else(|| {
            youtube
                .and_then(YoutubeDetails::song)
                .map(|(artist, track)| (Some(artist), track))
        });
    let guessed = || {
        parsed.map_or_else(
            || title_parts(title),
            |name| TitleParts {
                artist: name.artist.clone(),
                script: title_parts(&name.title).script,
                title: name.title.clone(),
                sure: false,
            },
        )
    };
    let parts = found.map_or_else(guessed, |(artist, track)| TitleParts {
        artist: artist.map(str::to_owned),
        script: title_parts(track).script,
        title: track.to_owned(),
        sure: true,
    });
    WireTitleParts {
        artist: parts.artist,
        title: parts.title,
        script: match parts.script {
            Script::Han => WireScript::Han,
            Script::Latin => WireScript::Latin,
            Script::Other => WireScript::Other,
        },
        sure: parts.sure,
    }
}

fn wire_youtube(details: &YoutubeDetails) -> WireYoutubeDetails {
    WireYoutubeDetails {
        views: details.views,
        uploaded: details.uploaded.clone(),
        channel: details.channel.clone(),
    }
}
