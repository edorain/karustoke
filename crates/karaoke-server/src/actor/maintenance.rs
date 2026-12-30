//! Host controls that look after the library's prepared files.

use karaoke_protocol::Intent;

use super::{Outcome, Session};

impl Session {
    /// Handles the host's library upkeep intents; other intents go on as before.
    pub(super) fn maintenance_intent(&mut self, intent: &Intent) -> Option<Outcome> {
        let result = if let Intent::RetryInstrumental { song_id } = intent {
            self.retry_instrumental(song_id)
        } else if let Intent::RetryLoudness { song_id } = intent {
            self.retry_loudness(song_id)
        } else {
            return None;
        };
        Some(match result {
            Ok(()) => Outcome::Accepted(self.state.revision().get()),
            Err(reason) => Outcome::Rejected(reason),
        })
    }
}
