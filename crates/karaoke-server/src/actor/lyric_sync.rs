//! Timed lyric lines for phones and lyric timing from a tap on the line being sung (LYR-TAP).

use karaoke_core::{LyricOffset, LyricTap, PitchTempoChange, PlayToken, Playback, SubtitleChoice};
use karaoke_protocol::{ServerMessage, VERSION, WireLyricLine, WireRejection};
use tracing::debug;

use super::{ConnectionId, Session};

/// The furthest a phone's song position may be from the server's at a tap.
pub(super) const TAP_POSITION_TOLERANCE_MS: u64 = 2000;

/// The taps that produced the current lyric timing of one track (LYR-TAP05).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Taps {
    token: PlayToken,
    track: SubtitleChoice,
    produced: LyricOffset,
    estimates: Vec<i64>,
}

fn milliseconds(position: std::time::Duration) -> u64 {
    u64::try_from(position.as_millis()).unwrap_or(u64::MAX)
}

impl Session {
    pub(super) fn lines_read(
        &mut self,
        token: PlayToken,
        track: u32,
        lines: Vec<karaoke_core::TimedLine>,
    ) {
        if self
            .state
            .current()
            .is_none_or(|current| current.play_token != token)
        {
            debug!(play_token = token.get(), "discarding lines of a stale load");
            return;
        }
        self.subtitles.lines.insert(track, lines);
        self.publish_lyric_lines();
    }

    /// The selected track's lines, empty when they cannot be read (LYR-TAP01, LYR-TAP02).
    pub(super) fn lyric_lines_snapshot(&self) -> Option<ServerMessage> {
        self.subtitles.tracks.as_ref()?;
        let track_id = self.subtitles.selected.get();
        let lines = if track_id == 0 {
            Vec::new()
        } else {
            self.subtitles
                .lines
                .get(&track_id)
                .map_or_else(Vec::new, |lines| {
                    lines.iter().map(WireLyricLine::from).collect()
                })
        };
        Some(ServerMessage::LyricLines {
            protocol_version: VERSION,
            play_token: self.state.current()?.play_token.get(),
            track_id,
            lines,
        })
    }

    /// Broadcasts the selected track's lines when they differ from the last broadcast.
    pub(super) fn publish_lyric_lines(&mut self) {
        let Some(frame) = self.lyric_lines_snapshot() else {
            return;
        };
        let ServerMessage::LyricLines {
            play_token,
            track_id,
            lines,
            ..
        } = &frame
        else {
            return;
        };
        let key = (*play_token, *track_id, lines.len());
        if self.subtitles.sent_lines == Some(key) {
            return;
        }
        self.subtitles.sent_lines = Some(key);
        self.broadcast_feature(&frame);
    }

    /// Sets the lyric timing from a tap saying that a line starts now (LYR-TAP03 to LYR-TAP06).
    pub(super) fn sync_lyric_line(
        &mut self,
        connection: ConnectionId,
        token: PlayToken,
        track: SubtitleChoice,
        (line, position_ms): (u32, u64),
    ) -> Result<(), WireRejection> {
        if track.get() == 0 || track != self.subtitles.selected {
            return Err(WireRejection::InvalidCommand);
        }
        let line_start_ms = usize::try_from(line)
            .ok()
            .and_then(|index| self.subtitles.lines.get(&track.get())?.get(index))
            .map(|line| line.start_ms)
            .ok_or(WireRejection::InvalidCommand)?;
        let (server_ms, paused) = match self.state.playback() {
            Playback::Playing { position, .. } => (milliseconds(*position), false),
            Playback::Paused { position, .. } => (milliseconds(*position), true),
            Playback::Idle | Playback::Loading(_) => {
                return Err(WireRejection::InvalidPlaybackState);
            }
        };
        if position_ms.abs_diff(server_ms) > TAP_POSITION_TOLERANCE_MS {
            return Err(WireRejection::Stale);
        }
        let current = self.subtitles.offset;
        let earlier = self
            .subtitles
            .taps
            .as_ref()
            .filter(|taps| taps.token == token && taps.track == track && taps.produced == current)
            .map_or(&[][..], |taps| taps.estimates.as_slice());
        let (offset, estimates) = LyricTap {
            position_ms,
            line_start_ms,
            paused,
        }
        .apply(current, earlier)
        .filter(|&(offset, _)| {
            super::tuning::within_limits(PitchTempoChange::LyricOffset(track, offset)).is_ok()
        })
        .ok_or(WireRejection::InvalidCommand)?;
        self.request_tuning(
            connection,
            token,
            PitchTempoChange::LyricOffset(track, offset),
        )?;
        debug!(
            play_token = token.get(),
            track = track.get(),
            line,
            offset_ms = offset.get(),
            taps = estimates.len(),
            "lyric timing set by a tap"
        );
        self.subtitles.taps = Some(Taps {
            token,
            track,
            produced: offset,
            estimates,
        });
        Ok(())
    }
}
