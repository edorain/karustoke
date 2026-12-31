//! Draws the singer streak counter over the song that earned it (STK07–STK10): its text and
//! the flame's traced outline, redrawn whenever either changes, up to 25 times a second.

use std::{collections::BTreeMap, io, thread::JoinHandle, time::Duration};

use karaoke_core::{ClientId, PlayToken};
use karaoke_player::{FlameClip, FlameSheet, FlameSize, MpvPlayer};
use tokio::time::Instant;

use crate::{
    tv_notices::Screen,
    tv_streak::{BADGE, Flame, Plan, Singer, StreakShow, UNDER_FLAME, flame_event, scene},
};

#[derive(Debug, Default)]
pub(super) struct StreakCounter {
    showing: Option<Showing>,
    sheets: BTreeMap<(FlameClip, FlameSize), Sheet>,
}

#[derive(Debug)]
struct Showing {
    token: PlayToken,
    singer: ClientId,
    plan: Plan,
    who: Singer,
    /// How long the counter has played; it stands still while the song is paused.
    elapsed: Duration,
    last: Option<Instant>,
    text: Option<String>,
    /// Set after the first failure, so a broken window logs once.
    failed: bool,
}

#[derive(Debug)]
enum Sheet {
    Loading(JoinHandle<io::Result<FlameSheet>>),
    Ready(FlameSheet),
    Failed,
}

impl StreakCounter {
    /// Starts the counter a song earned, or forgets it when none did.
    pub(super) fn show(&mut self, show: Option<StreakShow>) {
        self.showing = show.map(|show| {
            let plan = Plan::new(&show.streak);
            Showing {
                token: show.token,
                singer: show.singer,
                who: Singer {
                    name: show.name,
                    picture: show.picture,
                },
                plan,
                elapsed: Duration::ZERO,
                last: None,
                text: None,
                failed: false,
            }
        });
        let wanted: Vec<(FlameClip, FlameSize)> =
            self.showing.as_ref().map_or_else(Vec::new, |showing| {
                let entry = showing.plan.entry();
                vec![
                    (entry, FlameSize::Large),
                    (entry.then(), FlameSize::Large),
                    (entry.then(), FlameSize::Badge),
                ]
            });
        self.sheets.retain(|key, _| wanted.contains(key));
        for key in wanted {
            self.sheets.entry(key).or_insert_with(|| {
                let (clip, size) = key;
                Sheet::Loading(std::thread::spawn(move || FlameSheet::decode(clip, size)))
            });
        }
    }

    /// Uses a singer's new name on a counter that is showing.
    pub(super) fn rename(&mut self, singer: ClientId, name: &str) {
        if let Some(showing) = self
            .showing
            .as_mut()
            .filter(|showing| showing.singer == singer)
        {
            name.clone_into(&mut showing.who.name);
        }
    }

    /// Uses a singer's new picture on a counter that is showing.
    pub(super) fn set_picture(&mut self, singer: ClientId, picture: Option<u8>) {
        if let Some(showing) = self
            .showing
            .as_mut()
            .filter(|showing| showing.singer == singer)
        {
            showing.who.picture = picture;
        }
    }

    /// Draws the counter's next step when its song is on screen.
    pub(super) fn sync(
        &mut self,
        player: &mut MpvPlayer,
        screen: Screen,
        playing: bool,
        now: Instant,
    ) {
        self.finish_loading();
        let Some(showing) = self.showing.as_mut() else {
            return;
        };
        if screen != Screen::Song(showing.token) {
            // Another load resets the window, which clears the counter.
            showing.text = None;
            showing.last = None;
            if matches!(screen, Screen::Song(token) if token > showing.token) {
                self.showing = None;
            }
            return;
        }
        if playing && let Some(last) = showing.last {
            showing.elapsed = showing
                .elapsed
                .saturating_add(now.saturating_duration_since(last));
        }
        showing.last = playing.then_some(now);
        if showing.last.is_none() && showing.text.is_some() {
            return;
        }
        let (mut events, flame) = scene(&showing.plan, &showing.who, showing.elapsed.as_secs_f64());
        if let Some(event) = flame.and_then(|flame| flame_drawing(&mut self.sheets, &flame)) {
            events.insert(UNDER_FLAME.min(events.len()), event);
        }
        let text = (!events.is_empty()).then(|| events.join("\n"));
        let result = draw_text(player, showing, text);
        if let Err(error) = result
            && !showing.failed
        {
            showing.failed = true;
            tracing::warn!(play_token = showing.token.get(), %error, "TV streak counter failed");
        }
    }

    fn finish_loading(&mut self) {
        for (key, sheet) in &mut self.sheets {
            if matches!(sheet, Sheet::Loading(handle) if handle.is_finished()) {
                let Sheet::Loading(handle) = std::mem::replace(sheet, Sheet::Failed) else {
                    continue;
                };
                *sheet = match handle.join() {
                    Ok(Ok(decoded)) => Sheet::Ready(decoded),
                    Ok(Err(error)) => {
                        tracing::warn!(clip = ?key.0, %error, "could not decode the streak flame");
                        Sheet::Failed
                    }
                    Err(_panic) => Sheet::Failed,
                };
            }
        }
    }
}

fn draw_text(
    player: &mut MpvPlayer,
    showing: &mut Showing,
    text: Option<String>,
) -> io::Result<()> {
    if text == showing.text {
        return Ok(());
    }
    player.set_streak(text.as_deref())?;
    showing.text = text;
    Ok(())
}

/// The flame frame as a libass event: from the badge sheet once the counter has shrunk, and
/// the large sheet scaled before then. None while its sheet is still decoding.
fn flame_drawing(
    sheets: &mut BTreeMap<(FlameClip, FlameSize), Sheet>,
    flame: &Flame,
) -> Option<String> {
    let shrunk = flame.scale <= BADGE + 1e-6_f64;
    let size = if shrunk
        && matches!(
            sheets.get(&(flame.clip, FlameSize::Badge)),
            Some(Sheet::Ready(_))
        ) {
        FlameSize::Badge
    } else {
        FlameSize::Large
    };
    let Some(Sheet::Ready(sheet)) = sheets.get_mut(&(flame.clip, size)) else {
        return None;
    };
    let size = sheet.size();
    let drawing = sheet.drawing(flame.frame)?;
    Some(flame_event(flame, size, drawing))
}
