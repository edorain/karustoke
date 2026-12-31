//! The idle screen's edge glow and Campfire flame: seamless 29.28-second 1280x720 loops baked by
//! `assets/make-idle-glow.py`.

use std::{
    fs::{File, OpenOptions},
    io::{self, Seek as _, Write as _},
};

/// How far the glow reaches in from the screen's edges.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum GlowWidth {
    /// About 48 pixels of a 1280-wide screen.
    Thin,
    /// About 80 pixels of a 1280-wide screen.
    #[default]
    Medium,
    /// About 120 pixels of a 1280-wide screen.
    Wide,
}

impl GlowWidth {
    /// The width the G key switches to on the idle screen.
    #[must_use]
    pub(super) const fn next(self) -> Self {
        match self {
            Self::Thin => Self::Medium,
            Self::Medium => Self::Wide,
            Self::Wide => Self::Thin,
        }
    }

    /// The baked loop for this width.
    pub(super) const fn video(self) -> &'static [u8] {
        match self {
            Self::Thin => include_bytes!("../../assets/idle-glow-thin.mp4"),
            Self::Medium => include_bytes!("../../assets/idle-glow-medium.mp4"),
            Self::Wide => include_bytes!("../../assets/idle-glow-wide.mp4"),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Medium => "medium",
            Self::Wide => "wide",
        }
    }
}

/// Writes the loop to an unlinked temporary file, so mpv can read it through this process's
/// descriptor table for as long as the returned file stays open, and nothing is left behind.
pub(super) fn open(width: GlowWidth) -> io::Result<File> {
    unlinked(&format!("idle-glow-{}", width.name()), width.video())
}

/// The reaction glow: the Medium glow on pure black with no flame, baked by
/// `assets/make-reaction-glow.py`, which cheers add onto a playing song (REA04).
pub(super) fn open_reaction() -> io::Result<File> {
    unlinked(
        "reaction-glow",
        include_bytes!("../../assets/reaction-glow.mp4"),
    )
}

fn unlinked(name: &str, video: &[u8]) -> io::Result<File> {
    let path = std::env::temp_dir().join(format!("karustoke-{name}-{}.mp4", std::process::id()));
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)?;
    let written = file.write_all(video).and_then(|()| file.rewind());
    let removed = std::fs::remove_file(&path);
    written?;
    removed?;
    Ok(file)
}
