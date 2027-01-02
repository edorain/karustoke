//! Who may open Host controls from the LAN when the host set a PIN (`KARAOKE_HOST_PIN`).
//!
//! The web layer compares the PIN, because the PIN is configuration. The actor keeps what
//! changes: which participants entered it during this server session, and how many wrong
//! tries came in a row. A restart forgets both, as it forgets every participant.

use std::{collections::BTreeSet, time::Duration};

use karaoke_core::ClientId;
use karaoke_protocol::{SessionToken, WireRole};
use tokio::{sync::oneshot, time::Instant};
use tracing::{debug, info, warn};

use super::Session;

/// Wrong PINs in a row, from any phone, before PIN entry pauses.
pub(crate) const WRONG_TRIES: u8 = 5;
/// How long PIN entry pauses after too many wrong tries.
pub(crate) const PAUSE: Duration = Duration::from_secs(60);

/// What a phone sent with its request to open Host controls.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PinAttempt {
    /// Only asked whether it needs a PIN.
    Ask,
    /// Entered the host's PIN.
    Right,
    /// Entered something else.
    Wrong,
}

/// The answer to a request to open Host controls.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HostAccess {
    /// The phone may open Host controls now.
    Open,
    /// The phone must enter the PIN first.
    PinNeeded,
    /// The PIN was wrong.
    WrongPin,
    /// Too many wrong tries; PIN entry opens again after this long.
    Paused(Duration),
    /// The participant token is not one this session issued.
    Unknown,
}

/// The participants who entered the PIN, and the run of wrong tries.
#[derive(Debug, Default)]
pub(super) struct HostGate {
    unlocked: BTreeSet<ClientId>,
    wrong: u8,
    paused_until: Option<Instant>,
}

impl HostGate {
    fn answer(&mut self, singer: ClientId, attempt: PinAttempt, now: Instant) -> HostAccess {
        if attempt == PinAttempt::Ask {
            return if self.unlocked.contains(&singer) {
                HostAccess::Open
            } else {
                HostAccess::PinNeeded
            };
        }
        if let Some(until) = self.paused_until {
            if now < until {
                return HostAccess::Paused(until.saturating_duration_since(now));
            }
            self.paused_until = None;
            self.wrong = 0;
        }
        if attempt == PinAttempt::Right {
            self.wrong = 0;
            self.unlocked.insert(singer);
            info!(client_id = singer.get(), "host PIN accepted");
            return HostAccess::Open;
        }
        self.wrong = self.wrong.saturating_add(1);
        if self.wrong < WRONG_TRIES {
            debug!(
                client_id = singer.get(),
                wrong = self.wrong,
                "host PIN refused"
            );
            return HostAccess::WrongPin;
        }
        self.paused_until = now.checked_add(PAUSE);
        warn!(
            client_id = singer.get(),
            "host PIN entry paused after {WRONG_TRIES} wrong tries in a row"
        );
        HostAccess::Paused(PAUSE)
    }
}

impl Session {
    pub(super) fn answer_host_access(
        &mut self,
        token: SessionToken,
        attempt: PinAttempt,
        now: Instant,
        reply: oneshot::Sender<HostAccess>,
    ) {
        if reply.send(self.host_access(token, attempt, now)).is_err() {
            debug!("host access requester disconnected");
        }
    }

    /// Answers a LAN phone that wants to open Host controls while a PIN is set.
    pub(super) fn host_access(
        &mut self,
        token: SessionToken,
        attempt: PinAttempt,
        now: Instant,
    ) -> HostAccess {
        let Some(singer) = self.tokens.get(&token).copied() else {
            return HostAccess::Unknown;
        };
        self.host_gate.answer(singer, attempt, now)
    }

    /// The role a connection gets. A LAN Host connection behind a PIN (`pin_gated`) is a
    /// guest until its participant has entered the PIN this session.
    pub(super) fn gated_role(
        &self,
        role: WireRole,
        token: Option<SessionToken>,
        pin_gated: bool,
    ) -> WireRole {
        if !pin_gated || role != WireRole::Host {
            return role;
        }
        let singer = token.and_then(|token| self.tokens.get(&token));
        if singer.is_some_and(|singer| self.host_gate.unlocked.contains(singer)) {
            WireRole::Host
        } else {
            debug!("LAN Host connection joined as a guest until the host PIN is entered");
            WireRole::Guest
        }
    }
}
