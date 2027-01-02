//! The singer streak counter on the TV (STK07–STK10): libass events and one flame frame.
//!
//! It follows the human's handover package `karustoke-streak-counter` (31 December 2026):
//! libass events for the wash, number, words and bar, and one frame of the Open flame for mpv
//! to draw on top.
//!
//! Positions are in the 1280x720 overlay space. `scene` is a port of the package's
//! `tools/reference.py`, which holds the approved positions, sizes and motion.

use std::time::Duration;

use karaoke_core::{ClientId, PlayToken};
use karaoke_player::{FlameClip, FlameSize};
use karaoke_protocol::{WireStreak, WireStreakKind};

use crate::tv_notices::{PICTURE_DRAWINGS, clean};
use crate::wording::tv;

/// Seconds the counter stays large, with the bar draining, before it shrinks to a badge.
const LARGE_SECONDS: f64 = 8.0_f64;
const SHRINK_SECONDS: f64 = 0.55_f64;
const SLIDE_SECONDS: f64 = 0.42_f64;
/// The beats the entry clips flare on: the number lands, or the old number ticks up.
const LAND_SECONDS: f64 = 0.35_f64;
const TICK_SECONDS: f64 = 0.7_f64;
/// Right end of the words; the TV edge glow fills the outer 80 pixels.
const RIGHT_X: f64 = 1184.0_f64;
/// Bottom of the flame's handle.
const FOOT_Y: f64 = 512.0_f64;
const BADGE_SCALE: f64 = 0.5_f64;
const WASH_OPACITY: f64 = 0.72_f64;
/// The wash never reaches above this, so it stays off the join QR.
const WASH_TOP_Y: f64 = 206.0_f64;

const TEXT: &str = "f8f2ff";
const NUMBER: &str = "ffdf83";
const NUMBER_SHADOW: &str = "c8413a";
const HOT: &str = "ffffff";
const HOT_GLOW: &str = "ffc65c";
const NIGHT: &str = "100e16";
const BAR_FROM: [u8; 3] = [0xff, 0x7a, 0x6b];
const BAR_TO: [u8; 3] = [0xff, 0xdf, 0x83];
const FONT_NUMBER: &str = "Inter Black";
const FONT_WORDS: &str = "Inter ExtraBold";
const FONT_NAME: &str = "Inter Black";

/// The flame mark's height, fixed by the artwork.
const MARK_H: f64 = 225.0_f64;
/// Logo units to overlay units: the mark spans x 102 to 610 and y -150 to 496.
const UNIT: f64 = MARK_H / 646.0_f64;
/// The ring's centre, from the mark's top left.
const RING_X: f64 = (420.0_f64 - 102.0_f64) * UNIT;
const RING_Y: f64 = (230.0_f64 + 150.0_f64) * UNIT;
const MARK_W: f64 = (610.0_f64 - 102.0_f64) * UNIT;
/// Mark to words.
const GAP: f64 = 14.0_f64;
/// Inter's ASS `\fs` is this many times its CSS pixel size, as libass sizes by line height.
const FONT_SCALE: f64 = (1984.0_f64 + 494.0_f64) / 2048.0_f64;
/// The badge shrinks towards the words' right end, 62% down the mark.
const SCALE_ORIGIN_Y: f64 = 0.62_f64;
/// The flame's frames a second.
const FPS: f64 = 25.0_f64;
/// The counter's scale once it has shrunk.
pub(crate) const BADGE: f64 = BADGE_SCALE;

/// The counter one song earned, as the actor sends it when the song loads.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct StreakShow {
    pub(crate) token: PlayToken,
    pub(crate) singer: ClientId,
    pub(crate) streak: WireStreak,
    pub(crate) name: String,
    pub(crate) picture: Option<u8>,
}

/// What a song's counter shows, worked out once as it starts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Plan {
    number: u32,
    words: String,
    also: Option<String>,
    hot: bool,
    /// The run's previous length, which ticks up to `number`.
    old: Option<u32>,
    old_hot: bool,
    entry: FlameClip,
}

impl Plan {
    pub(crate) fn new(streak: &WireStreak) -> Self {
        let total = streak.kind == WireStreakKind::Total;
        let old = if total { None } else { streak.grows_from };
        let entry = if !streak.hot {
            FlameClip::EnterCampfire
        } else if total || old.is_none() {
            FlameClip::EnterWildfire
        } else if streak.number == 3 {
            FlameClip::EnterThird
        } else {
            FlameClip::EnterWildfireTick
        };
        let wording = crate::wording::get();
        Self {
            number: streak.number,
            words: wording.fill(if total { tv::TONIGHT } else { tv::IN_A_ROW }, &[]),
            also: streak
                .also_run
                .filter(|_| total)
                .map(|run| wording.fill(tv::ALSO_IN_A_ROW, &[("count", run.to_string().as_str())])),
            hot: streak.hot,
            old,
            old_hot: old.is_some_and(|old| old >= 3),
            entry,
        }
    }
}

impl Plan {
    /// The clip the flame starts with.
    pub(crate) const fn entry(&self) -> FlameClip {
        self.entry
    }
}

/// The flame frame to draw: its clip and frame, the mark's top left in overlay units, the
/// counter's scale and its opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Flame {
    pub(crate) clip: FlameClip,
    pub(crate) frame: u32,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) scale: f64,
    pub(crate) opacity: f64,
}

