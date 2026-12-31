//! Which build of the server is running, for the About screen, the TV and the log.
//!
//! The Docker build reads the checkout's Git history and passes two values to the compiler:
//! `KARAOKE_BUILD_DESCRIBE`, the output of `git describe --tags --long --always`, and
//! `KARAOKE_BUILD_DATE`, the commit's date. A build without them, such as `cargo build`, is a
//! development build.

/// The server's version and where it came from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BuildInfo {
    /// `0.1.0` for a release, `0.1.0+87` for 87 commits after it, or `dev` with no release tag.
    pub(crate) version: String,
    /// The short commit, when the build knew it.
    pub(crate) commit: Option<String>,
    /// The commit's date as `YYYY-MM-DD`, when the build knew it.
    pub(crate) date: Option<String>,
}

impl BuildInfo {
    /// The build this binary was compiled as.
    #[must_use]
    pub(crate) fn current() -> Self {
        Self::parse(
            option_env!("KARAOKE_BUILD_DESCRIBE"),
            option_env!("KARAOKE_BUILD_DATE"),
        )
    }

    /// Reads `git describe --tags --long --always` and the commit date. Anything it does not
    /// recognise is left out rather than shown.
    #[must_use]
    pub(crate) fn parse(describe: Option<&str>, date: Option<&str>) -> Self {
        let describe = describe.map(str::trim).filter(|value| !value.is_empty());
        let (version, commit) = describe.map_or((None, None), |text| {
            tagged(text).map_or_else(
                || (None, commit_hash(text)),
                |(version, commit)| (Some(version), Some(commit)),
            )
        });
        Self {
            version: version.unwrap_or_else(|| "dev".to_owned()),
            commit,
            date: date
                .map(str::trim)
                .filter(|value| is_date(value))
                .map(str::to_owned),
        }
    }

    /// The short form shown in quiet places, such as `0.1.0+87 · 15f4519`.
    #[must_use]
    pub(crate) fn label(&self) -> String {
        let commit = self.commit.as_deref().unwrap_or("commit unknown");
        format!("{} · {commit}", self.version)
    }
}

/// `v0.1.0-87-g15f4519` as (`0.1.0+87`, `15f4519`), and `v0.1.0-0-g8924b24` as (`0.1.0`, ...).
fn tagged(text: &str) -> Option<(String, String)> {
    let (rest, hash) = text.rsplit_once("-g")?;
    let commit = commit_hash(hash)?;
    let (tag, distance) = rest.rsplit_once('-')?;
    let distance: u32 = distance.parse().ok()?;
    let release = tag.strip_prefix('v')?;
    let mut parts = release.split('.');
    let numbers = parts
        .by_ref()
        .take(3)
        .filter(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        .count();
    if numbers != 3 || parts.next().is_some() {
        return None;
    }
    let version = if distance == 0 {
        release.to_owned()
    } else {
        format!("{release}+{distance}")
    };
    Some((version, commit))
}

fn commit_hash(text: &str) -> Option<String> {
    let valid = (7..=40).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    valid.then(|| text.to_ascii_lowercase())
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| {
            if index == 4 || index == 7 {
                *byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        })
}

/// What this server found it can do, for the About screen's setup rows.
#[derive(Clone, Debug, Default)]
pub(crate) struct Setup<'a> {
    /// The instrumental helper's path and cache key, when its check passed.
    pub(crate) separator: Option<(&'a std::path::Path, Option<&'a str>)>,
    /// The download tool's version, when its check passed.
    pub(crate) downloader: Option<&'a str>,
    /// The local title parser's model, when the host set one.
    pub(crate) title_model: Option<&'a str>,
    /// When the server started, in seconds since the Unix epoch.
    pub(crate) started_at: Option<i64>,
}

