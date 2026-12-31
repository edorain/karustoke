//! Timed lines read from a lyric file, so phones can follow along and tap to sync (LYR-TAP01).

/// A lyric file format whose lines can be read for following along.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LyricFormat {
    /// Line-synchronized LRC, as saved from the lyrics search.
    Lrc,
    /// `SubRip` cues.
    Srt,
    /// `WebVTT` cues.
    WebVtt,
    /// Advanced `SubStation` Alpha or `SubStation` Alpha dialogue events.
    Ass,
}

impl LyricFormat {
    /// The format named by a file extension, ignoring case.
    #[must_use]
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension.to_ascii_lowercase().as_str() {
            "lrc" => Some(Self::Lrc),
            "srt" => Some(Self::Srt),
            "vtt" => Some(Self::WebVtt),
            "ass" | "ssa" => Some(Self::Ass),
            _ => None,
        }
    }
}

/// One line of lyrics with its time in the file, before any lyric timing is applied.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimedLine {
    /// When the line starts, in milliseconds.
    pub start_ms: u32,
    /// When the line ends, if the format says. LRC lines end where the next one starts.
    pub end_ms: Option<u32>,
    /// The words, without styling. Empty for an LRC instrumental break.
    pub text: String,
}

/// The most lines read from one file.
pub const MAX_TIMED_LINES: usize = 2000;
/// The most characters kept from one line.
pub const MAX_LINE_CHARS: usize = 200;

/// Reads the timed lines of a lyric file, in time order.
///
/// Lines that cannot be read are skipped. The same words at the same time appear once.
#[must_use]
pub fn timed_lines(format: LyricFormat, text: &str) -> Vec<TimedLine> {
    let mut lines = match format {
        LyricFormat::Lrc => lrc(text),
        LyricFormat::Srt | LyricFormat::WebVtt => cues(text),
        LyricFormat::Ass => dialogue(text),
    };
    lines.sort_by_key(|line| line.start_ms);
    lines.dedup_by(|later, earlier| {
        later.start_ms == earlier.start_ms && later.text == earlier.text
    });
    lines.truncate(MAX_TIMED_LINES);
    lines
}

/// Parses `[H:]MM:SS[.fff]` with a dot or comma before up to three fraction digits.
fn clock(value: &str) -> Option<u32> {
    let value = value.trim();
    let (whole, fraction) = value.split_once(['.', ',']).unwrap_or((value, ""));
    let parts: Vec<&str> = whole.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut seconds: u32 = 0;
    for part in parts {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        seconds = seconds.checked_mul(60)?.checked_add(part.parse().ok()?)?;
    }
    if !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut millis: u32 = 0;
    for (digit, scale) in fraction.chars().zip([100_u32, 10, 1]) {
        millis = millis.checked_add(digit.to_digit(10)?.checked_mul(scale)?)?;
    }
    seconds.checked_mul(1000)?.checked_add(millis)
}

/// Collapses whitespace, drops `<...>` tags and word timings, and bounds the length.
fn clean(text: &str) -> String {
    let mut plain = String::new();
    let mut in_tag = false;
    for character in text.chars() {
        match character {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            _ => plain.push(character),
        }
    }
    plain
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_LINE_CHARS)
        .collect()
}

fn lrc(text: &str) -> Vec<TimedLine> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut starts = Vec::new();
        // One line may carry several times, as in `[00:10.00][01:20.00]chorus`.
        while let Some(tail) = rest.strip_prefix('[') {
            let Some((tag, after)) = tail.split_once(']') else {
                break;
            };
            let Some(start) = clock(tag) else {
                break;
            };
            starts.push(start);
            rest = after;
        }
        let words = clean(rest);
        lines.extend(starts.into_iter().map(|start_ms| TimedLine {
            start_ms,
            end_ms: None,
            text: words.clone(),
        }));
    }
    lines
}

struct Cue<'a> {
    start_ms: u32,
    end_ms: u32,
    words: Vec<&'a str>,
}

fn finish(lines: &mut Vec<TimedLine>, cue: Option<&Cue<'_>>) {
    if let Some(cue) = cue {
        let text = clean(&cue.words.join(" "));
        if !text.is_empty() {
            lines.push(TimedLine {
                start_ms: cue.start_ms,
                end_ms: Some(cue.end_ms),
                text,
            });
        }
    }
}

fn cues(text: &str) -> Vec<TimedLine> {
    let mut lines = Vec::new();
    let mut cue: Option<Cue<'_>> = None;
    for raw in text.lines().map(str::trim) {
        if let Some((start, end)) = raw.split_once("-->") {
            finish(&mut lines, cue.take().as_ref());
            let end = end.split_whitespace().next().unwrap_or_default();
            if let (Some(start_ms), Some(end_ms)) = (clock(start), clock(end)) {
                cue = Some(Cue {
                    start_ms,
                    end_ms,
                    words: Vec::new(),
                });
            }
        } else if raw.is_empty() {
            finish(&mut lines, cue.take().as_ref());
        } else if let Some(cue) = cue.as_mut() {
            cue.words.push(raw);
        }
    }
    finish(&mut lines, cue.take().as_ref());
    lines
}

/// Removes `{...}` override blocks and turns `\N`, `\n` and `\h` into spaces.
fn dialogue_words(text: &str) -> String {
    let mut plain = String::new();
    let mut in_block = false;
    let mut escaped = false;
    for character in text.chars() {
        if in_block {
            in_block = character != '}';
        } else if escaped {
            escaped = false;
            if matches!(character, 'N' | 'n' | 'h') {
                plain.push(' ');
            } else {
                plain.push('\\');
                plain.push(character);
            }
        } else if character == '{' {
            in_block = true;
        } else if character == '\\' {
            escaped = true;
        } else {
            plain.push(character);
        }
    }
    plain
}

