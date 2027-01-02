//! Singers the host adds for people without a phone.

use karaoke_core::{ClientId, register_phoneless_singer};
use karaoke_protocol::{Intent, WireRejection};
use tracing::{debug, warn};

use super::{Outcome, SINGER_CAPACITY, Session};

impl Session {
    /// Adds a singer with the next singer number and no token, so only the host
    /// queues for them. Returns `None` for any other intent.
    pub(super) fn add_singer_intent(&mut self, intent: &Intent) -> Option<Outcome> {
        let checked = intent.new_singer()?;
        let (name, picture) = match checked {
            Ok(singer) => singer,
            Err(reason) => return Some(Outcome::Rejected(reason)),
        };
        if self.state.singers().count() >= SINGER_CAPACITY {
            return Some(Outcome::Rejected(WireRejection::Busy));
        }
        let Some(id) = self.last_singer.checked_add(1) else {
            return Some(Outcome::Rejected(WireRejection::Busy));
        };
        let singer = ClientId::new(id);
        let applied = match register_phoneless_singer(&self.state, singer, name, picture) {
            Ok(applied) => applied,
            Err(reason) => {
                warn!(%reason, "adding a singer without a phone failed");
                return Some(Outcome::Rejected(reason.into()));
            }
        };
        self.last_singer = id;
        let revision = applied.state.revision().get();
        self.publish(applied);
        debug!(client_id = id, "host added a singer without a phone");
        Some(Outcome::Accepted(revision))
    }
}
