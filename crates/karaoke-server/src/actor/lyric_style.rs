use karaoke_core::LyricStyle;
use karaoke_protocol::{ServerMessage, VERSION, WireRejection};

use super::Session;

impl Session {
    /// Leveling and TV settings that only host tabs receive when they join.
    pub(super) fn host_settings_snapshots(&self) -> [Option<ServerMessage>; 6] {
        [
            self.normalization_snapshot(),
            self.normalization_settings_snapshot(),
            self.lyric_style_snapshot(),
            self.loudness_snapshot(),
            self.library_space_snapshot(),
            self.streak_counter_snapshot(),
        ]
    }

    /// The host's TV lyric style, when a TV is configured.
    pub(super) fn lyric_style_snapshot(&self) -> Option<ServerMessage> {
        let style = *self.lyric_style.as_ref()?.borrow();
        Some(ServerMessage::LyricStyle {
            protocol_version: VERSION,
            size: style.size,
            position: style.position,
        })
    }

    /// Applies a new style to the TV, saves it for later sessions and tells every host tab.
    pub(super) fn set_lyric_style(&mut self, style: LyricStyle) -> Result<(), WireRejection> {
        let sender = self
            .lyric_style
            .as_ref()
            .ok_or(WireRejection::InvalidPlaybackState)?;
        let changed = sender.send_if_modified(|current| {
            if *current == style {
                return false;
            }
            *current = style;
            true
        });
        if changed {
            tracing::info!(?style, "lyric style changed");
        }
        if let Some(frame) = self.lyric_style_snapshot() {
            self.broadcast_host(&frame);
        }
        Ok(())
    }
}
