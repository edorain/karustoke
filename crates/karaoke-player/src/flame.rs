//! The human's Open flame sprite sheets for the singer streak counter (STK08), traced into ASS
//! drawings so libass draws the flame with the counter's text.
//!
//! The sheets come from his handover package `karustoke-streak-counter` (31 December 2026):
//! 25 frames a second, laid out left to right then top to bottom, at the 720p size, one colour
//! with an alpha mask. ffmpeg decodes the mask, and each frame's outline is traced the first
//! time it is drawn. An `overlay-add` bitmap would be simpler, but mpv's software outputs,
//! such as the container's `wlshm`, draw it in the wrong colours wherever it overlaps libass
//! text (seen with mpv 0.37).

use std::{
    collections::BTreeMap,
    io::{self, Read as _},
    process::{Command, Stdio},
};

/// One of the flame's clips.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FlameClip {
    /// Pilot light to Campfire: a run of 2, or a 5th song.
    EnterCampfire,
    /// Pilot light, Campfire, then Wildfire on the tick: 3 in a row.
    EnterThird,
    /// Pilot light to Wildfire, flaring again on the tick: 4 or more in a row.
    EnterWildfireTick,
    /// Pilot light to Wildfire: every 10th song.
    EnterWildfire,
    /// The Campfire loop.
    Campfire,
    /// The Wildfire loop.
    Wildfire,
}

impl FlameClip {
    /// How many frames the clip has.
    #[must_use]
    pub const fn frames(self) -> u32 {
        match self {
            Self::EnterCampfire
            | Self::EnterThird
            | Self::EnterWildfireTick
            | Self::EnterWildfire => 65,
            Self::Campfire => 183,
            Self::Wildfire => 142,
        }
    }

    /// The loop that plays once the clip ends, or the clip itself for a loop.
    #[must_use]
    pub const fn then(self) -> Self {
        match self {
            Self::EnterCampfire | Self::Campfire => Self::Campfire,
            Self::EnterThird | Self::EnterWildfireTick | Self::EnterWildfire | Self::Wildfire => {
                Self::Wildfire
            }
        }
    }

    /// Whether the clip comes as a badge too: only the loops do.
    #[must_use]
    pub const fn has_badge(self) -> bool {
        matches!(self, Self::Campfire | Self::Wildfire)
    }

    /// The sheet's PNG and its columns at a size.
    const fn sheet(self, size: FlameSize) -> (&'static [u8], u32) {
        match (self, size) {
            (Self::Campfire, FlameSize::Badge) => (
                include_bytes!("../assets/streak/campfire-badge-720p.png"),
                43,
            ),
            (Self::Wildfire, FlameSize::Badge) => (
                include_bytes!("../assets/streak/wildfire-badge-720p.png"),
                43,
            ),
            (Self::Campfire, FlameSize::Large) => (
                include_bytes!("../assets/streak/campfire-large-720p.png"),
                21,
            ),
            (Self::Wildfire, FlameSize::Large) => (
                include_bytes!("../assets/streak/wildfire-large-720p.png"),
                21,
            ),
            (Self::EnterCampfire, _) => (
                include_bytes!("../assets/streak/enter-campfire-large-720p.png"),
                21,
            ),
            (Self::EnterThird, _) => (
                include_bytes!("../assets/streak/enter-third-large-720p.png"),
                21,
            ),
            (Self::EnterWildfireTick, _) => (
                include_bytes!("../assets/streak/enter-wildfire-tick-large-720p.png"),
                21,
            ),
            (Self::EnterWildfire, _) => (
                include_bytes!("../assets/streak/enter-wildfire-large-720p.png"),
                21,
            ),
        }
    }
}

/// The two sizes the sheets come in.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FlameSize {
    /// The full-size counter, 225 overlay units tall.
    Large,
    /// The badge it shrinks to, half that.
    Badge,
}

