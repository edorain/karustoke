//! Draws the actor's room notices over the current mpv generation.

use karaoke_core::PlayToken;
use karaoke_player::MpvPlayer;
use tokio::{sync::mpsc, time::Instant};

use super::{Mode, Selection, reactions::ReactionGlow, streak::StreakCounter};
use crate::tv_notices::{Board, Screen, TvMessage, drawing_with};

pub(crate) struct TvNotices {
    messages: mpsc::Receiver<TvMessage>,
    board: Board,
    drawn: Option<(PlayToken, Option<String>)>,
    streak: StreakCounter,
    glow: ReactionGlow,
}

impl TvNotices {
    pub(crate) fn new(messages: mpsc::Receiver<TvMessage>) -> Self {
        Self {
            messages,
            board: Board::default(),
            drawn: None,
            streak: StreakCounter::default(),
            glow: ReactionGlow::default(),
        }
    }

    pub(super) fn sync(&mut self, player: &mut MpvPlayer, track: Option<&Selection>) {
        let now = Instant::now();
        let mut cheers = 0_u8;
        while let Ok(message) = self.messages.try_recv() {
            match message {
                TvMessage::Show(item) => self.board.push(item, now),
                TvMessage::Renamed(singer, name) => {
                    self.streak.rename(singer, &name);
                    self.board.rename(singer, &name);
                }
                TvMessage::Picture(singer, picture) => {
                    self.streak
                        .set_picture(singer, picture.map(karaoke_core::Picture::get));
                    self.board.set_picture(singer, picture);
                }
                TvMessage::Streak(show) => self.streak.show(show.map(|show| *show)),
                TvMessage::Cheer(taps) => cheers = cheers.saturating_add(taps),
            }
        }
        let screen = track
            .filter(|track| {
                matches!(track.mode, Mode::Playing | Mode::Paused)
                    && player.active_token() == Some(track.token)
            })
            .map_or(Screen::Other, |track| Screen::Song(track.token));
        let playing = track.is_some_and(|track| track.mode == Mode::Playing);
        self.streak.sync(player, screen, playing, now);
        if cheers > 0 {
            self.glow.tap(cheers, screen, now);
        }
        self.glow.sync(player, screen, now);
        let wanted = self
            .board
            .current(screen, now)
            .map(|item| item.notice.clone())
            .map(|notice| drawing_with(&notice, self.board.badge(&notice)));
        let Screen::Song(token) = screen else {
            self.drawn = None;
            return;
        };
        let next = (token, wanted);
        if self.drawn.as_ref() == Some(&next) {
            return;
        }
        let shown_before = matches!(&self.drawn, Some((drawn, Some(_))) if *drawn == token);
        if (next.1.is_some() || shown_before)
            && let Err(error) = player.set_notice(next.1.as_deref())
        {
            tracing::warn!(play_token = token.get(), %error, "TV notice overlay failed");
        }
        self.drawn = Some(next);
    }
}
