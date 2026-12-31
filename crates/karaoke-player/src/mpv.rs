use std::{
    collections::{BTreeSet, VecDeque},
    fs::File,
    io,
    os::{
        fd::{AsRawFd as _, OwnedFd},
        unix::net::UnixStream as SocketPair,
    },
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use karaoke_core::{LyricPosition, LyricStyle, PlayToken, Volume};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    process::{Child, Command},
    runtime::Handle,
    time::{Instant, timeout},
};

use crate::{Player, PlayerCaps, PlayerEvent};

mod audio;
mod events;
mod glow;
mod loudness;
mod reaction;
mod streak;
mod subtitles;
mod tuning;
mod window;
use audio::AudioTracks;
use events::IpcEvents;
use glow::GlowWidth;
pub use subtitles::SubtitleTrack;

#[cfg(test)]
mod tests;

const IPC_LIMIT: usize = 32 * 1024;
const IPC_WRITE_LIMIT: Duration = Duration::from_millis(500);
const STARTUP_LIMIT: Duration = Duration::from_secs(10);
const GRACEFUL_STOP: Duration = Duration::from_millis(250);
const FORCE_STOP: Duration = Duration::from_secs(2);
const SKIP_MESSAGE: &str = "karaoke-skip";

/// Video and audio outputs to use on the host.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MpvOutput {
    /// Play fullscreen using the host's display and audio devices.
    #[default]
    Fullscreen,
    /// Decode to null video and audio outputs for an engine smoke test.
    Headless,
}

/// Configuration for a supervised mpv process.
#[derive(Clone, Debug)]
pub struct MpvOptions {
    /// Executable path or name to search for on PATH.
    pub executable: PathBuf,
    /// Video and audio output mode.
    pub output: MpvOutput,
    /// Optional display output name for fullscreen playback.
    pub fullscreen_screen: Option<String>,
}

impl Default for MpvOptions {
    fn default() -> Self {
        Self {
            executable: PathBuf::from("mpv"),
            output: MpvOutput::Fullscreen,
            fullscreen_screen: None,
        }
    }
}

/// Blocking player facade for a dedicated worker, backed by Tokio subprocess supervision.
///
/// One subprocess and its private IPC stream keep the TV window open across
/// songs. Each load is a new generation inside that process, and the window
/// stays black between songs. A failed engine is replaced by a new process on
/// the next load. The worker must run outside Tokio's async task threads
/// because control methods block.
#[derive(Debug)]
pub struct MpvPlayer {
    runtime: Handle,
    options: MpvOptions,
    engine: Option<Engine>,
    volume: Option<Volume>,
    lyric_style: LyricStyle,
    /// The server's build, drawn faintly on the exit card.
    stamp: Option<String>,
}

/// What the persistent window currently shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Showing {
    /// A black window between songs.
    Nothing,
    /// A song generation.
    Song,
    /// The idle join screen.
    Idle,
}

impl MpvPlayer {
    /// Configures the player without starting a subprocess.
    #[must_use]
    pub const fn new(runtime: Handle, options: MpvOptions) -> Self {
        Self {
            runtime,
            options,
            engine: None,
            volume: None,
            lyric_style: LyricStyle::DEFAULT,
            stamp: None,
        }
    }

    /// Names the server's build in a corner of the exit card, now and in any later window.
    /// Only digits, letters, spaces and `+ . ·` are kept, so the text cannot style the card.
    pub fn set_build_stamp(&mut self, stamp: &str) {
        let kept: String = stamp
            .chars()
            .filter(|character| {
                character.is_ascii_alphanumeric() || [' ', '+', '.', '·'].contains(character)
            })
            .take(64)
            .collect();
        self.stamp = Some(kept).filter(|text| !text.trim().is_empty());
        if let Some(engine) = self.engine.as_mut() {
            engine.stamp.clone_from(&self.stamp);
        }
    }

