//! Lights the TV edge glow for guests' cheers (REA04): each tap a step brighter, up to three,
//! rising in 150 ms, holding 400 ms after the last tap, then fading 0.8 s a step.

use std::time::Duration;

use karaoke_core::PlayToken;
use karaoke_player::MpvPlayer;
use tokio::time::Instant;

use crate::tv_notices::Screen;

/// The brightest step.
const TOP: f64 = 3.0_f64;
/// How long a step takes to light.
const RISE: f64 = 0.15_f64;
/// How long the glow holds after the last tap.
const HOLD: f64 = 0.4_f64;
/// How long each step takes to fade.
const FADE: f64 = 0.8_f64;
/// How long the filter stays after the glow has faded, so a cheer soon after needs no new one.
const QUIET: Duration = Duration::from_secs(10);

#[derive(Debug, Default)]
pub(super) struct ReactionGlow {
    /// The song the glow belongs to.
    token: Option<PlayToken>,
    /// The step the last tap reached.
    peak: f64,
    last_tap: Option<Instant>,
    /// The step shown now, which climbs towards the target.
    shown: f64,
    last_frame: Option<Instant>,
    /// The strength last given to the player, while its filter is added.
    sent: Option<f64>,
    /// When the glow went dark, to remove the filter once the room is quiet.
    dark_since: Option<Instant>,
    failed: bool,
}

impl ReactionGlow {
    /// Counts cheers for the song on screen; a cheer between songs lights nothing.
    pub(super) fn tap(&mut self, taps: u8, screen: Screen, now: Instant) {
        let Screen::Song(token) = screen else {
            return;
        };
        self.follow(token);
        self.peak = (self.target(now) + f64::from(taps)).min(TOP);
        self.last_tap = Some(now);
    }

    /// The step the glow is heading for: the peak while it holds, then fading.
    fn target(&self, now: Instant) -> f64 {
        let Some(last_tap) = self.last_tap else {
            return 0.0_f64;
        };
        let since = now.saturating_duration_since(last_tap).as_secs_f64();
        (self.peak - (since - HOLD).max(0.0_f64) / FADE).max(0.0_f64)
    }

    /// Starts afresh when another song is on screen; its load removed the filter.
    fn follow(&mut self, token: PlayToken) {
        if self.token != Some(token) {
            *self = Self {
                token: Some(token),
                ..Self::default()
            };
        }
    }

    /// Moves the glow on and gives the player its strength when it changes.
    pub(super) fn sync(&mut self, player: &mut MpvPlayer, screen: Screen, now: Instant) {
        let Screen::Song(token) = screen else {
            self.sent = None;
            return;
        };
        self.follow(token);
        let dt = self.last_frame.map_or(0.0_f64, |last| {
            now.saturating_duration_since(last).as_secs_f64()
        });
        self.last_frame = Some(now);
        let target = self.target(now);
        self.shown = if target > self.shown {
            (self.shown + dt / RISE).min(target)
        } else {
            target
        };
        let wanted = self.wanted(now);
        if wanted == self.sent {
            return;
        }
        match player.set_reaction_glow(wanted) {
            Ok(()) => self.sent = wanted,
            Err(error) => {
                // Stop trying for this song, so a broken filter does not stall the player.
                if !self.failed {
                    tracing::warn!(play_token = token.get(), %error, "cheer glow failed");
                }
                self.failed = true;
                self.sent = wanted;
            }
        }
    }

    /// The strength to show, or none once the glow has been dark for a while.
    fn wanted(&mut self, now: Instant) -> Option<f64> {
        let strength = strength(self.shown);
        if strength > 0.0_f64 {
            self.dark_since = None;
            return Some(strength);
        }
        self.sent?;
        let dark_since = *self.dark_since.get_or_insert(now);
        (now.saturating_duration_since(dark_since) < QUIET).then_some(0.0_f64)
    }
}

/// The glow's strength for a step, as a share of the idle screen's glow: 40%, 70% and 100%
/// at steps one to three, smooth in between, rounded to 2%.
fn strength(step: f64) -> f64 {
    let raw = if step <= 1.0_f64 {
        0.4_f64 * step
    } else {
        0.3_f64.mul_add(step.min(TOP) - 1.0_f64, 0.4_f64)
    };
    (raw.clamp(0.0_f64, 1.0_f64) * 50.0_f64).round() / 50.0_f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, seconds: f64) -> Instant {
        start.checked_add(Duration::from_secs_f64(seconds)).unwrap()
    }

    #[test]
    fn each_tap_is_a_step_that_holds_then_fades() {
        let start = Instant::now();
        let song = Screen::Song(PlayToken::new(3));
        let mut glow = ReactionGlow::default();
        glow.tap(1, song, start);
        assert!(
            (glow.target(at(start, 0.3_f64)) - 1.0_f64).abs() < 1e-9_f64,
            "holds after a tap"
        );
        assert!(
            (glow.target(at(start, 0.8_f64)) - 0.5_f64).abs() < 1e-9_f64,
            "half faded 0.4 s later"
        );
        assert!(
            glow.target(at(start, 1.3_f64)).abs() < 1e-9_f64,
            "dark 0.8 s after the hold"
        );
        glow.tap(5, song, at(start, 2.0_f64));
        assert!(
            (glow.target(at(start, 2.1_f64)) - 3.0_f64).abs() < 1e-9_f64,
            "never past three steps"
        );
        assert!(
            (glow.target(at(start, 4.8_f64)) - 0.0_f64).abs() < 1e-9_f64,
            "three steps fade in 2.4 s after the hold"
        );
        glow.tap(1, Screen::Other, at(start, 5.0_f64));
        assert!(
            glow.target(at(start, 5.1_f64)).abs() < 1e-9_f64,
            "no song, no glow"
        );
    }

    #[test]
    fn steps_map_to_the_agreed_strengths() {
        assert!(strength(0.0_f64).abs() < 1e-9_f64, "dark");
        assert!(
            (strength(1.0_f64) - 0.4_f64).abs() < 1e-9_f64,
            "40% at one step"
        );
        assert!((strength(2.0_f64) - 0.7_f64).abs() < 1e-9_f64, "70% at two");
        assert!(
            (strength(3.0_f64) - 1.0_f64).abs() < 1e-9_f64,
            "the idle glow's own at three"
        );
        assert!(
            (strength(1.5_f64) - 0.56_f64).abs() < 1e-9_f64,
            "smooth between, to 2%"
        );
    }

    #[test]
    fn a_new_song_starts_dark() {
        let start = Instant::now();
        let mut glow = ReactionGlow::default();
        glow.tap(2, Screen::Song(PlayToken::new(1)), start);
        glow.follow(PlayToken::new(2));
        assert!(
            glow.target(at(start, 0.1_f64)).abs() < 1e-9_f64,
            "the old song's cheers stay with it"
        );
    }
}
