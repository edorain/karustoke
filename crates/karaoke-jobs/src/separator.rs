use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata},
    io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use rustix::process::{Pid, Signal, kill_process_group};
use tempfile::TempDir;
use tokio::{
    io::AsyncReadExt as _,
    process::{Child, Command},
    time::timeout,
};
use tokio_util::sync::CancellationToken;

mod cache;

use cache::Cache;

const PREPARATION_LIMIT: Duration = Duration::from_secs(600);
const HELPER_CHECK_LIMIT: Duration = Duration::from_secs(20);
const CHECK_LIMIT: Duration = Duration::from_secs(3);
const AUDIO_SIZE_LIMIT: u64 = 512 << 20;
/// How much of the end of a failed command's standard error goes into its error.
const STDERR_TAIL: usize = 2048;

/// Adapter for an opt-in local helper that accepts an opened MP4 on stdin and emits FLAC on stdout.
#[derive(Debug)]
pub struct Separator {
    executable: PathBuf,
    cache: Cache,
    limit: Duration,
}

impl Separator {
    /// Enables the helper only after its readiness check and an `FFmpeg` check succeed.
    ///
    /// # Errors
    /// Returns an error if the helper, `FFmpeg` or the private cache is unavailable.
    pub async fn check(
        executable: PathBuf,
        root: &Path,
        persistent: Option<(&Path, &str)>,
        budget: u64,
    ) -> io::Result<Self> {
        let shutdown = CancellationToken::new();
        run_command(
            Command::new(&executable)
                .arg("--check")
                .stdin(Stdio::null())
                .stdout(Stdio::null()),
            &shutdown,
            HELPER_CHECK_LIMIT,
            None,
        )
        .await?;
        run_command(
            Command::new("ffmpeg")
                .arg("-version")
                .stdin(Stdio::null())
                .stdout(Stdio::null()),
            &shutdown,
            CHECK_LIMIT,
            None,
        )
        .await?;
        let cache = Cache::open(root, persistent, budget)?;
        Ok(Self {
            executable,
            cache,
            limit: PREPARATION_LIMIT,
        })
    }

    /// Gives each song this long to prepare in place of the default ten minutes.
    #[must_use]
    pub const fn with_time_limit(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }

    /// Returns the private cache path for this exact source version.
    #[must_use]
    pub fn prepared_path(&self, version: &Metadata) -> PathBuf {
        // Renaming changes ctime without changing media bytes. The inode and
        // modification time let the same prepared audio follow a library rename.
        let source = format!(
            "{}-{}-{}-{}-{}",
            version.dev(),
            version.ino(),
            version.len(),
            version.mtime(),
            version.mtime_nsec(),
        );
        self.cache.path(&source)
    }

    /// The FLAC storage budget in bytes.
    #[must_use]
    pub const fn budget(&self) -> u64 {
        self.cache.budget()
    }

    /// Checks identity and both timestamps before a new result is published.
    #[must_use]
    pub fn same_source(left: &Metadata, right: &Metadata) -> bool {
        left.dev() == right.dev()
            && left.ino() == right.ino()
            && left.len() == right.len()
            && left.mtime() == right.mtime()
            && left.mtime_nsec() == right.mtime_nsec()
            && left.ctime() == right.ctime()
            && left.ctime_nsec() == right.ctime_nsec()
    }

    /// Removes obsolete results and reports reusable paths and free cache bytes.
    ///
    /// # Errors
    /// Returns an error if the cache cannot be read or pruned.
    pub fn reconcile(&self, expected: &BTreeSet<&PathBuf>) -> io::Result<(BTreeSet<PathBuf>, u64)> {
        self.cache.reconcile(expected)
    }

