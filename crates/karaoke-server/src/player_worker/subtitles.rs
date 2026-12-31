use std::{collections::BTreeMap, fs::File, io, os::unix::fs::FileExt as _, path::Path};

use karaoke_core::{
    LyricFormat, LyricOffset, PitchTempoChange, PlayToken, SongId, TimedLine, timed_lines,
};
use karaoke_library::FileMediaStore;
use karaoke_player::MpvPlayer;
use karaoke_protocol::WireSubtitleTrack;
use tokio::sync::{mpsc, oneshot};
use tracing::warn;

use super::remembered::SourceVersion;
use crate::actor::{Message, SubtitleMessage, SubtitleRestore, SubtitleSource};

pub(super) fn restore(
    player: &mut MpvPlayer,
    actor: &mpsc::Sender<Message>,
    token: PlayToken,
    (store, song): (&FileMediaStore, &SongId),
) -> io::Result<()> {
    let (local, lines) = attach(player, store, song, token);
    send_lines(actor, token, lines)?;
    let (tracks, default) = match player.subtitles() {
        Ok(value) => value,
        Err(error) => {
            warn!(play_token = token.get(), %error, "could not discover subtitles");
            return Ok(());
        }
    };
    let tracks = tracks
        .into_iter()
        .map(|track| WireSubtitleTrack {
            id: track.id,
            label: if local.contains_key(&track.id) {
                track.label
            } else {
                format!("Embedded: {}", track.label)
            },
        })
        .collect();
    let (reply, response) = oneshot::channel();
    actor
        .blocking_send(Message::Subtitles(SubtitleMessage::Source(
            token,
            SubtitleSource {
                tracks,
                local,
                default,
            },
            reply,
        )))
        .map_err(io::Error::other)?;
    let (choice, offset) = response.blocking_recv().map_err(io::Error::other)?;
    let (selected, restored) = if let Some(choice) = choice.filter(|choice| *choice != default) {
        match player.tune(PitchTempoChange::Subtitle(choice)) {
            Ok(()) => (choice, SubtitleRestore::Retained),
            Err(error) => {
                warn!(play_token = token.get(), %error, "could not restore subtitle selection");
                player.tune(PitchTempoChange::Subtitle(default))?;
                (default, SubtitleRestore::FellBack)
            }
        }
    } else {
        (default, SubtitleRestore::Retained)
    };
    let offset = if restored == SubtitleRestore::Retained && selected.get() != 0 {
        restore_offset(player, token, selected, offset)?
    } else {
        LyricOffset::NEUTRAL
    };
    actor
        .blocking_send(Message::Subtitles(SubtitleMessage::Loaded(
            token, selected, restored, offset,
        )))
        .map_err(io::Error::other)
}

fn restore_offset(
    player: &mut MpvPlayer,
    token: PlayToken,
    selected: karaoke_core::SubtitleChoice,
    offset: LyricOffset,
) -> io::Result<LyricOffset> {
    match player.tune(PitchTempoChange::LyricOffset(selected, offset)) {
        Ok(()) => Ok(offset),
        Err(error) => {
            warn!(play_token = token.get(), %error, "could not restore lyric timing");
            player.tune(PitchTempoChange::LyricOffset(
                selected,
                LyricOffset::NEUTRAL,
            ))?;
            Ok(LyricOffset::NEUTRAL)
        }
    }
}

/// Sends the actor the lines read from each local track, before the track list (LYR-TAP01).
fn send_lines(
    actor: &mpsc::Sender<Message>,
    token: PlayToken,
    lines: Vec<(u32, Vec<TimedLine>)>,
) -> io::Result<()> {
    for (track, lines) in lines {
        actor
            .blocking_send(Message::Subtitles(SubtitleMessage::Lines(
                token, track, lines,
            )))
            .map_err(io::Error::other)?;
    }
    Ok(())
}

/// The most bytes of a lyric file read for its lines, as for the player (SUB02).
const LINES_LIMIT: usize = 1_048_576;

/// Reads the timed lines of a local lyric file without moving its shared cursor (LYR-TAP01).
fn lines_of(name: &str, file: &File) -> io::Result<Vec<TimedLine>> {
    let Some(format) = Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .and_then(LyricFormat::from_extension)
    else {
        return Ok(Vec::new());
    };
    let mut bytes = Vec::new();
    let mut chunk = vec![0_u8; 65_536];
    while bytes.len() <= LINES_LIMIT {
        let read = file.read_at(
            &mut chunk,
            u64::try_from(bytes.len()).map_err(io::Error::other)?,
        )?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(chunk.get(..read).unwrap_or_default());
    }
    if bytes.len() > LINES_LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let text = String::from_utf8(bytes)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(timed_lines(format, &text))
}

type Attached = (BTreeMap<u32, SourceVersion>, Vec<(u32, Vec<TimedLine>)>);

fn attach(
    player: &mut MpvPlayer,
    store: &FileMediaStore,
    song: &SongId,
    token: PlayToken,
) -> Attached {
    let mut local = BTreeMap::new();
    let mut lines = Vec::new();
    let files = match store.local_subtitles(song) {
        Ok(files) => files,
        Err(error) => {
            warn!(play_token = token.get(), song_id = song.as_str(), %error, "could not inspect local subtitles");
            return (local, lines);
        }
    };
    for candidate in files {
        let result = candidate.and_then(|(name, file)| {
            let version = SourceVersion::from(&file.metadata()?);
            let id = player
                .add_local_subtitle(&name, &file)
                .map_err(|error| io::Error::other(format!("{name}: {error}")))?;
            let read = lines_of(&name, &file).unwrap_or_else(|error| {
                warn!(play_token = token.get(), %error, "could not read lyric lines");
                Vec::new()
            });
            Ok((id, version, read))
        });
        match result {
            Ok((id, version, read)) => {
                local.insert(id, version);
                if !read.is_empty() {
                    lines.push((id, read));
                }
            }
            Err(error) => {
                warn!(play_token = token.get(), song_id = song.as_str(), %error, "skipping unusable local subtitle");
            }
        }
    }
    (local, lines)
}