/// Who sings, for the counter's name line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Singer {
    pub(crate) name: String,
    pub(crate) picture: Option<u8>,
}

/// The counter `t` seconds after it starts: libass events and the flame frame on top.
///
/// The first [`UNDER_FLAME`] events, the wash and the dark mic head, go under the flame, and the
/// rest over it, so the number sits in the ring.
pub(crate) fn scene(plan: &Plan, singer: &Singer, t: f64) -> (Vec<String>, Option<Flame>) {
    let frame = Frame::new(plan, singer, t);
    if frame.show <= 0.0_f64 {
        return (Vec::new(), None);
    }
    let mut events = Vec::new();
    frame.wash(&mut events);
    frame.mic_head(&mut events);
    frame.numbers(plan, &mut events);
    frame.words(plan, singer, &mut events);
    frame.bar(&mut events);
    (events, Some(frame.flame(plan)))
}

/// How many of a scene's events go under the flame.
pub(crate) const UNDER_FLAME: usize = 2;
/// The flame's coral, which the sprites carry as one colour.
const FLAME: &str = "ff7a6b";

/// The flame frame as a libass drawing: `drawing` is the traced outline of one sprite cell, in
/// the cell's pixels, drawn from the cell's top left.
pub(crate) fn flame_event(flame: &Flame, size: FlameSize, drawing: &str) -> String {
    let cell = size.cell();
    // Overlay units per cell pixel: the large cell is drawn at the counter's scale, the badge
    // cell at its own size, which the counter reaches at the badge scale.
    let units = match size {
        FlameSize::Large => flame.scale,
        FlameSize::Badge => flame.scale / BADGE_SCALE,
    };
    let scale = 100.0_f64 * units;
    format!(
        "{{\\an7\\pos({:.2},{:.2})\\p1\\bord0\\shad0\\fscx{scale:.2}\\fscy{scale:.2}\\1c{}\\1a{}}}{drawing}",
        cell.mark_left.mul_add(-units, flame.x),
        cell.mark_top.mul_add(-units, flame.y),
        bgr(FLAME),
        alpha(flame.opacity),
    )
}

/// Where everything sits at one moment.
struct Frame {
    t: f64,
    /// The shrink's progress, 0 large and 1 a badge.
    shrink: f64,
    /// The counter's scale.
    k: f64,
    /// Horizontal offset while it slides in.
    dx: f64,
    /// Opacity of the whole counter.
    show: f64,
    /// The scale's origin.
    origin_y: f64,
    /// The flame mark's left, the words' left and the ring's centre.
    mark_x: f64,
    words_x: f64,
    ring: (f64, f64),
    /// The name as shown and its size.
    name: String,
    name_px: f64,
}

impl Frame {
    fn new(plan: &Plan, singer: &Singer, t: f64) -> Self {
        let shrink = ease_shrink((t - LARGE_SECONDS) / SHRINK_SECONDS);
        let slide = ease_out(t / SLIDE_SECONDS);
        let name_px = if singer.name.chars().count() > 11 {
            28.0_f64
        } else {
            38.0_f64
        };
        let name = shorten(&singer.name, name_px);
        let words_w = text_width(&plan.words, &WORDS, 34.0_f64)
            .max(
                plan.also
                    .as_deref()
                    .map_or(0.0_f64, |also| text_width(also, &WORDS, 23.0_f64)),
            )
            .max(38.0_f64 + 9.0_f64 + text_width(&name, &NAME, name_px) + 3.0_f64);
        let words_x = RIGHT_X - words_w;
        let mark_x = words_x - GAP - MARK_W;
        let top = FOOT_Y - MARK_H;
        Self {
            t,
            shrink,
            k: (BADGE_SCALE - 1.0_f64).mul_add(shrink, 1.0_f64),
            dx: keys(
                slide,
                &[
                    (0.0_f64, 170.0_f64),
                    (0.72_f64, -7.0_f64),
                    (1.0_f64, 0.0_f64),
                ],
            ),
            show: keys(
                slide,
                &[(0.0_f64, 0.0_f64), (0.72_f64, 1.0_f64), (1.0_f64, 1.0_f64)],
            ),
            origin_y: MARK_H.mul_add(SCALE_ORIGIN_Y, top),
            mark_x,
            words_x,
            ring: (mark_x + RING_X, top + RING_Y),
            name,
            name_px,
        }
    }

    fn x(&self, x: f64) -> f64 {
        (x - RIGHT_X).mul_add(self.k, RIGHT_X) + self.dx
    }

    fn y(&self, y: f64) -> f64 {
        (y - self.origin_y).mul_add(self.k, self.origin_y)
    }

    fn shape(
        &self,
        (x, y): (f64, f64),
        path: &str,
        (colour, opacity): (&str, f64),
        extra: &str,
    ) -> String {
        let scale = 100.0_f64 * self.k;
        format!(
            "{{\\an7\\pos({:.2},{:.2})\\p1\\bord0\\shad0\\fscx{scale:.2}\\fscy{scale:.2}\\1c{}\\1a{}{extra}}}{path}",
            self.x(x),
            self.y(y),
            bgr(colour),
            alpha(opacity * self.show),
        )
    }

