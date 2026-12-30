//! `YouTube`'s own details of downloaded videos, kept by the downloader.

/// Library folder where downloads keep each video's details, one file per
/// video ID. The downloader writes the same folder.
pub const DETAILS_FOLDER: &str = ".karaoke-youtube";

const TEXT_LIMIT: usize = 200;

/// What `YouTube` reported about a video when it was downloaded.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct YoutubeDetails {
    /// View count on the day of the download.
    pub views: Option<u64>,
    /// Upload date as `YYYYMMDD`.
    pub uploaded: Option<String>,
    /// The channel that uploaded the video.
    pub channel: Option<String>,
    /// The music artist, when `YouTube` lists the video as a song.
    pub artist: Option<String>,
    /// The music track title, when `YouTube` lists the video as a song.
    pub track: Option<String>,
}

impl YoutubeDetails {
    /// Reads one tab-separated details line: views, upload date, channel,
    /// artist and track. Missing, malformed or overlong fields are left out.
    #[must_use]
    pub fn parse(line: &str) -> Self {
        let line = line.lines().next().unwrap_or_default();
        let mut fields = line.split('\t').map(text);
        let views = fields.next().flatten().and_then(|views| views.parse().ok());
        let uploaded = fields
            .next()
            .flatten()
            .filter(|date| date.len() == 8 && date.bytes().all(|byte| byte.is_ascii_digit()));
        Self {
            views,
            uploaded,
            channel: fields.next().flatten(),
            artist: fields.next().flatten(),
            track: fields.next().flatten(),
        }
    }

    /// The artist and track together, when `YouTube` lists both.
    #[must_use]
    pub fn song(&self) -> Option<(&str, &str)> {
        self.artist.as_deref().zip(self.track.as_deref())
    }
}

/// A trimmed field, or nothing for an empty, placeholder or overlong value.
fn text(field: &str) -> Option<String> {
    let field = field.trim();
    let placeholder = matches!(field, "" | "NA" | "None");
    let fits = field.chars().count() <= TEXT_LIMIT && !field.chars().any(char::is_control);
    (!placeholder && fits).then(|| field.to_owned())
}

#[cfg(test)]
mod tests {
    use super::YoutubeDetails;

    #[test]
    fn a_full_line_keeps_every_field() {
        let details =
            YoutubeDetails::parse("2100000000\t20111129\tAdeleVEVO\tAdele\tSomeone Like You\n");
        assert_eq!(details.views, Some(2_100_000_000), "views");
        assert_eq!(details.uploaded.as_deref(), Some("20111129"), "upload date");
        assert_eq!(details.channel.as_deref(), Some("AdeleVEVO"), "channel");
        assert_eq!(
            details.song(),
            Some(("Adele", "Someone Like You")),
            "artist and track"
        );
    }

    #[test]
    fn missing_and_malformed_fields_are_left_out() {
        let details = YoutubeDetails::parse("NA\t2011-11-29\t频道\t\t");
        assert_eq!(details.views, None, "no view count");
        assert_eq!(details.uploaded, None, "a date in another form is dropped");
        assert_eq!(
            details.channel.as_deref(),
            Some("频道"),
            "Unicode channels stay"
        );
        assert_eq!(details.song(), None, "no song without artist and track");
        assert_eq!(
            YoutubeDetails::parse(""),
            YoutubeDetails::default(),
            "an empty file"
        );
        let long = "x".repeat(201);
        assert_eq!(
            YoutubeDetails::parse(&format!("1\t\t{long}")).channel,
            None,
            "overlong text"
        );
    }
}