/// Where the flame mark sits inside a cell, in pixels of a 720-line screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlameCell {
    /// The cell's width.
    pub width: u32,
    /// The cell's height.
    pub height: u32,
    /// The mark's left edge inside the cell.
    pub mark_left: f64,
    /// The mark's top edge inside the cell.
    pub mark_top: f64,
}

impl FlameSize {
    /// The cell geometry from the package's `sprites.json`.
    #[must_use]
    pub const fn cell(self) -> FlameCell {
        match self {
            Self::Large => FlameCell {
                width: 182,
                height: 322,
                mark_left: 1.22_f64,
                mark_top: 95.68_f64,
            },
            Self::Badge => FlameCell {
                width: 92,
                height: 164,
                mark_left: 1.75_f64,
                mark_top: 49.04_f64,
            },
        }
    }
}

/// A decoded clip: every frame's alpha mask, one byte a pixel, and the outlines traced so far.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FlameSheet {
    clip: FlameClip,
    size: FlameSize,
    alpha: Vec<u8>,
    drawings: Vec<Option<String>>,
}

impl FlameSheet {
    /// Decodes a clip at a size with the `ffmpeg` on the PATH. It blocks for about a quarter of a
    /// second for an entry clip, so the player worker runs it on a thread of its own.
    ///
    /// # Errors
    /// Returns an error if ffmpeg cannot run or gives back fewer bytes than the clip needs.
    pub fn decode(clip: FlameClip, size: FlameSize) -> io::Result<Self> {
        let size = if clip.has_badge() {
            size
        } else {
            FlameSize::Large
        };
        let (png, columns) = clip.sheet(size);
        let frames = clip.frames();
        let rows = frames.div_ceil(columns);
        let mut child = Command::new("ffmpeg")
            .args([
                "-nostdin", "-v", "error", "-f", "png_pipe", "-i", "pipe:0", "-vf",
            ])
            .arg(format!(
                "format=rgba,untile={columns}x{rows},alphaextract,format=gray"
            ))
            .args(["-frames:v", &frames.to_string(), "-f", "rawvideo", "pipe:1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut input = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let writer = std::thread::spawn(move || io::Write::write_all(&mut input, png));
        let mut alpha = Vec::new();
        let read = child
            .stdout
            .take()
            .ok_or(io::ErrorKind::BrokenPipe)
            .map_err(io::Error::from)
            .and_then(|mut output| output.read_to_end(&mut alpha));
        let written = writer
            .join()
            .map_err(|_panic| io::Error::other("the PNG writer stopped"))?;
        let status = child.wait()?;
        read?;
        written?;
        if !status.success() {
            return Err(io::Error::other(format!("ffmpeg failed with {status}")));
        }
        let count = usize::try_from(frames).map_err(|_overflow| io::ErrorKind::InvalidData)?;
        let sheet = Self {
            clip,
            size,
            alpha,
            drawings: vec![None; count],
        };
        if count.checked_mul(sheet.frame_bytes()) != Some(sheet.alpha.len()) {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "ffmpeg returned a short flame sheet",
            ));
        }
        Ok(sheet)
    }

    /// The clip this sheet holds.
    #[must_use]
    pub const fn clip(&self) -> FlameClip {
        self.clip
    }

    /// The size this sheet holds. An entry clip is always large.
    #[must_use]
    pub const fn size(&self) -> FlameSize {
        self.size
    }

    fn frame_bytes(&self) -> usize {
        let cell = self.size.cell();
        usize::try_from(cell.width.saturating_mul(cell.height)).unwrap_or(0)
    }

    /// One frame's outline as an ASS drawing in cell pixels, from the cell's top left, traced
    /// the first time it is asked for.
    pub fn drawing(&mut self, index: u32) -> Option<&str> {
        let index = usize::try_from(index).ok()?;
        let bytes = self.frame_bytes();
        let cell = self.size.cell();
        let slot = self.drawings.get_mut(index)?;
        if slot.is_none() {
            let start = index.checked_mul(bytes)?;
            let mask = self.alpha.get(start..start.checked_add(bytes)?)?;
            let width = usize::try_from(cell.width).ok()?;
            *slot = Some(trace(mask, width));
        }
        slot.as_deref()
    }
}

