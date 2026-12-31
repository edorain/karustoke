//! Limits and timings a host can change in `.env`.
//!
//! Each was a fixed value before, and its default is that value, so a `.env`
//! that names none of them behaves as before. Every one is a whole number.

use std::{collections::BTreeMap, sync::OnceLock, time::Duration};

use karaoke_core::PitchTempoChange;
use karaoke_jobs::DownloadSettings;

use crate::config::ConfigError;

/// One whole-number setting: its key, its default and what it accepts.
#[derive(Debug)]
pub(crate) struct Knob {
    pub(crate) key: &'static str,
    pub(crate) default: u32,
    pub(crate) min: u32,
    pub(crate) max: u32,
    /// Accepted values are whole multiples of this.
    pub(crate) step: u32,
}

const fn knob(key: &'static str, default: u32, (min, max): (u32, u32), step: u32) -> Knob {
    Knob {
        key,
        default,
        min,
        max,
        step,
    }
}

// The widest limits the validated types accept, as the setting ranges' ends. A test
// checks them against the types.
const PITCH_CAP: u32 = 12;
const VIDEO_CAP: u32 = 30_000;
const LYRIC_CAP: u32 = 30_000;
const TEMPO_SLOWEST: u32 = 50;
const TEMPO_FASTEST: u32 = 200;
const DAY_MINUTES: u32 = 24 * 60;

const PITCH_LIMIT: Knob = knob("KARAOKE_PITCH_LIMIT", 6, (1, PITCH_CAP), 1);
const TEMPO_MIN: Knob = knob("KARAOKE_TEMPO_MIN", 75, (TEMPO_SLOWEST, 100), 1);
const TEMPO_MAX: Knob = knob("KARAOKE_TEMPO_MAX", 125, (100, TEMPO_FASTEST), 1);
const VIDEO_OFFSET_LIMIT: Knob = knob("KARAOKE_VIDEO_OFFSET_LIMIT_MS", 2000, (50, VIDEO_CAP), 50);
const LYRICS_OFFSET_LIMIT: Knob = knob(
    "KARAOKE_LYRICS_OFFSET_LIMIT_MS",
    15_000,
    (50, LYRIC_CAP),
    50,
);
const DOWNLOAD_REQUEST_PAUSE: Knob = knob("KARAOKE_DOWNLOAD_REQUEST_PAUSE_SECS", 1, (0, 60), 1);
const DOWNLOAD_PAUSE_MIN: Knob = knob("KARAOKE_DOWNLOAD_PAUSE_MIN_SECS", 3, (0, 600), 1);
const DOWNLOAD_PAUSE_MAX: Knob = knob("KARAOKE_DOWNLOAD_PAUSE_MAX_SECS", 8, (0, 600), 1);
const DOWNLOAD_MAX_HEIGHT: Knob = knob("KARAOKE_DOWNLOAD_MAX_HEIGHT", 1080, (144, 4320), 1);
const DOWNLOAD_MAX_SIZE: Knob = knob("KARAOKE_DOWNLOAD_MAX_SIZE_MB", 512, (16, 16_384), 1);
const DOWNLOAD_TIMEOUT: Knob = knob("KARAOKE_DOWNLOAD_TIMEOUT_SECS", 600, (30, 86_400), 1);
const SEPARATOR_TIMEOUT: Knob = knob("KARAOKE_SEPARATOR_TIMEOUT_SECS", 600, (30, 86_400), 1);
const UP_NEXT_LEAD: Knob = knob("KARAOKE_UP_NEXT_LEAD_SECS", 30, (5, 300), 1);
const NOTICE: Knob = knob("KARAOKE_NOTICE_SECS", 6, (1, 60), 1);
const DETAILS_REFRESH: Knob = knob("KARAOKE_DETAILS_REFRESH_MINS", 60, (5, 7 * DAY_MINUTES), 1);
const DETAILS_BLOCKED: Knob = knob(
    "KARAOKE_DETAILS_BLOCKED_PAUSE_MINS",
    360,
    (5, 7 * DAY_MINUTES),
    1,
);
const OLLAMA_PACE: Knob = knob("KARAOKE_OLLAMA_PACE_SECS", 3, (0, 3600), 1);
const OLLAMA_TIMEOUT: Knob = knob("KARAOKE_OLLAMA_TIMEOUT_SECS", 180, (10, 3600), 1);
const NEW_DAYS: Knob = knob("KARAOKE_NEW_DAYS", 7, (1, 365), 1);
const NOT_SUNG_DAYS: Knob = knob("KARAOKE_NOT_SUNG_DAYS", 30, (1, 3650), 1);
const FAVOURITE_PLAYS: Knob = knob("KARAOKE_FAVOURITE_PLAYS", 2, (1, 1000), 1);
const LIBRARY_LIMIT: Knob = knob("KARAOKE_LIBRARY_LIMIT_GB", 0, (0, 1_000_000), 1);

