//! Offline measurement of a source audio track.

use std::{fs::File, io, process::Stdio, time::Duration};

use karaoke_core::NormalizationSettings;
use tokio::{io::AsyncReadExt as _, process::Command, time::timeout};
use tokio_util::sync::CancellationToken;

const REPORT_LIMIT: u64 = 16 * 1024 * 1024;
const MEASUREMENT_LIMIT: Duration = Duration::from_secs(600);
/// Most points in a waveform outline.
pub const WAVEFORM_POINTS: usize = 200;
/// Loudness below the loudest point that still draws, in tenths of a LU.
const WAVEFORM_RANGE_TENTHS: i32 = 300;
/// Momentary loudness at or below this level draws nothing, in tenths of a LUFS.
const WAVEFORM_SILENCE_TENTHS: i32 = -700;

/// Whole-track measurements and the study's smoothed gain, in millidecibels.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Loudness {
    /// Integrated loudness, in tenths of a LUFS.
    pub integrated_tenths: i32,
    /// Loudness range, in tenths of a LU.
    pub range_tenths: i32,
    /// True peak, in tenths of a dBTP; silence has no finite peak.
    pub peak_tenths: Option<i32>,
    /// Gain points at one-second intervals, starting at one second.
    pub gains: Vec<i32>,
    /// Outline of the momentary loudness over the whole track, from 0 to
    /// 100, with at most [`WAVEFORM_POINTS`] evenly spaced points.
    pub waveform: Vec<u8>,
}

/// Container format of an opened audio source.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoudnessFormat {
    /// The primary audio of a library MP4.
    Mp4,
    /// A prepared instrumental FLAC.
    Flac,
}

/// Measures the primary audio of an already opened media file with `FFmpeg`.
///
/// # Errors
/// Returns an error for unavailable audio, invalid measurements, cancellation,
/// excessive output, or a failed or timed-out subprocess.
pub async fn analyze_loudness(
    source: File,
    format: LoudnessFormat,
    shutdown: &CancellationToken,
) -> io::Result<Loudness> {
    analyze_loudness_raw(source, format, shutdown)
        .await
        .map(|(analysis, _)| analysis)
}

/// Measures loudness and retains the raw one-second levels for reprocessing.
///
/// # Errors
/// Returns an error when the source cannot be analyzed.
pub async fn analyze_loudness_raw(
    source: File,
    format: LoudnessFormat,
    shutdown: &CancellationToken,
) -> io::Result<(Loudness, Vec<i32>)> {
    let demuxer = match format {
        LoudnessFormat::Mp4 => "mov",
        LoudnessFormat::Flac => "flac",
    };
    let mut child = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-hide_banner",
            "-nostats",
            "-v",
            "info",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-protocol_whitelist",
            "file,pipe",
            "-f",
            demuxer,
            "-i",
            "/proc/self/fd/0",
            "-map",
            "0:a:0",
            "-af",
            "aresample=async=1:first_pts=0,ebur128=peak=true",
            "-f",
            "null",
            "-",
        ])
        .stdin(source)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stderr = child.stderr.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let mut report = Vec::new();
    tokio::select! {
        () = shutdown.cancelled() => return Err(io::ErrorKind::Interrupted.into()),
        result = timeout(MEASUREMENT_LIMIT, async {
            stderr.take(REPORT_LIMIT.saturating_add(1)).read_to_end(&mut report).await?;
            if u64::try_from(report.len()).map_err(io::Error::other)? > REPORT_LIMIT {
                return Err(io::Error::other("loudness report exceeds limit"));
            }
            if !child.wait().await?.success() {
                return Err(io::Error::other("FFmpeg loudness analysis failed"));
            }
            Ok(())
        }) => result.map_err(|elapsed| io::Error::new(io::ErrorKind::TimedOut, elapsed))??,
    }
    parse_raw(&String::from_utf8_lossy(&report))
}

#[cfg(test)]
fn parse(report: &str) -> io::Result<Loudness> {
    parse_raw(report).map(|(analysis, _)| analysis)
}

