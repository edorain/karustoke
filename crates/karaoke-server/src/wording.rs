//! The host's wording file: lines of the phone pages and the TV, in the host's own words.
//!
//! The file is TOML with one section per language. Each key is a line exactly as Karustoke
//! has it in English, and each value is what the host wants shown instead:
//!
//! ```toml
//! [en]
//! "Thanks for singing" = "That's a wrap"
//! [zh-CN]
//! "Thanks for singing" = "今晚辛苦啦"
//! ```
//!
//! A mistake never stops the server. A line the file does not change, or changes badly, keeps
//! its built-in text, and the problems are listed on the host's Setup screen and in the log.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// The file the server reads from the song library when `KARAOKE_WORDING_FILE` is not set.
pub(crate) const FILE_NAME: &str = "karustoke-wording.toml";

/// The languages a wording file can change, spelled as its section names.
pub(crate) const LANGUAGES: [&str; 2] = ["en", "zh-CN"];

/// The lines the TV draws itself, as the server has them in English.
pub mod tv {
    pub(crate) const ADDED_ONE: &str = "{name} added a song";
    pub(crate) const ADDED_MANY: &str = "{name} added {count} songs";
    pub(crate) const TITLE_PLACE: &str = "{title} · {place}";
    pub(crate) const LATEST: &str = "Latest: {title} · {place}";
    pub(crate) const JOINED: &str = "{name} joined";
    pub(crate) const WELCOME: &str = "Welcome to karaoke night";
    pub(crate) const UP_NEXT: &str = "Up next: {name}";
    pub(crate) const GET_READY: &str = "{title} · get ready";
    pub(crate) const SKIPPED: &str = "{name} skipped the song";
    pub(crate) const NEXT: &str = "Next: {title} · {singer}";
    pub(crate) const READY: &str = "Ready to sing";
    pub(crate) const FAILED: &str = "Couldn’t play {title}";
    pub(crate) const MOVING_ON: &str = "Moving on to {title} · {singer}";
    pub(crate) const STARTING_NOW: &str = "starting now";
    pub(crate) const IN_LINE: &str = "{place} in line";
    pub(crate) const IN_A_ROW: &str = "in a row";
    pub(crate) const TONIGHT: &str = "songs tonight";
    pub(crate) const ALSO_IN_A_ROW: &str = "and {count} in a row";
    pub(crate) const END_SESSION: &str = "End session";
    pub(crate) const END_QUESTION: &str = "End tonight's session?";
    pub(crate) const END_NOTE: &str = "Phones show a goodbye and the TV goes\nback to the desktop.";
    pub(crate) const KEEP_GOING: &str = "Keep going";
    pub(crate) const THANKS: &str = "Thanks for singing";
    pub(crate) const SEE_YOU: &str = "See you next time";
}

/// Every line the TV draws itself, for the wording file the Setup screen offers.
pub(crate) const TV_LINES: [&str; 24] = [
    tv::ADDED_ONE,
    tv::ADDED_MANY,
    tv::TITLE_PLACE,
    tv::LATEST,
    tv::JOINED,
    tv::WELCOME,
    tv::UP_NEXT,
    tv::GET_READY,
    tv::SKIPPED,
    tv::NEXT,
    tv::READY,
    tv::FAILED,
    tv::MOVING_ON,
    tv::STARTING_NOW,
    tv::IN_LINE,
    tv::IN_A_ROW,
    tv::TONIGHT,
    tv::ALSO_IN_A_ROW,
    tv::END_SESSION,
    tv::END_QUESTION,
    tv::END_NOTE,
    tv::KEEP_GOING,
    tv::THANKS,
    tv::SEE_YOU,
];

/// The host's replacements, where they came from and what was skipped.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Wording {
    /// For each language, the built-in English line and the host's line for it.
    lines: BTreeMap<String, BTreeMap<String, String>>,
    /// The file the server looked for, when it had one to look for.
    file: Option<PathBuf>,
    /// Parts of the file that were skipped, in words for the host.
    problems: Vec<String>,
}

impl Wording {
    /// Where the server looks: the host's path, or the file in the song library.
    pub(crate) fn path(setting: Option<&str>, library_root: Option<&str>) -> Option<PathBuf> {
        setting
            .filter(|path| !path.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| library_root.map(|root| Path::new(root).join(FILE_NAME)))
    }

