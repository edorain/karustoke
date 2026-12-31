use serde::{Deserialize, Serialize};

/// An HTTP request to browse or search the current catalog.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LibraryQuery {
    /// Optional substring to find in song titles.
    pub q: Option<String>,
    /// Start index for the current query.
    pub offset: Option<usize>,
    /// Exact library-relative parent folder. An empty string selects the root.
    pub folder: Option<String>,
    /// Title order before taking a page.
    #[serde(default)]
    pub sort: LibrarySort,
}

/// An HTTP request for a download's cover picture.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CoverQuery {
    /// The `YouTube` video ID whose cover to read.
    pub video: String,
}

/// Supported ordering of library search results.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySort {
    /// Sort by normalized title from A to Z.
    #[default]
    TitleAsc,
    /// Sort by normalized title from Z to A.
    TitleDesc,
}

/// One page from the current catalog and the latest scan status.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct LibraryPage {
    /// Session revision at which the current catalog was installed.
    pub catalog_revision: Option<u64>,
    /// Latest scan status.
    pub status: LibraryStatus,
    /// Songs matching this page of the query.
    pub songs: Vec<LibrarySong>,
    /// Offset to request next, or null at the end.
    pub next_offset: Option<usize>,
    /// Total warnings from the last successful scan.
    pub warning_count: usize,
    /// First warnings in stable path order from the last successful scan.
    pub warnings: Vec<LibraryWarning>,
    /// Parent folders of catalogued songs. An empty string represents the root.
    #[serde(default)]
    pub folders: Vec<String>,
    /// Songs sung since the server started, latest first.
    #[serde(default)]
    pub sung_tonight: Vec<String>,
    /// Where the local title parser stands, when the host turned it on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_parser: Option<WireTitleParser>,
}

/// State of the library worker's most recent scan.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryStatus {
    /// No filesystem root was configured.
    #[default]
    NotConfigured,
    /// The worker is preparing the first catalog.
    Starting,
    /// The current catalog is available.
    Ready,
    /// The last scan failed. Any previous catalog is still available.
    Failed,
}

/// Where the optional local title parser stands.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct WireTitleParser {
    /// The Ollama model it asks.
    pub model: String,
    /// Whether the host paused it.
    pub paused: bool,
    /// Songs it split.
    pub split: usize,
    /// Songs it could not split, which keep the rules' guess.
    pub unsplit: usize,
    /// Songs still waiting to be asked about.
    pub waiting: usize,
    /// When it tries again after Ollama could not be reached, in seconds since
    /// the Unix epoch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<i64>,
}

/// A song available to queue.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct LibrarySong {
    /// Exact relative song ID.
    pub song_id: String,
    /// Original title.
    pub title: String,
    /// Artist and song title guessed from the original title.
    pub parsed: WireTitleParts,
    /// What `YouTube` reported when the song was downloaded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub youtube: Option<WireYoutubeDetails>,
    /// When the song file arrived or last changed, in seconds since the Unix
    /// epoch, once the server has read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<i64>,
    /// How often the room has sung the song, once it has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plays: Option<u32>,
    /// When the room last sang the song, in seconds since the Unix epoch, once
    /// it has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_sung: Option<i64>,
    /// Whether the name and artist shown are the local title parser's guess.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ai_guess: bool,
    /// The heading the song files under in title order: A to Z, Chinese by
    /// the pinyin of its first character, or # for anything else.
    pub letter: String,
    /// Stream details of the song file, once the server has read them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<WireMediaQuality>,
}

/// Artist and song title guessed from a song's original title.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct WireTitleParts {
    /// The performing artist, when the title names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    /// The song title without the artist or video noise.
    pub title: String,
    /// The writing system of the song title.
    pub script: WireScript,
    /// Whether the title followed a pattern clear enough to trust.
    pub sure: bool,
}

/// What `YouTube` reported about a downloaded video on the day of the download.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct WireYoutubeDetails {
    /// View count on the day of the download.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub views: Option<u64>,
    /// Upload date as `YYYYMMDD`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uploaded: Option<String>,
    /// The channel that uploaded the video.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
}

/// The writing system of a song title.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WireScript {
    /// Chinese characters without Japanese kana.
    Han,
    /// Latin letters and no Chinese characters.
    Latin,
    /// Any other script.
    Other,
}

/// Video and audio details of a library song file.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WireMediaQuality {
    /// The first video stream that is not cover art.
    pub video: Option<WireVideoQuality>,
    /// The first audio stream.
    pub audio: Option<WireAudioQuality>,
}

/// Picture size and codec of a video stream.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WireVideoQuality {
    /// `FFmpeg` codec name, such as `h264`.
    pub codec: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Codec and average bit rate of an audio stream.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WireAudioQuality {
    /// `FFmpeg` codec name, such as `opus`.
    pub codec: String,
    /// Average bit rate in kilobits per second, when the container reports one.
    pub kbps: Option<u32>,
}