/// The alpha a pixel counts as inside the flame from: half way, as an anti-aliased edge sits.
const THRESHOLD: f64 = 127.5_f64;
/// How far a simplified outline may stray from the traced one, in cell pixels.
const TOLERANCE: f64 = 0.2_f64;

/// Where a crossing sits: on the edge from sample point (x, y) to the right, or downwards.
type EdgeKey = (bool, i64, i64);
/// A point in cell pixels.
type Point = (f64, f64);
/// Each crossing segment by the edge it starts on: the edge it ends on and where it starts.
type Segments = BTreeMap<EdgeKey, (EdgeKey, Point)>;

/// Traces a mask's outlines with marching squares between pixel centres, joins them into closed
/// loops with the inside always on the same side, so holes such as the ring's stay clear under
/// either fill rule, and simplifies them.
fn trace(mask: &[u8], width: usize) -> String {
    let height = mask.len().checked_div(width).unwrap_or(0);
    let (Ok(columns), Ok(rows)) = (i64::try_from(width), i64::try_from(height)) else {
        return String::new();
    };
    let value = |x: i64, y: i64| -> f64 {
        let (Ok(column), Ok(row)) = (usize::try_from(x), usize::try_from(y)) else {
            return 0.0_f64;
        };
        if column >= width {
            return 0.0_f64;
        }
        row.checked_mul(width)
            .and_then(|start| start.checked_add(column))
            .and_then(|at| mask.get(at))
            .map_or(0.0_f64, |&alpha| f64::from(alpha))
    };
    let mut segments = Segments::new();
    for y in -1..rows {
        for x in -1..columns {
            cell_segments(&value, x, y, &mut segments);
        }
    }
    let mut loops = Vec::new();
    while let Some((&first, _)) = segments.first_key_value() {
        let mut loop_points = Vec::new();
        let mut key = first;
        while let Some((next, point)) = segments.remove(&key) {
            loop_points.push(point);
            key = next;
        }
        let simplified = simplify(&loop_points);
        if simplified.len() < 3 {
            continue;
        }
        let words: Vec<String> = simplified
            .iter()
            .map(|(x, y)| format!("{x:.1} {y:.1}"))
            .collect();
        if let [start, rest @ ..] = words.as_slice() {
            loops.push(format!("m {start} l {}", rest.join(" ")));
        }
    }
    loops.join(" ")
}