    /// Loads a descriptor already opened by the media store.
    ///
    /// The player keeps the descriptor open for the whole generation, and mpv
    /// opens it through this process's descriptor table, so it cannot reopen
    /// the original path by name. The window of the preceding generation is
    /// reused, and a new process starts only when none is running.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the subprocess or its private IPC stream
    /// cannot start, or mpv rejects the load. The engine is then discarded.
    pub fn load_file(&mut self, media: File, token: PlayToken) -> io::Result<()> {
        let result = self.ensure_engine().and_then(|()| {
            let engine = self.engine.as_mut().ok_or(io::ErrorKind::NotConnected)?;
            self.runtime.block_on(engine.load_song(media, token))
        });
        if result.is_err() {
            self.close_engine();
        }
        result
    }

    /// Returns the generation owned by the running subprocess, if present.
    #[must_use]
    pub fn active_token(&self) -> Option<PlayToken> {
        self.engine
            .as_ref()
            .filter(|engine| engine.showing == Showing::Song)
            .map(|engine| engine.token)
    }

    /// Returns the process ID of the persistent TV window, if one is running.
    #[must_use]
    pub fn window_process(&self) -> Option<u32> {
        self.engine.as_ref().and_then(|engine| engine.child.id())
    }

    /// Stops the persistent window and its process.
    ///
    /// # Errors
    /// Returns an error if the process does not exit after termination.
    pub fn close(&mut self) -> io::Result<()> {
        self.engine
            .take()
            .map_or(Ok(()), |engine| self.runtime.block_on(engine.stop()))
    }

    /// Starts the persistent window unless a live one is already running.
    fn ensure_engine(&mut self) -> io::Result<()> {
        // A window that exited or cannot be checked is replaced.
        let alive = self
            .engine
            .as_mut()
            .is_some_and(|engine| matches!(engine.child.try_wait(), Ok(None)));
        if !alive {
            self.close_engine();
            let mut engine = self.runtime.block_on(Engine::start(
                &self.options,
                None,
                PlayToken::new(0),
                (self.volume, self.lyric_style),
            ))?;
            engine.stamp.clone_from(&self.stamp);
            self.engine = Some(engine);
        }
        Ok(())
    }

    /// Discards a failed engine. Its process is killed on drop if it does not exit.
    fn close_engine(&mut self) {
        drop(self.close());
    }

    /// Sets the size and position of text lyrics, now and in any later window.
    ///
    /// # Errors
    /// Returns an error if the running window rejects the change.
    pub fn set_lyric_style(&mut self, style: LyricStyle) -> io::Result<()> {
        self.lyric_style = style;
        if let Some(engine) = self.engine.as_mut() {
            let (scale, align) = lyric_style_values(style);
            self.runtime.block_on(async {
                engine
                    .exchange(json!(["set_property", "sub-scale", scale]))
                    .await?;
                engine
                    .exchange(json!(["set_property", "sub-align-y", align]))
                    .await
            })?;
        }
        Ok(())
    }

    /// Sets the application's QR drawing in the video OSD, or removes it.
    ///
    /// # Errors
    /// Returns an error if the current engine cannot apply the overlay.
    pub fn set_join_qr(&mut self, drawing: Option<&str>) -> io::Result<()> {
        let engine = song(&mut self.engine)?;
        self.runtime
            .block_on(engine.exchange(qr_command(drawing)))?;
        Ok(())
    }

    /// Draws a room notice over the current song, or removes it.
    ///
    /// The notice uses its own overlay slot beside the join QR and exit prompt.
    ///
    /// # Errors
    /// Returns an error if no song is loaded or mpv rejects the overlay.
    pub fn set_notice(&mut self, drawing: Option<&str>) -> io::Result<()> {
        let engine = song(&mut self.engine)?;
        self.runtime
            .block_on(engine.exchange(notice_command(drawing)))?;
        Ok(())
    }

    /// Draws the singer streak counter over the current song, or removes it.
    ///
    /// # Errors
    /// Returns an error if no song is loaded or mpv rejects the overlay.
    pub fn set_streak(&mut self, drawing: Option<&str>) -> io::Result<()> {
        let engine = song(&mut self.engine)?;
        self.runtime
            .block_on(engine.exchange(streak::counter_command(drawing)))?;
        Ok(())
    }

