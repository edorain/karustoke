use serde::Serialize;

/// What the About screen shows: the server's build for everyone, and its setup for a host's
/// bug report. It holds no tokens, addresses or singer names.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct About {
    /// The version, such as `0.1.0` for a release or `0.1.0+87` for 87 commits after it.
    pub version: String,
    /// The short Git commit the server was built from, when the build knew it.
    pub commit: Option<String>,
    /// The commit's date, as `YYYY-MM-DD`, when the build knew it.
    pub built: Option<String>,
    /// The instrumental helper and its cache key, when instrumentals are available.
    pub instrumentals: Option<String>,
    /// The download tool and its version, when downloads are available.
    pub downloader: Option<String>,
    /// The local title parser's model, when one is set.
    pub title_parser: Option<String>,
    /// When the server started, in seconds since the Unix epoch.
    pub started_at: Option<i64>,
}

/// Encodes the About screen's facts.
///
/// # Errors
///
/// Returns a serialization error if JSON encoding fails.
pub fn encode_about(about: &About) -> serde_json::Result<String> {
    serde_json::to_string(about)
}
