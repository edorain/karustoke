//! How the TV draws lyric text, chosen by the host and kept for later sessions.

/// Lyric text size on the TV, relative to the original subtitle style.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LyricSize {
    /// The size used before this setting existed, about five percent of the
    /// screen height per line.
    Small,
    /// The default, about seven percent of the screen height per line.
    Medium,
    /// About nine percent.
    Large,
    /// About twelve percent, for big rooms.
    ExtraLarge,
}

impl LyricSize {
    /// Text scale as a percentage of the original subtitle style.
    #[must_use]
    pub const fn scale_percent(self) -> u16 {
        match self {
            Self::Small => 100,
            Self::Medium => 140,
            Self::Large => 175,
            Self::ExtraLarge => 220,
        }
    }
}

/// Where lyric text sits on the TV.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LyricPosition {
    /// Along the bottom edge.
    Bottom,
    /// Along the top edge, clear of subtitles burned into the video.
    Top,
}

/// The host's lyric style for the TV.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LyricStyle {
    /// Text size.
    pub size: LyricSize,
    /// Screen edge the text sits on.
    pub position: LyricPosition,
}

impl LyricStyle {
    /// The style a new library starts with.
    pub const DEFAULT: Self = Self {
        size: LyricSize::Medium,
        position: LyricPosition::Bottom,
    };
}

impl Default for LyricStyle {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_medium_at_the_bottom_and_sizes_grow() {
        assert_eq!(
            LyricStyle::default(),
            LyricStyle {
                size: LyricSize::Medium,
                position: LyricPosition::Bottom,
            }
        );
        let scales = [
            LyricSize::Small,
            LyricSize::Medium,
            LyricSize::Large,
            LyricSize::ExtraLarge,
        ]
        .map(LyricSize::scale_percent);
        assert_eq!(scales, [100, 140, 175, 220]);
    }
}