    /// Sets the cheer glow over the current song, adding its filter first if needed, or removes
    /// the filter. A strength of 0 keeps the filter but adds no light.
    ///
    /// # Errors
    /// Returns an error if no song is loaded or mpv rejects the filter.
    pub fn set_reaction_glow(&mut self, strength: Option<f64>) -> io::Result<()> {
        let engine = song(&mut self.engine)?;
        self.runtime.block_on(engine.reaction_glow(strength))
    }

    /// Presents the idle join screen on a paused background in the persistent window.
    /// It has no active song generation and is replaced when a song loads.
    /// # Errors
    /// Returns an error if the background or its overlay cannot be loaded.
    pub fn show_idle(&mut self, drawing: &str) -> io::Result<()> {
        let result = self.ensure_engine().and_then(|()| {
            let engine = self.engine.as_mut().ok_or(io::ErrorKind::NotConnected)?;
            self.runtime.block_on(engine.present_idle(drawing))
        });
        if result.is_err() {
            self.close_engine();
        }
        result
    }

    /// Reads at most one observation, waiting up to the supplied interval.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the process exits, IPC fails, or the load
    /// deadline expires before mpv reports a ready file.
    pub fn poll_event(&mut self, interval: Duration) -> io::Result<Option<PlayerEvent>> {
        let Ok(engine) = song(&mut self.engine) else {
            return Ok(None);
        };
        self.runtime.block_on(engine.poll_event(interval))
    }

    /// Returns whether the idle join screen is currently shown.
    #[must_use]
    pub fn has_idle_display(&self) -> bool {
        self.engine
            .as_ref()
            .is_some_and(|engine| engine.showing == Showing::Idle)
    }

    /// Services local exit controls, including the idle window's IPC.
    /// # Errors
    /// Returns an I/O error if the current window cannot communicate with mpv.
    pub fn exit_requested(&mut self, interval: Duration) -> io::Result<bool> {
        let Some(engine) = self.engine.as_mut() else {
            return Ok(false);
        };
        match engine.showing {
            Showing::Idle => self.runtime.block_on(async {
                engine.poll_event(interval).await?;
                engine.service_exit().await
            }),
            Showing::Song => self.runtime.block_on(engine.service_exit()),
            Showing::Nothing => Ok(false),
        }
    }

    /// Selects an audio-only cache file, or restores the original audio.
    ///
    /// # Errors
    /// Returns an error if mpv cannot attach or select the requested audio.
    pub fn select_audio(&mut self, instrumental: Option<&Path>) -> io::Result<()> {
        let engine = song(&mut self.engine)?;
        self.runtime.block_on(engine.select_audio(instrumental))
    }

    fn send(&mut self, command: Value) -> io::Result<()> {
        let engine = song(&mut self.engine)?;
        self.runtime.block_on(engine.send(command))
    }
}

impl Player for MpvPlayer {
    fn capabilities(&self) -> PlayerCaps {
        BTreeSet::from([
            crate::PlayerCapability::Pitch,
            crate::PlayerCapability::Tempo,
            crate::PlayerCapability::AudioDelay,
            crate::PlayerCapability::Subtitles,
        ])
    }

    fn load(&mut self, source: &Path, token: PlayToken) -> io::Result<()> {
        self.load_file(File::open(source)?, token)
    }

    fn play(&mut self) -> io::Result<()> {
        self.send(json!(["set_property", "pause", false]))
    }

    fn pause(&mut self) -> io::Result<()> {
        self.send(json!(["set_property", "pause", true]))
    }

    fn resume(&mut self) -> io::Result<()> {
        self.play()
    }

