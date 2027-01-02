//! Room notices drawn over the song on the TV (TVN01–TVN05).
//!
//! The actor turns accepted changes into notices. The player worker keeps a
//! short board of them and draws one at a time in the top-left corner.

use std::{collections::VecDeque, time::Duration};

use std::collections::BTreeMap;

use karaoke_core::{ClientId, EntryId, Event, Picture, PlayToken, State};
use tokio::time::Instant;

use crate::wording::tv;

/// How long one notice stays on the TV by default (`KARAOKE_NOTICE_SECS`).
#[cfg(test)]
pub(crate) const SHOWN_FOR: Duration = Duration::from_secs(6);
/// How long before the end of a song the next singer is called by default
/// (`KARAOKE_UP_NEXT_LEAD_SECS`).
#[cfg(test)]
pub(crate) const UP_NEXT_LEAD: Duration = Duration::from_secs(30);
/// Songs shorter than this get no Up next notice.
const UP_NEXT_MIN_LENGTH: Duration = Duration::from_secs(45);
/// A notice that cannot be shown within this time is dropped.
const QUEUED_FOR: Duration = Duration::from_secs(20);
const BOARD_CAPACITY: usize = 8;
/// Bound of the actor's channel to the player worker.
pub(crate) const CHANNEL_CAPACITY: usize = 32;

/// Where a request stands after the change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Place {
    /// It is the song that is loading or playing now.
    Now,
    /// Its one-based position among pending requests.
    InLine(usize),
}

/// The song and singer that play after a skip or failure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Next {
    pub(crate) title: String,
    pub(crate) singer: String,
}

/// One room event, in the words the TV shows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Notice {
    Added {
        singer: ClientId,
        name: String,
        count: u32,
        title: String,
        place: Place,
    },
    Joined {
        singer: ClientId,
        name: String,
    },
    UpNext {
        singer: ClientId,
        name: String,
        title: String,
    },
    Skipped {
        name: String,
        next: Next,
    },
    Ready {
        title: String,
        place: Place,
    },
    Failed {
        title: String,
        next: Next,
    },
}

/// A notice, and the song generation it belongs to, if any.
///
/// A notice with a token shows only while that generation plays.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Item {
    pub(crate) notice: Notice,
    pub(crate) token: Option<PlayToken>,
}

/// What the actor sends to the player worker.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum TvMessage {
    Show(Item),
    Renamed(ClientId, String),
    /// A singer chose a picture, or went back to the default.
    Picture(ClientId, Option<Picture>),
    /// The streak counter the loading song earned, or none.
    Streak(Option<Box<crate::tv_streak::StreakShow>>),
}

/// What led to the change being announced.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Cause {
    Skip(ClientId),
    UndoSkip,
    #[default]
    Other,
}

/// Turns one accepted change into notices.
pub(crate) fn announce(before: &State, events: &[Event], after: &State, cause: Cause) -> Vec<Item> {
    if cause == Cause::UndoSkip {
        return Vec::new();
    }
    let next = upcoming(after);
    let mut items: Vec<Item> = events
        .iter()
        .filter_map(|event| from_event(before, event, after, next.as_ref()))
        .collect();
    let token = |state: &State| state.current().map(|current| current.play_token);
    if let Cause::Skip(by) = cause
        && token(before) != token(after)
        && let Some((next, generation)) = next
    {
        items.push(Item {
            notice: Notice::Skipped {
                name: name(after, by),
                next,
            },
            token: Some(generation),
        });
    }
    items
}

fn upcoming(state: &State) -> Option<(Next, PlayToken)> {
    state.current().map(|current| {
        let next = Next {
            title: current.entry.title.clone(),
            singer: name(state, current.entry.singer),
        };
        (next, current.play_token)
    })
}

fn from_event(
    before: &State,
    event: &Event,
    after: &State,
    next: Option<&(Next, PlayToken)>,
) -> Option<Item> {
    let anywhere = |notice| Item {
        notice,
        token: None,
    };
    if let Event::EntryAdded(entry) = event {
        return place(after, entry.id).map(|place| {
            anywhere(Notice::Added {
                singer: entry.singer,
                name: name(after, entry.singer),
                count: 1,
                title: entry.title.clone(),
                place,
            })
        });
    }
    if let Event::EntryReady(entry) = event {
        return place(after, entry.id).map(|place| {
            anywhere(Notice::Ready {
                title: entry.title.clone(),
                place,
            })
        });
    }
    if let Event::SingerJoined { singer, name }
    | Event::PhonelessSingerJoined { singer, name, .. } = event
    {
        return Some(anywhere(Notice::Joined {
            singer: *singer,
            name: name.as_str().to_owned(),
        }));
    }
    let Event::PlaybackFailed { token, .. } = event else {
        return None;
    };
    let failed = before
        .current()
        .filter(|current| current.play_token == *token)?;
    let (next, generation) = next.filter(|(_, generation)| generation != token)?;
    Some(Item {
        notice: Notice::Failed {
            title: failed.entry.title.clone(),
            next: next.clone(),
        },
        token: Some(*generation),
    })
}

