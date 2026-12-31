//! Background media acquisition and installation.
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use karaoke_core::SongId;

use crate::{DownloadOptions, DownloadQuality, JobId, JobStatus, VideoId};
use rustix::process::{Pid, Signal, kill_process_group};
use tempfile::{Builder, TempPath};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    runtime::Handle,
    time::{Instant, timeout, timeout_at},
};
use tokio_util::sync::CancellationToken;

const VERSION: &str = "2026.12.12";
const LIMIT: Duration = Duration::from_secs(600);
const DIAGNOSTIC_LIMIT: usize = 1024;

/// Blocking boundary for obtaining and installing one media item.
pub trait Downloader {
    /// Acquires a playable MP4 and installs it into the library.
    ///
    /// # Errors
    /// Returns the terminal failure, cancellation or timeout status if installation did not occur.
    fn download(&self, run: &Transfer<'_>) -> Result<SongId, JobStatus>;
}

/// Adapter for the approved executable.
#[derive(Debug)]
pub struct YtDlp {
    root: PathBuf,
    binary: String,
    settings: DownloadSettings,
}

/// The pacing and limits of downloads that a host can change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DownloadSettings {
    /// Seconds between page requests to `YouTube`.
    pub request_pause_secs: u32,
    /// Fewest seconds of the random wait before each download.
    pub pause_min_secs: u32,
    /// Most seconds of the random wait before each download.
    pub pause_max_secs: u32,
    /// Tallest video, in pixels, that a Best copy fetches.
    pub max_height: u32,
    /// Largest download kept, in mebibytes.
    pub max_size_mb: u32,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            request_pause_secs: 1,
            pause_min_secs: 3,
            pause_max_secs: 8,
            max_height: 1080,
            max_size_mb: 512,
        }
    }
}

impl DownloadSettings {
    /// The largest download kept, in bytes.
    fn max_bytes(self) -> u64 {
        u64::from(self.max_size_mb).saturating_mul(1 << 20_u32)
    }
}

impl YtDlp {
    /// The yt-dlp release this build requires, as the About screen names it.
    pub const VERSION: &'static str = VERSION;

    /// Enables this adapter only when the executable reports the pinned version.
    pub async fn check(root: PathBuf, binary: String) -> Option<Self> {
        let version = timeout(
            Duration::from_secs(3),
            Command::new(&binary)
                .kill_on_drop(true)
                .arg("--ignore-config")
                .arg("--version")
                .output(),
        )
        .await;
        if version.is_ok_and(|output| {
            output.is_ok_and(|output| {
                output.status.success()
                    && std::str::from_utf8(&output.stdout)
                        .is_ok_and(|value| value.trim() == VERSION)
            })
        }) {
            return Some(Self {
                root,
                binary,
                settings: DownloadSettings::default(),
            });
        }
        tracing::warn!(expected_version = VERSION, "download tool unavailable");
        None
    }

    /// Uses the host's pacing and limits in place of the defaults.
    #[must_use]
    pub const fn with_settings(mut self, settings: DownloadSettings) -> Self {
        self.settings = settings;
        self
    }

