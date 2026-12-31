//! Keeps how often the room has sung each song, and when it last did, for the
//! Songs page's history rows.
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

pub(crate) type Records<T> = BTreeMap<String, T>;
pub(crate) type Counts = Records<u32>;
pub(crate) type Persistence = (Counts, watch::Sender<Counts>);
/// When each song was last sung, in seconds since the Unix epoch.
pub(crate) type LastSung = Records<i64>;
/// Reads today's time in seconds since the Unix epoch.
pub(crate) type WallClock = fn() -> Option<i64>;
pub(crate) type LastSungPersistence = (LastSung, watch::Sender<LastSung>);

const KEY_LIMIT: usize = 4096;

/// The stored key for a song: its video ID when it is a download.
pub(crate) fn key(song: &karaoke_core::SongId) -> String {
    karaoke_library::Song::from_id(song.clone())
        .and_then(|song| song.video_id().map(|video| format!("v:{video}")))
        .unwrap_or_else(|| format!("f:{}", song.as_str()))
}

fn encode_records<T: std::fmt::Display>(records: &Records<T>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (key, value) in records {
        bytes.extend(format!("{value} {}\n", key.len()).into_bytes());
        bytes.extend(key.as_bytes());
    }
    bytes
}

fn decode_records<T: std::str::FromStr>(bytes: &[u8]) -> io::Result<Records<T>> {
    let mut reader = Cursor::new(bytes);
    let mut records = Records::new();
    let mut header = String::new();
    while reader.read_line(&mut header)? != 0 {
        let mut fields = header.split_ascii_whitespace();
        let value = fields.next().and_then(|value| value.parse().ok());
        let length = fields
            .next()
            .and_then(|length| length.parse::<usize>().ok());
        let (Some(value), Some(length), None) = (value, length, fields.next()) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        if length > KEY_LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut key = vec![0; length];
        reader.read_exact(&mut key)?;
        records.insert(String::from_utf8(key).map_err(io::Error::other)?, value);
        header.clear();
    }
    Ok(records)
}

#[cfg(test)]
fn encode(counts: &Counts) -> Vec<u8> {
    encode_records(counts)
}

#[cfg(test)]
fn decode(bytes: &[u8]) -> io::Result<Counts> {
    decode_records(bytes)
}

/// The server's one wall clock, for when a song was last sung.
#[expect(
    clippy::disallowed_methods,
    reason = "the one real clock, injected into the actor for last sung times"
)]
pub(crate) fn unix_now() -> Option<i64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
}

/// Which of the two files a record lives in.
#[derive(Clone, Copy)]
enum Kind {
    Counts,
    LastSung,
}

impl Kind {
    const fn label(self) -> &'static str {
        match self {
            Self::Counts => "play counts",
            Self::LastSung => "last sung times",
        }
    }

    fn read(self, store: &FileMediaStore) -> io::Result<Vec<u8>> {
        match self {
            Self::Counts => store.read_play_counts(),
            Self::LastSung => store.read_last_sung(),
        }
    }

    fn write(self, store: &FileMediaStore, bytes: &[u8]) -> io::Result<()> {
        match self {
            Self::Counts => store.write_play_counts(bytes),
            Self::LastSung => store.write_last_sung(bytes),
        }
    }
}

async fn start_records<T>(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
    kind: Kind,
) -> Option<(Records<T>, watch::Sender<Records<T>>)>
where
    T: std::fmt::Display + std::str::FromStr + Clone + Send + Sync + 'static,
{
    let source = store.clone();
    let loaded = tokio::task::spawn_blocking(move || {
        kind.read(&source)
            .and_then(|bytes| decode_records::<T>(&bytes))
    })
    .await;
    let records = match loaded {
        Ok(Ok(records)) => records,
        Ok(Err(error)) => {
            tracing::warn!(%error, "could not read {}", kind.label());
            Records::new()
        }
        Err(error) => {
            tracing::warn!(%error, "could not load {}", kind.label());
            return None;
        }
    };
    let (sender, mut saved) = watch::channel(records.clone());
    let store = store.clone();
    let runtime = tokio::runtime::Handle::current();
    workers.spawn_blocking(move || {
        while runtime.block_on(saved.changed()).is_ok() {
            let records = saved.borrow_and_update().clone();
            if let Err(error) = kind.write(&store, &encode_records(&records)) {
                tracing::warn!(%error, "could not save {}", kind.label());
            }
        }
        Ok(())
    });
    Some((records, sender))
}

pub(crate) async fn start(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
) -> Option<Persistence> {
    start_records(workers, store, Kind::Counts).await
}

/// Loads when each song was last sung and saves each change.
pub(crate) async fn start_last_sung(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
) -> Option<LastSungPersistence> {
    start_records(workers, store, Kind::LastSung).await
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
    fn last_sung_times_survive_encoding() {
        let times = super::LastSung::from([("v:abcdefghij0".to_owned(), 1_767_139_200)]);
        assert_eq!(
            super::decode_records(&super::encode_records(&times)).unwrap(),
            times,
            "round trip"
        );
        assert!(
            super::decode_records::<i64>(b"soon 1\na").is_err(),
            "a bad time is refused"
        );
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