fn name(state: &State, singer: ClientId) -> String {
    state
        .display_name(singer)
        .map_or_else(|| "Someone".to_owned(), |name| name.as_str().to_owned())
}

fn place(state: &State, entry: EntryId) -> Option<Place> {
    if state
        .current()
        .is_some_and(|current| current.entry.id == entry)
    {
        return Some(Place::Now);
    }
    state
        .pending()
        .iter()
        .position(|pending| pending.id == entry)
        .map(|index| Place::InLine(index.saturating_add(1)))
}

/// Calls the next singer once near the end of each song.
#[derive(Debug, Default)]
pub(crate) struct UpNextWatch {
    length: Option<(PlayToken, Duration)>,
    announced: Option<PlayToken>,
}

impl UpNextWatch {
    /// Records the media length reported for a generation.
    pub(crate) const fn length(&mut self, token: PlayToken, length: Duration) {
        self.length = Some((token, length));
    }

    /// Returns the Up next notice when a position enters the last stretch.
    pub(crate) fn position(
        &mut self,
        state: &State,
        token: PlayToken,
        elapsed: Duration,
    ) -> Option<Item> {
        let current = state
            .current()
            .filter(|current| current.play_token == token)?;
        let (_, length) = self.length.filter(|(generation, _)| *generation == token)?;
        let remaining = length.checked_sub(elapsed)?;
        if length < UP_NEXT_MIN_LENGTH
            || remaining.is_zero()
            || remaining > crate::settings::get().up_next_lead
            || self.announced == Some(current.play_token)
        {
            return None;
        }
        let next = state.pending().iter().find(|entry| entry.song.is_some())?;
        self.announced = Some(token);
        Some(Item {
            notice: Notice::UpNext {
                singer: next.singer,
                name: name(state, next.singer),
                title: next.title.clone(),
            },
            token: Some(token),
        })
    }
}

/// What the TV shows now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Screen {
    /// A song generation is playing or paused.
    Song(PlayToken),
    /// Nothing can carry a notice: loading, idle or no player.
    Other,
}

#[derive(Debug)]
struct Queued {
    item: Item,
    since: Instant,
}

/// The notices waiting for the TV and the one on it.
#[derive(Debug, Default)]
pub(crate) struct Board {
    queue: VecDeque<Queued>,
    showing: Option<(Item, Instant)>,
    /// Each singer's chosen picture; singers missing here use the default.
    pictures: BTreeMap<ClientId, u8>,
}

impl Board {
    /// Queues a notice. A burst of adds from one singer becomes one notice.
    pub(crate) fn push(&mut self, item: Item, now: Instant) {
        if let Some((shown, until)) = &mut self.showing
            && merge(&mut shown.notice, &item.notice)
        {
            *until = now
                .checked_add(crate::settings::get().notice_shown_for)
                .unwrap_or(now);
            return;
        }
        if let Some(last) = self.queue.back_mut()
            && merge(&mut last.item.notice, &item.notice)
        {
            return;
        }
        if self.queue.len() >= BOARD_CAPACITY {
            self.queue.pop_front();
        }
        self.queue.push_back(Queued { item, since: now });
    }

    /// Remembers a singer's picture for the badge on their notices.
    pub(crate) fn set_picture(&mut self, singer: ClientId, picture: Option<Picture>) {
        match picture {
            Some(picture) => {
                self.pictures.insert(singer, picture.get());
            }
            None => {
                self.pictures.remove(&singer);
            }
        }
    }

    /// The picture to badge a notice with: the singer's for a notice about one singer, with 0
    /// for the default picture, and none for any other notice (picture layout B).
    pub(crate) fn badge(&self, notice: &Notice) -> Option<u8> {
        match notice {
            Notice::Added { singer, .. }
            | Notice::Joined { singer, .. }
            | Notice::UpNext { singer, .. } => {
                Some(self.pictures.get(singer).copied().unwrap_or(0))
            }
            Notice::Skipped { .. } | Notice::Ready { .. } | Notice::Failed { .. } => None,
        }
    }

