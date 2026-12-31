//! The streak a song earns for its singer as it starts (STK01–STK06 in docs/SPEC.md).

use serde::{Deserialize, Serialize};

/// Which run a streak counts.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WireStreakKind {
    /// The singer's songs back to back.
    Run,
    /// The singer's songs since the server started.
    Total,
}

/// What the current song's singer has earned, shown while the song plays.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WireStreak {
    /// The playback generation the streak belongs to.
    pub play_token: u64,
    /// Public ID of the singer.
    pub singer_id: u64,
    /// Which run the number counts.
    pub kind: WireStreakKind,
    /// The run's length or the song count, including this song.
    pub number: u32,
    /// Whether it is a big streak, drawn with the Wildfire flame.
    pub hot: bool,
    /// Songs back to back as well, when a song-count streak happens during a run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub also_run: Option<u32>,
    /// The run's previous length, shown first so the number can tick up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grows_from: Option<u32>,
}