/// A path omitted by the scanner.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct LibraryWarning {
    /// Relative display path. Invalid UTF-8 is replaced for display only.
    pub path: String,
    /// Why the path was skipped.
    pub reason: LibraryWarningReason,
}

/// Public reasons the worker can skip a path.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryWarningReason {
    /// The path could not be read.
    Unreadable,
    /// The path was not valid UTF-8.
    NonUtf8,
    /// The path was a symlink.
    Symlink,
}

/// Encodes a library page as JSON.
///
/// # Errors
///
/// Returns a serialization error if the page cannot be encoded.
pub fn encode_library(page: &LibraryPage) -> serde_json::Result<String> {
    serde_json::to_string(page)
}

#[cfg(test)]
mod tests {
    use crate::{
        ClientMessage, DecodeError, Intent, LibrarySong, ServerMessage, VERSION, WireAudioQuality,
        WireMediaQuality, WireScript, WireTitleParts, WireVideoQuality, decode_client,
        decode_server, encode_client, encode_server,
    };

    fn quality() -> WireMediaQuality {
        WireMediaQuality {
            video: Some(WireVideoQuality {
                codec: "h264".into(),
                width: 854,
                height: 480,
            }),
            audio: Some(WireAudioQuality {
                codec: "opus".into(),
                kbps: None,
            }),
        }
    }

    #[test]
    fn library_songs_carry_quality_only_once_known() {
        let unknown = LibrarySong {
            song_id: "a.mp4".into(),
            title: "a".into(),
            parsed: WireTitleParts {
                artist: None,
                title: "a".into(),
                script: WireScript::Latin,
                sure: false,
            },
            youtube: None,
            added: None,
            plays: None,
            last_sung: None,
            ai_guess: false,
            letter: "A".into(),
            quality: None,
        };
        insta::assert_snapshot!(serde_json::to_string(&unknown).unwrap(), @r#"{"song_id":"a.mp4","title":"a","parsed":{"title":"a","script":"latin","sure":false},"letter":"A"}"#);
        let known = LibrarySong {
            quality: Some(quality()),
            ..unknown
        };
        insta::assert_snapshot!(serde_json::to_string(&known).unwrap(), @r#"{"song_id":"a.mp4","title":"a","parsed":{"title":"a","script":"latin","sure":false},"letter":"A","quality":{"video":{"codec":"h264","width":854,"height":480},"audio":{"codec":"opus","kbps":null}}}"#);
    }

    #[test]
    fn media_quality_change_is_a_host_frame() {
        let frame = ServerMessage::MediaQualityChanged {
            protocol_version: VERSION,
            song_id: "a.mp4".into(),
            quality: quality(),
        };
        let json = encode_server(&frame).unwrap();
        insta::assert_snapshot!(json, @r#"{"type":"media_quality_changed","protocol_version":1,"song_id":"a.mp4","quality":{"video":{"codec":"h264","width":854,"height":480},"audio":{"codec":"opus","kbps":null}}}"#);
        assert_eq!(decode_server(&json).unwrap(), frame, "round trip");
    }

    #[test]
    fn library_delete_is_a_strict_host_intent() {
        let json = r#"{"type":"command","protocol_version":1,"command_id":2,"expected_revision":7,"command":{"type":"delete_song","song_id":"Album/Old.MP4"}}"#;
        let frame = decode_client(json).expect("delete command");
        assert!(
            matches!(&frame, ClientMessage::Command { command: intent @ Intent::DeleteSong { .. }, .. } if intent.requires_host())
        );
        insta::assert_snapshot!(encode_client(&frame).expect("encode delete"), @r#"{"type":"command","protocol_version":1,"command_id":2,"expected_revision":7,"command":{"type":"delete_song","song_id":"Album/Old.MP4"}}"#);
        let extra = json.replace("\"song_id\":", "\"confirmed\":true,\"song_id\":");
        assert_eq!(
            decode_client(&extra),
            Err(DecodeError::Invalid {
                command_id: Some(2)
            })
        );
    }

    #[test]
    fn library_rename_is_a_strict_host_intent() {
        let json = r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"rename_song","song_id":"Album/Old.MP4","title":"新しい曲"}}"#;
        let frame = decode_client(json).expect("rename command");
        assert!(
            matches!(&frame, ClientMessage::Command { command: intent @ Intent::RenameSong { .. }, .. } if intent.requires_host())
        );
        insta::assert_snapshot!(encode_client(&frame).expect("encode rename"), @r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"rename_song","song_id":"Album/Old.MP4","title":"新しい曲"}}"#);
        let extra = json.replace("\"title\":", "\"folder\":\"Other\",\"title\":");
        assert_eq!(
            decode_client(&extra),
            Err(DecodeError::Invalid {
                command_id: Some(1)
            })
        );
    }
}
