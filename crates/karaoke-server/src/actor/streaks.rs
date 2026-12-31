//! Counts each singer's runs and songs tonight, and works out the streak a song earns as it
//! starts (STK01–STK06 in docs/SPEC.md).

use std::collections::BTreeMap;

use karaoke_core::{ClientId, EntryId, QueueEntry};
use karaoke_protocol::{Intent, ServerMessage, VERSION, WireRejection, WireStreak, WireStreakKind};
use tracing::debug;

use super::{Outcome, Session};
use crate::{tv_notices::TvMessage, tv_streak::StreakShow};

/// The shortest run of songs back to back that shows a streak.
const RUN_FROM: u32 = 2;
/// The run that turns a streak into a big one.
const BIG_RUN_FROM: u32 = 3;
/// Every this many songs tonight shows a streak.
const TOTAL_EVERY: u32 = 5;
/// Every this many songs tonight is a big streak.
const BIG_TOTAL_EVERY: u32 = 10;

#[derive(Debug, Default)]
pub(super) struct Streaks {
    /// Whether the server shows streaks at all (`KARAOKE_STREAK_ENABLED`).
    pub(super) enabled: bool,
    /// Whether the host hid the TV counter for the rest of tonight (STK11).
    off_tv: bool,
    /// The singer of the last song that counted, and how many of theirs ran back to back.
    run: Option<(ClientId, u32)>,
    /// Songs that counted tonight, by singer.
    totals: BTreeMap<ClientId, u32>,
    /// The request that counted last, so a restart or an undone skip counts it once.
    last_entry: Option<EntryId>,
    /// The streak of the song that plays now.
    current: Option<WireStreak>,
}

impl Streaks {
    /// Counts a request that passed its halfway point.
    pub(super) fn count(&mut self, entry: EntryId, singer: ClientId) {
        if self.last_entry == Some(entry) {
            return;
        }
        self.last_entry = Some(entry);
        let total = self.totals.entry(singer).or_default();
        *total = total.saturating_add(1);
        let run = match self.run {
            Some((last, run)) if last == singer => run.saturating_add(1),
            _ => 1,
        };
        self.run = Some((singer, run));
    }

    /// Forgets a singer the host removed.
    pub(super) fn forget(&mut self, singer: ClientId) {
        self.totals.remove(&singer);
        if self.run.is_some_and(|(last, _)| last == singer) {
            self.run = None;
        }
    }

    /// A singer's current run and songs tonight.
    #[cfg(test)]
    pub(super) fn standing(&self, singer: ClientId) -> (u32, u32) {
        let run = self
            .run
            .filter(|(last, _)| *last == singer)
            .map_or(0, |(_, run)| run);
        (run, self.totals.get(&singer).copied().unwrap_or(0))
    }

    /// The run and song count a request makes for its singer if it counts.
    fn prospect(&self, entry: &QueueEntry) -> (u32, u32) {
        let run = self
            .run
            .filter(|(last, _)| *last == entry.singer)
            .map_or(0, |(_, run)| run);
        let total = self.totals.get(&entry.singer).copied().unwrap_or(0);
        if self.last_entry == Some(entry.id) {
            (run, total)
        } else {
            (run.saturating_add(1), total.saturating_add(1))
        }
    }
}

/// What a song earns for its singer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Earned {
    pub(super) kind: WireStreakKind,
    pub(super) number: u32,
    pub(super) hot: bool,
    pub(super) also_run: Option<u32>,
    pub(super) grows_from: Option<u32>,
}

/// What a run and a song count earn, or nothing.
pub(super) fn earned(run: u32, total: u32) -> Option<Earned> {
    let has_run = run >= RUN_FROM;
    let has_total = total > 0 && total.is_multiple_of(TOTAL_EVERY);
    let hot = run >= BIG_RUN_FROM || (has_total && total.is_multiple_of(BIG_TOTAL_EVERY));
    if has_total {
        Some(Earned {
            kind: WireStreakKind::Total,
            number: total,
            hot,
            also_run: has_run.then_some(run),
            grows_from: None,
        })
    } else if has_run {
        Some(Earned {
            kind: WireStreakKind::Run,
            number: run,
            hot,
            also_run: None,
            grows_from: (run > RUN_FROM).then(|| run.saturating_sub(1)),
        })
    } else {
        None
    }
}

