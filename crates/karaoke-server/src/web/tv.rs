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

    /// The idle screen's words and QR code, drawn over the moving edge glow: the wordmark top-left
    /// beside the flame baked into the glow, the invitation on the left, and a large QR on a white
    /// card on the right.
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
            "{wordmark}\n\
             {{\\an7\\pos(90,250)\\b1\\fs68\\bord0\\shad0\\1c&HFFFFFF&}}Add a song\\Nto get started\n\
             {{\\an7\\pos(90,412)\\fs30\\bord0\\shad0\\1c&HEED0D9&}}Scan with your phone camera to join\n\
             {{\\an7\\pos({card_left},{IDLE_QR_TOP})\\p1\\bord0\\shad0\\1c&HFFFFFF&}}{}\n\
             {qr}\n\
             {{\\an8\\pos({IDLE_QR_CENTRE},{caption_top})\\fs26\\bord0\\shad0\\1c&HEED0D9&}}Scan to join\n\
             {{\\an3\\pos(1250,700)\\fs17\\bord0\\shad0\\1c&HFFFFFF&\\1a&HA0&}}{build}",
            crate::tv_notices::rounded(card, card, 22),
            wordmark = WORDMARK,
            build = crate::build_info::BuildInfo::current().label(),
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

/// The human's Open flame wordmark, 29 px tall beside the Campfire flame that the idle glow loop
/// bakes in (its mark's top left at 90, 88). Drawn in quarter pixels (`\p3`) as one outline with
/// no overlapping parts, so it fills the same under either fill rule.
const WORDMARK: &str = "{\\an7\\pos(130,96)\\p3\\bord0\\shad0\\1c&HFFFFFF&}\
                        m 405 37 l 407 37 412 37 412 21 413 16 413 15 414 13 414 12 416 11 418 10 421 10 428 \
                        10 431 10 433 12 434 14 435 15 435 16 436 17 436 20 436 36 446 36 449 36 454 37 455 \
                        38 456 39 457 42 458 44 458 46 458 49 458 51 457 53 456 56 455 58 453 59 452 59 450 \
                        60 449 60 446 60 436 60 436 88 437 90 438 91 444 91 448 92 450 92 452 93 453 96 454 \
                        98 455 100 455 103 455 105 454 107 454 109 452 111 451 112 446 114 442 114 436 113 \
                        428 112 424 110 421 108 418 105 416 102 415 100 414 98 413 93 412 89 412 84 412 59 \
                        406 59 403 58 401 57 400 55 399 53 399 50 399 46 399 44 400 42 401 41 402 39 403 38 \
                        m 613 58 l 612 59 595 74 619 94 621 95 622 97 623 99 623 100 623 102 622 104 621 107 \
                        617 112 614 113 612 114 611 115 610 115 606 113 605 112 602 110 577 89 577 108 577 \
                        109 576 111 574 112 571 113 569 114 566 114 563 114 560 113 559 113 556 111 555 109 \
                        555 108 554 106 554 105 554 102 554 11 554 8 555 6 555 5 556 3 559 2 560 1 564 0 567 \
                        0 570 0 573 1 575 3 576 4 577 5 577 6 577 59 596 41 598 39 601 38 603 37 604 37 605 \
                        37 607 39 609 40 611 41 612 42 614 44 616 48 617 51 617 52 616 55 m 15 114 l 12 114 \
                        9 114 6 113 5 112 3 111 2 110 1 109 1 108 0 107 0 105 0 102 0 15 0 12 1 11 1 10 2 9 \
                        3 7 5 6 6 5 8 5 15 5 18 5 19 6 20 6 22 8 23 9 23 11 24 12 24 14 24 43 57 8 58 7 61 5 \
                        63 4 65 3 66 3 68 4 69 4 71 5 72 6 74 8 76 10 78 12 79 14 79 17 79 18 78 20 77 21 75 \
                        24 39 59 78 97 79 98 80 101 80 103 79 105 78 107 76 109 72 112 70 114 68 115 65 115 \
                        63 114 61 113 58 110 24 75 24 103 24 106 23 108 23 109 22 111 20 112 18 113 m 193 \
                        114 l 191 114 188 114 186 114 184 113 181 112 180 111 179 110 178 109 178 107 177 \
                        104 177 102 177 47 177 45 178 42 178 41 179 40 179 38 180 37 181 37 183 36 185 36 \
                        189 36 195 36 197 37 198 38 199 39 200 40 200 41 201 42 201 43 204 39 210 36 211 35 \
                        215 35 222 35 225 36 226 36 227 37 230 38 233 41 234 42 234 44 234 48 233 51 232 53 \
                        231 55 230 58 228 59 227 60 225 60 220 60 219 59 218 59 217 58 209 58 205 60 204 61 \
                        203 63 201 65 201 67 201 103 201 106 200 108 200 109 199 111 196 113 195 113 m 280 \
                        114 l 278 114 275 114 270 113 267 112 261 110 257 107 251 102 249 99 247 96 245 91 \
                        244 85 243 79 243 42 245 39 246 37 250 36 253 35 257 35 260 36 263 37 264 39 266 42 \
                        266 77 266 79 268 84 269 85 270 86 273 89 274 89 278 90 284 90 287 90 288 89 291 86 \
                        293 84 294 81 295 79 295 76 295 45 295 43 297 39 298 38 300 37 301 36 303 35 306 35 \
                        309 35 311 35 313 36 316 37 317 39 318 41 318 42 319 47 319 102 318 109 317 111 316 \
                        112 313 113 311 114 309 114 306 114 300 113 296 109 296 108 296 107 295 106 295 105 \
                        293 108 291 109 284 112 282 113 m 295 105 l 296 104 295 105 m 296 104 l 297 103 m \
                        297 103 l  m 464 84 l 463 79 463 75 463 70 464 68 465 64 466 59 468 55 469 53 472 50 \
                        473 48 477 44 480 41 482 40 486 38 490 36 494 35 499 34 503 34 508 34 510 35 514 36 \
                        519 37 523 39 525 40 528 43 530 44 534 48 537 51 538 53 540 57 542 61 543 66 543 68 \
                        544 73 544 77 543 82 542 86 541 90 539 94 538 96 535 100 534 101 530 105 527 108 525 \
                        109 521 111 517 113 512 114 510 114 505 115 501 115 496 114 492 113 488 112 484 110 \
                        482 109 478 106 477 105 473 101 470 98 469 96 467 92 465 88 m 480 72 l 480 75 482 78 \
                        484 82 486 84 489 87 492 88 494 89 496 89 499 89 502 89 505 88 508 86 510 84 513 81 \
                        515 77 516 74 516 72 516 70 516 67 514 63 512 59 510 56 507 54 504 53 501 52 499 52 \
                        497 52 494 52 492 53 490 54 488 56 484 59 483 61 481 65 480 68 m 677 115 l 667 115 \
                        660 114 656 113 652 112 648 109 644 107 642 104 639 102 638 100 635 96 633 91 631 87 \
                        630 83 630 78 630 72 630 67 631 64 632 61 633 58 634 55 637 50 640 47 642 45 644 43 \
                        647 41 650 40 654 38 657 36 660 36 664 34 668 34 671 34 675 34 678 35 682 35 685 36 \
                        687 37 690 38 693 41 696 43 699 46 701 48 702 50 703 53 704 55 705 57 706 60 706 64 \
                        706 69 705 72 704 74 703 77 702 78 699 80 697 81 694 82 692 82 654 82 657 89 659 91 \
                        661 92 668 94 670 95 673 95 678 94 681 94 682 94 683 93 684 93 687 92 688 91 690 91 \
                        691 90 693 90 695 90 697 91 699 93 700 95 701 96 702 98 702 100 703 102 703 103 703 \
                        104 702 106 699 109 696 110 694 111 685 114 681 115 m 654 69 l 681 69 682 69 684 68 \
                        684 66 684 64 684 63 683 61 681 58 680 57 678 57 676 56 673 55 671 55 668 55 666 56 \
                        662 57 660 58 658 60 656 62 656 63 654 66 m 157 114 l 153 114 150 114 148 113 145 \
                        112 143 110 142 108 142 107 144 104 140 108 135 111 132 112 128 114 124 114 120 114 \
                        116 113 112 112 109 111 101 106 97 102 92 95 90 92 89 89 87 81 87 74 87 68 89 60 90 \
                        57 92 54 97 47 104 42 109 39 114 37 119 36 122 36 126 36 129 36 132 37 139 41 143 45 \
                        142 43 142 42 143 41 144 39 146 37 147 37 149 36 151 36 159 36 161 37 162 39 164 40 \
                        164 42 165 44 165 46 165 104 165 106 164 109 163 111 162 112 160 113 159 113 m 127 \
                        90 l 129 90 131 89 133 88 135 87 137 85 139 83 141 77 141 74 140 71 139 67 138 65 \
                        136 63 134 62 131 60 128 59 125 59 122 59 119 60 116 62 115 62 114 64 112 66 111 70 \
                        110 73 110 76 110 78 112 83 113 85 114 86 116 87 118 88 119 89 120 89 123 90 m 370 \
                        114 l 364 115 355 115 352 115 344 113 338 110 335 109 331 105 330 104 329 103 329 98 \
                        329 97 333 90 334 89 336 88 340 88 341 89 345 90 347 91 349 92 350 92 355 95 360 96 \
                        362 96 365 95 368 94 369 94 369 93 370 93 370 91 370 89 369 88 369 87 367 86 365 85 \
                        362 85 361 84 357 83 352 82 344 79 341 77 338 74 336 73 334 70 333 68 331 63 331 58 \
                        331 53 332 50 333 48 334 47 335 44 339 41 341 39 343 38 345 37 347 36 350 36 355 35 \
                        368 35 371 35 373 36 374 36 376 37 380 39 384 40 387 43 388 44 389 45 389 47 389 48 \
                        388 50 387 52 385 55 384 57 383 58 381 59 379 59 374 58 367 54 364 53 356 53 353 55 \
                        353 60 354 62 355 62 356 63 357 63 358 64 362 65 365 65 367 66 369 66 372 67 377 68 \
                        381 70 383 71 384 72 386 73 387 74 390 77 391 79 391 81 392 85 392 93 391 96 391 99 \
                        389 103 387 105 386 106 383 109 380 111 375 113";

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
