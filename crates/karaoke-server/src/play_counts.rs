//! Keeps how often the room has sung each song, for the Songs page's
//! history rows.
//!
//! A song counts once per load when playback passes its halfway point. Counts
//! are keyed by the `YouTube` video ID for downloads, which a host rename
//! keeps, and by the song ID for other files.

use std::{
    collections::BTreeMap,
    io::{self, BufRead as _, Cursor, Read as _},
};

use karaoke_library::FileMediaStore;
use tokio::{sync::watch, task::JoinSet};

pub(crate) type Counts = BTreeMap<String, u32>;
pub(crate) type Persistence = (Counts, watch::Sender<Counts>);

const KEY_LIMIT: usize = 4096;

/// The stored key for a song: its video ID when it is a download.
pub(crate) fn key(song: &karaoke_core::SongId) -> String {
    karaoke_library::Song::from_id(song.clone())
        .and_then(|song| song.video_id().map(|video| format!("v:{video}")))
        .unwrap_or_else(|| format!("f:{}", song.as_str()))
}

fn encode(counts: &Counts) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (key, count) in counts {
        bytes.extend(format!("{count} {}\n", key.len()).into_bytes());
        bytes.extend(key.as_bytes());
    }
    bytes
}

fn decode(bytes: &[u8]) -> io::Result<Counts> {
    let mut reader = Cursor::new(bytes);
    let mut counts = Counts::new();
    let mut header = String::new();
    while reader.read_line(&mut header)? != 0 {
        let mut fields = header.split_ascii_whitespace();
        let count = fields.next().and_then(|count| count.parse().ok());
        let length = fields
            .next()
            .and_then(|length| length.parse::<usize>().ok());
        let (Some(count), Some(length), None) = (count, length, fields.next()) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        if length > KEY_LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut key = vec![0; length];
        reader.read_exact(&mut key)?;
        counts.insert(String::from_utf8(key).map_err(io::Error::other)?, count);
        header.clear();
    }
    Ok(counts)
}

fn load(store: &FileMediaStore) -> Counts {
    match store.read_play_counts().and_then(|bytes| decode(&bytes)) {
        Ok(counts) => counts,
        Err(error) => {
            tracing::warn!(%error, "could not read play counts");
            Counts::new()
        }
    }
}

pub(crate) async fn start(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
) -> Option<Persistence> {
    let source = store.clone();
    let counts = match tokio::task::spawn_blocking(move || load(&source)).await {
        Ok(counts) => counts,
        Err(error) => {
            tracing::warn!(%error, "could not load play counts");
            return None;
        }
    };
    let (sender, mut saved) = watch::channel(counts.clone());
    let store = store.clone();
    let runtime = tokio::runtime::Handle::current();
    workers.spawn_blocking(move || {
        while runtime.block_on(saved.changed()).is_ok() {
            let counts = saved.borrow_and_update().clone();
            if let Err(error) = store.write_play_counts(&encode(&counts)) {
                tracing::warn!(%error, "could not save play counts");
            }
        }
        Ok(())
    });
    Some((counts, sender))
}

#[cfg(test)]
mod tests {
    use karaoke_core::SongId;

    use super::{Counts, decode, encode, key};

    #[test]
    fn counts_survive_encoding_with_unicode_and_newlines() {
        let counts = Counts::from([
            ("v:abcdefghij0".to_owned(), 3),
            ("f:夜\n歌.mp4".to_owned(), 1),
        ]);
        assert_eq!(decode(&encode(&counts)).unwrap(), counts, "round trip");
        assert_eq!(
            decode(b"").unwrap(),
            Counts::new(),
            "a new library has none"
        );
        assert!(decode(b"x 1\na").is_err(), "a bad count is refused");
        assert!(decode(b"1 9\nshort").is_err(), "a cut key is refused");
    }

    #[test]
    fn downloads_count_by_video_and_other_files_by_path() {
        let song = |id: &str| SongId::new(id.into()).unwrap();
        assert_eq!(
            key(&song("A/Song [abcdefghij0 720p].mp4")),
            "v:abcdefghij0",
            "renames keep the count"
        );
        assert_eq!(
            key(&song("Local.mp4")),
            "f:Local.mp4",
            "local files by path"
        );
    }
}
