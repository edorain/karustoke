use std::{fs, path::Path};

use crate::{DownloadOptions, DownloadQuality};

use super::{DownloadSettings, YtDlp, file_name};

#[test]
fn selected_download_options_map_to_fixed_formats_and_creator_caption_arguments() {
    let adapter = YtDlp {
        root: "unused".into(),
        binary: "yt-dlp".to_owned(),
        settings: DownloadSettings::default(),
    };
    for (quality, format) in [
        (
            DownloadQuality::Best,
            "bv[height<=1080][vcodec^=avc1]+ba/bv[height<=1080]+ba/b[height<=1080]",
        ),
        (
            DownloadQuality::UpTo360p,
            "bv[height<=360][vcodec^=avc1]+ba/bv[height<=360]+ba/b[height<=360]",
        ),
        (
            DownloadQuality::UpTo720p,
            "bv[height<=720][vcodec^=avc1]+ba/bv[height<=720]+ba/b[height<=720]",
        ),
    ] {
        for captions in [false, true] {
            let command = adapter.command(
                Path::new("payload.mp4"),
                Path::new("title"),
                "https://www.youtube.com/watch?v=abcdefghij0",
                DownloadOptions { quality, captions },
            );
            let args: Vec<_> = command.as_std().get_args().collect();
            assert!(args.windows(2).any(|pair| pair == ["--format", format]));
            assert!(
                args.windows(2)
                    .any(|pair| pair == ["--merge-output-format", "mp4"]),
                "separate streams are joined into one MP4"
            );
            assert!(
                !args.iter().any(|arg| *arg == "--recode-video"
                    || *arg == "--audio-format"
                    || *arg == "--extract-audio"),
                "audio and video are copied, never re-encoded"
            );
            assert_eq!(args.iter().any(|arg| *arg == "--embed-subs"), captions);
            assert_eq!(
                args.windows(2)
                    .any(|pair| pair == ["--sub-langs", "all,-live_chat"]),
                captions
            );
            assert!(!args.iter().any(|arg| *arg == "--write-auto-subs"));
        }
    }
}

#[test]
fn download_copy_names_are_unique_and_keep_the_legacy_default() {
    let dir = tempfile::tempdir().unwrap();
    let title = dir.path().join("title");
    fs::write(&title, "Chanson 🎶").unwrap();
    let mut names = std::collections::BTreeSet::new();
    for quality in [
        DownloadQuality::Best,
        DownloadQuality::UpTo360p,
        DownloadQuality::UpTo720p,
    ] {
        for captions in [false, true] {
            let name = file_name(&title, "abcdefghij0", DownloadOptions { quality, captions });
            assert!(names.insert(name));
        }
    }
    assert!(names.contains("Chanson 🎶 [abcdefghij0].mp4"));
}

#[test]
fn downloads_pace_their_requests_to_youtube() {
    let adapter = YtDlp {
        root: "unused".into(),
        binary: "yt-dlp".to_owned(),
        settings: DownloadSettings::default(),
    };
    let command = adapter.command(
        Path::new("payload.mp4"),
        Path::new("title"),
        "https://www.youtube.com/watch?v=abcdefghij0",
        DownloadOptions::default(),
    );
    let args: Vec<_> = command.as_std().get_args().collect();
    for pair in [
        ["--sleep-requests", "1"],
        ["--sleep-interval", "3"],
        ["--max-sleep-interval", "8"],
    ] {
        assert!(args.windows(2).any(|found| found == pair), "{pair:?}");
    }
}

#[test]
fn downloads_ask_for_youtube_details_before_the_title() {
    let adapter = YtDlp {
        root: "unused".into(),
        binary: "yt-dlp".to_owned(),
        settings: DownloadSettings::default(),
    };
    let command = adapter.command(
        Path::new("work/payload.mp4"),
        Path::new("work/title"),
        "https://www.youtube.com/watch?v=abcdefghij0",
        DownloadOptions::default(),
    );
    let args: Vec<_> = command.as_std().get_args().collect();
    let prints: Vec<_> = args
        .windows(3)
        .filter(|window| window[0] == "--print-to-file")
        .map(|window| (window[1], window[2]))
        .collect();
    assert_eq!(prints.len(), 2, "details and title are both printed");
    assert!(
        prints[0].0.to_str().is_some_and(
            |template| template.contains("%(view_count|)s") && template.contains("%(track|)s")
        ),
        "the first print is the details line: {prints:?}"
    );
    assert_eq!(
        prints[0].1, "work/details",
        "details sit beside the title file"
    );
    assert_eq!(
        prints[1],
        ("after_move:title".as_ref(), "work/title".as_ref()),
        "the title stays last"
    );
}

#[test]
fn downloads_ask_for_a_jpeg_cover_before_the_payload_output() {
    let adapter = YtDlp {
        root: "unused".into(),
        binary: "yt-dlp".to_owned(),
        settings: DownloadSettings::default(),
    };
    let command = adapter.command(
        Path::new("work/payload.mp4"),
        Path::new("work/title"),
        "https://www.youtube.com/watch?v=abcdefghij0",
        DownloadOptions::default(),
    );
    let args: Vec<_> = command.as_std().get_args().collect();
    assert!(
        args.windows(3)
            .any(|found| found == ["--write-thumbnail", "--convert-thumbnails", "jpg"]),
        "{args:?}"
    );
    let outputs: Vec<_> = args
        .windows(2)
        .filter(|pair| pair[0] == "--output")
        .map(|pair| pair[1])
        .collect();
    assert_eq!(
        outputs,
        ["thumbnail:work/thumb.%(ext)s", "work/payload.mp4"],
        "the cover goes beside the title and the payload output stays last"
    );
}

#[test]
fn a_details_fetch_skips_the_download_and_keeps_the_same_line() {
    let adapter = YtDlp {
        root: "unused".into(),
        binary: "yt-dlp".to_owned(),
        settings: DownloadSettings::default(),
    };
    let command = adapter.details_command(
        Path::new("work/title"),
        "https://www.youtube.com/watch?v=abcdefghij0",
    );
    let args: Vec<_> = command.as_std().get_args().collect();
    assert!(
        args.contains(&"--skip-download".as_ref()),
        "no media is downloaded"
    );
    assert!(
        args.windows(2)
            .any(|pair| pair == ["--sleep-requests", "1"]),
        "requests stay paced"
    );
    let print = args
        .windows(3)
        .find(|window| window[0] == "--print-to-file")
        .expect("details are printed");
    assert_eq!(
        print[1]
            .to_str()
            .and_then(|template| template.strip_prefix("video:")),
        super::DETAILS_TEMPLATE.strip_prefix("after_move:"),
        "the line matches a download's"
    );
    assert_eq!(print[2], "work/details", "beside the title file");
}