    /// Reads the file. No file is the normal case and leaves every line built in.
    pub(crate) fn load(path: Option<PathBuf>) -> Self {
        let Some(path) = path else {
            return Self::default();
        };
        let mut wording = match fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => Self {
                problems: vec![format!("Karustoke couldn't read the file: {error}")],
                ..Self::default()
            },
        };
        wording.file = Some(path);
        wording
    }

    /// Reads the file's text. A file that is not TOML changes nothing.
    pub(crate) fn parse(text: &str) -> Self {
        let mut wording = Self::default();
        let table = match text.parse::<toml::Table>() {
            Ok(table) => table,
            Err(error) => {
                wording.problems.push(format!(
                    "The file isn't valid TOML, so every line is built in. {}",
                    summary(&error.to_string())
                ));
                return wording;
            }
        };
        for (section, value) in table {
            let toml::Value::Table(entries) = value else {
                wording.problems.push(format!(
                    "\"{section}\" was skipped. Put lines under an [en] or [zh-CN] heading."
                ));
                continue;
            };
            if !LANGUAGES.contains(&section.as_str()) {
                wording.problems.push(format!(
                    "[{section}] was skipped. The sections are [en] and [zh-CN]."
                ));
                continue;
            }
            let lines = wording.lines.entry(section.clone()).or_default();
            for (line, value) in entries {
                let toml::Value::String(text) = value else {
                    wording.problems.push(format!(
                        "\"{line}\" under [{section}] was skipped. Put the new line in quotes."
                    ));
                    continue;
                };
                if text.trim().is_empty() {
                    wording.problems.push(format!(
                        "\"{line}\" under [{section}] is empty, so it keeps its built-in text."
                    ));
                } else {
                    lines.insert(line, text);
                }
            }
        }
        wording.lines.retain(|_, lines| !lines.is_empty());
        wording
    }

    /// How many lines the file changes, across languages.
    pub(crate) fn changed(&self) -> usize {
        self.lines.values().map(BTreeMap::len).sum()
    }

    pub(crate) fn problems(&self) -> &[String] {
        &self.problems
    }

    /// The host's English line for a built-in line, or the built-in line, with its slots filled.
    /// A line that names a slot the TV does not fill keeps the built-in text.
    pub(crate) fn fill(&self, built_in: &str, values: &[(&str, &str)]) -> String {
        let custom = self
            .lines
            .get("en")
            .and_then(|lines| lines.get(built_in))
            .filter(|line| slots(line).all(|slot| values.iter().any(|(name, _)| *name == slot)));
        fill_slots(custom.map_or(built_in, String::as_str), values)
    }

    /// The words of the TV's exit card, its idle hint and its goodbye.
    pub(crate) fn tv_words(&self) -> karaoke_player::TvWords {
        karaoke_player::TvWords {
            end_session: self.fill(tv::END_SESSION, &[]),
            end_question: self.fill(tv::END_QUESTION, &[]),
            end_note: self.fill(tv::END_NOTE, &[]),
            keep_going: self.fill(tv::KEEP_GOING, &[]),
            thanks: self.fill(tv::THANKS, &[]),
            see_you: self.fill(tv::SEE_YOU, &[]),
        }
    }

    /// The module the phone pages import: the host's lines, the file, what was skipped, and
    /// the TV's own lines for the wording file the Setup screen offers.
    pub(crate) fn phone_module(&self) -> String {
        let file = self.file.as_ref().map(|path| path.display().to_string());
        let json = serde_json::json!({
            "file": file,
            "lines": self.lines,
            "problems": self.problems,
            "tv": TV_LINES,
        });
        format!(
            "// The host's wording file (KARAOKE_WORDING_FILE, or {FILE_NAME} in the song library).\n\
             // The server serves this module with the host's lines. This copy holds none,\n\
             // for the tests that import it from disk.\n\
             export const WORDING = Object.freeze({json});\n"
        )
    }
}

/// The first and last lines of a parser message: where, then what.
fn summary(message: &str) -> String {
    let lines: Vec<&str> = message
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('|') && !line.contains(" | "))
        .collect();
    match lines.as_slice() {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [first, .., last] => format!("{first}: {last}"),
    }
}

/// The `{word}` slots in a line, as the phone pages find them.
fn slots(line: &str) -> impl Iterator<Item = &str> {
    line.split('{').skip(1).filter_map(|rest| {
        let (name, _) = rest.split_once('}')?;
        (!name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
        .then_some(name)
    })
}

/// Puts each value in place of its `{name}`, leaving unknown slots as they are.
fn fill_slots(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let (before, tail) = rest.split_at(start);
        out.push_str(before);
        let value = tail.get(1..).and_then(|inner| {
            let (name, _) = inner.split_once('}')?;
            let (_, value) = values.iter().find(|(slot, _)| *slot == name)?;
            Some((name.len(), *value))
        });
        if let Some((length, value)) = value {
            out.push_str(value);
            rest = tail.get(length.saturating_add(2)..).unwrap_or_default();
        } else {
            out.push('{');
            rest = tail.get(1..).unwrap_or_default();
        }
    }
    out.push_str(rest);
    out
}

static WORDING: OnceLock<Wording> = OnceLock::new();

/// Fixes the host's wording for the life of the process. The composition root calls this
/// once, after loading the configuration.
pub(crate) fn install(wording: Wording) {
    if WORDING.set(wording).is_err() {
        tracing::warn!("wording was already set; keeping the first");
    }
}

/// The host's wording, or none when none was installed, as in tests.
pub(crate) fn get() -> &'static Wording {
    WORDING.get_or_init(Wording::default)
}

#[cfg(test)]
#[path = "wording_tests.rs"]
mod tests;