    fn acquire(&self, transfer: &Transfer<'_>) -> Result<SongId, JobStatus> {
        let root = fs::symlink_metadata(&self.root).map_err(|error| transfer.failed(&error))?;
        if !root.is_dir() {
            tracing::warn!(
                job_id = transfer.work.id.get(),
                "download library root is not a directory"
            );
            return Err(JobStatus::Failed);
        }
        let dir = Builder::new()
            .prefix(".karaoke-download-")
            .tempdir_in(&self.root)
            .map_err(|error| transfer.failed(&error))?;
        let payload = dir.path().join("payload.mp4");
        let title = dir.path().join("title");
        let url = transfer.work.video.watch_url();
        let mut command = self.command(&payload, &title, &url, transfer.options);
        transfer.process(&mut command)?;
        let metadata = fs::symlink_metadata(&payload).map_err(|error| transfer.failed(&error))?;
        if !metadata.is_file() || metadata.len() > self.settings.max_bytes() {
            tracing::warn!(
                job_id = transfer.work.id.get(),
                "download size or file type is invalid"
            );
            return Err(JobStatus::Failed);
        }
        transfer.validate(&payload, dir.path())?;
        transfer.check_stop()?;
        let filename = transfer.replace.map_or_else(
            || file_name(&title, transfer.work.video.as_str(), transfer.options),
            |song| song.as_str().to_owned(),
        );
        let id = SongId::new(filename.clone()).ok_or(JobStatus::Failed)?;
        let payload = TempPath::try_from_path(payload).map_err(|error| transfer.failed(&error))?;
        let target = self.root.join(filename);
        if transfer.replace.is_some() {
            payload.persist(target).map(drop)
        } else {
            payload.persist_noclobber(target)
        }
        .map_err(|error| transfer.failed(&error.error))?;
        let video = transfer.work.video.as_str();
        if let Err(error) = keep_details(&self.root, &details_path(&title), video) {
            tracing::warn!(job_id = transfer.work.id.get(), %error, "download details not kept");
        }
        if let Err(error) = keep_thumbnail(&self.root, &title.with_file_name("thumb.jpg"), video) {
            tracing::warn!(job_id = transfer.work.id.get(), %error, "download picture not kept");
        }
        Ok(id)
    }

    fn command(
        &self,
        payload: &Path,
        title: &Path,
        url: &str,
        options: DownloadOptions,
    ) -> Command {
        // YouTube serves its better audio and video as separate streams; a
        // single file with both exists only at low resolution. Take the best
        // audio as served and the best video within the height, preferring
        // H.264 so playback decodes cheaply, and join them without re-encoding.
        let height = match options.quality {
            DownloadQuality::Best => self.settings.max_height,
            DownloadQuality::UpTo360p => 360,
            DownloadQuality::UpTo720p => 720,
        };
        let format = format!(
            "bv[height<={height}][vcodec^=avc1]+ba/bv[height<={height}]+ba/b[height<={height}]"
        );
        let settings = self.settings;
        let mut command = Command::new(&self.binary);
        command
            .args([
                "--ignore-config",
                "--no-playlist",
                "--js-runtimes",
                "node",
                "--no-part",
                "--no-mtime",
                // Space out requests to YouTube: a pause between page requests and
                // a short random wait before each download, so back-to-back songs
                // look less like a bot and are less likely to trip its rate limit.
                "--sleep-requests",
            ])
            .arg(settings.request_pause_secs.to_string())
            .arg("--sleep-interval")
            .arg(settings.pause_min_secs.to_string())
            .arg("--max-sleep-interval")
            .arg(settings.pause_max_secs.to_string())
            .arg("--max-filesize")
            .arg(format!("{}M", settings.max_size_mb))
            .arg("--format")
            .arg(format)
            .args(["--merge-output-format", "mp4"]);
        if options.captions {
            command.args([
                "--embed-subs",
                "--sub-langs",
                "all,-live_chat",
                "--sub-format",
                "vtt/srt/best",
            ]);
        }
        // The cover picture goes beside the title file. Its --output comes
        // before the payload's, which test fixtures read as the last one.
        command
            .args([
                "--write-thumbnail",
                "--convert-thumbnails",
                "jpg",
                "--output",
            ])
            .arg(thumbnail_template(title))
            .arg("--output")
            .arg(payload)
            .args(["--print-to-file", DETAILS_TEMPLATE])
            .arg(details_path(title))
            .args(["--print-to-file", "after_move:title"])
            .arg(title)
            .args(["--no-simulate", "--", url]);
        command
    }
}