    fn text(&self, at: (f64, f64), style: &Style<'_>, content: &str) -> String {
        let size = style.px * FONT_SCALE * self.k * style.zoom;
        let opacity = alpha(style.opacity * self.show);
        format!(
            "{{\\an{}\\pos({:.2},{:.2})\\q2\\fn{}\\b0\\i{}\\fs{size:.2}\\bord{:.2}\\shad0\\1c{}\\3c{}\\1a{opacity}\\3a{opacity}{}}}{}",
            style.align,
            self.x(at.0),
            self.y(at.1),
            style.font,
            u8::from(style.italic),
            style.border * self.k * style.zoom,
            bgr(style.colour),
            bgr(NIGHT),
            style.extra,
            clean(content),
        )
    }

    fn wash(&self, events: &mut Vec<String>) {
        let (left, right) = (self.mark_x - 135.0_f64, RIGHT_X + 95.0_f64);
        let (up, down) = (FOOT_Y - MARK_H - 83.0_f64, FOOT_Y + 85.0_f64);
        let (rx, ry) = (
            (right - left) / 2.0_f64 * 0.66_f64,
            (down - up) / 2.0_f64 * 0.66_f64,
        );
        let extra = format!(
            "\\blur{:.1}\\clip(0,{WASH_TOP_Y:.0},1280,720)",
            42.0_f64 * self.k
        );
        let at = (
            f64::midpoint(left, right) - rx,
            f64::midpoint(up, down) - ry,
        );
        events.push(self.shape(
            at,
            &ellipse(rx, ry),
            (NIGHT, WASH_OPACITY * 0.9_f64),
            &extra,
        ));
    }

    fn mic_head(&self, events: &mut Vec<String>) {
        let radius = 159.0_f64 * UNIT;
        let at = (self.ring.0 - radius, self.ring.1 - radius);
        events.push(self.shape(at, &ellipse(radius, radius), (NIGHT, 1.0_f64), ""));
    }

    fn numbers(&self, plan: &Plan, events: &mut Vec<String>) {
        let at = if plan.old.is_some() {
            TICK_SECONDS
        } else {
            LAND_SECONDS
        };
        let px = 272.0_f64 * UNIT;
        if let Some(old) = plan.old
            && self.t < at + 0.13_f64
        {
            let q = ease_in((self.t - at) / 0.13_f64);
            let look = Look {
                zoom: 0.25f64.mul_add(-q, 1.0_f64),
                opacity: 1.0_f64 - q,
                dy: -0.45_f64 * px * q,
            };
            self.number(events, old, plan.old_hot, &look);
        }
        if self.t >= at {
            let q = ease_out((self.t - at) / 0.38_f64);
            let look = Look {
                zoom: keys(
                    q,
                    &[
                        (0.0_f64, 1.7_f64),
                        (0.55_f64, 0.9_f64),
                        (0.78_f64, 1.05_f64),
                        (1.0_f64, 1.0_f64),
                    ],
                ),
                opacity: keys(
                    q,
                    &[(0.0_f64, 0.0_f64), (0.55_f64, 1.0_f64), (1.0_f64, 1.0_f64)],
                ),
                dy: 0.0_f64,
            };
            self.number(events, plan.number, plan.hot, &look);
        }
    }

    fn number(&self, events: &mut Vec<String>, number: u32, hot: bool, look: &Look) {
        let digits = number.to_string();
        let px = 272.0_f64
            * UNIT
            * match digits.len() {
                1 => 1.0_f64,
                2 => 0.8_f64,
                _ => 0.56_f64,
            };
        let spacing = if digits.len() > 1 {
            format!("\\fsp{:.2}", -0.05_f64 * px * self.k * look.zoom)
        } else {
            String::new()
        };
        let at = (3.0f64.mul_add(-UNIT, self.ring.0), self.ring.1 + look.dy);
        let base = Style {
            align: 5,
            font: FONT_NUMBER,
            px,
            colour: NUMBER,
            opacity: look.opacity,
            border: 1.5_f64,
            extra: spacing,
            zoom: look.zoom,
            italic: true,
        };
        if hot {
            self.hot_number(events, at, &base, &digits);
        } else {
            let shadow = (0.045f64.mul_add(px, at.0), 0.055f64.mul_add(px, at.1));
            let style = Style {
                colour: NUMBER_SHADOW,
                border: 0.0_f64,
                ..base.clone()
            };
            events.push(self.text(shadow, &style, &digits));
            events.push(self.text(at, &base, &digits));
        }
    }

    /// A white-hot number: a soft gold glow, a sharp gold edge, then the white digits.
    fn hot_number(&self, events: &mut Vec<String>, at: (f64, f64), base: &Style<'_>, digits: &str) {
        let glow = bgr(HOT_GLOW);
        let spacing = &base.extra;
        let soft = Style {
            colour: HOT_GLOW,
            opacity: base.opacity * 0.55_f64,
            border: 5.0_f64,
            extra: format!(
                "{spacing}\\3c{glow}\\3a{}\\blur{:.1}",
                alpha(base.opacity * self.show * 0.55_f64),
                9.0_f64 * self.k
            ),
            ..base.clone()
        };
        events.push(self.text(at, &soft, digits));
        let edge = Style {
            colour: HOT_GLOW,
            extra: format!("{spacing}\\3c{glow}\\blur{:.1}", 3.0_f64 * self.k),
            ..base.clone()
        };
        events.push(self.text(at, &edge, digits));
        let white = Style {
            colour: HOT,
            border: 0.0_f64,
            ..base.clone()
        };
        events.push(self.text(at, &white, digits));
    }

