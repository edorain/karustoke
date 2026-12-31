use std::{fs, os::unix::fs::PermissionsExt};

use super::{DownloadSettings, DownloadWork, Downloader, JobStatus, Transfer, YtDlp};
use crate::{JobId, VideoId};
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn a_failed_subprocess_cleans_its_partial_download() {
    let fixture = tempfile::tempdir().expect("temporary fixture");
    let root = fixture.path().join("library");
    fs::create_dir(&root).expect("create library");
    let existing = root.join("existing.mp4");
    fs::write(&existing, b"existing file").expect("create existing file");
    let binary = fixture.path().join("fake-yt-dlp");
    fs::write(
        &binary,
        r#"#!/bin/sh
while [ "$#" -gt 0 ]; do
    if [ "$1" = --output ]; then
        printf partial > "$2"
        exit 1
    fi
    shift
done
exit 2
"#,
    )
    .expect("write executable fixture");
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).expect("make fixture runnable");
    let runtime = Handle::current();
    let adapter = YtDlp {
        root: root.clone(),
        binary: binary.to_str().expect("UTF-8 fixture path").to_owned(),
        settings: DownloadSettings::default(),
    };
    let result = tokio::task::spawn_blocking(move || {
        let work = DownloadWork {
            id: JobId::new(1),
            video: VideoId::from_url("https://youtu.be/abcdefghij0").expect("valid fixture"),
            cancel: CancellationToken::new(),
        };
        let shutdown = CancellationToken::new();
        let transfer = Transfer::new(&work, &shutdown, &runtime).expect("valid deadline");
        adapter.download(&transfer)
    })
    .await
    .expect("worker joins");
    assert_eq!(
        result,
        Err(JobStatus::Failed),
        "real process exit is mapped to failure"
    );
    let paths: Vec<_> = fs::read_dir(&root)
        .expect("read library")
        .map(|entry| entry.expect("library entry").path())
        .collect();
    assert_eq!(
        paths,
        vec![existing],
        "partial download and staging directory were removed"
    );
}

async fn run_fixture(script: &str) -> Result<karaoke_core::SongId, JobStatus> {
    let fixture = tempfile::tempdir().expect("temporary fixture");
    let root = fixture.path().join("library");
    fs::create_dir(&root).expect("create library");
    let binary = fixture.path().join("fake-yt-dlp");
    fs::write(&binary, script).expect("write executable fixture");
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).expect("make fixture runnable");
    let runtime = Handle::current();
    let adapter = YtDlp {
        root,
        binary: binary.to_str().expect("UTF-8 fixture path").to_owned(),
        settings: DownloadSettings::default(),
    };
    tokio::task::spawn_blocking(move || {
        let work = DownloadWork {
            id: JobId::new(1),
            video: VideoId::from_url("https://youtu.be/abcdefghij0").expect("valid fixture"),
            cancel: CancellationToken::new(),
        };
        let shutdown = CancellationToken::new();
        let transfer = Transfer::new(&work, &shutdown, &runtime).expect("valid deadline");
        adapter.download(&transfer)
    })
    .await
    .expect("worker joins")
}

#[tokio::test]
async fn a_youtube_bot_check_after_long_warnings_is_reported_as_blocked() {
    let result = run_fixture(
        r#"#!/bin/sh
i=0
while [ "$i" -lt 200 ]; do
    printf 'WARNING: [youtube] abcdefghij0: some harmless warning %s\n' "$i" >&2
    i=$((i + 1))
done
printf 'WARNING: [youtube] abcdefghij0: Unable to download webpage: HTTP Error 429: Too Many Requests\n' >&2
printf "ERROR: [youtube] abcdefghij0: Sign in to confirm you\342\200\231re not a bot. Use --cookies-from-browser or --cookies for the authentication.\n" >&2
exit 1
"#,
    )
    .await;
    assert_eq!(result, Err(JobStatus::Blocked));
}

#[tokio::test]
async fn a_rate_limit_alone_is_reported_as_blocked_and_other_errors_as_failed() {
    let limited = run_fixture(
        "#!/bin/sh\nprintf 'ERROR: [youtube] abcdefghij0: Unable to download webpage: HTTP Error 429: Too Many Requests\\n' >&2\nexit 1\n",
    )
    .await;
    assert_eq!(limited, Err(JobStatus::Blocked));
    let other = run_fixture(
        "#!/bin/sh\nprintf 'ERROR: [youtube] abcdefghij0: Video unavailable\\n' >&2\nexit 1\n",
    )
    .await;
    assert_eq!(other, Err(JobStatus::Failed));
}

#[tokio::test]
async fn diagnostics_keep_the_start_and_the_end_of_long_output() {
    let mut output = b"first line\n".to_vec();
    output.extend(std::iter::repeat_n(b'.', 64 * 1024));
    output.extend(b"\nERROR: the last line\n");
    let kept = super::capture_diagnostics(output.as_slice())
        .await
        .expect("read diagnostics");
    let text = String::from_utf8_lossy(&kept);
    assert!(text.starts_with("first line"), "start kept: {text:?}");
    assert!(
        text.ends_with("ERROR: the last line\n"),
        "end kept: {text:?}"
    );
    assert!(
        kept.len() <= super::DIAGNOSTIC_LIMIT.saturating_mul(2).saturating_add(64),
        "bounded: {}",
        kept.len()
    );
}