    /// Uses a singer's new name in notices that have not finished.
    pub(crate) fn rename(&mut self, singer: ClientId, new_name: &str) {
        let shown = self.showing.iter_mut().map(|(item, _)| item);
        for item in shown.chain(self.queue.iter_mut().map(|queued| &mut queued.item)) {
            if let Notice::Added {
                singer: owner,
                name,
                ..
            }
            | Notice::Joined {
                singer: owner,
                name,
            }
            | Notice::UpNext {
                singer: owner,
                name,
                ..
            } = &mut item.notice
                && *owner == singer
            {
                new_name.clone_into(name);
            }
        }
    }

    /// Returns the notice to draw on this screen now.
    pub(crate) fn current(&mut self, screen: Screen, now: Instant) -> Option<&Item> {
        if self
            .showing
            .as_ref()
            .is_some_and(|(item, until)| now >= *until || stale(item.token, screen))
        {
            self.showing = None;
        }
        self.queue.retain(|queued| {
            now.duration_since(queued.since) < QUEUED_FOR && !stale(queued.item.token, screen)
        });
        if self.showing.is_none()
            && let Some(index) = self
                .queue
                .iter()
                .position(|queued| fits(queued.item.token, screen))
            && let Some(queued) = self.queue.remove(index)
        {
            self.showing = Some((
                queued.item,
                now.checked_add(crate::settings::get().notice_shown_for)
                    .unwrap_or(now),
            ));
        }
        self.showing
            .as_ref()
            .map(|(item, _)| item)
            .filter(|item| fits(item.token, screen))
    }
}

fn merge(into: &mut Notice, from: &Notice) -> bool {
    let (
        Notice::Added {
            singer,
            count,
            title,
            place,
            ..
        },
        Notice::Added {
            singer: adder,
            title: latest,
            place: at,
            ..
        },
    ) = (into, from)
    else {
        return false;
    };
    if singer != adder {
        return false;
    }
    *count = count.saturating_add(1);
    latest.clone_into(title);
    *place = *at;
    true
}

fn fits(token: Option<PlayToken>, screen: Screen) -> bool {
    match (token, screen) {
        (_, Screen::Other) => false,
        (None, Screen::Song(_)) => true,
        (Some(owner), Screen::Song(playing)) => owner == playing,
    }
}

fn stale(token: Option<PlayToken>, screen: Screen) -> bool {
    matches!((token, screen), (Some(owner), Screen::Song(playing)) if playing > owner)
}

impl Notice {
    /// The headline and the detail line, before they are fitted to the card, in the host's
    /// wording where the wording file changes them.
    pub(crate) fn lines(&self) -> (String, String) {
        let words = crate::wording::get();
        match self {
            Self::Added {
                name,
                count: 1,
                title,
                place,
                ..
            } => (
                words.fill(tv::ADDED_ONE, &[("name", name.as_str())]),
                at_place(tv::TITLE_PLACE, title, *place),
            ),
            Self::Added {
                name,
                count,
                title,
                place,
                ..
            } => (
                words.fill(
                    tv::ADDED_MANY,
                    &[
                        ("name", name.as_str()),
                        ("count", count.to_string().as_str()),
                    ],
                ),
                at_place(tv::LATEST, title, *place),
            ),
            Self::Joined { name, .. } => (
                words.fill(tv::JOINED, &[("name", name.as_str())]),
                words.fill(tv::WELCOME, &[]),
            ),
            Self::UpNext { name, title, .. } => (
                words.fill(tv::UP_NEXT, &[("name", name.as_str())]),
                words.fill(tv::GET_READY, &[("title", title.as_str())]),
            ),
            Self::Skipped { name, next } => (
                words.fill(tv::SKIPPED, &[("name", name.as_str())]),
                next_song(tv::NEXT, next),
            ),
            Self::Ready { title, place } => (
                words.fill(tv::READY, &[]),
                at_place(tv::TITLE_PLACE, title, *place),
            ),
            Self::Failed { title, next } => (
                words.fill(tv::FAILED, &[("title", title.as_str())]),
                next_song(tv::MOVING_ON, next),
            ),
        }
    }

