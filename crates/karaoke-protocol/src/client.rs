use karaoke_core::{
    ClientId, Command, DisplayName, EntryId, LyricOffset, Picture, PitchTempoChange, PlayToken,
    PracticeLoop, Semitones, SongId, SubtitleChoice, Tempo, VideoOffset, Volume,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use crate::{MAX_INBOUND_BYTES, ProtocolVersion, SessionToken, WireAudioMode, WireRejection};

/// A versioned client-to-server application message.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientMessage {
    /// Joins or resumes a server session.
    Hello {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Previously issued token, if reconnecting.
        token: Option<SessionToken>,
        /// Invitation to admit a new participant.
        #[serde(skip_serializing_if = "Option::is_none")]
        invitation: Option<SessionToken>,
        /// Last revision applied by this client, if known.
        last_revision: Option<u64>,
    },
    /// Submits one intent for the authenticated connection.
    Command {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Client-generated ID within this session.
        command_id: u64,
        /// Optional revision on which the command depends.
        expected_revision: Option<u64>,
        /// The requested operation.
        command: Intent,
    },
    /// Checks the application connection.
    Ping {
        /// Protocol version.
        protocol_version: ProtocolVersion,
    },
}

/// Resolution choices for an online download.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WireDownloadQuality {
    /// Best available combined MP4.
    Best,
    /// Limit video height to 360 pixels.
    #[serde(rename = "up_to_360p")]
    UpTo360p,
    /// Limit video height to 720 pixels.
    #[serde(rename = "up_to_720p")]
    UpTo720p,
}