#[test]
fn details_move_into_the_private_folder_by_video_id() {
    let fixture = tempfile::tempdir().expect("temporary fixture");
    let details = fixture.path().join("details");
    fs::write(&details, "1200\t20260101\tChannel\tArtist\tTrack\n").expect("write details");
    let root = fixture.path().join("library");
    fs::create_dir(&root).expect("create library");
    super::keep_details(&root, &details, "abcdefghij0").expect("details kept");
    let kept = root.join(crate::DETAILS_FOLDER).join("abcdefghij0.tsv");
    assert_eq!(
        fs::read_to_string(kept).expect("read kept details"),
        "1200\t20260101\tChannel\tArtist\tTrack\n",
        "the line moves unchanged"
    );
    assert!(!details.exists(), "the staging file is gone");
    fs::write(&details, vec![b'x'; 5000]).expect("write oversized details");
    assert!(
        super::keep_details(&root, &details, "abcdefghij1").is_err(),
        "oversized details are refused"
    );
}

#[test]
fn covers_move_beside_the_details() {
    let fixture = tempfile::tempdir().expect("temporary fixture");
    let root = fixture.path().join("library");
    fs::create_dir(&root).expect("create library");
    let thumb = fixture.path().join("thumb.jpg");
    fs::write(&thumb, b"\xff\xd8 jpeg").expect("write cover");
    super::keep_thumbnail(&root, &thumb, "abcdefghij0").expect("cover kept");
    assert_eq!(
        fs::read(root.join(crate::DETAILS_FOLDER).join("abcdefghij0.jpg"))
            .expect("read kept cover"),
        b"\xff\xd8 jpeg",
        "the picture moves unchanged"
    );
    assert!(
        super::keep_thumbnail(&root, &thumb, "abcdefghij1").is_err(),
        "a missing cover is an error to log"
    );
}

fn tiny_mp4(path: &std::path::Path) {
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=size=64x64:duration=1",
        ])
        .args(["-f", "lavfi", "-i", "sine=duration=1", "-shortest"])
        .args(["-c:v", "libx264", "-c:a", "aac"])
        .arg(path)
        .status()
        .expect("run FFmpeg");
    assert!(made.success());
}

/// A stand-in for yt-dlp that copies `media` to the payload and names it "A New Title".
fn copying_fixture(dir: &std::path::Path, media: &std::path::Path) -> String {
    let binary = dir.join("fake-yt-dlp");
    fs::write(
        &binary,
        format!(
            r#"#!/bin/sh
for argument in "$@"; do
    if [ "$previous" = --output ]; then payload="$argument"; fi
    if [ "$previous" = after_move:title ]; then title="$argument"; fi
    previous="$argument"
done
cp '{}' "$payload"
printf 'A New Title' > "$title"
"#,
            media.display()
        ),
    )
    .expect("write executable fixture");
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).expect("make fixture runnable");
    binary.to_str().expect("UTF-8 fixture path").to_owned()
}

// A host's download again writes over the song it replaces and keeps its name.
#[tokio::test]
#[ignore = "requires FFmpeg and ffprobe"]
async fn a_replacing_download_keeps_the_old_name_and_overwrites_it() {
    let fixture = tempfile::tempdir().expect("temporary fixture");
    let root = fixture.path().join("library");
    fs::create_dir(&root).expect("create library");
    let old = root.join("Old Song [abcdefghij0].mp4");
    fs::write(&old, b"old 360p copy").expect("create the old copy");
    let media = fixture.path().join("new.mp4");
    tiny_mp4(&media);
    let runtime = Handle::current();
    let adapter = YtDlp {
        root: root.clone(),
        binary: copying_fixture(fixture.path(), &media),
        settings: DownloadSettings::default(),
    };
    let song = karaoke_core::SongId::new("Old Song [abcdefghij0].mp4".to_owned()).expect("song");
    let result = tokio::task::spawn_blocking(move || {
        let work = DownloadWork {
            id: JobId::new(1),
            video: VideoId::from_url("https://youtu.be/abcdefghij0").expect("valid fixture"),
            cancel: CancellationToken::new(),
        };
        let shutdown = CancellationToken::new();
        let transfer = Transfer::new(&work, &shutdown, &runtime)
            .expect("valid deadline")
            .replacing(Some(&song));
        adapter.download(&transfer)
    })
    .await
    .expect("worker joins");
    assert_eq!(
        result.map(|song| song.as_str().to_owned()),
        Ok("Old Song [abcdefghij0].mp4".to_owned())
    );
    assert_eq!(
        fs::read(&old).expect("read"),
        fs::read(&media).expect("read")
    );
    assert!(!root.join("A New Title [abcdefghij0].mp4").exists());
}
