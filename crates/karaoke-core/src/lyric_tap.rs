//! Lyric timing from a tap on the line being sung (LYR-TAP03 to LYR-TAP05).

use crate::LyricOffset;

/// Taken off a tap made while playing, because people tap a little after they hear a line start.
pub const TAP_REACTION_MS: i64 = 150;
/// A tap this close to the current timing refines it. A tap further away replaces it.
pub const TAP_AGREEMENT_MS: u64 = 1500;
/// The most taps averaged into one timing.
pub const TAP_MEMORY: usize = 3;

/// A tap saying that a line starts now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LyricTap {
    /// Song position when the line was tapped, in milliseconds.
    pub position_ms: u64,
    /// Start of the tapped line in the lyric file, in milliseconds.
    pub line_start_ms: u32,
    /// Whether playback was paused, so no reaction time is taken off.
    pub paused: bool,
}

impl LyricTap {
    /// The timing this tap alone implies, in milliseconds, before rounding.
    fn estimate(self) -> Option<i64> {
        let reaction = if self.paused { 0 } else { TAP_REACTION_MS };
        i64::try_from(self.position_ms)
            .ok()?
            .checked_sub(reaction)?
            .checked_sub(i64::from(self.line_start_ms))
    }

    /// Combines this tap with the taps behind the current timing.
    ///
    /// `earlier` holds the estimates that produced `current`, or nothing when the
    /// timing came from elsewhere. Returns the new timing, rounded to 50 ms, and the
    /// estimates it rests on, or `None` when the tap needs more than ±30 s. The server
    /// also checks the host's configured limit, ±15 s unless changed.
    #[must_use]
    pub fn apply(self, current: LyricOffset, earlier: &[i64]) -> Option<(LyricOffset, Vec<i64>)> {
        let estimate = self.estimate()?;
        let agrees = !earlier.is_empty()
            && estimate
                .checked_sub(i64::from(current.get()))?
                .unsigned_abs()
                <= TAP_AGREEMENT_MS;
        let mut estimates = if agrees { earlier.to_vec() } else { Vec::new() };
        estimates.push(estimate);
        let surplus = estimates.len().saturating_sub(TAP_MEMORY);
        let estimates = estimates.split_off(surplus);
        let sum = estimates
            .iter()
            .try_fold(0_i64, |total, value| total.checked_add(*value))?;
        let mean = sum.checked_div(i64::try_from(estimates.len()).ok()?)?;
        let offset = LyricOffset::new(i16::try_from(nearest_fifty(mean)?).ok()?)?;
        Some((offset, estimates))
    }
}

/// Rounds to the nearest 50 ms, halves away from zero.
fn nearest_fifty(milliseconds: i64) -> Option<i64> {
    let half = if milliseconds < 0 { -25 } else { 25 };
    milliseconds
        .checked_add(half)?
        .checked_div(50)?
        .checked_mul(50)
}

#[cfg(test)]
mod tests {
    use super::LyricTap;
    use crate::LyricOffset;

    fn tap(position_ms: u64, line_start_ms: u32, paused: bool) -> LyricTap {
        LyricTap {
            position_ms,
            line_start_ms,
            paused,
        }
    }

    fn offset(milliseconds: i16) -> LyricOffset {
        LyricOffset::new(milliseconds).expect("valid offset")
    }

    #[test]
    fn a_tap_while_playing_allows_for_reaction_time() {
        // Line in the file at 42.0 s, heard and tapped at 44.45 s: 2.3 s later.
        assert_eq!(
            tap(44_450, 42_000, false).apply(LyricOffset::NEUTRAL, &[]),
            Some((offset(2300), vec![2300])),
            "the reaction allowance comes off a playing tap"
        );
        assert_eq!(
            tap(40_000, 42_000, false).apply(LyricOffset::NEUTRAL, &[]),
            Some((offset(-2150), vec![-2150])),
            "lyrics that are late move earlier"
        );
    }

    #[test]
    fn a_paused_tap_is_exact_and_timings_round_to_fifty() {
        assert_eq!(
            tap(12_024, 10_000, true).apply(LyricOffset::NEUTRAL, &[]),
            Some((offset(2000), vec![2024])),
            "a paused tap takes nothing off"
        );
        assert_eq!(
            tap(12_025, 10_000, true).apply(LyricOffset::NEUTRAL, &[]),
            Some((offset(2050), vec![2025])),
            "halves round away from zero"
        );
        assert_eq!(
            tap(7_975, 10_000, true).apply(LyricOffset::NEUTRAL, &[]),
            Some((offset(-2050), vec![-2025])),
            "negative halves round away from zero too"
        );
    }

    #[test]
    fn agreeing_taps_average_and_distant_taps_replace() {
        let (first, taps) = tap(12_000, 10_000, true)
            .apply(LyricOffset::NEUTRAL, &[])
            .expect("first tap");
        let (second, taps) = tap(32_600, 30_000, true)
            .apply(first, &taps)
            .expect("second tap");
        assert_eq!(
            (second, taps.clone()),
            (offset(2300), vec![2000, 2600]),
            "a tap within 1.5 s refines the timing"
        );
        let (third, taps) = tap(52_400, 50_000, true)
            .apply(second, &taps)
            .expect("third tap");
        let (fourth, taps) = tap(72_100, 70_000, true)
            .apply(third, &taps)
            .expect("fourth tap");
        assert_eq!(
            (fourth, taps.clone()),
            (offset(2350), vec![2600, 2400, 2100]),
            "only the last three taps count"
        );
        assert_eq!(
            tap(95_000, 90_000, true).apply(fourth, &taps),
            Some((offset(5000), vec![5000])),
            "a tap far from the current timing replaces it"
        );
        assert_eq!(
            tap(12_600, 10_000, true).apply(offset(2000), &[]),
            Some((offset(2600), vec![2600])),
            "a timing set another way is not averaged"
        );
    }

    #[test]
    fn a_tap_beyond_thirty_seconds_changes_nothing() {
        assert_eq!(
            tap(90_000, 50_000, true).apply(LyricOffset::NEUTRAL, &[]),
            None,
            "40 s later is past the widest limit"
        );
        assert_eq!(
            tap(1_000, 32_000, true).apply(LyricOffset::NEUTRAL, &[]),
            None,
            "31 s earlier is past the widest limit"
        );
        assert_eq!(
            tap(40_020, 10_000, true).apply(LyricOffset::NEUTRAL, &[]),
            Some((offset(30_000), vec![30_020])),
            "a tap that rounds onto the widest limit is kept"
        );
        assert_eq!(
            tap(25_020, 10_000, true).apply(LyricOffset::NEUTRAL, &[]),
            Some((offset(15000), vec![15020])),
            "the server holds this to the host's limit, 15 s by default"
        );
    }
}
