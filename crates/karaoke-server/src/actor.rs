//! Single-writer session actor and its mailbox.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io,
    time::Duration,
};

use karaoke_core::{
    Applied, ClientId, Command, Ctx, DisplayName, EntryId, Event, PlayToken, PlaybackObservation,
    SongId, State, Volume, apply, apply_player_event, register_singer,
};
use karaoke_jobs::JobId;
use karaoke_protocol::{
    DiagnosticOutcome, DiagnosticRecord, Diagnostics, ErrorCode, Intent, LibraryPage, LibraryQuery,
    PublicState, ServerMessage, SessionToken, VERSION, WireAudioMode, WireEvent, WireRejection,
    WireRole,
};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::{
    download_worker::DownloadTask,
    library_worker::Scanned,
    player_worker::{AudioRequest, Desired, SeekRequest, TuningRequest},
    separator_worker::{CatalogUpdate, Preparation, Reconciled},
};

mod audio;
mod downloads;
mod edits;
mod goodbye;
#[cfg(test)]
mod goodbye_tests;
pub mod host_gate;
#[cfg(test)]
mod host_gate_tests;
#[cfg(test)]
mod instrumental_tests;
mod instrumentals;
#[cfg(test)]
mod join_qr_tests;
mod library;
mod lyric_style;
#[cfg(test)]
mod lyric_style_tests;
mod lyric_sync;
#[cfg(test)]
mod lyric_sync_tests;
mod lyrics;
mod mailbox;
mod maintenance;
#[cfg(test)]
mod maintenance_tests;
mod normalization;
#[cfg(test)]
mod notice_tests;
mod notices;
mod parsed_titles;
#[cfg(test)]
mod parsed_titles_tests;
#[cfg(test)]
mod player_tests;
mod plays;
#[cfg(test)]
mod plays_tests;
mod quality;
#[cfg(test)]
mod quality_tests;
mod recent;
mod seek;
mod singers;
#[cfg(test)]
mod singers_tests;
mod song_details;
#[cfg(test)]
mod song_details_tests;
mod space;
#[cfg(test)]
mod space_tests;
mod streaks;
#[cfg(test)]
mod streaks_tests;
#[cfg(test)]
mod subtitle_tests;
mod subtitles;
#[cfg(test)]
mod title_parser_tests;
mod tuning;
#[cfg(test)]
mod tuning_tests;
mod waveform;
use audio::Audio;
use downloads::Downloads;
use edits::{Edits, Renames};
use instrumentals::Instrumentals;
use library::Library;
use recent::Recent;

pub(crate) const MAILBOX_CAPACITY: usize = 256;
pub(crate) const OUTBOUND_CAPACITY: usize = 64;
const DEDUPE_CAPACITY: usize = 256;
const SINGER_CAPACITY: usize = 1024;
const CONNECTION_CAPACITY: usize = 256;
type TokenSource = fn(u64) -> Result<SessionToken, ErrorCode>;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct ConnectionId(u64);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ReceiptRequest {
    pub(crate) command_id: u64,
    pub(crate) expected_revision: Option<u64>,
    pub(crate) command: Intent,
}

/// A WebSocket connection that asks to join the session.
pub(crate) struct JoinRequest {
    pub(crate) role: WireRole,
    pub(crate) token: Option<SessionToken>,
    /// A LAN Host connection while the host set a PIN: it joins as a guest until its
    /// participant entered the PIN this session.
    pub(crate) pin_gated: bool,
    pub(crate) outbound: mpsc::Sender<ServerMessage>,
    pub(crate) cancelled: CancellationToken,
    pub(crate) response: oneshot::Sender<Option<ConnectionId>>,
}