/// Every setting, in the order `deploy/docker/example.env` lists them.
pub(crate) const KNOBS: [&Knob; 22] = [
    &LYRICS_OFFSET_LIMIT,
    &VIDEO_OFFSET_LIMIT,
    &PITCH_LIMIT,
    &TEMPO_MIN,
    &TEMPO_MAX,
    &DOWNLOAD_REQUEST_PAUSE,
    &DOWNLOAD_PAUSE_MIN,
    &DOWNLOAD_PAUSE_MAX,
    &DOWNLOAD_MAX_HEIGHT,
    &DOWNLOAD_MAX_SIZE,
    &DOWNLOAD_TIMEOUT,
    &SEPARATOR_TIMEOUT,
    &UP_NEXT_LEAD,
    &NOTICE,
    &DETAILS_REFRESH,
    &DETAILS_BLOCKED,
    &OLLAMA_PACE,
    &OLLAMA_TIMEOUT,
    &NEW_DAYS,
    &NOT_SUNG_DAYS,
    &FAVOURITE_PLAYS,
    &LIBRARY_LIMIT,
];

/// The settings' text as read from the configuration file and environment.
#[derive(Debug)]
pub(crate) struct RawSettings(BTreeMap<&'static str, Option<String>>);

impl Default for RawSettings {
    fn default() -> Self {
        Self(KNOBS.iter().map(|knob| (knob.key, None)).collect())
    }
}

impl RawSettings {
    /// The value slot for a setting key, or `None` for a key that is not a setting.
    pub(crate) fn slot(&mut self, key: &str) -> Option<&mut Option<String>> {
        self.0.get_mut(key)
    }

    /// An empty value keeps the default, so Compose can pass an unset variable through.
    fn number(&self, knob: &Knob) -> Result<u32, ConfigError> {
        let Some(text) = self
            .0
            .get(knob.key)
            .and_then(Option::as_deref)
            .filter(|text| !text.is_empty())
        else {
            return Ok(knob.default);
        };
        text.parse::<u32>()
            .ok()
            .filter(|value| {
                (knob.min..=knob.max).contains(value) && value.checked_rem(knob.step) == Some(0)
            })
            .ok_or(ConfigError::Setting {
                key: knob.key,
                min: knob.min,
                max: knob.max,
                step: knob.step,
            })
    }

    pub(crate) fn validate(&self) -> Result<Settings, ConfigError> {
        let mut numbers = BTreeMap::new();
        for knob in KNOBS {
            numbers.insert(knob.key, self.number(knob)?);
        }
        let settings =
            Settings::assemble(|knob| numbers.get(knob.key).copied().unwrap_or(knob.default));
        if settings.download.pause_min_secs > settings.download.pause_max_secs {
            return Err(ConfigError::DownloadPauses);
        }
        Ok(settings)
    }
}

/// The host's limits and timings, defaults filled in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Settings {
    /// Widest lyric timing either way, in milliseconds.
    pub(crate) lyric_offset_limit_ms: u32,
    /// Widest video timing either way, in milliseconds.
    pub(crate) video_offset_limit_ms: u32,
    /// Widest key change either way, in semitones.
    pub(crate) pitch_limit: u32,
    /// Slowest tempo, as a percentage.
    pub(crate) tempo_min: u32,
    /// Fastest tempo, as a percentage.
    pub(crate) tempo_max: u32,
    /// Pacing and limits of `yt-dlp` downloads.
    pub(crate) download: DownloadSettings,
    /// Longest one download may take.
    pub(crate) download_timeout: Duration,
    /// Longest one song's instrumental may take to prepare.
    pub(crate) separator_timeout: Duration,
    /// How long before the end of a song the TV calls the next singer.
    pub(crate) up_next_lead: Duration,
    /// How long one TV notice stays up.
    pub(crate) notice_shown_for: Duration,
    /// Time between fetches of `YouTube`'s details of library songs.
    pub(crate) details_refresh: Duration,
    /// Time those fetches wait after `YouTube` turned one away.
    pub(crate) details_blocked_pause: Duration,
    /// Time between titles sent to the local title parser.
    pub(crate) ollama_pace: Duration,
    /// Longest one title parser answer may take, in seconds.
    pub(crate) ollama_timeout_secs: u32,
    /// Days a song counts as new on the Songs page.
    pub(crate) new_days: u32,
    /// Days unsung before a song shows in Not sung in a while.
    pub(crate) not_sung_days: u32,
    /// Plays before a song shows in Favourites.
    pub(crate) favourite_plays: u32,
    /// Size the song library may reach, in gigabytes (10^9 bytes); 0 means no limit.
    pub(crate) library_limit_gb: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self::assemble(|knob| knob.default)
    }
}