    fn words(&self, plan: &Plan, singer: &Singer, events: &mut Vec<String>) {
        let line = self.ring.1 - 24.0_f64;
        let run_y = line + 20.4_f64;
        let also_y = line + 40.8_f64 + 14.4_f64;
        let also_room = if plan.also.is_some() {
            28.75_f64 * (1.0_f64 - self.shrink)
        } else {
            0.0_f64
        };
        let who_y = line + 40.8_f64 + 3.0_f64 + also_room + 23.75_f64;
        let words = Style::words(TEXT, 34.0_f64);
        events.push(self.text((self.words_x, run_y), &words, &plan.words));
        if let Some(also) = &plan.also
            && self.t < LARGE_SECONDS
        {
            events.push(self.text(
                (self.words_x, also_y),
                &Style::words(NUMBER, 23.0_f64),
                also,
            ));
        }
        events.push(self.shape(
            (self.words_x, who_y - 19.0_f64),
            &ellipse(19.0_f64, 19.0_f64),
            (NUMBER, 1.0_f64),
            "",
        ));
        events.push(self.picture(singer.picture, who_y));
        let name = Style {
            font: FONT_NAME,
            italic: false,
            ..Style::words(TEXT, self.name_px)
        };
        events.push(self.text((self.words_x + 47.0_f64, who_y), &name, &self.name));
    }

    /// The singer's picture outline, on the same grid as the TV notices' badges.
    fn picture(&self, picture: Option<u8>, who_y: f64) -> String {
        let q = 38.0_f64 / 212.0_f64;
        let outline = picture
            .and_then(|picture| PICTURE_DRAWINGS.get(usize::from(picture)))
            .or_else(|| PICTURE_DRAWINGS.first())
            .copied()
            .unwrap_or_default();
        let scale = 100.0_f64 * self.k * q;
        format!(
            "{{\\an7\\pos({:.2},{:.2})\\p1\\bord{:.2}\\shad0\\fscx{scale:.2}\\fscy{scale:.2}\\1a&HFF&\\3c{}\\3a{}}}{outline}",
            self.x(34.0f64.mul_add(q, self.words_x)),
            self.y(34.0f64.mul_add(q, who_y - 19.0_f64)),
            1.17_f64 * self.k,
            bgr(NIGHT),
            alpha(self.show),
        )
    }

    fn bar(&self, events: &mut Vec<String>) {
        let left = 1.0_f64 - self.t / LARGE_SECONDS;
        let fade = if self.t < LARGE_SECONDS {
            1.0_f64
        } else {
            (1.0_f64 - (self.t - LARGE_SECONDS) / 0.2_f64).max(0.0_f64)
        };
        if fade <= 0.0_f64 {
            return;
        }
        let (width, y) = (RIGHT_X - self.mark_x, FOOT_Y + 12.0_f64);
        events.push(self.shape(
            (self.mark_x, y),
            &format!("m 0 0 l {width:.1} 0 l {width:.1} 5 l 0 5"),
            (TEXT, 0.18_f64 * fade),
            "",
        ));
        if left <= 0.0_f64 {
            return;
        }
        let segment = width * left / 24.0_f64;
        for (index, colour) in gradient().iter().enumerate() {
            let offset = segment * f64::from(u32::try_from(index).unwrap_or(0));
            events.push(self.shape(
                (self.mark_x + offset, y),
                &rectangle(segment + 0.3_f64),
                (colour, fade),
                "",
            ));
        }
    }

    fn flame(&self, plan: &Plan) -> Flame {
        let frame = whole(self.t.mul_add(FPS, 1e-6_f64));
        let entry = plan.entry.frames();
        let (clip, frame) = if frame < entry {
            (plan.entry, frame)
        } else {
            let looped = plan.entry.then();
            (
                looped,
                frame
                    .saturating_sub(entry)
                    .checked_rem(looped.frames())
                    .unwrap_or(0),
            )
        };
        Flame {
            clip,
            frame,
            x: self.x(self.mark_x),
            y: self.y(FOOT_Y - MARK_H),
            scale: self.k,
            opacity: self.show,
        }
    }
}

/// How one number is drawn while it lands or leaves.
struct Look {
    zoom: f64,
    opacity: f64,
    dy: f64,
}

#[derive(Clone)]
struct Style<'a> {
    align: u8,
    font: &'a str,
    px: f64,
    colour: &'a str,
    opacity: f64,
    border: f64,
    extra: String,
    zoom: f64,
    italic: bool,
}

impl<'a> Style<'a> {
    const fn words(colour: &'a str, px: f64) -> Self {
        Self {
            align: 4,
            font: FONT_WORDS,
            px,
            colour,
            opacity: 1.0_f64,
            border: 2.0_f64,
            extra: String::new(),
            zoom: 1.0_f64,
            italic: true,
        }
    }
}

/// The bar's 24 colours, coral to gold, as `RRGGBB`.
fn gradient() -> Vec<String> {
    (0_u8..24)
        .map(|index| {
            BAR_FROM
                .iter()
                .zip(BAR_TO)
                .map(|(&from, to)| {
                    let step = (f64::from(to) - f64::from(from)) * f64::from(index) / 23.0_f64;
                    format!("{:02x}", whole(f64::from(from) + step + 0.5_f64))
                })
                .fold(String::new(), |colour, part| colour + &part)
        })
        .collect()
}