pub(crate) enum Message {
    Join(JoinRequest),
    Command {
        connection: ConnectionId,
        request: ReceiptRequest,
    },
    Disconnect(ConnectionId),
    Inspect(oneshot::Sender<Diagnostics>),
    Authenticate(SessionToken, oneshot::Sender<bool>),
    /// A LAN phone asks to open Host controls while the host set a PIN.
    HostAccess {
        token: SessionToken,
        attempt: host_gate::PinAttempt,
        now: tokio::time::Instant,
        reply: oneshot::Sender<host_gate::HostAccess>,
    },
    #[cfg(test)]
    LibraryScanned(io::Result<Scanned>),
    LibraryScannedAt(u64, io::Result<Scanned>),
    RenameFinished(io::Result<()>),
    DeleteFinished(io::Result<()>),
    PlayerObserved(PlaybackObservation),
    StartupAudioLoaded(PlayToken, WireAudioMode),
    AudioFinished(PlayToken, WireAudioMode, bool),
    SeekDuration(PlayToken, Duration),
    SeekFailed(SeekRequest),
    TuningFinished(TuningRequest, bool),
    Loudness(LoudnessMessage),
    TuningSource(
        PlayToken,
        Option<crate::player_worker::remembered::SourceVersion>,
        oneshot::Sender<crate::player_worker::remembered::Settings>,
    ),
    StartupTuningFinished(PlayToken, crate::player_worker::remembered::Settings),
    Subtitles(SubtitleMessage),
    LyricsFound(
        crate::lyrics_worker::Lookup,
        Result<Vec<karaoke_protocol::RetrievedLyrics>, karaoke_protocol::LyricStatus>,
    ),
    LyricsInstalled(crate::player_worker::lyrics::Installed),
    DownloadFinished(JobId, Result<SongId, karaoke_jobs::JobStatus>),
    /// Titles of videos a `YouTube` search just returned, for queue labels.
    SearchTitles(Vec<(karaoke_jobs::VideoId, String)>),
    InstrumentalFinished(SongId, Preparation),
    InstrumentalsReconciled(Reconciled),
    /// The worker removed these songs' instrumentals to make room for the song it is preparing.
    InstrumentalsRemoved(Vec<SongId>),
    /// Each song file's size in bytes, read just after a scan.
    LibrarySizes(BTreeMap<SongId, u64>),
    BrowseLibrary {
        query: LibraryQuery,
        reply: oneshot::Sender<LibraryPage>,
    },
    Details(DetailsMessage),
    Titles(TitleMessage),
}

/// One title for the local title parser to split.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TitleAsk {
    pub(crate) song: SongId,
    pub(crate) title: String,
}

/// Messages between the actor and the optional local title parser.
pub(crate) enum TitleMessage {
    /// The parser asks for a title the rules could not split, while the room is idle.
    Next(oneshot::Sender<Option<TitleAsk>>),
    /// The model's artist and title for one title, unchecked, or none when its
    /// answer was not one.
    Answered(TitleAsk, Option<(Option<String>, String)>),
    /// Ollama could not be reached or refused; the parser tries again at this
    /// time, in seconds since the Unix epoch.
    Unreachable(Option<i64>),
}

/// The actor's answer when the details worker asks for work.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DetailsTurn {
    /// Fill in this older download.
    Fetch(karaoke_jobs::VideoId),
    /// Nothing to do now; ask again after the usual pause.
    Wait,
    /// A host's refresh waits for downloads to finish; ask again soon.
    Soon,
    /// A download was blocked by `YouTube` since the last ask; pause longer.
    BackOff,
}

/// Messages between the actor and the idle-only details worker.
pub(crate) enum DetailsMessage {
    /// The worker asks for a video to fill in, while the room is idle.
    Next(oneshot::Sender<DetailsTurn>),
    /// The worker finished one fetch, successfully or not.
    Fetched(bool),
}

pub(crate) struct SubtitleSource {
    pub(crate) tracks: Vec<karaoke_protocol::WireSubtitleTrack>,
    pub(crate) local: BTreeMap<u32, crate::player_worker::remembered::SourceVersion>,
    pub(crate) default: karaoke_core::SubtitleChoice,
}

