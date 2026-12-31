//! Guests' cheers for the song that is playing (REA01–REA04): checked, limited per phone and
//! passed to the TV, where each tap lights the edge glow a step brighter.

use std::{
    collections::{BTreeMap, VecDeque},
    time::Duration,
};

use karaoke_core::Playback;
use karaoke_protocol::{Intent, ServerMessage, VERSION, WireRejection};
use tokio::time::Instant;
use tracing::debug;

use super::{ConnectionId, Outcome, Session};
use crate::tv_notices::TvMessage;

/// Taps a phone may send in any one second; the rest are dropped quietly (REA02).
const TAPS_PER_SECOND: u8 = 6;
/// The most taps one message may bundle.
const MOST_TAPS: u8 = 10;
const WINDOW: Duration = Duration::from_secs(1);
/// A phone's counted taps, oldest first.
type Recent = VecDeque<(Instant, u8)>;

#[derive(Debug, Default)]
pub(super) struct Reactions {
    /// Whether cheers light the TV (`KARAOKE_REACTIONS_ENABLED`).
    pub(super) enabled: bool,
    /// Each phone's taps counted in the last second.
    recent: BTreeMap<ConnectionId, Recent>,
}

impl Reactions {
    /// How many of a phone's taps count: up to six in any second.
    pub(super) fn admit(&mut self, phone: ConnectionId, taps: u8, now: Instant) -> u8 {
        let recent = self.recent.entry(phone).or_default();
        while recent
            .front()
            .is_some_and(|&(at, _)| now.saturating_duration_since(at) >= WINDOW)
        {
            recent.pop_front();
        }
        let used = recent
            .iter()
            .fold(0_u8, |sum, &(_, counted)| sum.saturating_add(counted));
        let admitted = taps.min(TAPS_PER_SECOND.saturating_sub(used));
        if admitted > 0 {
            recent.push_back((now, admitted));
        }
        admitted
    }

    /// Forgets a phone that has gone.
    pub(super) fn forget(&mut self, phone: ConnectionId) {
        self.recent.remove(&phone);
    }
}

impl Session {
    /// Handles a cheer; any other intent passes through.
    pub(super) fn cheer_intent(&mut self, id: ConnectionId, intent: &Intent) -> Option<Outcome> {
        let Intent::Cheer { play_token, taps } = *intent else {
            return None;
        };
        if !self.reactions.enabled || taps == 0 || taps > MOST_TAPS {
            return Some(Outcome::Rejected(WireRejection::InvalidCommand));
        }
        let playing = matches!(
            self.state.playback(),
            Playback::Playing { current, .. } if current.play_token.get() == play_token
        );
        // A late cheer for a song that has ended or paused is dropped without a fuss.
        if playing {
            let admitted = self.reactions.admit(id, taps, Instant::now());
            if admitted > 0
                && let Some(sender) = &self.notices.sender
                && sender.try_send(TvMessage::Cheer(admitted)).is_err()
            {
                debug!("TV cheer dropped because the player worker is busy");
            }
        }
        Some(Outcome::Accepted(self.state.revision().get()))
    }

    /// Tells a phone that it can cheer; with no frame, its Cheer button stays hidden.
    pub(super) const fn reactions_frame(&self) -> Option<ServerMessage> {
        if self.reactions.enabled {
            Some(ServerMessage::Reactions {
                protocol_version: VERSION,
                enabled: true,
            })
        } else {
            None
        }
    }
}