    /// Prepares and validates audio in a private staging directory.
    ///
    /// # Errors
    /// Returns an error if the helper fails, produces unusable audio, or exceeds its deadline.
    pub async fn prepare(
        &self,
        source: File,
        available: u64,
        shutdown: &CancellationToken,
    ) -> io::Result<PreparedAudio> {
        let staging = self.cache.stage()?;
        let payload = staging.path().join("instrumental.partial");
        let mut command = Command::new(&self.executable);
        // A killed helper cannot clean its scratch files. Keep them under the
        // same staging directory that the worker removes during recovery.
        command
            .stdin(source)
            .stdout(Stdio::piped())
            .env("TMPDIR", staging.path());
        let limit = available.min(AUDIO_SIZE_LIMIT);
        let size = run_command(
            &mut command,
            shutdown,
            self.limit,
            Some((File::create(&payload)?, limit)),
        )
        .await?;
        if size == 0 {
            return Err(io::Error::other("empty instrumental output"));
        }
        let mut validate = Command::new("ffmpeg");
        validate
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .args([
                "-nostdin",
                "-v",
                "error",
                "-xerror",
                "-abort_on",
                "empty_output",
                "-protocol_whitelist",
                "file",
                "-f",
                "flac",
                "-i",
            ])
            .arg(&payload)
            .args(["-map", "0:a:0", "-f", "null", "-"]);
        run_command(&mut validate, shutdown, self.limit, None).await?;
        Ok(PreparedAudio {
            _staging: staging,
            payload,
            size,
        })
    }
}

/// Validated audio that is still private until the source is rechecked.
#[derive(Debug)]
pub struct PreparedAudio {
    _staging: TempDir,
    payload: PathBuf,
    size: u64,
}

impl PreparedAudio {
    /// The size of the validated audio in bytes.
    #[must_use]
    pub const fn size(&self) -> u64 {
        self.size
    }

    /// Publishes validated audio at its destination on the same filesystem.
    ///
    /// # Errors
    /// Returns an error if the output cannot be renamed.
    pub fn publish(self, destination: &Path) -> io::Result<u64> {
        File::open(&self.payload)?.sync_all()?;
        fs::rename(self.payload, destination)?;
        Ok(self.size)
    }
}

async fn wait_for_output(child: &mut Child, output: Option<(File, u64)>) -> io::Result<u64> {
    let size = if let Some((file, limit)) = output {
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("separator output pipe is missing"))?;
        let mut bounded = stdout.take(limit);
        let mut file = tokio::fs::File::from_std(file);
        let size = tokio::io::copy(&mut bounded, &mut file).await?;
        tokio::io::AsyncWriteExt::flush(&mut file).await?;
        if bounded.into_inner().read(&mut [0]).await? != 0 {
            return Err(if limit < AUDIO_SIZE_LIMIT {
                io::ErrorKind::StorageFull.into()
            } else {
                io::Error::other("instrumental exceeds the per-song limit")
            });
        }
        size
    } else {
        0
    };
    let status = child.wait().await?;
    if status.success() {
        Ok(size)
    } else {
        Err(io::Error::other(format!(
            "separator command exited with {status}"
        )))
    }
}

async fn run_command(
    command: &mut Command,
    shutdown: &CancellationToken,
    deadline: Duration,
    output: Option<(File, u64)>,
) -> io::Result<u64> {
    command.stderr(Stdio::piped());
    let mut child = command.process_group(0).kill_on_drop(true).spawn()?;
    let stderr = child
        .stderr
        .take()
        .map(|pipe| tokio::spawn(stderr_tail(pipe)));
    let group = child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(Pid::from_raw);
    let error = tokio::select! {
        biased;
        () = shutdown.cancelled() => io::Error::from(io::ErrorKind::Interrupted),
        result = timeout(deadline, wait_for_output(&mut child, output)) => match result {
            Ok(Ok(size)) => return Ok(size),
            Ok(Err(error)) => error,
            Err(_) => io::Error::from(io::ErrorKind::TimedOut),
        },
    };
    if let Some(group) = group
        && let Err(error) = kill_process_group(group, Signal::KILL)
        && error != rustix::io::Errno::SRCH
    {
        tracing::warn!(%error, "separator process group cleanup failed");
    }
    if let Err(error) = child.kill().await {
        tracing::warn!(%error, "separator subprocess cleanup failed");
    }
    Err(with_stderr(error, stderr).await)
}