fn parse_raw(report: &str) -> io::Result<(Loudness, Vec<i32>)> {
    let mut levels = Vec::new();
    let mut momentary = Vec::new();
    let (frames, summary) = report
        .rsplit_once("Summary:")
        .ok_or_else(|| invalid("no summary after", last_line(report)))?;
    for line in frames
        .lines()
        .filter(|line| line.starts_with("[Parsed_ebur128_"))
    {
        let Some(time) = value(line, "t:").and_then(|time| time.parse::<f64>().ok()) else {
            continue;
        };
        if let Some(level) = value(line, "M:").and_then(level) {
            momentary.push(level);
        }
        if (time - time.round()).abs() < 0.025_f64 && time >= 0.975_f64 {
            let level = value(line, "S:").and_then(level);
            levels.push(level.ok_or_else(|| invalid("short-term level in", line))?);
        }
    }
    let field = |label: &str| {
        let found = value(summary, label);
        found
            .and_then(tenths)
            .ok_or_else(|| invalid(label, found.unwrap_or("nothing")))
    };
    let integrated_tenths = field("I:")?;
    let range_tenths = field("LRA:")?;
    let peak = value(summary, "Peak:").ok_or_else(|| invalid("Peak:", "nothing"))?;
    let peak_tenths = if peak == "-inf" {
        None
    } else {
        Some(tenths(peak).ok_or_else(|| invalid("Peak:", peak))?)
    };
    if levels.is_empty() {
        levels.push(integrated_tenths);
    }
    Ok((
        Loudness {
            integrated_tenths,
            range_tenths,
            peak_tenths,
            gains: envelope(&levels, NormalizationSettings::default()),
            waveform: waveform(&momentary),
        },
        levels,
    ))
}

/// Reduces momentary loudness, sampled every 100 ms, to an outline relative
/// to the track's loudest point. Each point keeps the loudest sample it covers.
fn waveform(momentary: &[i32]) -> Vec<u8> {
    let count = momentary.len().min(WAVEFORM_POINTS);
    let points: Vec<i32> = (0..count)
        .filter_map(|index| {
            let start = index.checked_mul(momentary.len())?.checked_div(count)?;
            let end = index
                .checked_add(1)?
                .checked_mul(momentary.len())?
                .checked_div(count)?
                .max(start.checked_add(1)?);
            momentary.get(start..end)?.iter().copied().max()
        })
        .collect();
    let Some(loudest) = points.iter().copied().max() else {
        return Vec::new();
    };
    if loudest <= WAVEFORM_SILENCE_TENTHS {
        return vec![0; points.len()];
    }
    let floor = loudest.saturating_sub(WAVEFORM_RANGE_TENTHS);
    points
        .iter()
        .map(|&level| {
            let above = level.clamp(floor, loudest).saturating_sub(floor);
            let scaled = above
                .saturating_mul(100)
                .checked_div(WAVEFORM_RANGE_TENTHS)
                .unwrap_or_default();
            u8::try_from(scaled).unwrap_or(u8::MAX)
        })
        .collect()
}

/// An unreadable report, naming the part that could not be read so that the
/// server log shows why a song has no loudness analysis.
fn invalid(part: &str, found: &str) -> io::Error {
    let found: String = found.chars().take(160).collect();
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("invalid loudness report: {part} {found:?}"),
    )
}

fn last_line(report: &str) -> &str {
    report
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("nothing")
}

fn value<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    line.split_once(label)?.1.split_whitespace().next()
}

/// The level `FFmpeg` prints for digital silence, in tenths of a LUFS.
const SILENCE_TENTHS: i32 = -1_207;

/// A momentary or short-term level. `FFmpeg` prints `nan` or `-inf` for some silent
/// stretches, which read as silence so each second keeps its place.
fn level(text: &str) -> Option<i32> {
    match text {
        "nan" | "-nan" | "-inf" => Some(SILENCE_TENTHS),
        _ => tenths(text),
    }
}

fn tenths(number: &str) -> Option<i32> {
    let (whole, fraction) = number.split_once('.')?;
    let whole = whole.parse::<i32>().ok()?.checked_mul(10)?;
    let fraction = fraction.parse::<i32>().ok()?;
    if fraction > 9_i32 {
        return None;
    }
    if number.starts_with('-') {
        whole.checked_sub(fraction)
    } else {
        whole.checked_add(fraction)
    }
}

#[cfg(test)]
fn smooth(levels: &[i32]) -> Vec<i32> {
    envelope(levels, NormalizationSettings::default())
}