fn seconds(value: u32) -> Duration {
    Duration::from_secs(u64::from(value))
}

fn minutes(value: u32) -> Duration {
    Duration::from_mins(u64::from(value))
}

impl Settings {
    fn assemble(number: impl Fn(&Knob) -> u32) -> Self {
        Self {
            lyric_offset_limit_ms: number(&LYRICS_OFFSET_LIMIT),
            video_offset_limit_ms: number(&VIDEO_OFFSET_LIMIT),
            pitch_limit: number(&PITCH_LIMIT),
            tempo_min: number(&TEMPO_MIN),
            tempo_max: number(&TEMPO_MAX),
            download: DownloadSettings {
                request_pause_secs: number(&DOWNLOAD_REQUEST_PAUSE),
                pause_min_secs: number(&DOWNLOAD_PAUSE_MIN),
                pause_max_secs: number(&DOWNLOAD_PAUSE_MAX),
                max_height: number(&DOWNLOAD_MAX_HEIGHT),
                max_size_mb: number(&DOWNLOAD_MAX_SIZE),
            },
            download_timeout: seconds(number(&DOWNLOAD_TIMEOUT)),
            separator_timeout: seconds(number(&SEPARATOR_TIMEOUT)),
            up_next_lead: seconds(number(&UP_NEXT_LEAD)),
            notice_shown_for: seconds(number(&NOTICE)),
            details_refresh: minutes(number(&DETAILS_REFRESH)),
            details_blocked_pause: minutes(number(&DETAILS_BLOCKED)),
            ollama_pace: seconds(number(&OLLAMA_PACE)),
            ollama_timeout_secs: number(&OLLAMA_TIMEOUT),
            new_days: number(&NEW_DAYS),
            not_sung_days: number(&NOT_SUNG_DAYS),
            favourite_plays: number(&FAVOURITE_PLAYS),
            library_limit_gb: number(&LIBRARY_LIMIT),
        }
    }

    /// The library's size limit in bytes, when the host set one.
    pub(crate) fn library_limit_bytes(&self) -> Option<u64> {
        Some(u64::from(self.library_limit_gb).saturating_mul(1_000_000_000))
            .filter(|bytes| *bytes > 0)
    }

    /// Whether a tuning change stays inside the host's limits. Loops and track
    /// choices have no host limit.
    pub(crate) fn allows(&self, change: PitchTempoChange) -> bool {
        match change {
            PitchTempoChange::Pitch(semitones) => {
                u32::from(semitones.get().unsigned_abs()) <= self.pitch_limit
            }
            PitchTempoChange::Tempo(tempo) => {
                (self.tempo_min..=self.tempo_max).contains(&u32::from(tempo.get()))
            }
            PitchTempoChange::VideoOffset(offset) => {
                u32::from(offset.get().unsigned_abs()) <= self.video_offset_limit_ms
            }
            PitchTempoChange::LyricOffset(_, offset) => {
                u32::from(offset.get().unsigned_abs()) <= self.lyric_offset_limit_ms
            }
            PitchTempoChange::Subtitle(_) | PitchTempoChange::Loop(_) => true,
        }
    }