    fn seek(&mut self, elapsed: Duration) -> io::Result<()> {
        let engine = song(&mut self.engine)?;
        self.runtime.block_on(async {
            // A seek rebuilds the filter, whose glow would race to catch up; the next cheer
            // adds it again at the new position.
            engine.remove_reaction().await?;
            engine
                .exchange(json!(["seek", elapsed.as_secs_f64(), "absolute+exact"]))
                .await
        })?;
        Ok(())
    }

    fn set_volume(&mut self, volume: Volume) -> io::Result<()> {
        if let Some(engine) = self.engine.as_mut() {
            self.runtime.block_on(engine.exchange(json!([
                "set_property",
                "volume",
                volume.get()
            ])))?;
        }
        self.volume = Some(volume);
        Ok(())
    }

    /// Ends the current song or idle screen and leaves the window black.
    ///
    /// An engine that cannot do so is terminated, and the next load starts a
    /// new process.
    fn stop(&mut self) -> io::Result<()> {
        let Some(engine) = self.engine.as_mut() else {
            return Ok(());
        };
        if self.runtime.block_on(engine.unload()).is_err() {
            return self.close();
        }
        Ok(())
    }
}

/// The engine, if it shows a song generation.
fn song(engine: &mut Option<Engine>) -> io::Result<&mut Engine> {
    engine
        .as_mut()
        .filter(|engine| engine.showing == Showing::Song)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "no song is loaded"))
}

#[derive(Debug)]
struct Engine {
    child: Child,
    ipc: BufReader<UnixStream>,
    partial: Vec<u8>,
    events: IpcEvents,
    token: PlayToken,
    request: u64,
    started: Instant,
    audio_tracks: Option<AudioTracks>,
    subtitle_files: Vec<File>,
    pitch: karaoke_core::Semitones,
    loudness: Option<String>,
    queued: VecDeque<PlayerEvent>,
    window: window::Controls,
    output: MpvOutput,
    showing: Showing,
    /// The descriptor of the loaded song or idle loop, kept open while mpv may read it.
    media: Option<File>,
    /// The idle glow's width, switched with the G key on the idle screen.
    glow: GlowWidth,
    /// The join drawing last shown on the idle screen, kept to redraw it after a switch.
    idle_drawing: Option<String>,
    /// The server's build, drawn faintly on the exit card.
    stamp: Option<String>,
    /// The cheer glow's filter over the current song, while it is added.
    reaction: Option<reaction::ReactionGlow>,
}

impl Engine {
    /// Starts the persistent window, and loads `media` into it when given.
    async fn start(
        options: &MpvOptions,
        media: Option<File>,
        token: PlayToken,
        (volume, lyric_style): (Option<Volume>, LyricStyle),
    ) -> io::Result<Self> {
        let (local, remote) = SocketPair::pair()?;
        local.set_nonblocking(true)?;
        let ipc = UnixStream::from_std(local)?;
        let child = spawn(options, remote, (volume, lyric_style))?;
        let mut engine = Self {
            child,
            ipc: BufReader::new(ipc),
            partial: Vec::new(),
            events: IpcEvents::finished(),
            token: PlayToken::new(0),
            request: 0,
            started: Instant::now(),
            audio_tracks: None,
            subtitle_files: Vec::new(),
            pitch: karaoke_core::Semitones::NEUTRAL,
            loudness: None,
            queued: VecDeque::new(),
            window: window::Controls::Playing,
            output: options.output,
            showing: Showing::Nothing,
            media: None,
            glow: GlowWidth::default(),
            idle_drawing: None,
            stamp: None,
            reaction: None,
        };
        let ready = async {
            if engine.output == MpvOutput::Fullscreen {
                // Every control is bound once; the window state decides what each key does.
                engine.window = window::Controls::Idle;
                engine.bind_exit().await?;
                engine.window = window::Controls::Playing;
                engine.bind_exit().await?;
            }
            engine
                .exchange(json!(["observe_property", 1_u8, "playback-time"]))
                .await?;
            engine
                .exchange(json!(["observe_property", 2_u8, "duration"]))
                .await?;
            if let Some(media) = media {
                engine.load_song(media, token).await?;
            }
            Ok::<_, io::Error>(())
        }
        .await;
        if let Err(error) = ready {
            engine.stop().await?;
            return Err(error);
        }
        Ok(engine)
    }