/// Adds one cell's oriented crossing segments, keyed by the edge each starts on.
fn cell_segments(value: &impl Fn(i64, i64) -> f64, x: i64, y: i64, segments: &mut Segments) {
    let (right, below) = (x.saturating_add(1), y.saturating_add(1));
    // Corners clockwise from the top left, as (x, y, value) in sample coordinates.
    let corners = [
        (x, y, value(x, y)),
        (right, y, value(right, y)),
        (right, below, value(right, below)),
        (x, below, value(x, below)),
    ];
    let inside = corners.map(|(_, _, alpha)| alpha > THRESHOLD);
    if inside.iter().all(|&corner| corner) || inside.iter().all(|&corner| !corner) {
        return;
    }
    // Edges clockwise: top, right, bottom, left, each with its two corners and its key.
    let edges: [(usize, usize, EdgeKey); 4] = [
        (0, 1, (true, x, y)),
        (1, 2, (false, right, y)),
        (3, 2, (true, x, below)),
        (0, 3, (false, x, y)),
    ];
    let crossing = |edge: usize| -> Option<(EdgeKey, Point)> {
        let &(from, to, key) = edges.get(edge)?;
        let (&(x0, y0, a0), &(x1, y1, a1)) = (corners.get(from)?, corners.get(to)?);
        if (a0 > THRESHOLD) == (a1 > THRESHOLD) {
            return None;
        }
        let along = (THRESHOLD - a0) / (a1 - a0);
        let (x0, y0, x1, y1) = (pixel(x0), pixel(y0), pixel(x1), pixel(y1));
        Some((
            key,
            (along.mul_add(x1 - x0, x0), along.mul_add(y1 - y0, y0)),
        ))
    };
    let crossings: Vec<usize> = (0..4).filter(|&edge| crossing(edge).is_some()).collect();
    let pairs: Vec<(usize, usize, usize)> = if let [a, b] = crossings[..] {
        // The corner shared by neither edge's far end decides the side; any corner off the
        // line will do, so take one of the two edges' corners.
        vec![(a, b, edges.get(a).map_or(0, |edge| edge.0))]
    } else {
        let centre = corners.iter().map(|&(_, _, alpha)| alpha).sum::<f64>() / 4.0_f64;
        let joined = centre > THRESHOLD;
        // A saddle: two diagonal corners inside. Cut off the two corners that the centre
        // does not join, each by the segment between that corner's two edges.
        let cut = |corner: usize| inside.get(corner).copied().unwrap_or(false) != joined;
        [(0_usize, 3_usize, 0_usize), (0, 1, 1), (1, 2, 2), (2, 3, 3)]
            .into_iter()
            .filter(|&(_, _, corner)| cut(corner))
            .collect()
    };
    for (a, b, corner) in pairs {
        let (Some((key_a, point_a)), Some((key_b, point_b)), Some(&(cx, cy, alpha))) =
            (crossing(a), crossing(b), corners.get(corner))
        else {
            continue;
        };
        let side = (point_b.0 - point_a.0).mul_add(
            pixel(cy) - point_a.1,
            -((point_b.1 - point_a.1) * (pixel(cx) - point_a.0)),
        );
        // Keep the inside on the right of the direction of travel (positive cross product in
        // screen coordinates, with y down).
        let forwards = (side > 0.0_f64) == (alpha > THRESHOLD);
        if forwards {
            segments.insert(key_a, (key_b, point_a));
        } else {
            segments.insert(key_b, (key_a, point_b));
        }
    }
}

/// A sample point's position in cell pixels: the centre of its pixel.
fn pixel(sample: i64) -> f64 {
    i32::try_from(sample).map_or(0.0_f64, |sample| f64::from(sample) + 0.5_f64)
}

/// Douglas–Peucker on a closed loop, split at its first point and the point farthest from it.
fn simplify(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let Some(&first) = points.first() else {
        return Vec::new();
    };
    let far = points
        .iter()
        .enumerate()
        .map(|(index, &(x, y))| (index, (x - first.0).hypot(y - first.1)))
        .fold(
            (0, 0.0_f64),
            |best, next| if next.1 > best.1 { next } else { best },
        )
        .0;
    let mut kept = Vec::new();
    let (head, tail) = points.split_at(far.min(points.len()));
    let mut closing = tail.to_vec();
    closing.push(first);
    reduce(
        head.iter()
            .copied()
            .chain(tail.first().copied())
            .collect::<Vec<_>>()
            .as_slice(),
        &mut kept,
    );
    kept.pop();
    reduce(&closing, &mut kept);
    kept.pop();
    kept
}