impl YtDlp {
    /// Reads `YouTube`'s details and cover for a video already in the
    /// library, without downloading it, and keeps them like a download's.
    ///
    /// # Errors
    /// Returns the provider block, failure, cancellation or timeout status.
    pub fn fetch_details(&self, transfer: &Transfer<'_>) -> Result<(), JobStatus> {
        let dir = Builder::new()
            .prefix(".karaoke-details-")
            .tempdir_in(&self.root)
            .map_err(|error| transfer.failed(&error))?;
        let title = dir.path().join("title");
        let url = transfer.work.video.watch_url();
        let mut command = self.details_command(&title, &url);
        transfer.process(&mut command)?;
        let video = transfer.work.video.as_str();
        keep_details(&self.root, &details_path(&title), video)
            .map_err(|error| transfer.failed(&error))?;
        if let Err(error) = keep_thumbnail(&self.root, &title.with_file_name("thumb.jpg"), video) {
            tracing::debug!(%error, "details fetched without a cover");
        }
        Ok(())
    }

    fn details_command(&self, title: &Path, url: &str) -> Command {
        let mut command = Command::new(&self.binary);
        command
            .args([
                "--ignore-config",
                "--no-playlist",
                "--js-runtimes",
                "node",
                "--sleep-requests",
            ])
            .arg(self.settings.request_pause_secs.to_string())
            .args([
                "--skip-download",
                "--write-thumbnail",
                "--convert-thumbnails",
                "jpg",
                "--output",
            ])
            .arg(thumbnail_template(title))
            .args(["--print-to-file", DETAILS_FETCH_TEMPLATE])
            .arg(details_path(title))
            .args(["--", url]);
        command
    }
}

impl Downloader for YtDlp {
    fn download(&self, run: &Transfer<'_>) -> Result<SongId, JobStatus> {
        self.acquire(run)
    }
}

/// `YouTube`'s own details of the video, one tab-separated line: views, upload
/// date, channel, and the music artist and track when `YouTube` lists them.
const DETAILS_TEMPLATE: &str =
    "after_move:%(view_count|)s\t%(upload_date|)s\t%(channel|)s\t%(artist|)s\t%(track|)s";
/// The same line for a fetch that skips the download, which has no move.
const DETAILS_FETCH_TEMPLATE: &str =
    "video:%(view_count|)s\t%(upload_date|)s\t%(channel|)s\t%(artist|)s\t%(track|)s";
const DETAILS_LIMIT: u64 = 4096;

fn details_path(title: &Path) -> PathBuf {
    title.with_file_name("details")
}

const THUMBNAIL_LIMIT: u64 = 2 << 20_u32;

fn thumbnail_template(title: &Path) -> std::ffi::OsString {
    let mut template = std::ffi::OsString::from("thumbnail:");
    template.push(title.with_file_name("thumb.%(ext)s"));
    template
}

/// Moves the video's details into the library's private details folder, one
/// file per video ID, so every copy of the video and a host rename share them.
fn keep_details(root: &Path, details: &Path, video_id: &str) -> io::Result<()> {
    keep(root, details, DETAILS_LIMIT, &format!("{video_id}.tsv"))
}

/// Moves the video's cover picture beside its details.
fn keep_thumbnail(root: &Path, thumbnail: &Path, video_id: &str) -> io::Result<()> {
    keep(root, thumbnail, THUMBNAIL_LIMIT, &format!("{video_id}.jpg"))
}

fn keep(root: &Path, source: &Path, limit: u64, name: &str) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let folder = root.join(crate::DETAILS_FOLDER);
    match fs::create_dir(&folder) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    if !fs::symlink_metadata(&folder)?.is_dir() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    fs::rename(source, folder.join(name))
}