    /// Adds, changes or removes the cheer glow's filter.
    async fn reaction_glow(&mut self, strength: Option<f64>) -> io::Result<()> {
        let Some(strength) = strength else {
            return self.remove_reaction().await;
        };
        if let Some(glow) = self.reaction.as_mut() {
            if (glow.strength - strength).abs() < 0.005_f64 {
                return Ok(());
            }
            glow.strength = strength;
            for command in reaction::level_commands(strength) {
                self.exchange(command).await?;
            }
            return Ok(());
        }
        let params = self
            .exchange(json!(["get_property", "video-params"]))
            .await?;
        let length = |name: &str| {
            params
                .get(name)
                .and_then(Value::as_u64)
                .filter(|&pixels| pixels > 0)
        };
        // A song with no picture has nothing to glow over.
        let Some(size) = length("w").zip(length("h")) else {
            return Ok(());
        };
        let position = self
            .exchange(json!(["get_property", "playback-time"]))
            .await?
            .as_f64()
            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
            .unwrap_or_default();
        let file = glow::open_reaction()?;
        self.exchange(reaction::add_command(&file, strength, size, position))
            .await?;
        self.reaction = Some(reaction::ReactionGlow {
            _file: file,
            strength,
        });
        Ok(())
    }

    async fn remove_reaction(&mut self) -> io::Result<()> {
        if self.reaction.take().is_some() {
            self.exchange(reaction::remove_command()).await?;
        }
        Ok(())
    }

    /// Returns the window to the state a new process would have before a load.
    async fn reset_window(&mut self) -> io::Result<()> {
        for command in [
            json!(["set_property", "pause", true]),
            json!(["af", "set", ""]),
            json!(["set_property", "speed", 1.0_f64]),
            json!(["set_property", "audio-delay", 0.0_f64]),
            json!(["set_property", "sub-delay", 0.0_f64]),
            json!(["set_property", "ab-loop-a", "no"]),
            json!(["set_property", "ab-loop-b", "no"]),
            json!(["set_property", "aid", "auto"]),
            json!(["set_property", "sid", "auto"]),
            json!(["set_property", "loop-file", "no"]),
            qr_command(None),
            json!(["osd-overlay", 43_i32, "none", ""]),
            notice_command(None),
            streak::counter_command(None),
        ] {
            self.exchange(command).await?;
        }
        // The filter chain outlives a file, so the glow goes before the next one loads.
        self.remove_reaction().await
    }

    /// Starts a new generation for whatever the reply to `loadfile` replaced.
    ///
    /// Frames read before the reply belong to the previous file and are dropped.
    fn begin_generation(&mut self, token: PlayToken, showing: Showing) {
        self.events = IpcEvents::new(token);
        self.token = token;
        self.started = Instant::now();
        self.audio_tracks = None;
        self.subtitle_files.clear();
        self.pitch = karaoke_core::Semitones::NEUTRAL;
        self.loudness = None;
        self.queued.clear();
        self.showing = showing;
    }

    /// Loads a song into the window, replacing what it showed.
    async fn load_song(&mut self, media: File, token: PlayToken) -> io::Result<()> {
        self.reset_window().await?;
        self.window = window::Controls::Playing;
        if self.output == MpvOutput::Fullscreen {
            let binding = format!("nonrepeatable script-message {SKIP_MESSAGE}");
            self.exchange(json!(["keybind", "ENTER", binding])).await?;
        }
        let path = format!("/proc/{}/fd/{}", std::process::id(), media.as_raw_fd());
        self.media = Some(media);
        self.exchange(load_command(&path, "mov")).await?;
        self.begin_generation(token, Showing::Song);
        Ok(())
    }