fn rectangle(width: f64) -> String {
    format!("m 0 0 l {width:.2} 0 l {width:.2} 5 l 0 5")
}

/// A centred ellipse drawing that starts at 0,0, so `\pos` is its top left.
fn ellipse(rx: f64, ry: f64) -> String {
    let c = 0.5523_f64;
    format!(
        "m 0.0 {ry:.1} b 0.0 {:.1} {:.1} 0.0 {rx:.1} 0.0 b {:.1} 0.0 {:.1} {:.1} {:.1} {ry:.1} b {:.1} {:.1} {:.1} {:.1} {rx:.1} {:.1} b {:.1} {:.1} 0.0 {:.1} 0.0 {ry:.1}",
        f64::mul_add(c, -ry, ry),
        f64::mul_add(c, -rx, rx),
        f64::mul_add(c, rx, rx),
        2.0_f64 * rx,
        f64::mul_add(c, -ry, ry),
        2.0_f64 * rx,
        2.0_f64 * rx,
        f64::mul_add(c, ry, ry),
        f64::mul_add(c, rx, rx),
        2.0_f64 * ry,
        2.0_f64 * ry,
        f64::mul_add(c, -rx, rx),
        2.0_f64 * ry,
        f64::mul_add(c, ry, ry),
    )
}

/// `RRGGBB` as an ASS colour.
fn bgr(rgb: &str) -> String {
    let part = |range: std::ops::Range<usize>| rgb.get(range).unwrap_or("00").to_ascii_uppercase();
    format!("&H{}{}{}&", part(4..6), part(2..4), part(0..2))
}

/// An opacity from 0 to 1 as an ASS alpha.
fn alpha(opacity: f64) -> String {
    format!(
        "&H{:02X}&",
        whole(255.0f64.mul_add(1.0_f64 - opacity.clamp(0.0_f64, 1.0_f64), 0.5_f64))
    )
}

/// The whole part of a number, or 0 below 0. Read as seconds, it needs no numeric cast.
fn whole(value: f64) -> u32 {
    Duration::try_from_secs_f64(value).map_or(0, |whole| {
        u32::try_from(whole.as_secs()).unwrap_or(u32::MAX)
    })
}

/// Straight lines between `(offset, value)` stops.
fn keys(progress: f64, stops: &[(f64, f64)]) -> f64 {
    for pair in stops.windows(2) {
        if let [(a, u), (b, v)] = *pair
            && progress <= b
        {
            return (v - u).mul_add((progress - a) / (b - a), u);
        }
    }
    stops.last().map_or(0.0_f64, |&(_, value)| value)
}

fn ease_out(x: f64) -> f64 {
    bezier((0.16_f64, 0.84_f64), (0.3_f64, 1.0_f64), x)
}

fn ease_shrink(x: f64) -> f64 {
    bezier((0.5_f64, 0.0_f64), (0.2_f64, 1.0_f64), x)
}

fn ease_in(x: f64) -> f64 {
    bezier((0.42_f64, 0.0_f64), (1.0_f64, 1.0_f64), x)
}