/// Client-visible operations. Worker observations use a separate server path.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Intent {
    /// Enqueue one request for the connected singer.
    AddToQueue {
        /// The public song ID.
        song_id: String,
    },
    /// Enqueue one request for another singer with host authority.
    AddToQueueFor {
        /// The public song ID.
        song_id: String,
        /// The singer who will sing it.
        singer: u64,
    },
    /// Hand a pending request to another singer with host authority.
    SetEntrySinger {
        /// Pending request ID.
        entry: u64,
        /// The singer who will sing it.
        singer: u64,
    },
    /// Try preparing a song's instrumental again after it failed, with host authority.
    RetryInstrumental {
        /// The exact current song ID.
        song_id: String,
    },
    /// Measure a song's loudness again after the analysis failed, with host authority.
    RetryLoudness {
        /// The exact current song ID.
        song_id: String,
    },
    /// Download an older song's video again in the best quality, replacing its file,
    /// with host authority.
    RedownloadSong {
        /// The exact current song ID.
        song_id: String,
    },
    /// Rename another singer with host authority.
    RenameSinger {
        /// The singer to rename.
        singer: u64,
        /// New display name.
        name: String,
    },
    /// Add a singer for someone without a phone, with host authority. The host queues
    /// for them; the server issues no token for this singer.
    AddSinger {
        /// Display name.
        name: String,
        /// Bundled picture ID, or zero for the default icon.
        picture: u8,
    },
    /// Remove another singer and their pending requests with host authority.
    RemoveSinger {
        /// The singer to remove.
        singer: u64,
    },
    /// Leave tonight: remove the connected guest and their pending requests.
    LeaveSession,
    /// Remove a request owned by the connected singer.
    RemoveOwnEntry {
        /// Pending request ID.
        entry: u64,
    },
    /// Remove any pending request with host authority.
    RemoveAnyEntry {
        /// Pending request ID.
        entry: u64,
    },
    /// Move a pending request after another or to the front.
    Reorder {
        /// Pending request to move.
        entry: u64,
        /// Anchor request, or null for the front.
        after: Option<u64>,
    },
    /// Clear pending requests with host authority.
    ClearQueue,
    /// Requests a rescan with host authority.
    RescanLibrary,
    /// Renames a library song with host authority.
    RenameSong {
        /// The exact current song ID.
        song_id: String,
        /// The new filename stem, without its MP4 extension.
        title: String,
    },
    /// Deletes a library song with host authority.
    DeleteSong {
        /// The exact current song ID.
        song_id: String,
    },
    /// Sets the name and artist the Songs page shows for a song, with host
    /// authority. An empty title goes back to the name taken from the file.
    EditSongDetails {
        /// The exact current song ID.
        song_id: String,
        /// The song's name, or empty to go back to the automatic name.
        title: String,
        /// Who sings it, or empty for no artist.
        artist: String,
    },
    /// Asks `YouTube` again for a download's details and cover, with host
    /// authority.
    RefreshSongDetails {
        /// The exact current song ID.
        song_id: String,
    },
    /// Pauses or resumes the local title parser, with host authority.
    PauseTitleParser {
        /// Whether the parser waits until the host resumes it.
        paused: bool,
    },
    /// Asks the local title parser again about one song, ahead of the rest,
    /// with host authority.
    ReparseTitle {
        /// The exact current song ID.
        song_id: String,
    },
    /// Request a background download of a single video.
    RequestDownload {
        /// The pasted `YouTube` URL.
        url: String,
    },
    /// Request a download with explicit copy settings.
    RequestDownloadWithOptions {
        /// The canonical or pasted video URL.
        url: String,
        /// The maximum resolution or best available.
        quality: WireDownloadQuality,
        /// Whether to include available creator captions.
        captions: bool,
    },
    /// Request a download and reserve a place for it in the karaoke queue.
    RequestDownloadAndQueue {
        /// The canonical or pasted video URL.
        url: String,
        /// The maximum resolution or best available.
        quality: WireDownloadQuality,
        /// Whether to include available creator captions.
        captions: bool,
    },
    /// Cancel a shared download with host authority.
    CancelDownload {
        /// The shared download job ID.
        job_id: u64,
    },
    /// Change the connected singer's profile picture.
    SelectPicture {
        /// Bundled picture ID, or zero for the default icon.
        picture: u8,
    },
    /// Changes the authenticated singer’s name.
    RenameSelf {
        /// New display name.
        name: String,
    },
    /// Advance past the current song.
    Skip,
    /// Brings back the song that the last skip moved past, while its replacement is current.
    UndoSkip,
    /// Reload the current song.
    Restart,
    /// Pause playback.
    Pause,
    /// Resume playback.
    Resume,
    /// Select the shared audio for the current load.
    SelectAudio {
        /// Generation supplied by the server.
        play_token: u64,
        /// Requested audio track.
        mode: WireAudioMode,
    },
    /// Seeks to an absolute position in the current load.
    Seek {
        /// Generation presented by the server.
        play_token: u64,
        /// Target position in milliseconds.
        position_ms: u64,
    },
    /// Change the current song's pitch in semitones.
    SetPitch {
        /// Generation presented by the server.
        play_token: u64,
        /// Signed shift in whole semitones.
        semitones: i8,
    },
    /// Change the current song's tempo while preserving pitch.
    SetTempo {
        /// Generation presented by the server.
        play_token: u64,
        /// Whole percentage of original speed.
        percent: u8,
    },
    /// Adjust video timing relative to audio.
    SetVideoOffset {
        /// Generation presented by the server.
        play_token: u64,
        /// Signed video offset in milliseconds.
        offset_ms: i16,
    },
    /// Adjust the selected lyric track timing.
    SetLyricOffset {
        /// Current play generation.
        play_token: u64,
        /// Currently selected track.
        track_id: u32,
        /// Signed lyric delay in milliseconds.
        offset_ms: i32,
    },
    /// Sets the lyric timing from a tap saying that a line of the selected track starts now.
    SyncLyricLine {
        /// Current play generation.
        play_token: u64,
        /// Currently selected track.
        track_id: u32,
        /// Index of the tapped line in the track's lyric lines.
        line: u32,
        /// Song position the phone saw at the tap, in milliseconds.
        position_ms: u64,
    },
    /// Set the shared practice loop of the current load.
    SetPracticeLoop {
        /// Current play generation.
        play_token: u64,
        /// Loop start in milliseconds.
        start_ms: u32,
        /// Loop end in milliseconds.
        end_ms: u32,
    },
    /// End the shared practice loop of the current load.
    ClearPracticeLoop {
        /// Current play generation.
        play_token: u64,
    },
    /// Select an available subtitle track or Off (zero).
    SelectSubtitle {
        /// Current play generation.
        play_token: u64,
        /// Engine track ID, or zero for Off.
        track_id: u32,
    },
    /// Searches for synchronized lyrics for the active load.
    FindLyrics {
        /// Current playback generation.
        play_token: u64,
        /// Search keywords.
        query: String,
    },
    /// Chooses a result from the requester's most recent search.
    ChooseLyrics {
        /// Current playback generation.
        play_token: u64,
        /// Provider result ID.
        candidate_id: u64,
    },
    /// Enable or bypass automatic loudness leveling for this session.
    SetNormalization {
        /// Whether automatic leveling is enabled.
        enabled: bool,
    },
    /// Changes one host normalization parameter.
    SetNormalizationParameter {
        /// Parameter to change.
        #[serde(with = "crate::normalization::WireNormalizationParameter")]
        parameter: karaoke_core::NormalizationParameter,
        /// Tenths of a dB/LU, or seconds for smoothing.
        value: i32,
    },
    /// Restores the default normalization parameters.
    ResetNormalization,
    /// Sets the TV lyric style for this and later sessions.
    SetLyricStyle {
        /// Text size.
        #[serde(with = "crate::lyric_style::WireLyricSize")]
        size: karaoke_core::LyricSize,
        /// Screen edge.
        #[serde(with = "crate::lyric_style::WireLyricPosition")]
        position: karaoke_core::LyricPosition,
    },
    /// Set the shared join QR visibility during playback.
    SetJoinQr {
        /// Whether the overlay should be visible.
        visible: bool,
    },
    /// Set the playback volume.
    SetVolume {
        /// Whole percentage from zero to 100.
        percent: u8,
    },
    /// Show or hide the streak counter on the TV for the rest of tonight (STK11).
    ShowStreakCounter {
        /// Whether the TV shows the counter.
        shown: bool,
    },
}