fn file_name(title_file: &Path, video_id: &str, options: DownloadOptions) -> String {
    let mut title = String::new();
    let result = File::open(title_file).and_then(|file| file.take(1024).read_to_string(&mut title));
    if let Err(error) = result {
        tracing::debug!(%error, "download title unavailable");
        title.clear();
    }
    let sanitized: String = title
        .trim()
        .chars()
        .filter(|&ch| !ch.is_control() && ch != '/')
        .collect();
    let label = if sanitized.trim().is_empty() {
        "YouTube"
    } else {
        sanitized
            .get(..sanitized.floor_char_boundary(220))
            .unwrap_or(&sanitized)
            .trim()
    };
    let quality = match options.quality {
        DownloadQuality::Best => "",
        DownloadQuality::UpTo360p => " 360p",
        DownloadQuality::UpTo720p => " 720p",
    };
    let captions = if options.captions { " cc" } else { "" };
    format!("{label} [{video_id}{quality}{captions}].mp4")
}

/// One claimed job sent to the owned download worker.
#[derive(Debug)]
pub struct DownloadWork {
    /// The shared job identity.
    pub id: JobId,
    /// The validated video identity.
    pub video: VideoId,
    /// Signals host cancellation of this job.
    pub cancel: CancellationToken,
}

/// Worker context for one transfer and its deadline.
#[derive(Debug)]
pub struct Transfer<'a> {
    work: &'a DownloadWork,
    shutdown: &'a CancellationToken,
    runtime: &'a Handle,
    deadline: Instant,
    options: DownloadOptions,
    replace: Option<&'a SongId>,
}

impl<'a> Transfer<'a> {
    /// Captures the download deadline at the start of work.
    #[must_use]
    pub fn new(
        work: &'a DownloadWork,
        shutdown: &'a CancellationToken,
        runtime: &'a Handle,
    ) -> Option<Self> {
        Self::with_options(work, shutdown, runtime, DownloadOptions::default())
    }

    /// Captures the deadline and settings for the claimed copy.
    #[must_use]
    pub fn with_options(
        work: &'a DownloadWork,
        shutdown: &'a CancellationToken,
        runtime: &'a Handle,
        options: DownloadOptions,
    ) -> Option<Self> {
        Some(Self {
            work,
            shutdown,
            runtime,
            deadline: Instant::now().checked_add(LIMIT)?,
            options,
            replace: None,
        })
    }

    /// Gives the transfer this long from now in place of the default ten minutes.
    #[must_use]
    pub fn lasting(mut self, limit: Duration) -> Option<Self> {
        self.deadline = Instant::now().checked_add(limit)?;
        Some(self)
    }

    /// Installs the copy over an existing library song, keeping its name, so its
    /// lyric files and remembered details still belong to it.
    #[must_use]
    pub const fn replacing(mut self, song: Option<&'a SongId>) -> Self {
        self.replace = song;
        self
    }

    fn failed(&self, error: &io::Error) -> JobStatus {
        tracing::warn!(job_id = self.work.id.get(), %error, "download I/O failed");
        JobStatus::Failed
    }