/// Keeps a polyline's ends and every point that strays more than [`TOLERANCE`] from the chord.
fn reduce(points: &[(f64, f64)], kept: &mut Vec<(f64, f64)>) {
    let (Some(&start), Some(&end)) = (points.first(), points.last()) else {
        return;
    };
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    let length = dx.hypot(dy);
    let distance = |&(x, y): &(f64, f64)| {
        if length > 0.0_f64 {
            (dx.mul_add(start.1 - y, -(dy * (start.0 - x)))).abs() / length
        } else {
            (x - start.0).hypot(y - start.1)
        }
    };
    let worst = points
        .iter()
        .enumerate()
        .map(|(index, point)| (index, distance(point)))
        .fold(
            (0, 0.0_f64),
            |best, next| if next.1 > best.1 { next } else { best },
        );
    if worst.1 > TOLERANCE && worst.0 > 0 && worst.0 < points.len().saturating_sub(1) {
        let (left, right) = points.split_at(worst.0);
        let mut first_half = left.to_vec();
        first_half.extend(right.first().copied());
        reduce(&first_half, kept);
        kept.pop();
        reduce(right, kept);
    } else {
        kept.push(start);
        kept.push(end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_clip_decodes_and_draws_its_outline() {
        for clip in [
            FlameClip::EnterCampfire,
            FlameClip::EnterThird,
            FlameClip::EnterWildfireTick,
            FlameClip::EnterWildfire,
            FlameClip::Campfire,
            FlameClip::Wildfire,
        ] {
            let mut sheet = FlameSheet::decode(clip, FlameSize::Large).unwrap();
            let drawing = sheet.drawing(clip.frames() - 1).unwrap().to_owned();
            assert!(drawing.starts_with("m "), "{clip:?} draws its last frame");
            assert!(
                sheet.drawing(clip.frames()).is_none(),
                "{clip:?} has no extra frame"
            );
        }
        let badge = FlameSheet::decode(FlameClip::Wildfire, FlameSize::Badge).unwrap();
        assert_eq!(badge.size(), FlameSize::Badge, "loops come as badges");
        let entry = FlameSheet::decode(FlameClip::EnterThird, FlameSize::Badge).unwrap();
        assert_eq!(
            entry.size(),
            FlameSize::Large,
            "entry clips come large only"
        );
    }

    /// The signed area of each loop in a drawing: positive one way round, negative the other.
    fn loop_areas(drawing: &str) -> Vec<f64> {
        drawing
            .split('m')
            .filter(|part| !part.trim().is_empty())
            .map(|part| {
                let numbers: Vec<f64> = part
                    .split_whitespace()
                    .filter(|word| *word != "l")
                    .map(|word| word.parse().unwrap())
                    .collect();
                let points: Vec<(f64, f64)> =
                    numbers.chunks(2).map(|pair| (pair[0], pair[1])).collect();
                points
                    .iter()
                    .zip(points.iter().cycle().skip(1))
                    .map(|(a, b)| f64::mul_add(b.0, -a.1, a.0 * b.1))
                    .sum::<f64>()
                    / 2.0_f64
            })
            .collect()
    }

    #[test]
    fn a_ring_traces_to_an_outline_and_a_hole_going_opposite_ways() {
        let size = 40_u32;
        let mask: Vec<u8> = (0..size * size)
            .map(|at| {
                let (x, y) = (
                    f64::from(at % size) + 0.5_f64 - 20.0_f64,
                    f64::from(at / size) + 0.5_f64 - 20.0_f64,
                );
                let radius = x.hypot(y);
                if (8.0_f64..16.0_f64).contains(&radius) {
                    255
                } else {
                    0
                }
            })
            .collect();
        let areas = loop_areas(&trace(&mask, 40));
        assert_eq!(areas.len(), 2, "an outer edge and a hole: {areas:?}");
        assert!(
            areas[0] * areas[1] < 0.0_f64,
            "the hole runs the other way round: {areas:?}"
        );
        let ring = areas.iter().sum::<f64>().abs();
        let expected = std::f64::consts::PI * 8.0_f64.mul_add(-8.0_f64, 16.0_f64 * 16.0_f64);
        assert!(
            (ring - expected).abs() < expected * 0.05_f64,
            "about the ring's area: {ring} {expected}"
        );
    }

    #[test]
    fn an_empty_mask_draws_nothing() {
        assert_eq!(trace(&[0; 64], 8), "", "no outline");
        let areas = loop_areas(&trace(&[255; 64], 8));
        assert_eq!(areas.len(), 1, "a full square is one loop");
        assert!(
            (areas[0].abs() - 64.0_f64).abs() < 4.0_f64,
            "of about its area: {areas:?}"
        );
    }
}