    /// Ends the current file and leaves the window black.
    async fn unload(&mut self) -> io::Result<()> {
        if self.showing == Showing::Nothing {
            return Ok(());
        }
        self.showing = Showing::Nothing;
        self.events = IpcEvents::finished();
        self.queued.clear();
        self.exchange(json!(["stop"])).await?;
        self.reset_window().await?;
        self.media = None;
        self.subtitle_files.clear();
        self.audio_tracks = None;
        Ok(())
    }

    /// Shows the idle screen: the glow loop on repeat, with the join drawing and exit hint over it.
    async fn present_idle(&mut self, drawing: &str) -> io::Result<()> {
        self.reset_window().await?;
        self.window = window::Controls::Idle;
        self.idle_drawing = Some(drawing.to_owned());
        let glow = glow::open(self.glow)?;
        let path = format!("/proc/{}/fd/{}", std::process::id(), glow.as_raw_fd());
        self.exchange(json!(["set_property", "loop-file", "inf"]))
            .await?;
        self.exchange(load_command(&path, "mov")).await?;
        self.media = Some(glow);
        self.begin_generation(PlayToken::new(0), Showing::Idle);
        loop {
            match self.poll_event(Duration::from_millis(100)).await? {
                Some(PlayerEvent::Loaded(_)) => break,
                Some(PlayerEvent::Error { kind, .. }) => return Err(kind.into()),
                Some(PlayerEvent::Ended(_)) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Some(
                    PlayerEvent::SkipRequested(_)
                    | PlayerEvent::Duration { .. }
                    | PlayerEvent::Position { .. },
                )
                | None => {}
            }
        }
        self.exchange(json!(["set_property", "pause", false]))
            .await?;
        self.exchange(qr_command(Some(drawing))).await?;
        self.draw_exit_hint().await
    }

    async fn send(&mut self, command: Value) -> io::Result<()> {
        self.write_command(command, false).await.map(|_| ())
    }

    async fn write_command(&mut self, command: Value, await_reply: bool) -> io::Result<u64> {
        self.request = self
            .request
            .checked_add(2)
            .ok_or_else(|| io::Error::other("mpv request IDs exhausted"))?;
        // Odd IDs keep delayed replies to synchronous requests out of playback events.
        let request = self.request | u64::from(await_reply);
        let mut frame = serde_json::to_vec(&json!({"command":command,"request_id":request}))
            .map_err(io::Error::other)?;
        frame.push(b'\n');
        timeout(IPC_WRITE_LIMIT, self.ipc.get_mut().write_all(&frame))
            .await
            .map_err(|_error| {
                io::Error::new(io::ErrorKind::TimedOut, "mpv IPC write timed out")
            })??;
        Ok(request)
    }

    async fn poll_event(&mut self, interval: Duration) -> io::Result<Option<PlayerEvent>> {
        if self.child.try_wait()?.is_some() {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "mpv exited"));
        }
        if !self.events.ready() && self.started.elapsed() >= STARTUP_LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "mpv did not load the file",
            ));
        }
        if let Some(event) = self.queued.pop_front() {
            return Ok(Some(event));
        }
        let read = timeout(interval, read_frame(&mut self.ipc, &mut self.partial)).await;
        match read {
            Ok(Ok(frame)) => self.events.decode(&frame),
            Ok(Err(error)) => Err(error),
            Err(_elapsed) => Ok(None),
        }
    }

    async fn stop(self) -> io::Result<()> {
        let Self { mut child, ipc, .. } = self;
        drop(ipc);
        if let Ok(status) = timeout(GRACEFUL_STOP, child.wait()).await {
            status?;
            return Ok(());
        }
        timeout(FORCE_STOP, child.kill())
            .await
            .map_err(|_elapsed| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    "mpv did not exit after termination",
                )
            })?
    }
}

/// The mpv text subtitle scale and vertical alignment of a lyric style.
fn lyric_style_values(style: LyricStyle) -> (f64, &'static str) {
    let align = match style.position {
        LyricPosition::Bottom => "bottom",
        LyricPosition::Top => "top",
    };
    (f64::from(style.size.scale_percent()) / 100.0, align)
}