impl Intent {
    /// Whether this operation is restricted to the local host.
    #[must_use]
    pub const fn requires_host(&self) -> bool {
        match self {
            Self::RescanLibrary
            | Self::RenameSong { .. }
            | Self::DeleteSong { .. }
            | Self::EditSongDetails { .. }
            | Self::RefreshSongDetails { .. }
            | Self::PauseTitleParser { .. }
            | Self::ReparseTitle { .. }
            | Self::CancelDownload { .. }
            | Self::SetNormalizationParameter { .. }
            | Self::ResetNormalization
            | Self::SetLyricStyle { .. }
            | Self::AddToQueueFor { .. }
            | Self::SetEntrySinger { .. }
            | Self::RenameSinger { .. }
            | Self::AddSinger { .. }
            | Self::RemoveSinger { .. }
            | Self::RetryInstrumental { .. }
            | Self::RetryLoudness { .. }
            | Self::RedownloadSong { .. }
            | Self::ShowStreakCounter { .. }
            | Self::SetNormalization { .. } => true,
            Self::RequestDownload { .. }
            | Self::RequestDownloadWithOptions { .. }
            | Self::RequestDownloadAndQueue { .. }
            | Self::AddToQueue { .. }
            | Self::RemoveOwnEntry { .. }
            | Self::RemoveAnyEntry { .. }
            | Self::Reorder { .. }
            | Self::ClearQueue
            | Self::RenameSelf { .. }
            | Self::LeaveSession
            | Self::SelectPicture { .. }
            | Self::Skip
            | Self::UndoSkip
            | Self::Restart
            | Self::Pause
            | Self::Resume
            | Self::SelectAudio { .. }
            | Self::Seek { .. }
            | Self::SetPitch { .. }
            | Self::SetTempo { .. }
            | Self::SetVideoOffset { .. }
            | Self::SetLyricOffset { .. }
            | Self::SyncLyricLine { .. }
            | Self::SetPracticeLoop { .. }
            | Self::ClearPracticeLoop { .. }
            | Self::SelectSubtitle { .. }
            | Self::FindLyrics { .. }
            | Self::ChooseLyrics { .. }
            | Self::SetJoinQr { .. }
            | Self::SetVolume { .. } => false,
        }
    }