    /// The `settings.mjs` module that tells the phone pages the host's limits.
    pub(crate) fn phone_module(&self) -> String {
        format!(
            "// The host's limits from the server's configuration (KARAOKE_* in .env).\n\
             // The server serves this module with the host's values. This copy holds\n\
             // the defaults, for the tests that import it from disk.\n\
             export const SETTINGS = Object.freeze({{\n    \
             lyricOffsetLimitMs: {},\n    \
             videoOffsetLimitMs: {},\n    \
             pitchLimit: {},\n    \
             tempoMin: {},\n    \
             tempoMax: {},\n    \
             newDays: {},\n    \
             notSungDays: {},\n    \
             favouritePlays: {},\n\
             }});\n",
            self.lyric_offset_limit_ms,
            self.video_offset_limit_ms,
            self.pitch_limit,
            self.tempo_min,
            self.tempo_max,
            self.new_days,
            self.not_sung_days,
            self.favourite_plays,
        )
    }
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();

/// Fixes the host's settings for the life of the process. The composition root
/// calls this once, after loading the configuration.
pub(crate) fn install(settings: Settings) {
    if SETTINGS.set(settings).is_err() {
        tracing::warn!("host settings were already set; keeping the first");
    }
}

/// The host's settings, or the defaults when none were installed, as in tests.
pub(crate) fn get() -> &'static Settings {
    SETTINGS.get_or_init(Settings::default)
}

#[cfg(test)]
mod tests {
    use karaoke_core::{
        LyricOffset, PitchTempoChange, Semitones, SubtitleChoice, Tempo, VideoOffset,
    };

    use super::{KNOBS, RawSettings, Settings};
    use crate::config::ConfigError;

    fn raw(entries: &[(&str, &str)]) -> RawSettings {
        let mut raw = RawSettings::default();
        for (key, value) in entries {
            *raw.slot(key).expect("a setting key") = Some((*value).to_owned());
        }
        raw
    }

    #[test]
    fn defaults_are_the_values_that_were_fixed_before() {
        let settings = RawSettings::default().validate().expect("defaults");
        assert_eq!(settings, Settings::default(), "no entries means defaults");
        assert_eq!(settings.lyric_offset_limit_ms, 15_000, "±15 s lyric timing");
        assert_eq!(settings.video_offset_limit_ms, 2000, "±2 s video timing");
        assert_eq!(
            (settings.pitch_limit, settings.tempo_min, settings.tempo_max),
            (6, 75, 125),
            "±6 semitones, 75 to 125 percent"
        );
        assert_eq!(
            settings.download,
            karaoke_jobs::DownloadSettings::default(),
            "1 s, 3 to 8 s, 1080p, 512 MB"
        );
        assert_eq!(settings.download_timeout.as_secs(), 600, "ten minutes");
        assert_eq!(settings.separator_timeout.as_secs(), 600, "ten minutes");
        assert_eq!(
            settings.up_next_lead,
            crate::tv_notices::UP_NEXT_LEAD,
            "30 s before the end"
        );
        assert_eq!(
            settings.notice_shown_for,
            crate::tv_notices::SHOWN_FOR,
            "six seconds"
        );
        assert_eq!(settings.details_refresh.as_secs(), 3600, "hourly");
        assert_eq!(
            settings.details_blocked_pause.as_secs(),
            6 * 3600,
            "six hours"
        );
        assert_eq!(settings.ollama_pace.as_secs(), 3, "three seconds");
        assert_eq!(settings.ollama_timeout_secs, 180, "three minutes");
        assert_eq!(
            (
                settings.new_days,
                settings.not_sung_days,
                settings.favourite_plays
            ),
            (7, 30, 2),
            "a week, a month, two plays"
        );
    }

    #[test]
    fn setting_ranges_end_at_what_the_validated_types_accept() {
        assert_eq!(
            super::PITCH_CAP,
            u32::from(Semitones::LIMIT.unsigned_abs()),
            "pitch"
        );
        assert_eq!(
            super::VIDEO_CAP,
            u32::from(VideoOffset::LIMIT_MS.unsigned_abs()),
            "video"
        );
        assert_eq!(
            super::LYRIC_CAP,
            u32::from(LyricOffset::LIMIT_MS.unsigned_abs()),
            "lyrics"
        );
        assert_eq!(
            (super::TEMPO_SLOWEST, super::TEMPO_FASTEST),
            (u32::from(Tempo::SLOWEST), u32::from(Tempo::FASTEST)),
            "tempo"
        );
    }

    #[test]
    fn every_default_is_an_accepted_value() {
        for knob in KNOBS {
            assert!(
                (knob.min..=knob.max).contains(&knob.default) && knob.default % knob.step == 0,
                "{} default is accepted",
                knob.key
            );
            assert!(
                knob.key.starts_with("KARAOKE_"),
                "{} shares the prefix",
                knob.key
            );
        }
    }

