use axum::{
    body::Body,
    http::header,
    response::{IntoResponse, Response},
};
// D22: the guest page, the LAN Host page and the loopback Host page are one document.
// Host mode reveals the components marked `data-host` once the connection is granted Host.
const PAGE: &str = include_str!("../../assets/karaoke.html");
const STYLESHEET: &str = include_str!("../../assets/karaoke.css");
const PHONE: &str = include_str!("../../assets/phone.mjs");
const SESSION: &str = include_str!("../../assets/session.mjs");
const LOCALIZATION: &str = include_str!("../../assets/localization.mjs");
const LAYERS_SCRIPT: &str = include_str!("../../assets/layers.mjs");
/// Modules that `phone.mjs` imports, served from `/assets/` under the same names.
pub(super) const PHONE_MODULES: [(&str, &str); 14] = [
    ("/assets/feed.mjs", include_str!("../../assets/feed.mjs")),
    (
        "/assets/motion.mjs",
        include_str!("../../assets/motion.mjs"),
    ),
    ("/assets/toast.mjs", include_str!("../../assets/toast.mjs")),
    ("/assets/about.mjs", include_str!("../../assets/about.mjs")),
    (
        "/assets/queue-drag.mjs",
        include_str!("../../assets/queue-drag.mjs"),
    ),
    (
        "/assets/normalization-controls.mjs",
        include_str!("../../assets/normalization-controls.mjs"),
    ),
    (
        "/assets/format.mjs",
        include_str!("../../assets/format.mjs"),
    ),
    (
        "/assets/youtube.mjs",
        include_str!("../../assets/youtube.mjs"),
    ),
    (
        "/assets/waveform.mjs",
        include_str!("../../assets/waveform.mjs"),
    ),
    (
        "/assets/sheets.mjs",
        include_str!("../../assets/sheets.mjs"),
    ),
    (
        "/assets/host-pin.mjs",
        include_str!("../../assets/host-pin.mjs"),
    ),
    (
        "/assets/singers.mjs",
        include_str!("../../assets/singers.mjs"),
    ),
    (
        "/assets/lyric-style.mjs",
        include_str!("../../assets/lyric-style.mjs"),
    ),
    (
        "/assets/lyric-sync.mjs",
        include_str!("../../assets/lyric-sync.mjs"),
    ),
];
/// A brand file's path, its content type and its bytes.
pub(super) type BrandFile = (&'static str, &'static str, &'static [u8]);

/// The Open flame logo and icons, served under `/assets/brand/` as the pages link them.
pub(super) const BRAND_FILES: [BrandFile; 9] = [
    (
        "/assets/brand/mark.svg",
        "image/svg+xml",
        include_bytes!("../../assets/brand/mark.svg"),
    ),
    (
        "/assets/brand/wordmark.svg",
        "image/svg+xml",
        include_bytes!("../../assets/brand/wordmark.svg"),
    ),
    (
        "/assets/brand/flame-pilot-light.webp",
        "image/webp",
        include_bytes!("../../assets/brand/flame-pilot-light.webp"),
    ),
    (
        "/assets/brand/favicon.svg",
        "image/svg+xml",
        include_bytes!("../../assets/brand/favicon.svg"),
    ),
    (
        "/assets/brand/icon-32.png",
        "image/png",
        include_bytes!("../../assets/brand/icon-32.png"),
    ),
    (
        "/assets/brand/icon-180.png",
        "image/png",
        include_bytes!("../../assets/brand/icon-180.png"),
    ),
    (
        "/assets/brand/icon-192.png",
        "image/png",
        include_bytes!("../../assets/brand/icon-192.png"),
    ),
    (
        "/assets/brand/icon-512.png",
        "image/png",
        include_bytes!("../../assets/brand/icon-512.png"),
    ),
    (
        "/assets/brand/manifest.webmanifest",
        "application/manifest+json",
        include_bytes!("../../assets/brand/manifest.webmanifest"),
    ),
];

const GUEST_STYLESHEET_PATH: &str = "/assets/karaoke.css";
const LOCAL_TV_PLACEHOLDER: &str = "<!--local-tv-link-->";
const LOCAL_TV_LINK: &str =
    r#"<a id="local-tv-link" class="wide soft mode-link" href="/tv">Open TV display</a>"#;

pub(super) fn page() -> Response {
    asset("text/html; charset=utf-8", PAGE.into())
}

const GUEST_BODY_CLASS: &str = r#"class="guest-phone""#;
const LOCAL_HOST_BODY_CLASS: &str = r#"class="local-host""#;

/// The loopback host page: host stylesheet path, `local-host` body and the TV link.
fn host_html() -> String {
    PAGE.replace(GUEST_STYLESHEET_PATH, "/assets/host.css")
        .replace(GUEST_BODY_CLASS, LOCAL_HOST_BODY_CLASS)
        .replace(LOCAL_TV_PLACEHOLDER, LOCAL_TV_LINK)
}

/// The LAN Host page keeps the guest body, so it still asks for admission, under its own path.
fn lan_host_html() -> String {
    PAGE.replace(GUEST_STYLESHEET_PATH, "/host/assets/host.css")
}

pub(super) fn host_page() -> Response {
    asset("text/html; charset=utf-8", host_html().into())
}

pub(super) fn lan_host_page() -> Response {
    asset("text/html; charset=utf-8", lan_host_html().into())
}

pub(super) fn host_stylesheet() -> Response {
    asset("text/css; charset=utf-8", STYLESHEET.into())
}

pub(super) fn guest_stylesheet() -> Response {
    asset("text/css; charset=utf-8", STYLESHEET.into())
}

pub(super) fn script() -> Response {
    asset("text/javascript; charset=utf-8", PHONE.into())
}

pub(super) fn session_script() -> Response {
    asset("text/javascript; charset=utf-8", SESSION.into())
}

pub(super) fn localization_script() -> Response {
    asset("text/javascript; charset=utf-8", LOCALIZATION.into())
}

pub(super) fn layers_script() -> Response {
    asset("text/javascript; charset=utf-8", LAYERS_SCRIPT.into())
}

/// The host's wording for the phone pages, from the wording file.
pub(super) fn wording_script() -> Response {
    asset(
        "text/javascript; charset=utf-8",
        crate::wording::get().phone_module().into(),
    )
}

/// The host's limits for the phone pages, made from the server's configuration.
pub(super) fn settings_script() -> Response {
    asset(
        "text/javascript; charset=utf-8",
        crate::settings::get().phone_module().into(),
    )
}

pub(super) fn brand_file(content_type: &'static str, body: &'static [u8]) -> Response {
    asset(content_type, body.into())
}

pub(super) fn module_script(source: &'static str) -> Response {
    asset("text/javascript; charset=utf-8", source.into())
}

pub(super) fn asset(content_type: &'static str, body: Body) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        body,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::{
        GUEST_BODY_CLASS, GUEST_STYLESHEET_PATH, LOCAL_HOST_BODY_CLASS, LOCAL_TV_LINK,
        LOCAL_TV_PLACEHOLDER, PAGE, host_html, lan_host_html,
    };

    // The host pages are made by replacing markers in the shared page. A renamed marker would
    // otherwise leave a host page silently without its TV link, body class or stylesheet.
    #[test]
    fn every_host_page_marker_appears_once_in_the_shared_page() {
        for marker in [
            GUEST_STYLESHEET_PATH,
            GUEST_BODY_CLASS,
            LOCAL_TV_PLACEHOLDER,
        ] {
            assert_eq!(PAGE.matches(marker).count(), 1, "{marker}");
        }
        assert!(
            !PAGE.contains(LOCAL_TV_LINK),
            "only the loopback page links the TV"
        );
    }

    #[test]
    fn the_loopback_host_page_gets_its_class_stylesheet_and_tv_link() {
        let page = host_html();
        assert!(page.contains(LOCAL_HOST_BODY_CLASS));
        assert!(page.contains(r#"href="/assets/host.css""#));
        assert!(page.contains(LOCAL_TV_LINK));
        for leftover in [
            GUEST_BODY_CLASS,
            LOCAL_TV_PLACEHOLDER,
            GUEST_STYLESHEET_PATH,
        ] {
            assert!(!page.contains(leftover), "{leftover}");
        }
    }

    #[test]
    fn the_lan_host_page_keeps_admission_and_uses_its_own_stylesheet() {
        let page = lan_host_html();
        assert!(
            page.contains(GUEST_BODY_CLASS),
            "the LAN Host page still asks for admission"
        );
        assert!(page.contains(r#"href="/host/assets/host.css""#));
        assert!(!page.contains(GUEST_STYLESHEET_PATH));
        assert!(!page.contains(LOCAL_TV_LINK));
    }
}
