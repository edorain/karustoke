//! A first guess at a song's artist and title from its display title.
//!
//! Downloads keep the uploader's video title, so it often carries the artist,
//! the song and noise such as "Official MV" or 【歌詞】. These rules split it
//! without any I/O. A result the rules cannot settle is marked unsure, so a
//! later source or the host can correct it.

/// The writing system of a song title, used to group songs for browsing.
///
/// This is the script of the characters, not the language: Malay and English
/// titles both read as Latin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Script {
    /// Chinese characters without Japanese kana.
    Han,
    /// Latin letters and no Chinese characters.
    Latin,
    /// Any other script, including Japanese and Korean.
    Other,
}

/// Artist and song title guessed from a display title.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TitleParts {
    /// The performing artist, when the title names one.
    pub artist: Option<String>,
    /// The song title without the artist or video noise.
    pub title: String,
    /// The writing system of the song title.
    pub script: Script,
    /// Whether the title followed a pattern clear enough to trust.
    pub sure: bool,
}

/// Splits a display title into artist and song title.
#[must_use]
pub fn title_parts(raw: &str) -> TitleParts {
    let (artist, title, sure) = split(raw);
    let title = if title.is_empty() { tidy(raw) } else { title };
    let artist = artist.filter(|artist| !artist.is_empty() && *artist != title);
    let script = script_of(&title)
        .or_else(|| artist.as_deref().and_then(script_of))
        .unwrap_or(Script::Other);
    let sure = sure && artist.is_some();
    TitleParts {
        artist,
        title,
        script,
        sure,
    }
}

/// A local model's split of a display title, when it holds up.
///
/// The artist and the song title must each be written in the title, apart and
/// unchanged apart from case, so the model cannot add, translate or invent a
/// name. The result stays unsure.
#[must_use]
pub fn checked_split(raw: &str, artist: Option<&str>, title: &str) -> Option<TitleParts> {
    let (artist, title) = (artist?.trim(), title.trim());
    let folded = fold(raw);
    let (artist_key, title_key) = (fold(artist), fold(title));
    let written = |part: &str| !part.is_empty() && folded.contains(part);
    if !written(&artist_key) || !written(&title_key) || artist_key == title_key {
        return None;
    }
    if artist_key.contains(&title_key) || title_key.contains(&artist_key) {
        return None;
    }
    let script = script_of(title)
        .or_else(|| script_of(artist))
        .unwrap_or(Script::Other);
    Some(TitleParts {
        artist: Some(artist.to_owned()),
        title: title.to_owned(),
        script,
        sure: false,
    })
}