    const fn is_unit(&self) -> bool {
        match self {
            Self::ClearQueue
            | Self::LeaveSession
            | Self::RescanLibrary
            | Self::Skip
            | Self::UndoSkip
            | Self::Restart
            | Self::Pause
            | Self::Resume
            | Self::ResetNormalization => true,
            Self::RequestDownload { .. }
            | Self::RequestDownloadWithOptions { .. }
            | Self::RequestDownloadAndQueue { .. }
            | Self::CancelDownload { .. }
            | Self::AddToQueue { .. }
            | Self::AddToQueueFor { .. }
            | Self::SetEntrySinger { .. }
            | Self::RenameSinger { .. }
            | Self::AddSinger { .. }
            | Self::RemoveSinger { .. }
            | Self::RetryInstrumental { .. }
            | Self::RetryLoudness { .. }
            | Self::RedownloadSong { .. }
            | Self::RemoveOwnEntry { .. }
            | Self::RemoveAnyEntry { .. }
            | Self::Reorder { .. }
            | Self::RenameSong { .. }
            | Self::DeleteSong { .. }
            | Self::EditSongDetails { .. }
            | Self::RefreshSongDetails { .. }
            | Self::PauseTitleParser { .. }
            | Self::ReparseTitle { .. }
            | Self::RenameSelf { .. }
            | Self::SelectPicture { .. }
            | Self::SelectAudio { .. }
            | Self::Seek { .. }
            | Self::SetPitch { .. }
            | Self::SetTempo { .. }
            | Self::SetVideoOffset { .. }
            | Self::SetLyricOffset { .. }
            | Self::SyncLyricLine { .. }
            | Self::SetPracticeLoop { .. }
            | Self::ClearPracticeLoop { .. }
            | Self::SelectSubtitle { .. }
            | Self::FindLyrics { .. }
            | Self::ChooseLyrics { .. }
            | Self::SetVolume { .. }
            | Self::SetJoinQr { .. }
            | Self::ShowStreakCounter { .. }
            | Self::SetNormalizationParameter { .. }
            | Self::SetLyricStyle { .. }
            | Self::SetNormalization { .. } => false,
        }
    }
}

/// The checked name and picture of a singer the host adds for someone without a phone.
pub type NewSinger = (DisplayName, Option<Picture>);

impl Intent {
    /// The checked name and picture of a singer the host adds for someone without a
    /// phone, or `None` for any other intent.
    #[must_use]
    pub fn new_singer(&self) -> Option<Result<NewSinger, WireRejection>> {
        let Self::AddSinger { name, picture } = self else {
            return None;
        };
        Some(valid_name(name.clone()).and_then(|name| Ok((name, valid_picture(*picture)?))))
    }
}

/// Checks a normalization change before it becomes the one normalization command.
fn normalization_command(intent: &Intent) -> Result<Command, WireRejection> {
    if let Intent::SetNormalizationParameter { parameter, value } = intent {
        karaoke_core::NormalizationSettings::default()
            .changed(*parameter, *value)
            .ok_or(WireRejection::InvalidCommand)?;
    }
    Ok(Command::SetNormalization)
}

impl TryFrom<Intent> for Command {
    type Error = WireRejection;