impl Session {
    /// Counts the current request towards its singer's streaks.
    pub(super) fn count_streak(&mut self, entry: EntryId, singer: ClientId) {
        self.streaks.count(entry, singer);
        debug!(
            entry_id = entry.get(),
            client_id = singer.get(),
            "song counted for streaks"
        );
    }

    /// Works out the streak of the song that now plays and tells every phone.
    pub(super) fn publish_streak(&mut self) {
        if !self.streaks.enabled {
            return;
        }
        let current = self.state.current().and_then(|current| {
            let (run, total) = self.streaks.prospect(&current.entry);
            earned(run, total).map(|earned| WireStreak {
                play_token: current.play_token.get(),
                singer_id: current.entry.singer.get(),
                kind: earned.kind,
                number: earned.number,
                hot: earned.hot,
                also_run: earned.also_run,
                grows_from: earned.grows_from,
            })
        });
        if current == self.streaks.current {
            return;
        }
        self.streaks.current = current;
        if let Some(streak) = &current {
            debug!(
                play_token = streak.play_token,
                client_id = streak.singer_id,
                number = streak.number,
                "song earns a streak"
            );
        }
        self.broadcast_feature(&self.streak_frame());
        self.show_streak_on_tv();
    }

    /// Shows or hides the TV counter for the rest of tonight; the counting goes on (STK11).
    pub(super) fn streak_counter_intent(&mut self, intent: &Intent) -> Option<Outcome> {
        let Intent::ShowStreakCounter { shown } = intent else {
            return None;
        };
        if !self.streaks.enabled {
            return Some(Outcome::Rejected(WireRejection::InvalidCommand));
        }
        if self.streaks.off_tv == *shown {
            self.streaks.off_tv = !shown;
            debug!(shown, "host switched the TV streak counter");
            self.show_streak_on_tv();
            if let Some(frame) = self.streak_counter_snapshot() {
                self.broadcast_host(&frame);
            }
        }
        Some(Outcome::Accepted(self.state.revision().get()))
    }

    /// The host's switch for the TV counter, when streaks are on.
    pub(super) fn streak_counter_snapshot(&self) -> Option<ServerMessage> {
        self.streaks
            .enabled
            .then_some(ServerMessage::StreakCounter {
                protocol_version: VERSION,
                shown: !self.streaks.off_tv,
            })
    }

    /// Hands the song's counter to the TV, with the singer's name and picture as they are now.
    fn show_streak_on_tv(&self) {
        let Some(sender) = &self.notices.sender else {
            return;
        };
        let current = self.streaks.current.filter(|_| !self.streaks.off_tv);
        let show = current.as_ref().and_then(|streak| {
            let current = self.state.current()?;
            let singer = current.entry.singer;
            Some(Box::new(StreakShow {
                token: current.play_token,
                singer,
                streak: *streak,
                name: self
                    .state
                    .display_name(singer)
                    .map_or_else(|| "Someone".to_owned(), |name| name.as_str().to_owned()),
                picture: self.state.picture(singer).map(karaoke_core::Picture::get),
            }))
        });
        if sender.try_send(TvMessage::Streak(show)).is_err() {
            debug!("TV streak dropped because the player worker is busy");
        }
    }

    /// The streak of the song that plays now, for a phone that just joined.
    pub(super) fn streak_snapshot(&self) -> Option<ServerMessage> {
        self.streaks.enabled.then(|| self.streak_frame())
    }

    const fn streak_frame(&self) -> ServerMessage {
        ServerMessage::Streak {
            protocol_version: VERSION,
            streak: self.streaks.current,
        }
    }
}