fn fold(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// A guessed artist, song title and whether the guess is sure.
type Guess = (Option<String>, String, bool);

fn split(raw: &str) -> Guess {
    let tokens = tokens(raw);
    let mut featured = Vec::new();
    let mut kept = Vec::new();
    for token in tokens {
        match token {
            Token::Group(_, text) if is_featuring(&text) => featured.push(tidy(&text)),
            Token::Group(_, text) if is_noise_group(&text) => {}
            other @ (Token::Text(_) | Token::Group(..)) => kept.push(other),
        }
    }
    let (artist, title, sure) = bracketed_title(&kept).unwrap_or_else(|| separated(&kept));
    let (title, inline) = featuring_suffix(&title);
    featured.extend(inline);
    let artist = artist.map(|artist| with_featured(artist, &featured));
    (artist, title, sure)
}

/// Uses 《》 first, then 【】, as the song title when the title has one.
fn bracketed_title(tokens: &[Token]) -> Option<Guess> {
    let position = tokens
        .iter()
        .position(|token| matches!(token, Token::Group(Kind::Angle, _)))
        .or_else(|| {
            tokens
                .iter()
                .position(|token| matches!(token, Token::Group(Kind::Lenticular, _)))
        })?;
    let Some(Token::Group(_, inner)) = tokens.get(position) else {
        return None;
    };
    let title = tidy(&strip_noise_words(inner));
    if title.is_empty() {
        return None;
    }
    let before = plain_text(tokens.get(..position).unwrap_or_default());
    let after = plain_text(tokens.get(position.saturating_add(1)..).unwrap_or_default());
    let artist = [before, after]
        .into_iter()
        .map(|text| tidy(&strip_noise_words(&text)))
        .find(|text| !text.is_empty());
    Some((artist, title, true))
}

/// Splits "Artist - Title" and its variants.
fn separated(tokens: &[Token]) -> Guess {
    let text = rejoin(tokens);
    let separator = SEPARATORS
        .iter()
        .find(|separator| text.contains(**separator));
    let parts: Vec<String> = separator.map_or_else(
        || vec![tidy(&strip_noise_words(&text))],
        |separator| {
            text.split(*separator)
                .map(|part| tidy(&strip_noise_words(part)))
                .filter(|part| !part.is_empty() && !is_noise_part(part))
                .collect()
        },
    );
    let dash = separator.is_some_and(|separator| DASHES.contains(separator));
    match parts.as_slice() {
        [title] => (None, title.clone(), false),
        [artist, title] => (Some(artist.clone()), title.clone(), dash),
        [artist, title, ..] => (Some(artist.clone()), title.clone(), false),
        [] => (None, String::new(), false),
    }
}

const DASHES: [&str; 3] = [" - ", " – ", " — "];
const SEPARATORS: [&str; 6] = [" - ", " – ", " — ", " | ", "｜", "|"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Round,
    Square,
    Lenticular,
    Angle,
    Corner,
}

impl Kind {
    const fn of_opener(character: char) -> Option<(Self, char)> {
        match character {
            '(' => Some((Self::Round, ')')),
            '（' => Some((Self::Round, '）')),
            '[' => Some((Self::Square, ']')),
            '【' => Some((Self::Lenticular, '】')),
            '〖' => Some((Self::Lenticular, '〗')),
            '《' => Some((Self::Angle, '》')),
            '〈' => Some((Self::Angle, '〉')),
            '「' => Some((Self::Corner, '」')),
            '『' => Some((Self::Corner, '』')),
            _ => None,
        }
    }

    const fn wrap(self) -> (char, char) {
        match self {
            Self::Round => ('(', ')'),
            Self::Square => ('[', ']'),
            Self::Lenticular => ('【', '】'),
            Self::Angle => ('《', '》'),
            Self::Corner => ('「', '」'),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Token {
    Text(String),
    Group(Kind, String),
}

/// Splits text into plain runs and closed bracket groups. An unclosed
/// opener stays part of the text.
fn tokens(raw: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut text = String::new();
    let mut characters = raw.chars();
    while let Some(character) = characters.next() {
        let Some((kind, closer)) = Kind::of_opener(character) else {
            text.push(character);
            continue;
        };
        let rest: String = characters.clone().collect();
        if let Some((inner, _)) = rest.split_once(closer) {
            let skip = inner.chars().count().saturating_add(1);
            for _ in 0..skip {
                characters.next();
            }
            if !text.is_empty() {
                tokens.push(Token::Text(std::mem::take(&mut text)));
            }
            tokens.push(Token::Group(kind, inner.to_owned()));
        } else {
            text.push(character);
        }
    }
    if !text.is_empty() {
        tokens.push(Token::Text(text));
    }
    tokens
}

fn plain_text(tokens: &[Token]) -> String {
    tokens
        .iter()
        .filter_map(|token| match token {
            Token::Text(text) => Some(text.as_str()),
            Token::Group(..) => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn rejoin(tokens: &[Token]) -> String {
    let mut text = String::new();
    for token in tokens {
        match token {
            Token::Text(part) => text.push_str(part),
            Token::Group(kind, inner) => {
                let (open, close) = kind.wrap();
                text.push(' ');
                text.push(open);
                text.push_str(inner);
                text.push(close);
                text.push(' ');
            }
        }
    }
    text
}

/// Words that describe the video rather than the song.
const NOISE_WORDS: [&str; 22] = [
    "official",
    "mv",
    "m/v",
    "music",
    "video",
    "lyric",
    "lyrics",
    "audio",
    "visualizer",
    "karaoke",
    "ktv",
    "instrumental",
    "hd",
    "hq",
    "4k",
    "1080p",
    "720p",
    "480p",
    "live",
    "remastered",
    "cover",
    "teaser",
];

/// Words that only make a part noise together with noise words, like
/// "KTV Version".
const NOISE_COMPANIONS: [&str; 5] = ["version", "ver", "ver.", "edition", "full"];

/// Chinese and Japanese markers of video noise, matched anywhere.
const NOISE_MARKERS: [&str; 26] = [
    "官方",
    "歌詞",
    "歌词",
    "動態",
    "动态",
    "高清",
    "完整版",
    "伴奏",
    "純享",
    "纯享",
    "字幕",
    "中字",
    "主題曲",
    "主题曲",
    "片尾曲",
    "片頭曲",
    "片头曲",
    "插曲",
    "無損",
    "无损",
    "高音質",
    "高音质",
    "現場",
    "现场",
    "卡拉",
    "歌ってみた",
];

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|character: char| character.is_whitespace() || matches!(character, ',' | '，'))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

fn is_noise_word(word: &str) -> bool {
    NOISE_WORDS.contains(&word) || NOISE_MARKERS.iter().any(|marker| word.contains(marker))
}

fn has_marker(text: &str) -> bool {
    let lower = text.to_lowercase();
    NOISE_MARKERS.iter().any(|marker| lower.contains(marker))
}

fn is_noise_group(text: &str) -> bool {
    has_marker(text) || words(text).any(|word| is_noise_word(&word))
}

fn is_noise_part(text: &str) -> bool {
    let mut any = false;
    for word in words(text) {
        if is_noise_word(&word) {
            any = true;
        } else if !NOISE_COMPANIONS.contains(&word.as_str()) {
            return false;
        }
    }
    any
}

/// Drops noise words from the end of a run of text, such as "Official MV".
fn strip_noise_words(text: &str) -> String {
    let mut kept: Vec<&str> = text.split_whitespace().collect();
    while kept
        .last()
        .is_some_and(|word| is_noise_word(&word.to_lowercase()))
    {
        kept.pop();
    }
    kept.join(" ")
}

fn is_featuring(text: &str) -> bool {
    let lower = text.trim_start().to_lowercase();
    ["feat.", "feat ", "ft.", "ft ", "featuring "]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

/// Moves a trailing "feat. Someone" out of the song title.
fn featuring_suffix(title: &str) -> (String, Option<String>) {
    for marker in [" feat. ", " ft. ", " featuring ", " feat ", " ft "] {
        if let Some(index) = find_ascii_caseless(title, marker)
            && let (Some(head), Some(tail)) = (title.get(..index), title.get(index..))
        {
            let head = tidy(head);
            if !head.is_empty() {
                return (head, Some(tidy(tail)));
            }
        }
    }
    (title.to_owned(), None)
}

fn find_ascii_caseless(haystack: &str, needle: &str) -> Option<usize> {
    haystack.char_indices().find_map(|(index, _)| {
        haystack
            .get(index..)
            .and_then(|rest| rest.get(..needle.len()))
            .filter(|candidate| candidate.eq_ignore_ascii_case(needle))
            .map(|_| index)
    })
}

fn with_featured(artist: String, featured: &[String]) -> String {
    let guests: Vec<String> = featured
        .iter()
        .map(|guest| strip_featuring_word(guest))
        .filter(|guest| !guest.is_empty())
        .collect();
    if guests.is_empty() {
        artist
    } else {
        format!("{artist} feat. {}", guests.join(", "))
    }
}

fn strip_featuring_word(text: &str) -> String {
    let trimmed = text.trim();
    for prefix in ["featuring", "feat.", "feat", "ft.", "ft"] {
        if let Some(index) = find_ascii_caseless(trimmed, prefix).filter(|index| *index == 0)
            && let Some(rest) = trimmed.get(index.saturating_add(prefix.len())..)
        {
            return tidy(rest);
        }
    }
    tidy(trimmed)
}

/// Collapses spaces and trims separators left at either end.
fn tidy(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    joined
        .trim_matches(|character: char| {
            character.is_whitespace()
                || matches!(
                    character,
                    '-' | '–' | '—' | '|' | '｜' | ':' | '：' | '/' | ',' | '，' | '~' | '・' | '+'
                )
        })
        .to_owned()
}

fn script_of(text: &str) -> Option<Script> {
    let mut han = false;
    let mut latin = false;
    for character in text.chars() {
        match character {
            '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7af}' | '\u{1100}'..='\u{11ff}' => {
                return Some(Script::Other);
            }
            '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}' | '\u{f900}'..='\u{faff}' => {
                han = true;
            }
            'a'..='z' | 'A'..='Z' | '\u{c0}'..='\u{24f}' if character.is_alphabetic() => {
                latin = true;
            }
            _ => {}
        }
    }
    if han {
        Some(Script::Han)
    } else if latin {
        Some(Script::Latin)
    } else if text.chars().any(char::is_alphabetic) {
        Some(Script::Other)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