/// A CSS cubic Bézier easing curve, solved for `x` by bisection.
fn bezier((x1, y1): (f64, f64), (x2, y2): (f64, f64), x: f64) -> f64 {
    if x <= 0.0_f64 {
        return 0.0_f64;
    }
    if x >= 1.0_f64 {
        return 1.0_f64;
    }
    let curve = |t: f64, p1: f64, p2: f64| {
        let u = 1.0_f64 - t;
        (3.0_f64 * u * u * t).mul_add(p1, (3.0_f64 * u * t * t).mul_add(p2, t * t * t))
    };
    let (mut low, mut high, mut mid) = (0.0_f64, 1.0_f64, 0.5_f64);
    for _ in 0_u8..30 {
        mid = f64::midpoint(low, high);
        if curve(mid, x1, x2) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve(mid, y1, y2)
}

/// Inter `ExtraBold` Italic's advance widths in thousandths of the CSS pixel size, from the
/// package's `widths.json`, by letter.
const WORDS: [(char, u16); 319] = [
    (' ', 219),
    ('!', 358),
    ('"', 586),
    ('#', 655),
    ('$', 660),
    ('%', 1029),
    ('&', 692),
    ('\'', 354),
    ('(', 382),
    (')', 376),
    ('*', 583),
    ('+', 686),
    (',', 353),
    ('-', 471),
    ('.', 353),
    ('/', 400),
    ('0', 691),
    ('1', 441),
    ('2', 638),
    ('3', 657),
    ('4', 689),
    ('5', 652),
    ('6', 661),
    ('7', 588),
    ('8', 664),
    ('9', 661),
    (':', 353),
    (';', 359),
    ('<', 686),
    ('=', 686),
    ('>', 686),
    ('?', 579),
    ('@', 1036),
    ('A', 770),
    ('B', 665),
    ('C', 744),
    ('D', 722),
    ('E', 617),
    ('F', 585),
    ('G', 752),
    ('H', 749),
    ('I', 286),
    ('J', 590),
    ('K', 738),
    ('L', 565),
    ('M', 943),
    ('N', 766),
    ('O', 773),
    ('P', 652),
    ('Q', 773),
    ('R', 662),
    ('S', 660),
    ('T', 677),
    ('U', 727),
    ('V', 770),
    ('W', 1059),
    ('X', 761),
    ('Y', 752),
    ('Z', 679),
    ('[', 382),
    ('\\', 397),
    (']', 382),
    ('^', 493),
    ('_', 484),
    ('`', 382),
    ('a', 638),
    ('b', 637),
    ('c', 595),
    ('d', 638),
    ('e', 595),
    ('f', 424),
    ('g', 640),
    ('h', 635),
    ('i', 284),
    ('j', 283),
    ('k', 593),
    ('l', 283),
    ('m', 927),
    ('n', 635),
    ('o', 619),
    ('p', 637),
    ('q', 638),
    ('r', 420),
    ('s', 573),
    ('t', 383),
    ('u', 636),
    ('v', 615),
    ('w', 863),
    ('x', 594),
    ('y', 618),
    ('z', 581),
    ('{', 487),
    ('|', 388),
    ('}', 486),
    ('~', 686),
    ('¡', 358),
    ('¢', 595),
    ('£', 650),
    ('¤', 776),
    ('¥', 579),
    ('¦', 367),
    ('§', 605),
    ('¨', 635),
    ('©', 914),
    ('ª', 498),
    ('«', 691),
    ('¬', 686),
    ('®', 662),
    ('¯', 424),
    ('°', 461),
    ('±', 686),
    ('²', 467),
    ('³', 482),
    ('´', 258),
    ('µ', 646),
    ('¶', 599),
    ('·', 353),
    ('¸', 404),
    ('¹', 345),
    ('º', 495),
    ('»', 692),
    ('¼', 861),
    ('½', 896),
    ('¾', 932),
    ('¿', 577),
    ('À', 770),
    ('Á', 770),
    ('Â', 770),
    ('Ã', 770),
    ('Ä', 770),
    ('Å', 770),
    ('Æ', 1042),
    ('Ç', 744),
    ('È', 617),
    ('É', 617),
    ('Ê', 617),
    ('Ë', 617),
    ('Ì', 286),
    ('Í', 286),
    ('Î', 286),
    ('Ï', 286),
    ('Ð', 770),
    ('Ñ', 766),
    ('Ò', 773),
    ('Ó', 773),
    ('Ô', 773),
    ('Õ', 773),
    ('Ö', 773),
    ('×', 686),
    ('Ø', 773),
    ('Ù', 727),
    ('Ú', 727),
    ('Û', 727),
    ('Ü', 727),
    ('Ý', 752),
    ('Þ', 683),
    ('ß', 674),
    ('à', 638),
    ('á', 638),
    ('â', 638),
    ('ã', 638),
    ('ä', 638),
    ('å', 638),
    ('æ', 929),
    ('ç', 595),
    ('è', 595),
    ('é', 595),
    ('ê', 595),
    ('ë', 595),
    ('ì', 284),
    ('í', 284),
    ('î', 284),
    ('ï', 284),
    ('ð', 605),
    ('ñ', 635),
    ('ò', 619),
    ('ó', 619),
    ('ô', 619),
    ('õ', 619),
    ('ö', 619),
    ('÷', 686),
    ('ø', 619),
    ('ù', 636),
    ('ú', 636),
    ('û', 636),
    ('ü', 636),
    ('ý', 618),
    ('þ', 637),
    ('ÿ', 618),
    ('Ā', 770),
    ('ā', 638),
    ('Ă', 770),
    ('ă', 638),
    ('Ą', 770),
    ('ą', 638),
    ('Ć', 744),
    ('ć', 595),
    ('Ĉ', 744),
    ('ĉ', 595),
    ('Ċ', 744),
    ('ċ', 595),
    ('Č', 744),
    ('č', 595),
    ('Ď', 722),
    ('ď', 754),
    ('Đ', 770),
    ('đ', 638),
    ('Ē', 617),
    ('ē', 595),
    ('Ĕ', 617),
    ('ĕ', 595),
    ('Ė', 617),
    ('ė', 595),
    ('Ę', 617),
    ('ę', 595),
    ('Ě', 617),
    ('ě', 595),
    ('Ĝ', 752),
    ('ĝ', 640),
    ('Ğ', 752),
    ('ğ', 640),
    ('Ġ', 752),
    ('ġ', 640),
    ('Ģ', 752),
    ('ģ', 640),
    ('Ĥ', 749),
    ('ĥ', 635),
    ('Ħ', 820),
    ('ħ', 635),
    ('Ĩ', 286),
    ('ĩ', 284),
    ('Ī', 286),
    ('ī', 284),
    ('Ĭ', 286),
    ('ĭ', 284),
    ('Į', 286),
    ('į', 284),
    ('İ', 286),
    ('ı', 284),
    ('Ĳ', 875),
    ('ĳ', 566),
    ('Ĵ', 590),
    ('ĵ', 283),
    ('Ķ', 738),
    ('ķ', 593),
    ('ĸ', 612),
    ('Ĺ', 565),
    ('ĺ', 283),
    ('Ļ', 565),
    ('ļ', 283),
    ('Ľ', 565),
    ('ľ', 395),
    ('Ŀ', 584),
    ('ŀ', 485),
    ('Ł', 565),
    ('ł', 283),
    ('Ń', 766),
    ('ń', 635),
    ('Ņ', 766),
    ('ņ', 635),
    ('Ň', 766),
    ('ň', 635),
    ('Ŋ', 766),
    ('ŋ', 635),
    ('Ō', 773),
    ('ō', 619),
    ('Ŏ', 773),
    ('ŏ', 619),
    ('Ő', 773),
    ('ő', 619),
    ('Œ', 1028),
    ('œ', 979),
    ('Ŕ', 662),
    ('ŕ', 420),
    ('Ŗ', 662),
    ('ŗ', 420),
    ('Ř', 662),
    ('ř', 420),
    ('Ś', 660),
    ('ś', 573),
    ('Ŝ', 660),
    ('ŝ', 573),
    ('Ş', 660),
    ('ş', 573),
    ('Š', 660),
    ('š', 573),
    ('Ţ', 677),
    ('ţ', 383),
    ('Ť', 677),
    ('ť', 432),
    ('Ŧ', 677),
    ('ŧ', 383),
    ('Ũ', 727),
    ('ũ', 636),
    ('Ū', 727),
    ('ū', 636),
    ('Ŭ', 727),
    ('ŭ', 636),
    ('Ů', 727),
    ('ů', 636),
    ('Ű', 727),
    ('ű', 636),
    ('Ų', 727),
    ('ų', 636),
    ('Ŵ', 1059),
    ('ŵ', 863),
    ('Ŷ', 752),
    ('ŷ', 618),
    ('Ÿ', 752),
    ('Ź', 679),
    ('ź', 581),
    ('Ż', 679),
    ('ż', 581),
    ('Ž', 679),
    ('ž', 581),
    ('ſ', 359),
    ('–', 500),
    ('’', 372),
    ('…', 1058),
];
/// Inter Black's advance widths, as [`WORDS`].
const NAME: [(char, u16); 319] = [
    (' ', 199),
    ('!', 381),
    ('"', 625),
    ('#', 662),
    ('$', 666),
    ('%', 1044),
    ('&', 695),
    ('\'', 372),
    ('(', 388),
    (')', 388),
    ('*', 608),
    ('+', 693),
    (',', 373),
    ('-', 475),
    ('.', 373),
    ('/', 412),
    ('0', 711),
    ('1', 452),
    ('2', 646),
    ('3', 669),
    ('4', 702),
    ('5', 666),
    ('6', 675),
    ('7', 595),
    ('8', 679),
    ('9', 675),
    (':', 373),
    (';', 378),
    ('<', 693),
    ('=', 693),
    ('>', 693),
    ('?', 601),
    ('@', 1059),
    ('A', 795),
    ('B', 668),
    ('C', 748),
    ('D', 723),
    ('E', 613),
    ('F', 584),
    ('G', 754),
    ('H', 750),
    ('I', 291),
    ('J', 596),
    ('K', 759),
    ('L', 565),
    ('M', 956),
    ('N', 770),
    ('O', 775),
    ('P', 656),
    ('Q', 787),
    ('R', 668),
    ('S', 666),
    ('T', 687),
    ('U', 722),
    ('V', 795),
    ('W', 1082),
    ('X', 786),
    ('Y', 775),
    ('Z', 694),
    ('[', 388),
    ('\\', 412),
    (']', 388),
    ('^', 500),
    ('_', 493),
    ('`', 401),
    ('a', 597),
    ('b', 646),
    ('c', 603),
    ('d', 646),
    ('e', 606),
    ('f', 422),
    ('g', 647),
    ('h', 649),
    ('i', 296),
    ('j', 296),
    ('k', 606),
    ('l', 296),
    ('m', 943),
    ('n', 649),
    ('o', 625),
    ('p', 646),
    ('q', 646),
    ('r', 434),
    ('s', 588),
    ('t', 399),
    ('u', 649),
    ('v', 632),
    ('w', 877),
    ('x', 609),
    ('y', 636),
    ('z', 590),
    ('{', 505),
    ('|', 405),
    ('}', 505),
    ('~', 693),
    ('¡', 381),
    ('¢', 603),
    ('£', 662),
    ('¤', 793),
    ('¥', 588),
    ('¦', 397),
    ('§', 621),
    ('¨', 649),
    ('©', 914),
    ('ª', 513),
    ('«', 726),
    ('¬', 693),
    ('®', 659),
    ('¯', 406),
    ('°', 463),
    ('±', 693),
    ('²', 475),
    ('³', 494),
    ('´', 401),
    ('µ', 664),
    ('¶', 596),
    ('·', 373),
    ('¸', 446),
    ('¹', 358),
    ('º', 509),
    ('»', 726),
    ('¼', 883),
    ('½', 910),
    ('¾', 952),
    ('¿', 601),
    ('À', 795),
    ('Á', 795),
    ('Â', 795),
    ('Ã', 795),
    ('Ä', 795),
    ('Å', 795),
    ('Æ', 1047),
    ('Ç', 748),
    ('È', 613),
    ('É', 613),
    ('Ê', 613),
    ('Ë', 613),
    ('Ì', 291),
    ('Í', 291),
    ('Î', 291),
    ('Ï', 291),
    ('Ð', 781),
    ('Ñ', 770),
    ('Ò', 775),
    ('Ó', 775),
    ('Ô', 775),
    ('Õ', 775),
    ('Ö', 775),
    ('×', 693),
    ('Ø', 775),
    ('Ù', 722),
    ('Ú', 722),
    ('Û', 722),
    ('Ü', 722),
    ('Ý', 775),
    ('Þ', 697),
    ('ß', 692),
    ('à', 597),
    ('á', 597),
    ('â', 597),
    ('ã', 597),
    ('ä', 597),
    ('å', 597),
    ('æ', 904),
    ('ç', 603),
    ('è', 606),
    ('é', 606),
    ('ê', 606),
    ('ë', 606),
    ('ì', 296),
    ('í', 296),
    ('î', 296),
    ('ï', 296),
    ('ð', 613),
    ('ñ', 649),
    ('ò', 625),
    ('ó', 625),
    ('ô', 625),
    ('õ', 625),
    ('ö', 625),
    ('÷', 693),
    ('ø', 625),
    ('ù', 649),
    ('ú', 649),
    ('û', 649),
    ('ü', 649),
    ('ý', 636),
    ('þ', 646),
    ('ÿ', 636),
    ('Ā', 795),
    ('ā', 597),
    ('Ă', 795),
    ('ă', 597),
    ('Ą', 795),
    ('ą', 597),
    ('Ć', 748),
    ('ć', 603),
    ('Ĉ', 748),
    ('ĉ', 603),
    ('Ċ', 748),
    ('ċ', 603),
    ('Č', 748),
    ('č', 603),
    ('Ď', 723),
    ('ď', 792),
    ('Đ', 723),
    ('đ', 646),
    ('Ē', 613),
    ('ē', 606),
    ('Ĕ', 613),
    ('ĕ', 606),
    ('Ė', 613),
    ('ė', 606),
    ('Ę', 613),
    ('ę', 606),
    ('Ě', 613),
    ('ě', 606),
    ('Ĝ', 754),
    ('ĝ', 647),
    ('Ğ', 754),
    ('ğ', 647),
    ('Ġ', 754),
    ('ġ', 647),
    ('Ģ', 754),
    ('ģ', 647),
    ('Ĥ', 750),
    ('ĥ', 649),
    ('Ħ', 833),
    ('ħ', 649),
    ('Ĩ', 291),
    ('ĩ', 296),
    ('Ī', 291),
    ('ī', 296),
    ('Ĭ', 291),
    ('ĭ', 296),
    ('Į', 291),
    ('į', 296),
    ('İ', 291),
    ('ı', 296),
    ('Ĳ', 887),
    ('ĳ', 592),
    ('Ĵ', 596),
    ('ĵ', 296),
    ('Ķ', 759),
    ('ķ', 606),
    ('ĸ', 639),
    ('Ĺ', 565),
    ('ĺ', 296),
    ('Ļ', 565),
    ('ļ', 296),
    ('Ľ', 565),
    ('ľ', 442),
    ('Ŀ', 591),
    ('ŀ', 525),
    ('Ł', 614),
    ('ł', 296),
    ('Ń', 770),
    ('ń', 649),
    ('Ņ', 770),
    ('ņ', 649),
    ('Ň', 770),
    ('ň', 649),
    ('Ŋ', 770),
    ('ŋ', 649),
    ('Ō', 775),
    ('ō', 625),
    ('Ŏ', 775),
    ('ŏ', 625),
    ('Ő', 775),
    ('ő', 625),
    ('Œ', 1029),
    ('œ', 978),
    ('Ŕ', 668),
    ('ŕ', 434),
    ('Ŗ', 668),
    ('ŗ', 434),
    ('Ř', 668),
    ('ř', 434),
    ('Ś', 666),
    ('ś', 588),
    ('Ŝ', 666),
    ('ŝ', 588),
    ('Ş', 666),
    ('ş', 588),
    ('Š', 666),
    ('š', 588),
    ('Ţ', 687),
    ('ţ', 399),
    ('Ť', 687),
    ('ť', 497),
    ('Ŧ', 687),
    ('ŧ', 399),
    ('Ũ', 722),
    ('ũ', 649),
    ('Ū', 722),
    ('ū', 649),
    ('Ŭ', 722),
    ('ŭ', 649),
    ('Ů', 722),
    ('ů', 649),
    ('Ű', 722),
    ('ű', 649),
    ('Ų', 722),
    ('ų', 649),
    ('Ŵ', 1082),
    ('ŵ', 877),
    ('Ŷ', 775),
    ('ŷ', 636),
    ('Ÿ', 775),
    ('Ź', 694),
    ('ź', 590),
    ('Ż', 694),
    ('ż', 590),
    ('Ž', 694),
    ('ž', 590),
    ('ſ', 370),
    ('–', 500),
    ('’', 353),
    ('…', 1119),
];

fn text_width(text: &str, table: &[(char, u16)], px: f64) -> f64 {
    let thousandths: u32 = text
        .chars()
        .map(|character| {
            table
                .binary_search_by_key(&character, |&(letter, _)| letter)
                .ok()
                .and_then(|index| table.get(index))
                .map_or_else(
                    || {
                        if u32::from(character) > 0x2e80 {
                            1000
                        } else {
                            640
                        }
                    },
                    |&(_, width)| u32::from(width),
                )
        })
        .sum();
    f64::from(thousandths) / 1000.0_f64 * px
}

/// A name cut with an ellipsis so it fits 270 pixels.
fn shorten(name: &str, px: f64) -> String {
    let mut shown = name.to_owned();
    while text_width(&shown, &NAME, px) > 270.0_f64 && !shown.is_empty() {
        let mut kept = shown.trim_end_matches('…').to_owned();
        kept.pop();
        shown = format!("{}…", kept.trim_end());
    }
    shown
}

#[cfg(test)]
#[path = "tv_streak_tests.rs"]
mod tests;