fn dialogue(text: &str) -> Vec<TimedLine> {
    const DEFAULT_FORMAT: &str =
        "Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text";
    let fields_of = |format: &str| -> Vec<String> {
        format
            .split(',')
            .map(|field| field.trim().to_ascii_lowercase())
            .collect()
    };
    let mut lines = Vec::new();
    let mut fields = fields_of(DEFAULT_FORMAT);
    let mut events = false;
    for raw in text.lines().map(str::trim) {
        if raw.starts_with('[') {
            events = raw.eq_ignore_ascii_case("[events]");
            continue;
        }
        if !events {
            continue;
        }
        if let Some(format) = raw.strip_prefix("Format:") {
            fields = fields_of(format);
            continue;
        }
        let Some(event) = raw.strip_prefix("Dialogue:") else {
            continue;
        };
        let values: Vec<&str> = event.splitn(fields.len(), ',').collect();
        let field = |name: &str| {
            fields
                .iter()
                .position(|field| field == name)
                .and_then(|index| values.get(index))
                .copied()
        };
        let (Some(start_ms), Some(end_ms), Some(words)) = (
            field("start").and_then(clock),
            field("end").and_then(clock),
            field("text"),
        ) else {
            continue;
        };
        let text = clean(&dialogue_words(words));
        if !text.is_empty() {
            lines.push(TimedLine {
                start_ms,
                end_ms: Some(end_ms),
                text,
            });
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::{LyricFormat, MAX_LINE_CHARS, TimedLine, timed_lines};

    fn line(start_ms: u32, end_ms: Option<u32>, text: &str) -> TimedLine {
        TimedLine {
            start_ms,
            end_ms,
            text: text.to_owned(),
        }
    }

    #[test]
    fn lrc_lines_keep_breaks_repeats_and_skip_tags() {
        let text = "[ar:Singer]\n[ti:Song]\n[offset:+100]\n[00:05.20]First line\n\
                    [00:09.5]<00:09.50>Second <00:10.10>line\n[00:12.00]\n\
                    [00:14.00][01:02.250]Chorus\nno time here\n[length: 03:20]";
        assert_eq!(
            timed_lines(LyricFormat::Lrc, text),
            [
                line(5200, None, "First line"),
                line(9500, None, "Second line"),
                line(12000, None, ""),
                line(14000, None, "Chorus"),
                line(62250, None, "Chorus"),
            ],
            "LRC metadata tags are skipped, breaks kept and repeated times expanded"
        );
    }

    #[test]
    fn srt_and_vtt_cues_join_their_text_lines() {
        let srt = "1\n00:00:01,000 --> 00:00:03,500\n<i>Hello</i>\nworld\n\n\
                   2\n00:01:02,000 --> 00:01:04,000\nAgain\n";
        assert_eq!(
            timed_lines(LyricFormat::Srt, srt),
            [
                line(1000, Some(3500), "Hello world"),
                line(62000, Some(64000), "Again"),
            ],
            "SRT cues keep their end and drop styling tags"
        );
        let vtt = "WEBVTT\n\nNOTE skip me\n\n00:02.000 --> 00:04.000 align:start\nOne\n\n\
                   01:00:00.000 --> 01:00:01.000\nHour\n";
        assert_eq!(
            timed_lines(LyricFormat::WebVtt, vtt),
            [
                line(2000, Some(4000), "One"),
                line(3_600_000, Some(3_601_000), "Hour")
            ],
            "VTT cues allow cue settings and optional hours"
        );
    }

    #[test]
    fn ass_dialogue_uses_its_format_and_drops_overrides() {
        let text = "[Script Info]\nTitle: x\n\n[Events]\n\
                    Format: Layer, Start, End, Style, Text\n\
                    Dialogue: 0,0:00:05.20,0:00:07.00,Default,{\\k20}Hi, there\\Nfriend\n\
                    Dialogue: 1,0:00:05.20,0:00:07.00,Default,Hi, there friend\n\
                    Comment: 0,0:00:08.00,0:00:09.00,Default,hidden\n\
                    Dialogue: 0,0:00:01.00,0:00:02.00,Default,{\\pos(1,1)}\n";
        assert_eq!(
            timed_lines(LyricFormat::Ass, text),
            [line(5200, Some(7000), "Hi, there friend")],
            "ASS text keeps commas, loses overrides and is not repeated across layers"
        );
    }

    #[test]
    fn lines_are_bounded_and_formats_follow_extensions() {
        let long = format!("[00:01.00]{}", "a".repeat(MAX_LINE_CHARS + 50));
        let lines = timed_lines(LyricFormat::Lrc, &long);
        assert_eq!(
            lines.first().map(|line| line.text.chars().count()),
            Some(MAX_LINE_CHARS),
            "a long line is cut"
        );
        assert_eq!(
            ["LRC", "srt", "Vtt", "ass", "SSA", "txt"].map(LyricFormat::from_extension),
            [
                Some(LyricFormat::Lrc),
                Some(LyricFormat::Srt),
                Some(LyricFormat::WebVtt),
                Some(LyricFormat::Ass),
                Some(LyricFormat::Ass),
                None
            ],
            "extensions match the formats the player loads"
        );
        assert!(
            timed_lines(LyricFormat::Srt, "garbage\n00:99 --> nope\n").is_empty(),
            "unreadable cues are skipped"
        );
    }
}
