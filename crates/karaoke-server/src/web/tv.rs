use std::{fmt::Write as _, net::IpAddr, sync::Arc};

use axum::{
    Router,
    extract::State,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use qrcode::{
    QrCode,
    render::{svg, unicode::Dense1x2},
    types::QrError,
};

const PAGE: &str = include_str!("../../assets/tv.html");
const SCRIPT: &str = include_str!("../../assets/tv.mjs");

#[derive(Clone)]
pub(super) struct Display {
    page: String,
    join: Option<Arc<Join>>,
}

struct Join {
    url: String,
    code: QrCode,
    svg: String,
}

impl Display {
    pub(super) fn new(join_url: &str) -> Result<Self, QrError> {
        let text = join_url
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;");
        if join_url
            .split('#')
            .next()
            .unwrap_or_default()
            .parse::<Uri>()
            .ok()
            .as_ref()
            .and_then(Uri::host)
            .is_some_and(local_only)
        {
            return Ok(Self {
                page: PAGE.replace(
                    "{{join}}",
                    &format!(r#"<p>Set KARAOKE_GUEST_BIND to your LAN address to let phones join.</p><p><a id="join-link" href="{text}">Join on this computer</a></p>"#),
                ),
                join: None,
            });
        }
        let url = join_url.to_owned();
        let code = QrCode::new(&url)?;
        let svg = code
            .render::<svg::Color<'_>>()
            .min_dimensions(256, 256)
            .build();
        let join = format!(
            r#"<a id="join-link" href="{text}" title="Open or copy the join link"><img src="/tv/join.svg" alt="Scan to join karaoke"></a><p>Scan the QR code to join</p>"#
        );
        Ok(Self {
            page: PAGE.replace("{{join}}", &join),
            join: Some(Arc::new(Join { url, code, svg })),
        })
    }

    pub(super) fn startup_banner(&self, host_origin: &str) -> Option<String> {
        let join = self.join.as_ref()?;
        let mut banner = format!(
            "Guest join URL: {}\nTV display: {host_origin}/tv\n",
            join.url
        );
        let qr = join.code.render::<Dense1x2>().build();
        for line in qr.lines() {
            // Keep the symbol dark on a light background on either terminal theme.
            banner.push_str("\x1b[30;47m");
            banner.push_str(line);
            banner.push_str("\x1b[0m\n");
        }
        Some(banner)
    }

    pub(super) fn overlay(&self) -> Option<String> {
        self.join.as_ref().and_then(|join| overlay(&join.code))
    }

    /// The idle screen's words and QR code, drawn over the moving edge glow: the app's mark and
    /// name top-left, the invitation on the left, and a large QR on a white card on the right.
    pub(super) fn idle_overlay(&self) -> Option<String> {
        let join = self.join.as_ref()?;
        let size = qr_size(&join.code, 300);
        let card = size.saturating_add(IDLE_QR_PAD.saturating_mul(2));
        let card_left = IDLE_QR_CENTRE.saturating_sub(card / 2);
        let qr = draw_qr(
            &join.code,
            size,
            card_left.saturating_add(IDLE_QR_PAD),
            IDLE_QR_TOP.saturating_add(IDLE_QR_PAD),
        )?;
        let caption_top = IDLE_QR_TOP.saturating_add(card).saturating_add(16);
        Some(format!(
            "{mark}\n\
             {{\\an4\\pos(130,110)\\b1\\fs30\\bord0\\shad0\\1c&HFFFFFF&}}Karustoke\n\
             {{\\an7\\pos(90,250)\\b1\\fs68\\bord0\\shad0\\1c&HFFFFFF&}}Add a song\\Nto get started\n\
             {{\\an7\\pos(90,412)\\fs30\\bord0\\shad0\\1c&HEED0D9&}}Scan with your phone camera to join\n\
             {{\\an7\\pos({card_left},{IDLE_QR_TOP})\\p1\\bord0\\shad0\\1c&HFFFFFF&}}{}\n\
             {qr}\n\
             {{\\an8\\pos({IDLE_QR_CENTRE},{caption_top})\\fs26\\bord0\\shad0\\1c&HEED0D9&}}Scan to join",
            crate::tv_notices::rounded(card, card, 22),
            mark = MARK,
        ))
    }

    pub(super) fn router(self) -> Router {
        Router::new()
            .route(
                "/tv",
                get(|State(display): State<Self>| async move { display.page() }),
            )
            .route(
                "/tv/join.svg",
                get(|State(display): State<Self>| async move { display.qr() }),
            )
            .route(
                "/assets/tv.mjs",
                get(|| async {
                    super::phone::asset("text/javascript; charset=utf-8", SCRIPT.into())
                }),
            )
            .with_state(self)
    }

    pub(super) fn page(&self) -> Response {
        response("text/html; charset=utf-8", self.page.clone())
    }

    pub(super) fn qr(&self) -> Response {
        self.join.as_ref().map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |join| response("image/svg+xml", join.svg.clone()),
        )
    }
}

/// The centre line of the idle QR card, its top edge and the white margin around the symbol.
const IDLE_QR_CENTRE: usize = 998;
const IDLE_QR_TOP: usize = 170;
const IDLE_QR_PAD: usize = 20;

/// The Open flame mark (assets/brand/), 44 px tall beside the name, drawn in quarter pixels (`\p3`).
const MARK: &str = "{\\an7\\pos(90,88)\\p3\\bord0\\shad0\\1c&H6B7AFF&}\
                    m 15 175 l 16 174 18 173 20 172 22 171 24 171 26 170 27 169 29 168 31 167 33 166 34 \
                    165 36 164 38 163 40 161 41 160 43 159 45 158 46 157 48 156 50 154 51 153 53 152 55 \
                    151 56 149 58 148 59 147 61 145 62 144 64 143 65 141 67 140 68 138 70 137 70 136 70 \
                    135 69 134 67 134 65 134 63 133 61 132 59 132 57 131 56 130 54 129 52 128 50 127 49 \
                    125 47 124 46 122 45 121 43 119 42 118 41 116 40 114 39 112 39 110 38 108 37 106 37 \
                    104 37 102 36 100 36 98 36 96 36 94 36 92 37 90 37 88 37 86 37 84 38 82 38 80 39 78 \
                    39 76 40 74 41 72 41 70 42 68 43 67 44 65 45 63 46 61 47 59 48 58 49 56 50 54 51 53 \
                    52 51 54 50 55 48 56 46 58 45 59 44 61 42 62 41 64 40 65 38 67 37 69 36 70 35 72 34 \
                    74 33 76 32 77 31 79 30 81 29 83 28 84 29 85 30 85 32 85 34 85 36 85 38 85 40 86 42 \
                    86 44 87 46 87 48 88 50 88 52 89 54 90 56 91 58 92 59 93 61 94 63 95 65 96 66 97 68 \
                    98 70 98 72 96 72 94 71 92 70 90 70 88 69 86 69 84 68 82 68 80 68 78 69 76 69 74 70 \
                    72 70 70 71 68 72 66 73 65 74 63 75 62 77 60 78 59 80 58 81 56 83 56 85 55 87 54 89 \
                    53 90 53 92 53 95 52 97 52 99 53 101 53 103 53 105 54 107 54 109 55 110 56 112 57 \
                    114 58 116 60 117 61 119 63 120 64 121 66 123 68 124 70 125 71 125 73 126 75 127 77 \
                    127 79 127 81 127 83 127 86 127 88 127 90 126 91 126 93 125 95 124 97 123 99 122 100 \
                    121 102 119 103 118 105 116 106 115 106 114 108 112 108 111 109 109 110 107 111 105 \
                    111 103 112 101 112 99 113 97 113 95 113 93 113 91 113 89 113 87 113 85 112 83 112 \
                    81 112 79 111 77 110 76 110 74 109 72 108 70 107 68 106 66 105 65 104 63 104 61 103 \
                    59 102 57 101 55 101 53 100 51 100 49 99 48 98 46 98 44 97 42 97 40 97 38 96 36 96 \
                    34 96 32 95 30 95 28 95 26 95 24 94 22 94 20 94 18 94 16 94 14 94 12 94 10 94 8 94 6 \
                    94 4 95 2 94 0 93 0 91 1 89 1 87 2 85 3 83 4 81 4 79 5 78 6 76 7 74 8 72 9 71 10 69 \
                    11 67 12 66 14 64 15 62 16 61 17 59 19 58 20 56 21 55 23 53 24 52 26 51 27 49 29 48 \
                    30 47 32 46 33 44 35 43 37 42 38 41 40 40 42 39 44 38 45 37 47 36 49 35 51 34 53 34 \
                    54 33 56 32 58 32 60 31 62 30 64 30 66 29 68 29 70 29 72 28 74 28 76 28 78 27 80 27 \
                    82 27 84 27 86 27 88 27 90 27 92 26 94 26 96 26 98 26 100 25 102 25 104 25 106 24 \
                    108 24 110 24 112 23 114 23 116 22 118 22 120 21 121 20 123 20 125 19 127 18 129 18 \
                    131 17 133 16 135 15 137 15 138 14 140 13 142 12 144 11 146 10 147 9 149 8 151 7 153 \
                    6 154 5 156 4 158 3 159 1 161 1 163 0 165 0 167 0 169 1 171 2 173 4 174 6 175 8 176 \
                    10 176 12 176 14 175";

fn overlay(code: &QrCode) -> Option<String> {
    let size = qr_size(code, 180);
    let left = 1280_usize.saturating_sub(size).saturating_sub(24);
    draw_qr(code, size, left, 24)
}

fn qr_size(code: &QrCode, target: usize) -> usize {
    // Four white modules on every edge are required for a scannable symbol.
    let modules = code.width().saturating_add(8);
    let scale = target.checked_div(modules).unwrap_or(1).max(1);
    modules.saturating_mul(scale)
}

fn draw_qr(code: &QrCode, size: usize, left: usize, top: usize) -> Option<String> {
    let width = code.width();
    let scale = size.checked_div(width.saturating_add(8))?;
    let mut drawing = format!(
        "{{\\an7\\pos({left},{top})\\p1\\bord0\\shad0\\1c&HFFFFFF&}}m 0 0 l {size} 0 {size} {size} 0 {size}\n{{\\an7\\pos({left},{top})\\p1\\bord0\\shad0\\1c&H000000&}}"
    );
    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == qrcode::Color::Dark {
                let x = x.saturating_add(4).saturating_mul(scale);
                let y = y.saturating_add(4).saturating_mul(scale);
                let right = x.saturating_add(scale);
                let bottom = y.saturating_add(scale);
                write!(
                    drawing,
                    "m {x} {y} l {right} {y} {right} {bottom} {x} {bottom} "
                )
                .ok()?;
            }
        }
    }
    Some(drawing)
}

fn local_only(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
}

fn response(content_type: &'static str, body: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        body,
    )
        .into_response()
}
