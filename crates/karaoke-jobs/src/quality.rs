//! Stream details of a library MP4, read with `ffprobe`.

use std::{fs::File, io, process::Stdio, time::Duration};

use tokio::{io::AsyncReadExt as _, process::Command, time::timeout};
use tokio_util::sync::CancellationToken;

const REPORT_LIMIT: u64 = 64 * 1024;
const PROBE_LIMIT: Duration = Duration::from_secs(30);
const CODEC_NAME_LIMIT: usize = 24;

/// Video and audio details of a library song's first streams.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MediaQuality {
    /// The first video stream that is not cover art.
    pub video: Option<VideoQuality>,
    /// The first audio stream.
    pub audio: Option<AudioQuality>,
}

/// Picture size and codec of a video stream.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VideoQuality {
    /// `FFmpeg` codec name, such as `h264`.
    pub codec: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Codec and bit rate of an audio stream.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AudioQuality {
    /// `FFmpeg` codec name, such as `opus`.
    pub codec: String,
    /// Average bit rate in kilobits per second, when the container reports one.
    pub kbps: Option<u32>,
}

/// Reads the stream details of an already opened MP4 with `ffprobe`.
///
/// # Errors
/// Returns an error for cancellation, excessive output, a report without any
/// audio or video stream, or a failed or timed-out subprocess.
pub async fn probe_quality(source: File, shutdown: &CancellationToken) -> io::Result<MediaQuality> {
    let mut child = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-f",
            "mov",
            "-i",
            "/proc/self/fd/0",
            "-show_entries",
            "stream=codec_type,codec_name,width,height,bit_rate:stream_disposition=attached_pic",
            "-of",
            "compact=p=0",
        ])
        .stdin(source)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let mut report = Vec::new();
    tokio::select! {
        () = shutdown.cancelled() => return Err(io::ErrorKind::Interrupted.into()),
        result = timeout(PROBE_LIMIT, async {
            stdout.take(REPORT_LIMIT.saturating_add(1)).read_to_end(&mut report).await?;
            if u64::try_from(report.len()).map_err(io::Error::other)? > REPORT_LIMIT {
                return Err(io::Error::other("stream report exceeds limit"));
            }
            if !child.wait().await?.success() {
                return Err(io::Error::other("ffprobe stream report failed"));
            }
            Ok(())
        }) => result.map_err(|elapsed| io::Error::new(io::ErrorKind::TimedOut, elapsed))??,
    }
    parse(&String::from_utf8_lossy(&report))
}

fn parse(report: &str) -> io::Result<MediaQuality> {
    let mut quality = MediaQuality::default();
    for line in report.lines() {
        let field = |key: &str| {
            line.split('|')
                .find_map(|pair| pair.split_once('=').filter(|(name, _)| *name == key))
                .map(|(_, value)| value.trim())
        };
        if field("disposition:attached_pic") == Some("1") {
            continue;
        }
        let Some(codec) = field("codec_name").and_then(codec_name) else {
            continue;
        };
        let number = |key| field(key).and_then(|value| value.parse::<u32>().ok());
        match field("codec_type") {
            Some("video") if quality.video.is_none() => {
                if let (Some(width), Some(height)) = (number("width"), number("height"))
                    && width > 0
                    && height > 0
                {
                    quality.video = Some(VideoQuality {
                        codec,
                        width,
                        height,
                    });
                }
            }
            Some("audio") if quality.audio.is_none() => {
                quality.audio = Some(AudioQuality {
                    codec,
                    kbps: number("bit_rate")
                        .map(|bits| {
                            bits.saturating_add(500)
                                .checked_div(1000)
                                .unwrap_or_default()
                        })
                        .filter(|&kbps| kbps > 0),
                });
            }
            _ => {}
        }
    }
    if quality.video.is_none() && quality.audio.is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "no audio or video stream",
        ));
    }
    Ok(quality)
}

/// Keeps a short codec name made of ASCII letters, digits and underscores.
fn codec_name(name: &str) -> Option<String> {
    (!name.is_empty()
        && name.len() <= CODEC_NAME_LIMIT
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
    .then(|| name.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_first_video_and_audio_streams() {
        let report = "codec_name=h264|codec_type=video|width=854|height=480|bit_rate=66981|disposition:attached_pic=0\n\
            codec_name=opus|codec_type=audio|bit_rate=135438|disposition:attached_pic=0\n\
            codec_name=aac|codec_type=audio|bit_rate=128000|disposition:attached_pic=0\n";
        assert_eq!(
            parse(report).unwrap(),
            MediaQuality {
                video: Some(VideoQuality {
                    codec: "h264".into(),
                    width: 854,
                    height: 480
                }),
                audio: Some(AudioQuality {
                    codec: "opus".into(),
                    kbps: Some(135)
                }),
            },
            "first streams of each kind"
        );
    }

    #[test]
    fn skips_cover_art_and_keeps_an_unknown_bit_rate() {
        let report = "codec_name=mjpeg|codec_type=video|width=1280|height=720|bit_rate=N/A|disposition:attached_pic=1\n\
            codec_name=aac|codec_type=audio|bit_rate=N/A|disposition:attached_pic=0\n\
            codec_name=h264|codec_type=video|width=640|height=360|bit_rate=N/A|disposition:attached_pic=0\n";
        let quality = parse(report).unwrap();
        assert_eq!(
            quality.video.map(|video| (video.codec, video.height)),
            Some(("h264".to_owned(), 360)),
            "cover art is not the picture"
        );
        assert_eq!(
            quality.audio,
            Some(AudioQuality {
                codec: "aac".into(),
                kbps: None
            }),
            "unknown bit rate"
        );
    }

    #[test]
    fn audio_only_and_odd_codec_names() {
        let report = "codec_name=../x|codec_type=video|width=1|height=1\n\
            codec_name=MP3|codec_type=audio|bit_rate=320000\n";
        let quality = parse(report).unwrap();
        assert_eq!(quality.video, None, "unsafe codec name is dropped");
        assert_eq!(
            quality.audio.map(|audio| (audio.codec, audio.kbps)),
            Some(("mp3".to_owned(), Some(320))),
            "lowercase name and rounded bit rate"
        );
    }

    #[test]
    fn a_report_without_streams_is_invalid() {
        assert_eq!(
            parse("").unwrap_err().kind(),
            io::ErrorKind::InvalidData,
            "empty report"
        );
        assert_eq!(
            parse("codec_name=h264|codec_type=video|width=0|height=0\n")
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData,
            "no usable picture size"
        );
    }

    #[tokio::test]
    #[ignore = "requires FFmpeg and ffprobe"]
    async fn probes_a_real_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("song.mp4");
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=854x480:rate=25",
                "-f",
                "lavfi",
                "-i",
                "sine=f=440",
                "-t",
                "2",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "fixture");
        let quality = probe_quality(File::open(&path).unwrap(), &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            quality
                .video
                .map(|video| (video.codec, video.width, video.height)),
            Some(("h264".to_owned(), 854, 480)),
            "picture"
        );
        assert_eq!(
            quality.audio.map(|audio| audio.codec),
            Some("aac".to_owned()),
            "sound"
        );
    }
}
