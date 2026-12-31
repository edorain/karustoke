//! The song library's size against the host's limit (LIB10 in docs/SPEC.md). Past the limit
//! the host sees the least-sung songs and picks which to delete; nothing is deleted here.

use std::collections::BTreeMap;

use karaoke_core::SongId;
use karaoke_protocol::{ServerMessage, VERSION, WireSpareSong};

use super::Session;

/// Most songs offered at once. Phones show only as many as it takes to get under the limit.
const OFFERED: usize = 50;

#[derive(Debug, Default)]
pub(super) struct Space {
    /// The host's limit in bytes, when one is set.
    pub(super) limit: Option<u64>,
    /// Each song file's size, from the latest scan.
    sizes: BTreeMap<SongId, u64>,
    /// The frame hosts last received, so an unchanged one is not sent again.
    sent: Option<ServerMessage>,
}

impl Session {
    pub(super) fn library_sizes(&mut self, sizes: BTreeMap<SongId, u64>) {
        self.space.sizes = sizes;
        self.refresh_library_space();
    }

    /// The library's size and, while it is over the limit, the songs to choose from.
    pub(super) fn library_space_snapshot(&self) -> Option<ServerMessage> {
        let limit = self.space.limit?;
        let used = self
            .library
            .song_ids()
            .filter_map(|song| self.space.sizes.get(song))
            .fold(0_u64, |total, size| total.saturating_add(*size));
        let songs = if used > limit {
            let mut songs: Vec<_> = self
                .library
                .songs()
                .filter_map(|song| {
                    let size_bytes = *self.space.sizes.get(&song.id)?;
                    let last_sung = self.plays.last_sung(&song.id);
                    Some(WireSpareSong {
                        song_id: song.id.as_str().to_owned(),
                        title: song.title.clone(),
                        size_bytes,
                        last_sung,
                    })
                })
                .collect();
            // Never sung first, then sung longest ago; the larger file first between equals.
            songs.sort_by(|left, right| {
                (left.last_sung, std::cmp::Reverse(left.size_bytes))
                    .cmp(&(right.last_sung, std::cmp::Reverse(right.size_bytes)))
            });
            songs.truncate(OFFERED);
            songs
        } else {
            Vec::new()
        };
        Some(ServerMessage::LibrarySpace {
            protocol_version: VERSION,
            used_bytes: used,
            limit_bytes: limit,
            songs,
        })
    }

    /// Tells hosts when the library's size or the songs to choose from change.
    pub(super) fn refresh_library_space(&mut self) {
        let Some(frame) = self.library_space_snapshot() else {
            return;
        };
        if self.space.sent.as_ref() == Some(&frame) {
            return;
        }
        if let ServerMessage::LibrarySpace {
            used_bytes,
            limit_bytes,
            ..
        } = &frame
            && used_bytes > limit_bytes
        {
            tracing::warn!(
                used_bytes,
                limit_bytes,
                "the song library is over KARAOKE_LIBRARY_LIMIT_GB; host Library lists songs to delete"
            );
        }
        self.space.sent = Some(frame.clone());
        self.broadcast_host(&frame);
    }
}