pub(crate) enum SubtitleMessage {
    Source(
        PlayToken,
        SubtitleSource,
        oneshot::Sender<(
            Option<karaoke_core::SubtitleChoice>,
            karaoke_core::LyricOffset,
        )>,
    ),
    Loaded(
        PlayToken,
        karaoke_core::SubtitleChoice,
        SubtitleRestore,
        karaoke_core::LyricOffset,
    ),
    /// The timed lines read from one local lyric track of a load (LYR-TAP01).
    Lines(PlayToken, u32, Vec<karaoke_core::TimedLine>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SubtitleRestore {
    Retained,
    FellBack,
}

pub(crate) enum LoudnessMessage {
    Analyzed(
        crate::loudness_worker::Job,
        Option<crate::loudness_worker::RawAnalysis>,
    ),
    /// Stream details read before a song's original loudness analysis.
    Probed(SongId, karaoke_jobs::MediaQuality),
    Applied(PlayToken, WireAudioMode, bool, u64),
    SourceMismatch(
        PlayToken,
        WireAudioMode,
        (
            crate::player_worker::remembered::SourceVersion,
            crate::player_worker::remembered::SourceVersion,
        ),
        bool,
    ),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Outcome {
    Accepted(u64),
    Rejected(WireRejection),
}

struct Connection {
    singer: ClientId,
    role: WireRole,
    outbound: mpsc::Sender<ServerMessage>,
    cancelled: CancellationToken,
}

struct Receipt {
    request: ReceiptRequest,
    outcome: Outcome,
}

pub(crate) struct Session {
    state: State,
    issue_token: TokenSource,
    tokens: BTreeMap<SessionToken, ClientId>,
    receipts: BTreeMap<ClientId, VecDeque<Receipt>>,
    connections: BTreeMap<ConnectionId, Connection>,
    recent: Recent,
    library: Library,
    renames: Renames,
    edits: Edits,
    downloads: Downloads,
    instrumentals: Instrumentals,
    audio: Audio,
    seek: seek::Seek,
    tuning: tuning::Tuning,
    subtitles: subtitles::Subtitles,
    lyrics: lyrics::Lyrics,
    normalization: normalization::Normalization,
    qualities: quality::Qualities,
    plays: plays::Plays,
    space: space::Space,
    streaks: streaks::Streaks,
    names: song_details::Names,
    title_parser: parsed_titles::TitleParser,
    player: Option<watch::Sender<Desired>>,
    join_qr: Option<watch::Sender<bool>>,
    lyric_style: Option<watch::Sender<karaoke_core::LyricStyle>>,
    notices: notices::Notices,
    host_gate: host_gate::HostGate,
    last_connection: u64,
    last_singer: u64,
    last_entry: u64,
    /// The last revision that changed more than the playback position. An expected revision is
    /// stale only when something other than position updates happened since it.
    edited_revision: u64,
}

impl Session {
    pub(crate) fn new(catalog: BTreeSet<SongId>) -> Self {
        Self::from_state(State::new(catalog, BTreeMap::new()))
    }

    fn from_state(state: State) -> Self {
        Self {
            state,
            issue_token: issue_os_token,
            tokens: BTreeMap::new(),
            receipts: BTreeMap::new(),
            connections: BTreeMap::new(),
            recent: Recent::default(),
            library: Library::default(),
            renames: Renames::default(),
            edits: Edits::default(),
            downloads: Downloads::default(),
            instrumentals: Instrumentals::default(),
            audio: Audio::default(),
            seek: seek::Seek::default(),
            tuning: tuning::Tuning::default(),
            subtitles: subtitles::Subtitles::default(),
            lyrics: lyrics::Lyrics::default(),
            normalization: normalization::Normalization::default(),
            qualities: quality::Qualities::default(),
            plays: plays::Plays::default(),
            space: space::Space::default(),
            streaks: streaks::Streaks::default(),
            names: song_details::Names::default(),
            title_parser: parsed_titles::TitleParser::default(),
            player: None,
            join_qr: None,
            lyric_style: None,
            notices: notices::Notices::default(),
            host_gate: host_gate::HostGate::default(),
            last_connection: 0,
            last_singer: 0,
            last_entry: 0,
            edited_revision: 0,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_token_source(catalog: BTreeSet<SongId>, issue_token: TokenSource) -> Self {
        Self {
            issue_token,
            ..Self::new(catalog)
        }
    }

    /// Connects the TV's join QR switch, starting from the session's current choice.
    fn attach_join_qr(&mut self, sender: watch::Sender<bool>) {
        sender.send_replace(self.state.join_qr());
        self.join_qr = Some(sender);
    }

    fn authenticate(&self, token: SessionToken, reply: oneshot::Sender<bool>) {
        if reply.send(self.tokens.contains_key(&token)).is_err() {
            debug!("authentication requester disconnected");
        }
    }

    pub(crate) fn join(
        &mut self,
        role: WireRole,
        token: Option<SessionToken>,
        outbound: mpsc::Sender<ServerMessage>,
        cancelled: CancellationToken,
    ) -> Option<ConnectionId> {
        if cancelled.is_cancelled() {
            return None;
        }
        let id = ConnectionId(self.last_connection.checked_add(1)?);
        // Reserve both initial frames before registering a singer. The same
        // actor turn installs the connection before any later revision.
        let mut initial = outbound.try_reserve_many(2).ok()?;
        let singer = match (self.connections.len() < CONNECTION_CAPACITY, token) {
            (false, _) => Err(ErrorCode::Unavailable),
            (true, Some(token)) => self
                .tokens
                .get(&token)
                .copied()
                .map(|singer| (singer, None))
                .ok_or(ErrorCode::InvalidSession),
            (true, None) => self
                .create_singer()
                .map(|(singer, token)| (singer, Some(token))),
        };
        let (singer, issued) = match singer {
            Ok(identity) => identity,
            Err(code) => {
                initial.next()?.send(ServerMessage::Error {
                    protocol_version: VERSION,
                    code,
                });
                return None;
            }
        };
        initial.next()?.send(ServerMessage::Welcome {
            protocol_version: VERSION,
            client_id: singer.get(),
            role,
            token: issued,
            build: crate::build_info::BuildInfo::current().label(),
        });
        initial.next()?.send(ServerMessage::Snapshot {
            protocol_version: VERSION,
            revision: self.state.revision().get(),
            state: PublicState::from(&self.state),
        });
        drop(initial);
        self.send_feature_state(&outbound, role, singer)?;
        self.connections.insert(
            id,
            Connection {
                singer,
                role,
                outbound,
                cancelled,
            },
        );
        self.last_connection = id.0;
        debug!(
            client_id = singer.get(),
            connection_id = id.0,
            ?role,
            "connection joined"
        );
        Some(id)
    }

    fn send_feature_state(
        &self,
        outbound: &mpsc::Sender<ServerMessage>,
        role: WireRole,
        singer: ClientId,
    ) -> Option<()> {
        if self.join_qr.is_some() {
            outbound
                .try_send(ServerMessage::JoinQr {
                    protocol_version: VERSION,
                    visible: self.state.join_qr(),
                })
                .ok()?;
        }
        if self.downloads.enabled() {
            outbound
                .try_send(ServerMessage::DownloadsAvailable {
                    protocol_version: VERSION,
                })
                .ok()?;
            if role == WireRole::Host {
                outbound.try_send(self.downloads.host_queue()).ok()?;
            }
        }
        if let Some(frame) = self.seek_snapshot() {
            outbound.try_send(frame).ok()?;
        }
        if let Some(frame) = self.streak_snapshot() {
            outbound.try_send(frame).ok()?;
        }
        for frame in self.waveform_snapshot() {
            outbound.try_send(frame).ok()?;
        }
        if role == WireRole::Host {
            for frame in self.host_settings_snapshots().into_iter().flatten() {
                outbound.try_send(frame).ok()?;
            }
        }
        for status in self.downloads.latest(singer) {
            outbound.try_send(status).ok()?;
        }
        for frame in self.instrumentals.connection_frames() {
            outbound.try_send(frame).ok()?;
        }
        if let Some(frame) = self.audio_snapshot() {
            outbound.try_send(frame).ok()?;
        }
        if let Some(frame) = self.tuning_snapshot() {
            outbound.try_send(frame).ok()?;
        }
        if let Some(frame) = self.practice_loop_snapshot() {
            outbound.try_send(frame).ok()?;
        }
        if let Some(frame) = self.subtitle_snapshot() {
            outbound.try_send(frame).ok()?;
        }
        if let Some(frame) = self.lyric_snapshot() {
            outbound.try_send(frame).ok()?;
        }
        if let Some(frame) = self.lyric_lines_snapshot() {
            outbound.try_send(frame).ok()?;
        }
        if let Some(frame) = self.lyrics.frame(singer, self.lyric_duration()) {
            outbound.try_send(frame).ok()?;
        }
        Some(())
    }

    fn create_singer(&mut self) -> Result<(ClientId, SessionToken), ErrorCode> {
        if self.tokens.len() >= SINGER_CAPACITY {
            return Err(ErrorCode::Unavailable);
        }
        let id = self
            .last_singer
            .checked_add(1)
            .ok_or(ErrorCode::Unavailable)?;
        let token = (self.issue_token)(id)?;
        if self.tokens.contains_key(&token) {
            return Err(ErrorCode::Unavailable);
        }
        let singer = ClientId::new(id);
        let joined = register_singer(
            &self.state,
            singer,
            DisplayName::new(format!("Singer {id}")),
        )
        .map_err(|reason| {
            warn!(%reason, "singer registration failed");
            ErrorCode::Unavailable
        })?;
        self.tokens.insert(token, singer);
        self.last_singer = id;
        self.publish(joined);
        Ok((singer, token))
    }

    pub(crate) fn disconnect(&mut self, id: ConnectionId) {
        self.edits.disconnect(id);
        if let Some(connection) = self.connections.remove(&id) {
            connection.cancelled.cancel();
            debug!(
                connection_id = id.0,
                client_id = connection.singer.get(),
                "connection removed"
            );
        }
    }

    pub(crate) fn command(&mut self, id: ConnectionId, request: ReceiptRequest) {
        let Some(connection) = self.connections.get(&id) else {
            return;
        };
        let (singer, role) = (connection.singer, connection.role);
        let command_id = request.command_id;
        let outcome = if let Some(outcome) = self.cached(singer, role, &request) {
            outcome
        } else if let Some(retry) = self.edits.retry(singer, role, id, &request) {
            match retry {
                Ok(()) => return,
                Err(reason) => Outcome::Rejected(reason),
            }
        } else {
            let Some(outcome) = self.evaluate(id, singer, role, &request) else {
                return;
            };
            self.remember(singer, request, outcome);
            outcome
        };
        self.reply(id, singer, command_id, outcome);
    }

    fn remember(&mut self, singer: ClientId, request: ReceiptRequest, outcome: Outcome) {
        if outcome != Outcome::Rejected(WireRejection::Busy) {
            let history = self.receipts.entry(singer).or_default();
            if history.len() == DEDUPE_CAPACITY {
                history.pop_front();
            }
            history.push_back(Receipt { request, outcome });
        }
    }

    fn reply(&mut self, id: ConnectionId, singer: ClientId, command_id: u64, outcome: Outcome) {
        let diagnostic = match outcome {
            Outcome::Accepted(revision) => DiagnosticOutcome::Accepted { revision },
            Outcome::Rejected(reason) => DiagnosticOutcome::Rejected { reason },
        };
        self.recent.record(DiagnosticRecord {
            client_id: singer.get(),
            connection_id: id.0,
            command_id,
            revision: self.state.revision().get(),
            outcome: diagnostic,
        });
        let message = match outcome {
            Outcome::Accepted(revision) => ServerMessage::Accepted {
                protocol_version: VERSION,
                command_id,
                revision,
            },
            Outcome::Rejected(reason) => ServerMessage::Rejected {
                protocol_version: VERSION,
                command_id,
                reason,
            },
        };
        debug!(
            client_id = singer.get(),
            connection_id = id.0,
            command_id,
            revision = self.state.revision().get(),
            ?outcome,
            "command evaluated"
        );
        if self
            .connections
            .get(&id)
            .is_some_and(|connection| connection.outbound.try_send(message).is_err())
        {
            self.disconnect(id);
        }
    }

    fn cached(
        &self,
        singer: ClientId,
        role: WireRole,
        request: &ReceiptRequest,
    ) -> Option<Outcome> {
        self.receipts
            .get(&singer)?
            .iter()
            .find(|receipt| receipt.request.command_id == request.command_id)
            .map(|receipt| {
                if role != WireRole::Host
                    && (request.command.requires_host() || receipt.request.command.requires_host())
                {
                    Outcome::Rejected(WireRejection::Forbidden)
                } else if receipt.request == *request {
                    receipt.outcome
                } else {
                    Outcome::Rejected(WireRejection::Conflict)
                }
            })
    }

    fn evaluate(
        &mut self,
        id: ConnectionId,
        singer: ClientId,
        role: WireRole,
        request: &ReceiptRequest,
    ) -> Option<Outcome> {
        if role != WireRole::Host && request.command.requires_host() {
            return Some(Outcome::Rejected(WireRejection::Forbidden));
        }
        if request.expected_revision.is_some_and(|expected| {
            expected < self.edited_revision || expected > self.state.revision().get()
        }) {
            return Some(Outcome::Rejected(WireRejection::Stale));
        }
        if let Some(outcome) = self
            .song_details_intent(&request.command)
            .or_else(|| self.title_parser_intent(&request.command))
            .or_else(|| self.maintenance_intent(&request.command))
            .or_else(|| self.streak_counter_intent(&request.command))
            .or_else(|| self.add_singer_intent(&request.command))
        {
            return Some(outcome);
        }
        if matches!(
            request.command,
            Intent::RenameSong { .. } | Intent::DeleteSong { .. }
        ) {
            return self
                .start_edit(id, singer, role, request)
                .err()
                .map(Outcome::Rejected);
        }
        Some(self.apply_intent(id, singer, role, &request.command))
    }

    fn apply_intent(
        &mut self,
        id: ConnectionId,
        singer: ClientId,
        role: WireRole,
        intent: &Intent,
    ) -> Outcome {
        if let Some(outcome) = self.download_command(singer, role.into(), intent) {
            return outcome;
        }
        if matches!(intent, Intent::SetJoinQr { .. }) && self.join_qr.is_none() {
            return Outcome::Rejected(WireRejection::InvalidCommand);
        }
        let command = match self.admit(intent) {
            Ok(command) => command,
            Err(reason) => return Outcome::Rejected(reason),
        };
        if let Command::AddToQueue(song) | Command::AddToQueueFor(song, _) = &command
            && self.edits.reserves(song)
        {
            return Outcome::Rejected(WireRejection::Busy);
        }
        let tuning = if let Command::Tune(token, change) = command {
            Some((token, change))
        } else {
            None
        };
        let adding = matches!(command, Command::AddToQueue(_) | Command::AddToQueueFor(..));
        let rescanning = matches!(command, Command::RescanLibrary);
        let resume = matches!(command, Command::UndoSkip)
            .then(|| self.state.undo_skip_position())
            .flatten();
        let entry_id = self.last_entry.checked_add(1).map(EntryId::new);
        let applied = apply(
            &self.state,
            command,
            &Ctx {
                client: singer,
                role: role.into(),
                entry_id,
            },
        );
        match applied {
            Ok(applied) => {
                if let Some(outcome) = self.player_control(id, intent, tuning) {
                    return outcome;
                }
                if let Intent::SelectAudio { play_token, mode } = *intent
                    && let Err(reason) = self.request_audio(id, PlayToken::new(play_token), mode)
                {
                    return Outcome::Rejected(reason);
                }
                if rescanning {
                    if let Err(reason) = self.library.request() {
                        return Outcome::Rejected(reason);
                    }
                    self.retry_instrumentals_on_scan();
                }
                if let Some(entry) = entry_id.filter(|_| adding) {
                    self.last_entry = entry.get();
                }
                let revision = applied.state.revision().get();
                self.publish_resuming(applied, resume, id, notices::cause(intent, singer));
                Outcome::Accepted(revision)
            }
            Err(reason) => Outcome::Rejected(reason.into()),
        }
    }

    /// Publishes an accepted change; after an undone skip, the new load resumes where it was.
    fn publish_resuming(
        &mut self,
        applied: Applied,
        resume: Option<Duration>,
        id: ConnectionId,
        cause: crate::tv_notices::Cause,
    ) {
        let resumed = applied.state.current().map(|current| current.play_token);
        self.notices.cause = cause;
        self.publish(applied);
        if let (Some(position), Some(token)) = (resume, resumed) {
            self.resume_after_load(token, position, id);
        }
    }

    fn player_control(
        &mut self,
        id: ConnectionId,
        intent: &Intent,
        tuning: Option<(PlayToken, karaoke_core::PitchTempoChange)>,
    ) -> Option<Outcome> {
        let result = if matches!(
            intent,
            Intent::FindLyrics { .. } | Intent::ChooseLyrics { .. }
        ) {
            self.lyrics_command(id, intent)
        } else if let Some((token, change)) = tuning {
            self.request_tuning(id, token, change)
        } else if let Intent::SyncLyricLine {
            play_token,
            track_id,
            line,
            position_ms,
        } = *intent
        {
            self.sync_lyric_line(
                id,
                PlayToken::new(play_token),
                karaoke_core::SubtitleChoice::new(track_id),
                (line, position_ms),
            )
        } else if let Intent::Seek {
            play_token,
            position_ms,
        } = *intent
        {
            self.seek_leaving_loop(id, PlayToken::new(play_token), position_ms)
        } else if let Intent::SetNormalization { enabled } = *intent {
            self.set_normalization(enabled)
        } else if let Intent::SetNormalizationParameter { parameter, value } = *intent {
            self.change_normalization(parameter, value)
        } else if *intent == Intent::ResetNormalization {
            self.save_normalization(karaoke_core::NormalizationSettings::default())
        } else if let Intent::SetLyricStyle { size, position } = *intent {
            self.set_lyric_style(karaoke_core::LyricStyle { size, position })
        } else {
            return None;
        };
        Some(match result {
            Ok(()) => Outcome::Accepted(self.state.revision().get()),
            Err(reason) => Outcome::Rejected(reason),
        })
    }

    fn publish(&mut self, applied: Applied) {
        let cause = std::mem::take(&mut self.notices.cause);
        if applied.events.is_empty() {
            return;
        }
        self.announce(&applied, cause);
        let catalog_changed = self.state.catalog_revision() != applied.state.catalog_revision();
        let token = |state: &State| state.current().map(|current| current.play_token);
        let load_changed = token(&self.state) != token(&applied.state);
        self.forget_removed(&applied.events);
        if self.state.join_qr() != applied.state.join_qr()
            && let Some(overlay) = &self.join_qr
        {
            overlay.send_replace(applied.state.join_qr());
        }
        self.state = applied.state;
        if !applied
            .events
            .iter()
            .all(|event| matches!(event, Event::PlaybackPosition { .. }))
        {
            self.edited_revision = self.state.revision().get();
        }
        if load_changed {
            self.reset_audio();
            self.reset_tuning();
            self.lyrics.reset();
            self.reset_normalization();
        }
        self.update_player();
        let revision = self.state.revision().get();
        let frame = ServerMessage::Event {
            protocol_version: VERSION,
            revision,
            events: applied.events.iter().map(WireEvent::from).collect(),
        };
        self.connections.retain(|id, connection| {
            if connection.outbound.try_send(frame.clone()).is_ok() {
                return true;
            }
            connection.cancelled.cancel();
            self.edits.disconnect(*id);
            debug!(
                client_id = connection.singer.get(),
                connection_id = id.0,
                revision,
                "outbound connection dropped"
            );
            false
        });
        if load_changed {
            self.publish_load();
        }
        if catalog_changed {
            self.prune_tuning();
            self.reconcile_instrumentals();
            self.reconcile_loudness();
            self.refresh_library_space();
        }
        self.schedule_instrumental();
    }

    /// Tells phones what belongs to the song that now loads, or that nothing does.
    fn publish_load(&mut self) {
        self.publish_audio();
        self.publish_tuning();
        self.update_normalization();
        self.publish_streak();
    }

    fn forget_removed(&mut self, events: &[Event]) {
        self.downloads.forget_removed_entries(events);
        self.forget_removed_singers(events);
    }

    /// Retires the tokens, receipts and connections of singers the host removed. Their
    /// phones hear that the session is no longer valid and show the join prompt.
    fn forget_removed_singers(&mut self, events: &[Event]) {
        for event in events {
            let Event::SingerRemoved(singer) = event else {
                continue;
            };
            self.streaks.forget(*singer);
            self.tokens.retain(|_, owner| owner != singer);
            self.receipts.remove(singer);
            let removed: Vec<ConnectionId> = self
                .connections
                .iter()
                .filter(|(_, connection)| connection.singer == *singer)
                .map(|(id, _)| *id)
                .collect();
            for id in removed {
                if let Some(connection) = self.connections.get(&id)
                    && connection
                        .outbound
                        .try_send(ServerMessage::Error {
                            protocol_version: VERSION,
                            code: ErrorCode::InvalidSession,
                        })
                        .is_err()
                {
                    debug!(connection_id = id.0, "removed singer's notice dropped");
                }
                self.disconnect(id);
            }
        }
    }

    fn update_player(&self) {
        if let Some(player) = &self.player {
            let mut desired = Desired::from(&self.state);
            if self.audio.starting_instrumental
                && let Some(track) = &mut desired.track
            {
                track.mode = crate::player_worker::Mode::LoadingInstrumental;
            }
            player.send_if_modified(|previous| {
                if *previous == desired {
                    return false;
                }
                *previous = desired;
                true
            });
        }
    }

    pub(crate) fn diagnostics(&self) -> Diagnostics {
        self.recent.snapshot(&self.state)
    }

    fn player_observed(&mut self, observation: PlaybackObservation) {
        if let PlaybackObservation::Position { token, elapsed } = observation {
            self.note_progress(token, elapsed);
        }
        match apply_player_event(&self.state, observation) {
            Ok(applied) => {
                self.publish(applied);
                // A load that finished while its instrumental became ready can switch now.
                self.switch_to_preferred_audio();
            }
            Err(reason) => {
                warn!(%reason, revision = self.state.revision().get(), "player observation rejected");
            }
        }
    }
}

fn issue_os_token(_id: u64) -> Result<SessionToken, ErrorCode> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| {
        warn!(%error, "session token generation failed");
        ErrorCode::Unavailable
    })?;
    Ok(SessionToken::new(bytes))
}

pub(crate) async fn run(
    mut receiver: mpsc::Receiver<Message>,
    shutdown: CancellationToken,
    catalog: BTreeSet<SongId>,
) {
    mailbox::drive(&mut receiver, &shutdown, Session::new(catalog)).await;
}

#[cfg(test)]
pub(crate) async fn run_with_library(
    receiver: mpsc::Receiver<Message>,
    shutdown: CancellationToken,
    requests: mpsc::Sender<()>,
    player: watch::Sender<Desired>,
    volume: Volume,
) {
    run_with_workers(
        receiver,
        shutdown,
        LibraryWorkers {
            requests,
            player,
            volume,
            download: None,
            rename: None,
            delete: None,
            separator: None,
            normalization: None,
            normalization_settings: None,
            video_timing: None,
            subtitle_settings: None,
            records: SongRecords::default(),
            screen: TvChannels::default(),
            lyrics: None,
        },
        None,
        None,
    )
    .await;
}

pub(crate) struct DownloadChannels {
    pub(crate) work: mpsc::Sender<DownloadTask>,
    pub(crate) scan_generation: watch::Sender<u64>,
    /// Wakes the details worker when a host asks for a refresh.
    pub(crate) details_wake: std::sync::Arc<tokio::sync::Notify>,
}

pub(crate) struct SeparatorChannels {
    pub(crate) prepare: mpsc::Sender<SongId>,
    /// Ready instrumentals the worker may remove to make room for the job it is given next,
    /// sung longest ago first.
    pub(crate) room: watch::Sender<std::sync::Arc<[SongId]>>,
    pub(crate) catalog: watch::Sender<Option<CatalogUpdate>>,
    pub(crate) audio: mpsc::Sender<AudioRequest>,
}

pub(crate) type NormalizationChannels = (
    mpsc::Sender<crate::loudness_worker::Job>,
    watch::Sender<crate::player_worker::normalization::Plan>,
);

pub(crate) type LyricsWorkers = (
    mpsc::Sender<crate::lyrics_worker::Lookup>,
    mpsc::Sender<crate::player_worker::lyrics::Install>,
);

pub(crate) struct LibraryWorkers {
    pub(crate) requests: mpsc::Sender<()>,
    pub(crate) player: watch::Sender<Desired>,
    pub(crate) volume: Volume,
    pub(crate) download: Option<DownloadChannels>,
    pub(crate) separator: Option<SeparatorChannels>,
    pub(crate) rename: Option<mpsc::Sender<karaoke_library::SongRename>>,
    pub(crate) delete: Option<mpsc::Sender<SongId>>,
    pub(crate) normalization: Option<NormalizationChannels>,
    pub(crate) normalization_settings: Option<crate::normalization_settings::Persistence>,
    pub(crate) video_timing: Option<crate::player_worker::remembered::persistence::Persistence>,
    pub(crate) subtitle_settings: Option<crate::player_worker::remembered::subtitles::Persistence>,
    pub(crate) records: SongRecords,
    pub(crate) screen: TvChannels,
    pub(crate) lyrics: Option<LyricsWorkers>,
}

/// What the room keeps about songs, each saved as it changes.
#[derive(Default)]
pub(crate) struct SongRecords {
    pub(crate) play_counts: Option<crate::play_counts::Persistence>,
    pub(crate) last_sung: Option<crate::play_counts::LastSungPersistence>,
    pub(crate) song_names: Option<crate::song_names::Persistence>,
    pub(crate) parsed_titles: Option<crate::song_names::Persistence>,
    pub(crate) title_parser: Option<TitleParserSetup>,
}

/// What the host sees and steers of the local title parser.
pub(crate) struct TitleParserSetup {
    /// The Ollama model it asks.
    pub(crate) model: String,
    /// Whether the host paused it, saved as it changes.
    pub(crate) paused: (bool, watch::Sender<bool>),
    /// Wakes the parser early when the host resumes it or asks again.
    pub(crate) wake: std::sync::Arc<tokio::sync::Notify>,
}

/// The actor's ways of changing what the TV draws over a song.
#[derive(Default)]
pub(crate) struct TvChannels {
    pub(crate) join_qr: Option<watch::Sender<bool>>,
    pub(crate) notices: Option<mpsc::Sender<crate::tv_notices::TvMessage>>,
    pub(crate) lyric_style: Option<watch::Sender<karaoke_core::LyricStyle>>,
    /// Whether songs show singer streaks (`KARAOKE_STREAK_ENABLED`).
    pub(crate) streaks: bool,
}

impl Session {
    fn configure_records(&mut self, records: SongRecords) {
        if let Some((names, sender)) = records.song_names {
            self.names.configure(names, sender);
        }
        self.names.configure_parsed(records.parsed_titles);
        self.title_parser.configure(records.title_parser);
        if let Some((counts, sender)) = records.play_counts {
            self.plays.configure(counts, sender);
        }
        if let Some(last_sung) = records.last_sung {
            self.plays
                .configure_last_sung(last_sung, crate::play_counts::unix_now);
        }
    }
}

pub(crate) async fn run_with_workers(
    mut receiver: mpsc::Receiver<Message>,
    shutdown: CancellationToken,
    workers: LibraryWorkers,
    seeks: Option<mpsc::Sender<SeekRequest>>,
    tuning: Option<mpsc::Sender<TuningRequest>>,
) {
    let mut state = State::new_with_volume(BTreeSet::new(), BTreeMap::new(), workers.volume);
    if workers.screen.join_qr.is_none() {
        state = state.without_join_qr();
    }
    let mut session = Session::from_state(state);
    session.library.configure(workers.requests);
    session.space.limit = crate::settings::get().library_limit_bytes();
    session.player = Some(workers.player);
    if let Some(sender) = workers.screen.join_qr {
        session.attach_join_qr(sender);
    }
    session.notices.sender = workers.screen.notices;
    session.lyric_style = workers.screen.lyric_style;
    session.streaks.enabled = workers.screen.streaks;
    session.lyrics.workers = workers.lyrics;
    session.seek.worker = seeks;
    session.tuning.worker = tuning;
    if let Some(persistence) = workers.video_timing {
        session.tuning.configure_persistence(persistence);
    }
    if let Some(persistence) = workers.subtitle_settings {
        session.subtitles.configure(persistence);
    }
    if let Some((settings, sender)) = workers.normalization_settings {
        session.normalization.settings = settings;
        session.normalization.persistence = Some(sender);
    }
    session.configure_records(workers.records);
    if let Some((worker, player)) = workers.normalization {
        session.normalization.worker = Some(worker);
        session.normalization.player = Some(player);
    }
    if let Some(separator) = workers.separator {
        session.configure_separator(separator.prepare);
        session.configure_room(separator.room);
        session.enable_background_preparation(separator.catalog);
        session.configure_audio(separator.audio);
    }
    if let Some(download) = workers.download {
        session.downloads.configure(download.work);
        session.downloads.enable_scans(download.scan_generation);
        session.library.details_wake = Some(download.details_wake);
    }
    if let Some(rename) = workers.rename {
        session.renames.configure(rename);
    }
    if let Some(delete) = workers.delete {
        session.configure_deletes(delete);
    }
    mailbox::drive(&mut receiver, &shutdown, session).await;
}