    fn try_from(intent: Intent) -> Result<Self, Self::Error> {
        let invalid = WireRejection::InvalidCommand;
        Ok(match intent {
            Intent::AddToQueue { song_id } => {
                Self::AddToQueue(SongId::new(song_id).ok_or(invalid)?)
            }
            Intent::AddToQueueFor { .. }
            | Intent::SetEntrySinger { .. }
            | Intent::RenameSinger { .. }
            | Intent::RemoveSinger { .. } => return singer_command(&intent),
            Intent::RemoveOwnEntry { entry } => Self::RemoveOwnEntry(EntryId::new(entry)),
            Intent::RemoveAnyEntry { entry } => Self::RemoveAnyEntry(EntryId::new(entry)),
            Intent::Reorder { entry, after } => reorder(entry, after),
            Intent::ClearQueue => Self::ClearQueue,
            Intent::LeaveSession => Self::LeaveSession,
            Intent::RescanLibrary => Self::RescanLibrary,
            Intent::RequestDownload { .. }
            | Intent::RequestDownloadWithOptions { .. }
            | Intent::RequestDownloadAndQueue { .. }
            | Intent::RenameSong { .. }
            | Intent::DeleteSong { .. }
            | Intent::EditSongDetails { .. }
            | Intent::RefreshSongDetails { .. }
            | Intent::PauseTitleParser { .. }
            | Intent::ReparseTitle { .. }
            | Intent::RetryInstrumental { .. }
            | Intent::RetryLoudness { .. }
            | Intent::RedownloadSong { .. }
            | Intent::CancelDownload { .. }
            | Intent::AddSinger { .. }
            | Intent::ShowStreakCounter { .. } => return Err(invalid),
            Intent::SetNormalizationParameter { .. }
            | Intent::ResetNormalization
            | Intent::SetNormalization { .. } => return normalization_command(&intent),
            Intent::SetLyricStyle { .. } => Self::SetLyricStyle,
            Intent::SetJoinQr { visible } => Self::SetJoinQr(visible),
            Intent::SelectPicture { picture } => Self::SelectPicture(valid_picture(picture)?),
            Intent::RenameSelf { name } => Self::RenameSelf(valid_name(name)?),
            Intent::Skip => Self::Skip,
            Intent::UndoSkip => Self::UndoSkip,
            Intent::Restart => Self::Restart,
            Intent::Pause => Self::Pause,
            Intent::Resume => Self::Resume,
            Intent::Seek { play_token, .. } => Self::Seek(PlayToken::new(play_token)),
            Intent::SelectAudio { play_token, .. } => Self::SelectAudio(PlayToken::new(play_token)),
            Intent::FindLyrics { play_token, .. } | Intent::ChooseLyrics { play_token, .. } => {
                Self::RetrieveLyrics(PlayToken::new(play_token))
            }
            Intent::SetPitch { .. }
            | Intent::SetTempo { .. }
            | Intent::SetLyricOffset { .. }
            | Intent::SyncLyricLine { .. }
            | Intent::SetVideoOffset { .. }
            | Intent::SelectSubtitle { .. } => return tuning_command(&intent),
            Intent::SetPracticeLoop { .. } | Intent::ClearPracticeLoop { .. } => {
                return loop_command(&intent);
            }
            Intent::SetVolume { percent } => Self::SetVolume(Volume::new(percent).ok_or(invalid)?),
        })
    }
}

const fn reorder(entry: u64, after: Option<u64>) -> Command {
    let after = match after {
        Some(after) => Some(EntryId::new(after)),
        None => None,
    };
    Command::Reorder {
        entry: EntryId::new(entry),
        after,
    }
}

/// Host commands that act for or on another singer.
fn singer_command(intent: &Intent) -> Result<Command, WireRejection> {
    let invalid = WireRejection::InvalidCommand;
    if let Intent::AddToQueueFor { song_id, singer } = intent {
        let song = SongId::new(song_id.clone()).ok_or(invalid)?;
        Ok(Command::AddToQueueFor(song, ClientId::new(*singer)))
    } else if let Intent::SetEntrySinger { entry, singer } = *intent {
        Ok(Command::SetEntrySinger {
            entry: EntryId::new(entry),
            singer: ClientId::new(singer),
        })
    } else if let Intent::RenameSinger { singer, name } = intent {
        Ok(Command::RenameSinger(
            ClientId::new(*singer),
            valid_name(name.clone())?,
        ))
    } else if let Intent::RemoveSinger { singer } = *intent {
        Ok(Command::RemoveSinger(ClientId::new(singer)))
    } else {
        Err(invalid)
    }
}

/// Sets or clears the shared practice loop.
fn loop_command(intent: &Intent) -> Result<Command, WireRejection> {
    let invalid = WireRejection::InvalidCommand;
    if let Intent::SetPracticeLoop {
        play_token,
        start_ms,
        end_ms,
    } = *intent
    {
        let range = PracticeLoop::new(start_ms, end_ms).ok_or(invalid)?;
        Ok(Command::Tune(
            PlayToken::new(play_token),
            PitchTempoChange::Loop(Some(range)),
        ))
    } else if let Intent::ClearPracticeLoop { play_token } = *intent {
        Ok(Command::Tune(
            PlayToken::new(play_token),
            PitchTempoChange::Loop(None),
        ))
    } else {
        Err(invalid)
    }
}