    fn check_stop(&self) -> Result<(), JobStatus> {
        if self.work.cancel.is_cancelled() || self.shutdown.is_cancelled() {
            return Err(JobStatus::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(JobStatus::TimedOut);
        }
        Ok(())
    }

    fn validate(&self, media: &Path, dir: &Path) -> Result<(), JobStatus> {
        let report = dir.join("probe");
        let output = File::create(&report).map_err(|error| self.failed(&error))?;
        let mut probe = Command::new("ffprobe");
        probe
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-show_entries",
                "stream=codec_type:format=format_name",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(media)
            .stdout(output);
        self.run_command(&mut probe)?;
        let result = fs::read_to_string(report).map_err(|error| self.failed(&error))?;
        if result.lines().any(|line| line == "codec_type=video")
            && result.lines().any(|line| line == "codec_type=audio")
            && result.lines().any(|line| {
                line.strip_prefix("format_name=")
                    .is_some_and(|value| value.split(',').any(|name| name == "mp4"))
            })
        {
            Ok(())
        } else {
            tracing::warn!(job_id = self.work.id.get(), "download is not an MP4 video");
            Err(JobStatus::Failed)
        }
    }

    fn process(&self, command: &mut Command) -> Result<(), JobStatus> {
        self.run_command(command.stdout(Stdio::null()))
    }

    fn run_command(&self, command: &mut Command) -> Result<(), JobStatus> {
        self.check_stop()?;
        self.runtime.block_on(async {
            let mut child = command.process_group(0).stdin(Stdio::null()).stderr(Stdio::piped())
                .kill_on_drop(true).spawn().map_err(|error| self.failed(&error))?;
            let group = child.id().and_then(|id| i32::try_from(id).ok()).and_then(Pid::from_raw);
            let stderr = child.stderr.take().ok_or_else(|| self.failed(&io::Error::other("missing stderr pipe")))?;
            let completion = async { tokio::try_join!(child.wait(), capture_diagnostics(stderr)) };
            // Dropping the wait and stderr reader leaves the child handle available for cleanup.
            let reason = tokio::select! {
                biased;
                () = self.work.cancel.cancelled() => JobStatus::Cancelled,
                () = self.shutdown.cancelled() => JobStatus::Cancelled,
                result = timeout_at(self.deadline, completion) => match result {
                    Ok(Ok((status, _))) if status.success() => return Ok(()),
                    Ok(Ok((status, diagnostic))) => {
                        let blocked = blocked_by_provider(&diagnostic);
                        tracing::warn!(
                            job_id = self.work.id.get(),
                            %status,
                            blocked,
                            stderr = ?String::from_utf8_lossy(&diagnostic).trim(),
                            "download subprocess failed"
                        );
                        // A rate limit or bot check is reported as such and never
                        // retried here, since quick retries prolong the block.
                        return Err(if blocked { JobStatus::Blocked } else { JobStatus::Failed });
                    }
                    Ok(Err(error)) => self.failed(&error),
                    Err(_) => JobStatus::TimedOut,
                },
            };
            if let Some(group) = group
                && let Err(error) = kill_process_group(group, Signal::KILL)
                && error != rustix::io::Errno::SRCH
            {
                tracing::warn!(job_id = self.work.id.get(), %error, "download process group cleanup failed");
            }
            if let Err(error) = child.kill().await {
                tracing::warn!(job_id = self.work.id.get(), %error, "download subprocess cleanup failed");
            }
            Err(reason)
        })
    }
}

/// Keeps the start and the end of a subprocess's error output, where yt-dlp
/// puts its final error line, and drains the rest so the child can finish.
async fn capture_diagnostics<R: AsyncRead + Unpin>(mut stderr: R) -> io::Result<Vec<u8>> {
    let mut head = Vec::with_capacity(DIAGNOSTIC_LIMIT);
    let mut tail: VecDeque<u8> = VecDeque::with_capacity(DIAGNOSTIC_LIMIT);
    let mut skipped: usize = 0;
    let mut buffer = [0_u8; 4096];
    loop {
        let read = stderr.read(&mut buffer).await?;
        let Some(chunk) = buffer.get(..read).filter(|chunk| !chunk.is_empty()) else {
            break;
        };
        let room = DIAGNOSTIC_LIMIT.saturating_sub(head.len()).min(chunk.len());
        let (start, rest) = chunk.split_at_checked(room).unwrap_or((chunk, &[]));
        head.extend_from_slice(start);
        tail.extend(rest);
        let excess = tail.len().saturating_sub(DIAGNOSTIC_LIMIT);
        tail.drain(..excess);
        skipped = skipped.saturating_add(excess);
    }
    if skipped > 0 {
        head.extend_from_slice(format!("\n[{skipped} bytes not kept]\n").as_bytes());
    }
    head.extend(tail);
    Ok(head)
}

/// Whether yt-dlp's output shows the video site refusing this server for now.
fn blocked_by_provider(diagnostic: &[u8]) -> bool {
    let text = String::from_utf8_lossy(diagnostic);
    text.contains("HTTP Error 429")
        || (text.contains("Sign in to confirm you") && text.contains("not a bot"))
}

#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod tests;

mod search;
pub use search::VideoMatch;