fn spawn(
    options: &MpvOptions,
    remote: SocketPair,
    (volume, lyric_style): (Option<Volume>, LyricStyle),
) -> io::Result<Child> {
    let mut command = Command::new(&options.executable);
    command.args([
        "--no-config",
        "--audio-pitch-correction=yes",
        "--terminal=no",
        "--osc=no",
        "--input-terminal=no",
        "--input-default-bindings=no",
        "--idle=yes",
        "--pause=yes",
        "--input-ipc-client=fd://1",
        "--load-scripts=no",
        "--ytdl=no",
        "--autoload-files=no",
        "--audio-file-auto=no",
        "--sub-auto=no",
        "--sub-ass-override=strip",
        "--sub-font-size=48",
        "--sub-color=#FFFFFFFF",
        "--sub-border-color=#FF000000",
        "--sub-border-size=3",
        "--sub-back-color=#D9000000",
        "--sub-shadow-offset=2",
        "--cover-art-auto=no",
        "--load-unsafe-playlists=no",
        "--demuxer=lavf",
        "--stop-screensaver=always",
    ]);
    // Without its fonts the streak counter falls back to another font and its words sit wider.
    if let Ok(fonts) = streak::fonts_dir() {
        command.arg(format!("--osd-fonts-dir={}", fonts.display()));
    }
    match options.output {
        MpvOutput::Fullscreen => {
            // The window stays open and black between songs instead of closing.
            command.args([
                "--fullscreen=yes",
                "--input-vo-keyboard=yes",
                "--force-window=yes",
            ]);
            if let Some(screen) = &options.fullscreen_screen {
                command.arg(format!("--fs-screen-name={screen}"));
            }
        }
        MpvOutput::Headless => {
            command.args(["--vo=null", "--ao=null", "--input-vo-keyboard=no"]);
        }
    }
    if let Some(volume) = volume {
        command.arg(format!("--volume={}", volume.get()));
    }
    let (scale, align) = lyric_style_values(lyric_style);
    command.args([
        format!("--sub-scale={scale}"),
        format!("--sub-align-y={align}"),
    ]);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(OwnedFd::from(remote)))
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
}

/// Replaces the current file. The container format applies to this file only,
/// because other commands change the global value while a song plays.
fn load_command(url: &str, format: &str) -> Value {
    json!({
        "name": "loadfile",
        "url": url,
        "flags": "replace",
        "options": {"demuxer-lavf-format": format},
    })
}

fn qr_command(drawing: Option<&str>) -> Value {
    drawing.map_or_else(
        || json!(["osd-overlay", 42_i32, "none", ""]),
        |data| {
            json!([
                "osd-overlay",
                42_i32,
                "ass-events",
                data,
                1280_i32,
                720_i32,
                1_i32
            ])
        },
    )
}

fn notice_command(drawing: Option<&str>) -> Value {
    drawing.map_or_else(
        || json!(["osd-overlay", 44_i32, "none", ""]),
        |data| {
            json!([
                "osd-overlay",
                44_i32,
                "ass-events",
                data,
                1280_i32,
                720_i32,
                1_i32
            ])
        },
    )
}

// Keep partial bytes across timeout cancellation. fill_buf itself is cancel safe.
async fn read_frame(
    reader: &mut BufReader<UnixStream>,
    partial: &mut Vec<u8>,
) -> io::Result<Vec<u8>> {
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "mpv IPC closed"));
        }
        let end = available.iter().position(|&byte| byte == b'\n');
        let count = end.map_or(available.len(), |index| index.saturating_add(1));
        if partial.len().saturating_add(count) > IPC_LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "mpv IPC frame exceeds limit",
            ));
        }
        let bytes = available
            .get(..count)
            .ok_or_else(|| io::Error::other("invalid IPC frame length"))?;
        partial.extend_from_slice(bytes);
        reader.consume(count);
        if end.is_some() {
            return Ok(std::mem::take(partial));
        }
    }
}