fn tuning_command(intent: &Intent) -> Result<Command, WireRejection> {
    let invalid = WireRejection::InvalidCommand;
    // A tap names a line, so its timing is worked out on the server (LYR-TAP03).
    if let Intent::SyncLyricLine { play_token, .. } = *intent {
        return Ok(Command::SyncLyrics(PlayToken::new(play_token)));
    }
    let (token, change) = if let Intent::SetPitch {
        play_token,
        semitones,
    } = *intent
    {
        (
            play_token,
            PitchTempoChange::Pitch(Semitones::new(semitones).ok_or(invalid)?),
        )
    } else if let Intent::SetTempo {
        play_token,
        percent,
    } = *intent
    {
        (
            play_token,
            PitchTempoChange::Tempo(Tempo::new(percent).ok_or(invalid)?),
        )
    } else if let Intent::SetVideoOffset {
        play_token,
        offset_ms,
    } = *intent
    {
        (
            play_token,
            PitchTempoChange::VideoOffset(VideoOffset::new(offset_ms).ok_or(invalid)?),
        )
    } else if let Intent::SetLyricOffset {
        play_token,
        track_id,
        offset_ms,
    } = *intent
    {
        (
            play_token,
            PitchTempoChange::LyricOffset(
                SubtitleChoice::new(track_id),
                LyricOffset::new(offset_ms).ok_or(invalid)?,
            ),
        )
    } else if let Intent::SelectSubtitle {
        play_token,
        track_id,
    } = *intent
    {
        (
            play_token,
            PitchTempoChange::Subtitle(SubtitleChoice::new(track_id)),
        )
    } else {
        return Err(invalid);
    };
    Ok(Command::Tune(PlayToken::new(token), change))
}

fn valid_name(name: String) -> Result<DisplayName, WireRejection> {
    if name.trim().is_empty()
        || name.chars().take(81).count() > 80
        || name.chars().any(char::is_control)
    {
        return Err(WireRejection::InvalidCommand);
    }
    Ok(DisplayName::new(name))
}

/// A rejected client frame. Its text and token are intentionally excluded.
#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum DecodeError {
    /// The frame exceeds the inbound limit.
    #[error("message exceeds the inbound limit")]
    Oversized,
    /// JSON or the message shape was invalid.
    #[error("invalid client message")]
    Invalid {
        /// A command ID recovered from a well-formed JSON object, if available.
        command_id: Option<u64>,
    },
}

/// Decodes and validates a client frame.
///
/// # Errors
///
/// Returns a typed error for oversized, malformed, or unsupported frames.
pub fn decode_client(text: &str) -> Result<ClientMessage, DecodeError> {
    if text.len() > MAX_INBOUND_BYTES {
        return Err(DecodeError::Oversized);
    }
    if let Ok(decoded) = serde_json::from_str::<ClientMessage>(text) {
        // Serde's internally tagged unit variants do not reject extra fields.
        if let ClientMessage::Command {
            command_id,
            command,
            ..
        } = &decoded
            && command.is_unit()
            && !serde_json::from_str::<Value>(text).is_ok_and(|value| {
                value
                    .get("command")
                    .and_then(Value::as_object)
                    .is_some_and(|fields| fields.len() == 1)
            })
        {
            return Err(DecodeError::Invalid {
                command_id: Some(*command_id),
            });
        }
        return Ok(decoded);
    }
    let command_id = serde_json::from_str::<Value>(text)
        .ok()
        .filter(|value| value.get("type").and_then(Value::as_str) == Some("command"))
        .and_then(|value| value.get("command_id").and_then(Value::as_u64));
    Err(DecodeError::Invalid { command_id })
}

/// Encodes a client application frame.
///
/// # Errors
///
/// Returns a serialization error if JSON encoding fails.
pub fn encode_client(message: &ClientMessage) -> serde_json::Result<String> {
    serde_json::to_string(message)
}

fn valid_picture(picture: u8) -> Result<Option<Picture>, WireRejection> {
    if picture == 0 {
        Ok(None)
    } else {
        Picture::new(picture)
            .map(Some)
            .ok_or(WireRejection::InvalidCommand)
    }
}