    #[test]
    fn a_host_value_replaces_the_default_and_empty_keeps_it() {
        let settings = raw(&[
            ("KARAOKE_LYRICS_OFFSET_LIMIT_MS", "30000"),
            ("KARAOKE_DOWNLOAD_MAX_HEIGHT", "2160"),
            ("KARAOKE_NOTICE_SECS", ""),
        ])
        .validate()
        .expect("valid values");
        assert_eq!(settings.lyric_offset_limit_ms, 30_000, "host value");
        assert_eq!(settings.download.max_height, 2160, "host value");
        assert_eq!(
            settings.notice_shown_for.as_secs(),
            6,
            "empty keeps the default"
        );
    }

    #[test]
    fn values_outside_the_range_or_off_the_step_are_refused() {
        for (key, value) in [
            ("KARAOKE_LYRICS_OFFSET_LIMIT_MS", "30050"),
            ("KARAOKE_LYRICS_OFFSET_LIMIT_MS", "15010"),
            ("KARAOKE_VIDEO_OFFSET_LIMIT_MS", "0"),
            ("KARAOKE_PITCH_LIMIT", "13"),
            ("KARAOKE_TEMPO_MIN", "101"),
            ("KARAOKE_TEMPO_MAX", "201"),
            ("KARAOKE_NEW_DAYS", "-1"),
            ("KARAOKE_NEW_DAYS", "1.5"),
            ("KARAOKE_NEW_DAYS", "seven"),
        ] {
            assert!(
                matches!(
                    raw(&[(key, value)]).validate(),
                    Err(ConfigError::Setting { key: refused, .. }) if refused == key
                ),
                "{key}={value} is refused"
            );
        }
        assert!(
            matches!(
                raw(&[
                    ("KARAOKE_DOWNLOAD_PAUSE_MIN_SECS", "9"),
                    ("KARAOKE_DOWNLOAD_PAUSE_MAX_SECS", "8")
                ])
                .validate(),
                Err(ConfigError::DownloadPauses)
            ),
            "the shortest wait cannot pass the longest"
        );
    }

    #[test]
    fn tuning_changes_are_held_to_the_host_limits() {
        let defaults = Settings::default();
        let pitch =
            |value| PitchTempoChange::Pitch(Semitones::new(value).expect("within an octave"));
        let tempo = |value| PitchTempoChange::Tempo(Tempo::new(value).expect("within the caps"));
        let video = |value| PitchTempoChange::VideoOffset(VideoOffset::new(value).expect("a step"));
        let lyric = |value| {
            PitchTempoChange::LyricOffset(
                SubtitleChoice::new(1),
                LyricOffset::new(value).expect("a step"),
            )
        };
        for (change, allowed) in [
            (pitch(-6), true),
            (pitch(6), true),
            (pitch(7), false),
            (pitch(-12), false),
            (tempo(75), true),
            (tempo(125), true),
            (tempo(74), false),
            (tempo(126), false),
            (video(2000), true),
            (video(-2050), false),
            (lyric(-15_000), true),
            (lyric(15_050), false),
            (PitchTempoChange::Loop(None), true),
        ] {
            assert_eq!(
                defaults.allows(change),
                allowed,
                "{change:?} under the defaults"
            );
        }
        let wide = raw(&[
            ("KARAOKE_PITCH_LIMIT", "12"),
            ("KARAOKE_TEMPO_MIN", "50"),
            ("KARAOKE_TEMPO_MAX", "200"),
            ("KARAOKE_VIDEO_OFFSET_LIMIT_MS", "30000"),
            ("KARAOKE_LYRICS_OFFSET_LIMIT_MS", "30000"),
        ])
        .validate()
        .expect("the widest values");
        for change in [
            pitch(-12),
            tempo(50),
            tempo(200),
            video(30_000),
            lyric(-30_000),
        ] {
            assert!(wide.allows(change), "{change:?} under the widest limits");
        }
    }

    #[test]
    fn docker_passes_every_setting_and_the_example_lists_its_default() {
        let compose = include_str!("../../../compose.yaml");
        let example = include_str!("../../../deploy/docker/example.env");
        for knob in KNOBS {
            let passed = format!("      {key}: \"${{{key}:-}}\"", key = knob.key);
            assert!(
                compose.contains(&passed),
                "compose.yaml passes {}",
                knob.key
            );
            let listed = format!("# {}={}\n", knob.key, knob.default);
            assert!(example.contains(&listed), "example.env lists {}", knob.key);
        }
    }

    #[test]
    fn the_phone_module_on_disk_holds_the_defaults() {
        assert_eq!(
            Settings::default().phone_module(),
            include_str!("../assets/settings.mjs"),
            "regenerate assets/settings.mjs from Settings::phone_module"
        );
    }
}