    const fn mark(&self) -> (&'static str, &'static str) {
        // Glyph, then the icon colour as ASS BGR.
        match self {
            Self::Added { .. } => ("+", "FFABC9"),
            Self::Joined { .. } => ("♪", "FFD68F"),
            Self::UpNext { .. } => ("›", "7AD2FF"),
            Self::Skipped { .. } => ("»", "7AD2FF"),
            Self::Ready { .. } => ("✓", "B0E68E"),
            Self::Failed { .. } => ("!", "8F9FFF"),
        }
    }
}

/// A line about the next song: its title and singer.
fn next_song(line: &str, next: &Next) -> String {
    crate::wording::get().fill(
        line,
        &[
            ("title", next.title.as_str()),
            ("singer", next.singer.as_str()),
        ],
    )
}

/// A line about a song and its place in line.
fn at_place(line: &str, title: &str, place: Place) -> String {
    crate::wording::get().fill(
        line,
        &[("title", title), ("place", place_text(place).as_str())],
    )
}

fn place_text(place: Place) -> String {
    let words = crate::wording::get();
    match place {
        Place::Now => words.fill(tv::STARTING_NOW, &[]),
        Place::InLine(position) => {
            words.fill(tv::IN_LINE, &[("place", ordinal(position).as_str())])
        }
    }
}

