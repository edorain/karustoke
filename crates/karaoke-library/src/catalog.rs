use std::collections::BTreeSet;

use caseless::Caseless;
use pinyin::ToPinyin;
use unicode_normalization::UnicodeNormalization;

use crate::Song;

/// A searchable catalog ordered by the transliterated song name, then the
/// whole title and exact relative path.
#[derive(Debug, Default)]
pub struct Catalog {
    entries: Vec<IndexedSong>,
    folders: Vec<String>,
}

/// A song's name and artist as a host set them for the Songs page.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GivenName {
    /// The song's name.
    pub title: String,
    /// Who sings it, if the host named someone.
    pub artist: Option<String>,
}

#[derive(Debug)]
struct IndexedSong {
    search_key: String,
    sort_key: String,
    song: Song,
}

impl Catalog {
    /// Builds search keys without changing the display titles or song identities.
    #[must_use]
    pub fn new(songs: Vec<Song>) -> Self {
        let folders = songs
            .iter()
            .map(Song::folder)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect();
        let entries: Vec<_> = songs
            .into_iter()
            .map(|song| IndexedSong {
                search_key: search_key(&song.title),
                sort_key: title_order(&song.title, None),
                song,
            })
            .collect();
        let mut catalog = Self { entries, folders };
        catalog.sort();
        catalog
    }

    /// Orders again by the song names a host gave, and lets search find those
    /// names and artists too. Other songs keep the name taken from their title.
    pub fn reorder<F: Fn(&Song) -> Option<GivenName>>(&mut self, given: F) {
        for entry in &mut self.entries {
            let name = given(&entry.song);
            entry.sort_key = title_order(
                &entry.song.title,
                name.as_ref().map(|name| name.title.as_str()),
            );
            entry.search_key = name.map_or_else(
                || search_key(&entry.song.title),
                |name| {
                    let artist = name.artist.unwrap_or_default();
                    search_key(&format!("{}\n{}\n{artist}", entry.song.title, name.title))
                },
            );
        }
        self.sort();
    }

    fn sort(&mut self) {
        self.entries.sort_unstable_by(|left, right| {
            (&left.sort_key, &left.song.id).cmp(&(&right.sort_key, &right.song.id))
        });
    }

    /// Finds normalized title substrings in catalog order. An empty query browses the catalog.
    pub fn search(&self, text: &str) -> impl Iterator<Item = &Song> {
        matching(self.entries.iter(), text)
    }

    /// Finds normalized title substrings in descending title order, with ties in exact path order.
    pub fn search_descending(&self, text: &str) -> impl Iterator<Item = &Song> {
        let entries = self
            .entries
            .chunk_by(|left, right| left.sort_key == right.sort_key)
            .rev()
            .flatten();
        matching(entries, text)
    }

    /// Returns the catalogued parent folders, including an empty path for root songs.
    #[must_use]
    pub fn folders(&self) -> &[String] {
        &self.folders
    }
}

fn matching<'a>(
    entries: impl Iterator<Item = &'a IndexedSong>,
    text: &str,
) -> impl Iterator<Item = &'a Song> {
    let query = search_key(text);
    entries
        .filter(move |entry| entry.search_key.contains(&query))
        .map(|entry| &entry.song)
}

fn search_key(text: &str) -> String {
    // Start with canonical decomposition so case folding handles combining
    // characters consistently, then compose both operands into NFC.
    text.nfd().default_case_fold().nfc().collect()
}

/// Orders by the song's own name, as the Songs page shows it, so "Damien Rice
/// - Delicate" files under D for Delicate. The whole title breaks ties.
fn title_order(title: &str, given: Option<&str>) -> String {
    let name = given.map_or_else(|| crate::title::title_parts(title).title, str::to_owned);
    format!("{}\u{0}{}", sort_key(&name), sort_key(title))
}

/// The heading a song files under in title order: the first letter of its
/// sort key, A to Z, so Chinese files under the pinyin of its first
/// character, or # for a digit, a sign or another script.
#[must_use]
pub fn title_letter(title: &str, given: Option<&str>) -> String {
    let order = title_order(title, given);
    order
        .nfd()
        .next()
        .filter(char::is_ascii_alphabetic)
        .map_or_else(
            || "#".to_owned(),
            |letter| letter.to_ascii_uppercase().to_string(),
        )
}

fn sort_key(text: &str) -> String {
    let mut transliterated = String::new();
    for character in text.chars() {
        if let Some(pinyin) = character.to_pinyin() {
            transliterated.push_str(pinyin.plain());
        } else {
            transliterated.push(character);
        }
    }
    search_key(&transliterated)
}