/// The facts the About screen shows. A helper that is missing is left out.
#[must_use]
pub(crate) fn about(build: &BuildInfo, setup: &Setup<'_>) -> karaoke_protocol::About {
    let instrumentals = setup.separator.map(|(path, key)| {
        let name = path
            .file_name()
            .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy());
        key.map_or_else(|| name.to_string(), |key| format!("{name} ({key})"))
    });
    karaoke_protocol::About {
        version: build.version.clone(),
        commit: build.commit.clone(),
        built: build.date.clone(),
        instrumentals,
        downloader: setup.downloader.map(|version| format!("yt-dlp {version}")),
        title_parser: setup.title_model.map(str::to_owned),
        started_at: setup.started_at,
    }
}

#[cfg(test)]
mod tests {
    use super::{BuildInfo, Setup, about};

    #[test]
    fn about_names_the_helpers_that_passed_their_checks() {
        let build = BuildInfo::parse(Some("v0.1.0-87-g15f4519"), Some("2026-12-31"));
        let path = std::path::Path::new("/usr/local/bin/karaoke-demucs");
        let facts = about(
            &build,
            &Setup {
                separator: Some((path, Some("htdemucs_8726e21a_torch28_cu126_v1"))),
                downloader: Some("2026.12.12"),
                title_model: Some("qwen3:8b"),
                started_at: Some(1_767_139_200),
            },
        );
        assert_eq!(facts.version, "0.1.0+87");
        assert_eq!(facts.commit.as_deref(), Some("15f4519"));
        assert_eq!(facts.built.as_deref(), Some("2026-12-31"));
        assert_eq!(
            facts.instrumentals.as_deref(),
            Some("karaoke-demucs (htdemucs_8726e21a_torch28_cu126_v1)")
        );
        assert_eq!(facts.downloader.as_deref(), Some("yt-dlp 2026.12.12"));
        assert_eq!(facts.title_parser.as_deref(), Some("qwen3:8b"));
        let bare = about(&build, &Setup::default());
        assert_eq!(
            (
                bare.instrumentals,
                bare.downloader,
                bare.title_parser,
                bare.started_at
            ),
            (None, None, None, None),
            "missing helpers are left out"
        );
    }

    #[test]
    fn commits_after_a_release_show_the_release_and_the_count() {
        let build = BuildInfo::parse(Some("v0.1.0-87-g15f4519\n"), Some("2026-12-31\n"));
        assert_eq!(build.version, "0.1.0+87");
        assert_eq!(build.commit.as_deref(), Some("15f4519"));
        assert_eq!(build.date.as_deref(), Some("2026-12-31"));
        assert_eq!(build.label(), "0.1.0+87 · 15f4519");
    }

    #[test]
    fn a_release_commit_shows_the_release_alone() {
        let build = BuildInfo::parse(Some("v0.2.0-0-g8924b24"), None);
        assert_eq!(build.version, "0.2.0");
        assert_eq!(build.label(), "0.2.0 · 8924b24");
        assert_eq!(build.date, None);
    }

    #[test]
    fn a_checkout_without_release_tags_shows_its_commit() {
        let build = BuildInfo::parse(Some("563776d"), Some("2026-12-31"));
        assert_eq!(build.label(), "dev · 563776d");
    }

    #[test]
    fn a_build_without_git_is_a_development_build() {
        for describe in [None, Some(""), Some("  ")] {
            let build = BuildInfo::parse(describe, Some(""));
            assert_eq!(build.label(), "dev · commit unknown");
            assert_eq!(build.date, None);
        }
    }

    #[test]
    fn unrecognised_text_is_left_out() {
        for describe in [
            "v0.1-3-g15f4519",
            "release-3-g15f4519",
            "v0.1.0-x-g15f4519",
            "v0.1.0-3-gNOTHEX!",
            "{\\b1}",
        ] {
            let build = BuildInfo::parse(Some(describe), Some("31/12/2026"));
            assert_eq!(build.version, "dev", "{describe}");
            assert_eq!(build.commit, None, "{describe}");
            assert_eq!(build.date, None);
        }
    }
}
