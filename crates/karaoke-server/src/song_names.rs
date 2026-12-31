//! Keeps the names and artists a host gave songs for the Songs page.
//!
//! Names are keyed like play counts: by the `YouTube` video ID for
//! downloads, which a rename keeps, and by the song path otherwise.

use std::{
    collections::BTreeMap,
    io::{self, BufRead as _, Cursor, Read as _},
};

use karaoke_library::{FileMediaStore, GivenName};
use tokio::{sync::watch, task::JoinSet};

pub(crate) type Names = BTreeMap<String, GivenName>;
pub(crate) type Persistence = (Names, watch::Sender<Names>);

/// The longest name or artist a host may give, in characters.
pub(crate) const NAME_LIMIT: usize = 200;
const BYTE_LIMIT: usize = 4096;

fn encode(names: &Names) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (key, name) in names {
        let artist = name.artist.as_deref().unwrap_or_default();
        let header = format!("{} {} {}\n", key.len(), name.title.len(), artist.len());
        bytes.extend(header.into_bytes());
        for part in [key.as_str(), name.title.as_str(), artist] {
            bytes.extend(part.as_bytes());
        }
    }
    bytes
}

fn field(reader: &mut Cursor<&[u8]>, length: usize) -> io::Result<String> {
    if length > BYTE_LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes)?;
    String::from_utf8(bytes).map_err(io::Error::other)
}

fn decode(bytes: &[u8]) -> io::Result<Names> {
    let mut reader = Cursor::new(bytes);
    let mut names = Names::new();
    let mut header = String::new();
    while reader.read_line(&mut header)? != 0 {
        let lengths: Vec<usize> = header
            .split_ascii_whitespace()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map_err(io::Error::other)?;
        let [key, title, artist] = lengths[..] else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let key = field(&mut reader, key)?;
        let title = field(&mut reader, title)?;
        let artist = field(&mut reader, artist)?;
        let artist = (!artist.is_empty()).then_some(artist);
        names.insert(key, GivenName { title, artist });
        header.clear();
    }
    Ok(names)
}

/// Which file a set of names lives in.
#[derive(Clone, Copy)]
enum Kind {
    /// Names a host gave.
    Given,
    /// Splits the local title parser found, keyed by song and title.
    Parsed,
}

impl Kind {
    const fn label(self) -> &'static str {
        match self {
            Self::Given => "song names",
            Self::Parsed => "parsed titles",
        }
    }

    fn read(self, store: &FileMediaStore) -> io::Result<Vec<u8>> {
        match self {
            Self::Given => store.read_song_names(),
            Self::Parsed => store.read_parsed_titles(),
        }
    }

    fn write(self, store: &FileMediaStore, bytes: &[u8]) -> io::Result<()> {
        match self {
            Self::Given => store.write_song_names(bytes),
            Self::Parsed => store.write_parsed_titles(bytes),
        }
    }
}

async fn start_kind(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
    kind: Kind,
) -> Option<Persistence> {
    let source = store.clone();
    let loaded =
        tokio::task::spawn_blocking(move || kind.read(&source).and_then(|bytes| decode(&bytes)))
            .await;
    let names = match loaded {
        Ok(Ok(names)) => names,
        Ok(Err(error)) => {
            tracing::warn!(%error, "could not read {}", kind.label());
            Names::new()
        }
        Err(error) => {
            tracing::warn!(%error, "could not load {}", kind.label());
            return None;
        }
    };
    let (sender, mut saved) = watch::channel(names.clone());
    let store = store.clone();
    let runtime = tokio::runtime::Handle::current();
    workers.spawn_blocking(move || {
        while runtime.block_on(saved.changed()).is_ok() {
            let names = saved.borrow_and_update().clone();
            if let Err(error) = kind.write(&store, &encode(&names)) {
                tracing::warn!(%error, "could not save {}", kind.label());
            }
        }
        Ok(())
    });
    Some((names, sender))
}

/// Loads the names a host gave and saves each change.
pub(crate) async fn start(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
) -> Option<Persistence> {
    start_kind(workers, store, Kind::Given).await
}

/// Loads the splits the local title parser found and saves each new one.
pub(crate) async fn start_parsed(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
) -> Option<Persistence> {
    start_kind(workers, store, Kind::Parsed).await
}

/// What a host's edit does to a song's name.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Edit {
    /// Show this name and artist.
    Name(GivenName),
    /// Go back to the name taken from the file.
    Reset,
}

/// A host's name and artist, trimmed; an empty name resets. None when too
/// long or holding control characters.
pub(crate) fn given(title: &str, artist: &str) -> Option<Edit> {
    let (title, artist) = (title.trim(), artist.trim());
    if title.chars().count() > NAME_LIMIT || artist.chars().count() > NAME_LIMIT {
        return None;
    }
    if title.chars().chain(artist.chars()).any(char::is_control) {
        return None;
    }
    if title.is_empty() {
        return Some(Edit::Reset);
    }
    Some(Edit::Name(GivenName {
        title: title.to_owned(),
        artist: (!artist.is_empty()).then(|| artist.to_owned()),
    }))
}

#[cfg(test)]
mod tests {
    use karaoke_library::GivenName;

    use super::{Edit, NAME_LIMIT, Names, decode, encode, given};

    #[test]
    fn names_survive_encoding_with_unicode_and_newlines_in_keys() {
        let names = Names::from([
            (
                "v:abcdefghij0".to_owned(),
                GivenName {
                    title: "搁浅".to_owned(),
                    artist: Some("周杰伦".to_owned()),
                },
            ),
            (
                "f:夜\n歌.mp4".to_owned(),
                GivenName {
                    title: "Night".to_owned(),
                    artist: None,
                },
            ),
        ]);
        assert_eq!(decode(&encode(&names)).unwrap(), names, "round trip");
        assert_eq!(decode(b"").unwrap(), Names::new());
        assert!(decode(b"1 2\nab").is_err(), "a short header is refused");
        assert!(decode(b"9 1 0\nshort").is_err(), "a cut key is refused");
    }

    #[test]
    fn a_given_name_is_trimmed_and_an_empty_one_resets() {
        assert_eq!(
            given(" Over You ", " Daughtry "),
            Some(Edit::Name(GivenName {
                title: "Over You".to_owned(),
                artist: Some("Daughtry".to_owned())
            }))
        );
        assert_eq!(
            given("  ", "Anyone"),
            Some(Edit::Reset),
            "no name goes back to the automatic one"
        );
        assert_eq!(
            given("Song", ""),
            Some(Edit::Name(GivenName {
                title: "Song".to_owned(),
                artist: None
            }))
        );
        assert_eq!(given(&"x".repeat(NAME_LIMIT + 1), ""), None, "too long");
        assert_eq!(
            given("Bad\u{7}", ""),
            None,
            "control characters are refused"
        );
    }
}