/// Builds gain points from previously measured short-term loudness.
/// Invalid settings produce no gain points.
#[must_use]
pub fn envelope(levels: &[i32], settings: NormalizationSettings) -> Vec<i32> {
    if !settings.valid() {
        return Vec::new();
    }
    let radius = usize::try_from(settings.smoothing / 2_i32).unwrap_or_default();
    let points: Vec<_> = levels
        .iter()
        .map(|&level| {
            if level < settings.quiet {
                0_i32
            } else {
                settings
                    .target
                    .saturating_sub(level)
                    .clamp(settings.reduction.saturating_neg(), settings.boost)
            }
        })
        .collect();
    points
        .iter()
        .enumerate()
        .filter_map(|(index, _)| {
            let window = points.get(
                index.saturating_sub(radius)
                    ..index
                        .saturating_add(radius)
                        .saturating_add(1)
                        .min(points.len()),
            )?;
            let sum = window.iter().sum::<i32>().saturating_mul(100);
            let count = i32::try_from(window.len()).ok()?;
            sum.saturating_add(sum.signum().saturating_mul(count / 2))
                .checked_div(count)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_smooths_bounded_gain_and_does_not_boost_silence() {
        let levels = [-600_i32; 15];
        assert_eq!(smooth(&levels), vec![0_i32; 15]);
        assert_eq!(smooth(&[-350_i32; 15]), vec![6_000_i32; 15]);
        assert_eq!(smooth(&[-20_i32; 15]), vec![-12_000_i32; 15]);
        let levels = [
            -350_i32, -350_i32, -350_i32, -350_i32, -20_i32, -20_i32, -20_i32, -20_i32,
        ];
        assert_eq!(
            smooth(&levels),
            vec![
                6_000_i32,
                2_400_i32,
                0_i32,
                -1_714_i32,
                -4_286_i32,
                -6_000_i32,
                -8_400_i32,
                -12_000_i32
            ]
        );
    }

    #[test]
    fn ffmpeg_report_preserves_measurements_and_uses_one_point_per_second() {
        let report = "[Parsed_ebur128_1 @ 0] t: 0.89998 TARGET:-23 LUFS M: -35.7 S: -120.7 I: -35.7 LUFS LRA: 0.0 LU\n\
            [Parsed_ebur128_1 @ 0] t: 0.99998 TARGET:-23 LUFS M: -35.7 S: -120.7 I: -35.7 LUFS LRA: 0.0 LU\n\
            [Parsed_ebur128_1 @ 0] t: 1.99998 TARGET:-23 LUFS M: -35.7 S: -35.7 I: -35.7 LUFS LRA: 0.0 LU\n\
            [Parsed_ebur128_1 @ 0] Summary:\n\
            Integrated loudness:\n I: -19.4 LUFS\n Threshold: -30.0 LUFS\n Loudness range:\n LRA: 12.3 LU\n True peak:\n Peak: -1.2 dBFS\n";
        let analysis = parse(report).expect("valid report");
        assert_eq!(analysis.integrated_tenths, -194_i32);
        assert_eq!(analysis.range_tenths, 123_i32);
        assert_eq!(analysis.peak_tenths, Some(-12_i32));
        assert_eq!(analysis.gains, vec![3_000_i32, 3_000_i32]);
        assert!(parse("no audio").is_err());
    }

    #[test]
    fn silent_stretches_that_ffmpeg_reports_as_nan_read_as_silence() {
        // Frame lines from Ean's server log on 2026-12-31, for songs whose analysis
        // failed on every scan because a silent stretch printed nan.
        let report = "[Parsed_ebur128_1 @ 0x7fe254016a80] t: 22.999977  TARGET:-23 LUFS    M: -18.0 S: -19.0     I: -18.6 LUFS       LRA:  12.3 LU  FTPK:  -3.1  -3.2 dBFS  TPK:  -3.1\n\
            [Parsed_ebur128_1 @ 0x7fe254016a80] t: 23.999977  TARGET:-23 LUFS    M:-150.1 S:   nan     I: -18.6 LUFS       LRA:  12.3 LU  FTPK:  -inf  -inf dBFS  TPK:  -3.1\n\
            [Parsed_ebur128_1 @ 0x7fd710016a80] t: 24.999977 TARGET:-23 LUFS    M:   nan S:   nan     I:  -9.9 LUFS       LRA:   7.5 LU  FTPK:  -inf  -inf dBFS  TPK:   0.2\n\
            [Parsed_ebur128_1 @ 0] Summary:\n\
            Integrated loudness:\n I: -18.6 LUFS\n Threshold: -28.9 LUFS\n Loudness range:\n LRA: 12.3 LU\n True peak:\n Peak: 1.0 dBFS\n";
        let (analysis, levels) = parse_raw(report).expect("a silent stretch is not an error");
        assert_eq!(
            levels,
            vec![-190_i32, -1_207_i32, -1_207_i32],
            "one level a second, silence for nan"
        );
        assert_eq!(analysis.integrated_tenths, -186_i32);
        assert_eq!(analysis.range_tenths, 123_i32);
        assert_eq!(analysis.peak_tenths, Some(10_i32));
        assert_eq!(
            analysis.gains.len(),
            3,
            "silence keeps its seconds in the gain curve"
        );
        assert_eq!(
            analysis.waveform,
            vec![100_u8, 0_u8, 0_u8],
            "silence draws nothing"
        );
    }

    #[test]
    fn an_unreadable_report_names_the_part_that_failed() {
        let message = |report: &str| parse(report).map(|_| ()).unwrap_err().to_string();
        assert_eq!(
            message("Output file is empty, nothing was encoded\n"),
            "invalid loudness report: no summary after \"Output file is empty, nothing was encoded\""
        );
        let report = "[Parsed_ebur128_0 @ 0] t: 0.99998 TARGET:-23 LUFS M: -20.0 S: loud\n\
            [Parsed_ebur128_0 @ 0] Summary:\n I: -19.4 LUFS\n LRA: 1.0 LU\n Peak: -1.0 dBFS\n";
        assert!(
            message(report).contains("short-term level in \"[Parsed_ebur128_0 @ 0] t: 0.99998")
        );
        let summary = "[Parsed_ebur128_0 @ 0] Summary:\n I: -inf LUFS\n";
        assert_eq!(message(summary), "invalid loudness report: I: \"-inf\"");
    }

    #[test]
    fn ffmpeg_report_outlines_momentary_loudness_against_the_loudest_point() {
        let report = "[Parsed_ebur128_1 @ 0] t: 0.0999792  TARGET:-23 LUFS    M:-120.7 S:-120.7     I: -70.0 LUFS       LRA:   0.0 LU  FTPK: -20.0 dBFS  TPK: -20.0 dBFS\n\
            [Parsed_ebur128_1 @ 0] t: 0.199979   TARGET:-23 LUFS    M: -26.8 S:-120.7     I: -26.8 LUFS       LRA:   0.0 LU  FTPK: -20.1 dBFS  TPK: -20.0 dBFS\n\
            [Parsed_ebur128_1 @ 0] t: 0.299979   TARGET:-23 LUFS    M: -11.8 S:-120.7     I: -20.0 LUFS       LRA:   0.0 LU  FTPK: -2.0 dBFS  TPK: -2.0 dBFS\n\
            [Parsed_ebur128_1 @ 0] t: 0.399979   TARGET:-23 LUFS    M: -60.0 S:-120.7     I: -20.0 LUFS       LRA:   0.0 LU  FTPK: -40.0 dBFS  TPK: -2.0 dBFS\n\
            [Parsed_ebur128_1 @ 0] Summary:\n\
            Integrated loudness:\n I: -20.0 LUFS\n Threshold: -30.0 LUFS\n Loudness range:\n LRA: 1.0 LU\n True peak:\n Peak: -2.0 dBFS\n";
        let analysis = parse(report).expect("valid report");
        assert_eq!(analysis.waveform, vec![0_u8, 50_u8, 100_u8, 0_u8]);
    }

    #[test]
    fn waveform_keeps_the_loudest_sample_of_each_point() {
        let momentary: Vec<i32> = (0_i32..1_000_i32)
            .map(|index| {
                if index % 5_i32 == 0_i32 {
                    -100_i32
                } else {
                    -400_i32
                }
            })
            .collect();
        let outline = waveform(&momentary);
        assert_eq!(outline.len(), WAVEFORM_POINTS);
        assert!(outline.iter().all(|&point| point == 100_u8));
        let quiet = waveform(&[-400_i32, -250_i32, -100_i32]);
        assert_eq!(quiet, vec![0_u8, 50_u8, 100_u8]);
    }

    #[test]
    fn waveform_is_flat_for_silence_and_empty_without_samples() {
        assert_eq!(waveform(&[-1_207_i32; 12]), vec![0_u8; 12]);
        assert_eq!(waveform(&[]), Vec::<u8>::new());
    }
}

#[cfg(test)]
#[test]
fn custom_envelope_uses_cached_levels_and_respects_new_limits() {
    let levels = [-600_i32, -350_i32, -20_i32];
    let settings = NormalizationSettings {
        target: -240,
        boost: 120,
        reduction: 240,
        quiet: -500,
        peak: -10,
        smoothing: 1,
    };
    assert_eq!(
        envelope(&levels, settings),
        vec![0_i32, 11_000_i32, -22_000_i32]
    );
    assert_eq!(
        envelope(&levels, NormalizationSettings::default()),
        smooth(&levels)
    );
}