/// Keeps only the last bytes of a command's standard error while it runs.
async fn stderr_tail(mut pipe: tokio::process::ChildStderr) -> Vec<u8> {
    let mut tail = Vec::new();
    let mut chunk = [0_u8; 4096];
    while let Ok(read @ 1..) = pipe.read(&mut chunk).await {
        tail.extend_from_slice(chunk.get(..read).unwrap_or_default());
        let excess = tail.len().saturating_sub(STDERR_TAIL);
        tail.drain(..excess);
    }
    tail
}

/// Adds what the command last printed to standard error, keeping the error's kind.
async fn with_stderr(
    error: io::Error,
    stderr: Option<tokio::task::JoinHandle<Vec<u8>>>,
) -> io::Error {
    if error.kind() == io::ErrorKind::Interrupted {
        return error;
    }
    let Some(task) = stderr else { return error };
    let Ok(Ok(tail)) = timeout(Duration::from_secs(1), task).await else {
        return error;
    };
    let text = String::from_utf8_lossy(&tail);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        error
    } else {
        io::Error::new(error.kind(), format!("{error}; stderr: {text}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn helper_output_cannot_write_past_the_available_budget() {
        let file = tempfile::tempfile().unwrap();
        let inspection = file.try_clone().unwrap();
        let mut command = Command::new("printf");
        command.arg("0123456789").stdout(Stdio::piped());
        let result = run_command(
            &mut command,
            &CancellationToken::new(),
            CHECK_LIMIT,
            Some((file, 4)),
        )
        .await;
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert_eq!(inspection.metadata().unwrap().len(), 4);
    }

    #[tokio::test]
    async fn a_failed_command_reports_the_end_of_its_standard_error() {
        let mut command = Command::new("sh");
        command
            .args(["-c", "printf 'model missing\\n' >&2; exit 3"])
            .stdout(Stdio::null());
        let error = run_command(&mut command, &CancellationToken::new(), CHECK_LIMIT, None)
            .await
            .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("exited with"), "{message}");
        assert!(message.ends_with("stderr: model missing"), "{message}");
    }

    #[tokio::test]
    async fn only_the_end_of_long_standard_error_is_kept() {
        let mut command = Command::new("sh");
        command
            .args([
                "-c",
                "head -c 100000 /dev/zero | tr '\\0' a >&2; printf ' last' >&2; exit 1",
            ])
            .stdout(Stdio::null());
        let error = run_command(&mut command, &CancellationToken::new(), CHECK_LIMIT, None)
            .await
            .unwrap_err();
        let message = error.to_string();
        assert!(message.ends_with(" last"), "{message}");
        assert!(message.len() < STDERR_TAIL + 200, "{}", message.len());
    }

    #[test]
    fn prepared_path_follows_a_rename_but_changes_for_replacement() {
        let library = tempfile::tempdir().unwrap();
        let old_song = library.path().join("Old.mp4");
        let renamed_song = library.path().join("New.mp4");
        let replacement = library.path().join("Replacement.mp4");
        fs::write(&old_song, b"source").unwrap();
        fs::write(&replacement, b"source").unwrap();
        let separator = Separator {
            executable: PathBuf::new(),
            cache: Cache::open(library.path(), None, 512).unwrap(),
            limit: PREPARATION_LIMIT,
        };
        let old = fs::metadata(&old_song).unwrap();
        fs::rename(&old_song, &renamed_song).unwrap();
        let renamed = fs::metadata(&renamed_song).unwrap();
        assert_eq!(
            separator.prepared_path(&old),
            separator.prepared_path(&renamed)
        );

        fs::rename(&replacement, &renamed_song).unwrap();
        let replaced = fs::metadata(&renamed_song).unwrap();
        assert_ne!(
            separator.prepared_path(&renamed),
            separator.prepared_path(&replaced)
        );
        assert!(!Separator::same_source(&renamed, &replaced));
    }
}