fn ordinal(value: usize) -> String {
    let suffix = match (value % 10, value % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{value}{suffix}")
}

// Card geometry in the 1280x720 overlay space.
const LEFT: usize = 40;
const TOP: usize = 36;
const PAD_X: usize = 20;
const PAD_RIGHT: usize = 26;
const PAD_Y: usize = 18;
const ICON: usize = 52;
const GAP: usize = 18;
const HEADLINE_PX: usize = 34;
const DETAIL_PX: usize = 24;
const LINE_GAP: usize = 6;
const MAX_TEXT: usize = 600;
const RADIUS: usize = 18;

const BADGE: usize = 32;
const BADGE_RING: usize = 3;
/// How far the badge reaches past the icon's bottom-right edge.
const BADGE_OUT: usize = 8;
/// The pictures' outlines are 18 pixels wide inside the badge.
const BADGE_INSET: usize = 7;

/// The phone's preset pictures as ASS outlines, drawn at `\p4` (eighths of a pixel) from the
/// same 24-unit icons as the page, so each is 18 overlay pixels wide. Every stroke traces back on
/// itself, so a drawing encloses no area: closing a contour adds no line and no fill hides the
/// inner strokes. Index 0 is the default person.
pub(crate) const PICTURE_DRAWINGS: [&str; 5] = [
    // Default person
    "m 30 120 l 30 108 b 30 95 41 84 54 84 l 90 84 b 103 84 114 95 114 108 l 114 120 l 114 108 b 114 95 103 84 90 84 l 54 84 b 41 84 30 95 30 108 l 30 120 m 93 48 b 93 60 84 69 72 69 b 60 69 51 60 51 48 b 51 36 60 27 72 27 b 84 27 93 36 93 48 b 93 36 84 27 72 27 b 60 27 51 36 51 48 b 51 60 60 69 72 69 b 84 69 93 60 93 48",
    // Cat
    "m 24 66 l 24 18 l 60 48 l 84 48 l 120 18 l 120 66 b 120 93 99 114 72 114 b 45 114 24 93 24 66 b 24 93 45 114 72 114 b 99 114 120 93 120 66 l 120 18 l 84 48 l 60 48 l 24 18 l 24 66 m 48 72 l 54 72 l 48 72 m 90 72 l 96 72 l 90 72 m 66 90 l 72 96 l 78 90 l 72 96 l 66 90",
    // Fox
    "m 24 24 l 72 54 l 120 24 l 108 96 l 72 126 l 36 96 l 24 24 l 36 96 l 72 126 l 108 96 l 120 24 l 72 54 l 24 24 m 42 72 l 72 102 l 102 72 l 72 102 l 42 72 m 72 102 l 72 120 l 72 102",
    // Bear
    "m 30 48 b 18 45 10 33 12 21 b 14 9 25 0 38 1 b 50 2 60 12 60 24 l 84 24 b 84 12 94 2 106 1 b 119 0 130 9 132 21 b 134 33 126 45 114 48 l 114 78 b 114 101 95 120 72 120 b 49 120 30 101 30 78 l 30 48 l 30 78 b 30 101 49 120 72 120 b 95 120 114 101 114 78 l 114 48 b 126 45 134 33 132 21 b 130 9 119 0 106 1 b 94 2 84 12 84 24 l 60 24 b 60 12 50 2 38 1 b 25 0 14 9 12 21 b 10 33 18 45 30 48 m 48 72 l 54 72 l 48 72 m 90 72 l 96 72 l 90 72 m 84 90 b 84 93 79 96 72 96 b 65 96 60 93 60 90 b 60 87 65 84 72 84 b 79 84 84 87 84 90 b 84 87 79 84 72 84 b 65 84 60 87 60 90 b 60 93 65 96 72 96 b 79 96 84 93 84 90",
    // Owl
    "m 24 24 l 48 42 l 96 42 l 120 24 l 120 84 b 120 111 99 132 72 132 b 45 132 24 111 24 84 l 24 24 l 24 84 b 24 111 45 132 72 132 b 99 132 120 111 120 84 l 120 24 l 96 42 l 48 42 l 24 24 m 66 72 b 66 82 58 90 48 90 b 38 90 30 82 30 72 b 30 62 38 54 48 54 b 58 54 66 62 66 72 b 66 62 58 54 48 54 b 38 54 30 62 30 72 b 30 82 38 90 48 90 b 58 90 66 82 66 72 m 114 72 b 114 82 106 90 96 90 b 86 90 78 82 78 72 b 78 62 86 54 96 54 b 106 54 114 62 114 72 b 114 62 106 54 96 54 b 86 54 78 62 78 72 b 78 82 86 90 96 90 b 106 90 114 82 114 72 m 66 96 l 72 108 l 78 96 l 72 108 l 66 96",
];

/// The ASS events that draw a notice as a card in the top-left corner, without a badge.
#[cfg(test)]
pub(crate) fn drawing(notice: &Notice) -> String {
    drawing_with(notice, None)
}

/// The card, with the singer's picture as a ringed badge on the icon's bottom-right edge when
/// `picture` names one of [`PICTURE_DRAWINGS`] (picture layout B).
pub(crate) fn drawing_with(notice: &Notice, picture: Option<u8>) -> String {
    let card = card(notice);
    let Some(outline) = picture.and_then(|picture| PICTURE_DRAWINGS.get(usize::from(picture)))
    else {
        return card;
    };
    let (icon_left, icon_top) = icon_origin();
    let badge_left = icon_left
        .saturating_add(ICON)
        .saturating_add(BADGE_OUT)
        .saturating_sub(BADGE);
    let badge_top = icon_top
        .saturating_add(ICON)
        .saturating_add(BADGE_OUT)
        .saturating_sub(BADGE);
    let ring = BADGE.saturating_add(BADGE_RING.saturating_mul(2));
    format!(
        "{card}\n\
         {{\\an7\\pos({},{})\\p1\\bord0\\shad0\\1c&H1E0F11&}}{}\n\
         {{\\an7\\pos({badge_left},{badge_top})\\p1\\bord0\\shad0\\1c&H443138&}}{}\n\
         {{\\an7\\pos({},{})\\p4\\bord1\\shad0\\1a&HFF&\\3c&H83DFFF&}}{outline}",
        badge_left.saturating_sub(BADGE_RING),
        badge_top.saturating_sub(BADGE_RING),
        rounded(ring, ring, ring / 2),
        rounded(BADGE, BADGE, BADGE / 2),
        badge_left.saturating_add(BADGE_INSET),
        badge_top.saturating_add(BADGE_INSET),
    )
}

/// Where the round icon sits: centred down the card's left side.
const fn icon_origin() -> (usize, usize) {
    (
        LEFT.saturating_add(PAD_X),
        TOP.saturating_add(card_height().saturating_sub(ICON) / 2),
    )
}

const HEADLINE_HEIGHT: usize = HEADLINE_PX + HEADLINE_PX / 6;

const fn card_height() -> usize {
    PAD_Y * 2 + HEADLINE_HEIGHT + LINE_GAP + DETAIL_PX + DETAIL_PX / 5
}

fn card(notice: &Notice) -> String {
    let (headline, detail) = notice.lines();
    let headline = fit(&clean(&headline), Weight::Bold);
    let detail = fit(&clean(&detail), Weight::Regular);
    let text_width = width(&headline, Weight::Bold).max(width(&detail, Weight::Regular));
    let text_left = LEFT
        .saturating_add(PAD_X)
        .saturating_add(ICON)
        .saturating_add(GAP);
    let card_width = text_left
        .saturating_sub(LEFT)
        .saturating_add(text_width)
        .saturating_add(PAD_RIGHT);
    let card_height = card_height();
    let (icon_left, icon_top) = icon_origin();
    let headline_top = TOP.saturating_add(PAD_Y);
    let detail_top = headline_top
        .saturating_add(HEADLINE_HEIGHT)
        .saturating_add(LINE_GAP);
    let (glyph, colour) = notice.mark();
    let half = ICON / 2;
    format!(
        "{{\\an7\\pos({LEFT},{TOP})\\p1\\bord0\\shad0\\1c&H1E0F11&\\1a&H24&}}{}\n\
         {{\\an7\\pos({icon_left},{icon_top})\\p1\\bord0\\shad0\\1c&H{colour}&}}{}\n\
         {{\\an5\\pos({},{})\\q2\\b1\\fs28\\bord0\\shad0\\1c&H211314&}}{glyph}\n\
         {{\\an7\\pos({text_left},{headline_top})\\q2\\b1\\fs{HEADLINE_PX}\\bord0\\shad0\\1c&HFFFFFF&}}{headline}\n\
         {{\\an7\\pos({text_left},{detail_top})\\q2\\fs{DETAIL_PX}\\bord0\\shad0\\1c&HEED0D9&}}{detail}",
        rounded(card_width, card_height, RADIUS),
        rounded(ICON, ICON, half),
        icon_left.saturating_add(half),
        icon_top.saturating_add(half),
    )
}

pub(crate) fn rounded(width: usize, height: usize, radius: usize) -> String {
    let (w, h, r) = (width, height, radius.min(width / 2).min(height / 2));
    let (wr, hr) = (w.saturating_sub(r), h.saturating_sub(r));
    // Bezier handles 0.552 of the radius long draw quarter circles.
    let k = r.saturating_mul(552) / 1000;
    let (rk, wrk, hrk) = (
        r.saturating_sub(k),
        wr.saturating_add(k),
        hr.saturating_add(k),
    );
    format!(
        "m {r} 0 l {wr} 0 b {wrk} 0 {w} {rk} {w} {r} l {w} {hr} b {w} {hrk} {wrk} {h} {wr} {h} \
         l {r} {h} b {rk} {h} 0 {hrk} 0 {hr} l 0 {r} b 0 {rk} {rk} 0 {r} 0"
    )
}

/// Keeps user text from opening ASS override blocks or escapes.
pub(crate) fn clean(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '{' => '｛',
            '}' => '｝',
            '\\' => '＼',
            other if other.is_control() => ' ',
            other => other,
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
enum Weight {
    Bold,
    Regular,
}

/// Shortens a line so it fits the card, keeping a short ending after the last ` · `.
///
/// The ending holds the place in line, the next singer or the like, so the
/// title before it gives way first.
fn fit(text: &str, weight: Weight) -> String {
    if width(text, weight) <= MAX_TEXT {
        return text.to_owned();
    }
    let (head, tail) = text
        .rsplit_once(" · ")
        .filter(|(_, tail)| width(tail, weight) <= MAX_TEXT / 2)
        .map_or((text, String::new()), |(head, tail)| {
            (head, format!(" · {tail}"))
        });
    let budget = MAX_TEXT
        .saturating_sub(width(&tail, weight))
        .saturating_sub(width("…", weight));
    let mut used = 0_usize;
    let mut out = String::new();
    for character in head.chars() {
        used = used.saturating_add(char_width(character, weight));
        if used > budget {
            break;
        }
        out.push(character);
    }
    out.truncate(out.trim_end().len());
    out.push('…');
    out.push_str(&tail);
    out
}

/// Estimated rendered width in overlay pixels.
fn width(text: &str, weight: Weight) -> usize {
    text.chars().fold(0, |sum, character| {
        sum.saturating_add(char_width(character, weight))
    })
}

fn char_width(character: char, weight: Weight) -> usize {
    let (px, latin) = match weight {
        Weight::Bold => (HEADLINE_PX, 580),
        Weight::Regular => (DETAIL_PX, 530),
    };
    let per_mille: usize = if wide(character) { 1000 } else { latin };
    px.saturating_mul(per_mille) / 1000
}

fn wide(character: char) -> bool {
    matches!(u32::from(character),
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFD)
}

#[cfg(test)]
#[path = "tv_notices_tests.rs"]
mod tests;
