// The About sheet, the screenshot strip and the goodbye screen.
// About shows everyone the server's build; the host also sees its setup, can copy it as text for
// a bug report, and can put a thin line with the build and the time on every screen, so that any
// screenshot says where it came from. When the night ends, the page gives way to a goodbye with
// the night's numbers; when the server stops answering, the same screen offers to try again.
import { element } from "./sheets.mjs";
import { wordingChecks, wordingFile } from "./localization.mjs";
import { WORDING } from "./wording.mjs";

const STRIP_KEY = "karaoke.screenshot-strip.v1";
const STRIP_TICK_MS = 15000;

const tvStates = {
    idle: "Idle",
    loading: "Loading a song",
    playing: "Playing",
    paused: "Paused",
};

/// "2 h 14 min", "14 min" or "under a minute".
export function duration(minutes) {
    if (!Number.isSafeInteger(minutes) || minutes < 1) return "under a minute";
    const hours = Math.floor(minutes / 60);
    const rest = minutes % 60;
    if (!hours) return `${rest} min`;
    return rest ? `${hours} h ${rest} min` : `${hours} h`;
}

/// Whole minutes since the server started, by this phone's clock.
export function upMinutes(startedAt, nowMs) {
    if (!Number.isSafeInteger(startedAt)) return null;
    return Math.max(0, Math.floor((nowMs / 1000 - startedAt) / 60));
}

/// The build line under the logo, such as "0.1.0+87 · 15f4519 · built 2026-12-31".
export function buildLine(about) {
    if (!about) return null;
    const parts = [about.version, about.commit ?? "commit unknown"];
    if (about.built) parts.push(`built ${about.built}`);
    return parts.join(" · ");
}

/// The host's setup rows, English labels and values. A helper the server lacks is left out,
/// and so is the wording file while it changes nothing and has nothing to say.
export function setupRows({ about, view, nowMs, wording = null }) {
    const rows = [];
    if (about?.instrumentals) rows.push(["Instrumentals", about.instrumentals]);
    if (about?.downloader) rows.push(["Downloader", about.downloader]);
    if (about?.title_parser) rows.push(["Title parser", about.title_parser]);
    if (wording?.notes?.length) rows.push(["Wording", "Your file needs a look"]);
    else if (wording?.changed) rows.push(["Wording", "From your file"]);
    if (view) rows.push(["TV", tvStates[view.playback?.type] ?? "Idle"]);
    const minutes = upMinutes(about?.started_at, nowMs);
    if (minutes !== null) rows.push(["Session", `Up ${duration(minutes)}`]);
    if (view) {
        rows.push(["Singers", String(view.singers?.length ?? 0)]);
        rows.push(["In the queue", String(view.pending?.length ?? 0)]);
    }
    return rows;
}

/// What the host reads under Setup about the wording file: the server's notes on the file,
/// then each line that matches nothing or names a slot Karustoke does not fill.
export function wordingNotes(t, wording = WORDING) {
    const checks = wordingChecks(wording.lines, wording.tv);
    const notes = [
        ...(wording.problems ?? []),
        ...checks.unmatched.map(line => t("\"{line}\" matches no line in this build, so it is skipped.", { line })),
        ...checks.badSlots.map(line => t("\"{line}\" uses a slot Karustoke doesn't fill, so it keeps its built-in text.", { line })),
    ];
    return { changed: checks.changed, notes };
}

/// Hands the browser the wording file to save.
function saveWordingFile() {
    const url = URL.createObjectURL(new Blob([wordingFile()], { type: "text/plain;charset=utf-8" }));
    const link = element("a", { href: url, download: "karustoke-wording.toml", hidden: "" });
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
}

function clock(nowMs) {
    const now = new Date(nowMs);
    const pad = value => String(value).padStart(2, "0");
    const offset = -now.getTimezoneOffset();
    const sign = offset < 0 ? "-" : "+";
    const hours = Math.floor(Math.abs(offset) / 60);
    const minutes = Math.abs(offset) % 60;
    const zone = `UTC${sign}${hours}${minutes ? `:${pad(minutes)}` : ""}`;
    return {
        date: `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`,
        time: `${pad(now.getHours())}:${pad(now.getMinutes())}`,
        zone,
    };
}

/// The plain text that Copy details puts on the clipboard, for a bug report. It holds no tokens,
/// addresses or singer names.
export function detailsText({ about, view, role, pageBuild, serverBuild, screen, nowMs }) {
    const lines = [];
    if (about) {
        const where = [about.commit ?? "commit unknown"];
        if (about.built) where.push(`built ${about.built}`);
        lines.push(`Karustoke ${about.version} (${where.join(", ")})`);
    } else {
        lines.push(`Karustoke ${serverBuild ?? "build unknown"}`);
    }
    for (const [label, value] of setupRows({ about, view, nowMs })) lines.push(`${label}: ${value}`);
    const page = !pageBuild || !serverBuild || pageBuild === serverBuild
        ? "same build"
        : `older page (${pageBuild}), reload to update`;
    lines.push(`This phone: ${role ?? "guest"} page, ${page}${screen ? `, ${screen}` : ""}`);
    const { date, time, zone } = clock(nowMs);
    lines.push(`At: ${date} ${time} (${zone})`);
    return lines.join("\n");
}

/// The strip's two ends: the build and the TV on the left, the time on the right.
export function stripParts({ serverBuild, view, nowMs }) {
    const { time, zone } = clock(nowMs);
    return {
        build: serverBuild ?? "build unknown",
        tv: `TV ${(tvStates[view?.playback?.type] ?? "Idle").toLowerCase()}`,
        time: `${time} ${zone}`,
    };
}

/// The goodbye's three numbers.
export function nightStats(night) {
    return [
        [String(night.songs), night.songs === 1 ? "song" : "songs"],
        [String(night.singers), night.singers === 1 ? "singer" : "singers"],
        [night.minutes >= 60 ? `${Math.floor(night.minutes / 60)}:${String(night.minutes % 60).padStart(2, "0")}` : String(night.minutes),
            night.minutes >= 60 ? "hours" : "minutes"],
    ];
}

function readStrip() {
    try {
        return localStorage.getItem(STRIP_KEY) === "on";
    } catch {
        return false;
    }
}

function saveStrip(on) {
    try {
        if (on) localStorage.setItem(STRIP_KEY, "on");
        else localStorage.removeItem(STRIP_KEY);
    } catch {
        // The switch still works for this page.
    }
}

function closeButton(t) {
    return element("button", { type: "button", class: "close", "aria-label": t("Close"), "data-close": "" }, "✕");
}

function flame() {
    return element("img", { class: "about-flame", src: "/assets/brand/flame-pilot-light.webp", alt: "" });
}

// Built at run time, like the other sheets, so the page stays under its size budget.
function buildParts(t, pick) {
    const sheet = element("dialog", { id: "about-sheet", class: "sheet", "aria-labelledby": "about-heading" });
    const head = element("div", { class: "between" });
    head.append(element("h2", { id: "about-heading" }, t("About")), closeButton(t));
    const top = element("div", { class: "about-top" });
    const build = element("small", { id: "about-build" });
    top.append(flame(), element("img", { class: "about-name", src: "/assets/brand/wordmark.svg", alt: "Karustoke" }), build);
    const setup = element("section", { id: "about-setup", class: "about-setup", "data-host": "", "aria-labelledby": "about-setup-heading" });
    const facts = element("dl", { id: "about-facts", class: "about-facts" });
    const copy = element("button", { id: "copy-details", type: "button", class: "primary" }, t("Copy details"));
    const toggleRow = element("label", { class: "about-toggle" });
    const toggleText = element("span", {}, t("Show build on screenshots"));
    toggleText.append(element("small", {}, t("A thin line at the top of every screen on this phone")));
    const toggle = element("input", { id: "strip-toggle", type: "checkbox", role: "switch" });
    toggleRow.append(toggleText, toggle);
    const wording = element("div", { class: "about-wording" });
    const wordingNotesList = element("ul", { id: "about-wording-notes", class: "about-wording-notes", hidden: "" });
    const download = element("button", { id: "download-wording", type: "button", class: "wide soft" }, t("Download wording file"));
    const wordingHelp = element("small", { id: "about-wording-help" }, WORDING.file
        ? t("Every line on the phones and TV, ready to edit. Karustoke reads {file} when it starts.", { file: WORDING.file })
        : t("Every line on the phones and TV, ready to edit. Set a song library or KARAOKE_WORDING_FILE so Karustoke can read it."));
    wording.append(wordingNotesList, download, wordingHelp);
    setup.append(element("h3", { id: "about-setup-heading" }, t("Setup")), facts, copy, wording, toggleRow);
    const credits = element("p", { class: "about-credits" }, t("Made with yt-dlp, FFmpeg, mpv and LRCLIB."));
    credits.append(element("br"), "© 2026 Ean Lee Haw Hua · MIT License");
    sheet.append(head, top, setup, credits);

    const row = element("button", { id: "open-about", type: "button", class: "about-row", "aria-haspopup": "dialog" });
    const rowText = element("span", {}, t("About Karustoke"));
    const version = element("small", { id: "about-version" }, t("Waiting for the session"));
    rowText.append(version);
    row.append(rowText, element("span", { "aria-hidden": "true" }, "›"));
    const sessionSheet = pick("session-sheet");
    sessionSheet.insertBefore(row, sessionSheet.querySelector(".language-choice"));

    // The logo opens About too. It becomes a button with the same pictures inside.
    const logo = document.querySelector("header .brand");
    const brand = element("button", { id: "brand", class: "brand", type: "button", "aria-haspopup": "dialog", "aria-label": t("About Karustoke") });
    if (logo) {
        brand.append(...logo.childNodes);
        logo.replaceWith(brand);
    }

    const strip = element("div", { id: "screenshot-strip", "aria-hidden": "true", hidden: "" });
    const goodbye = element("section", { id: "goodbye", class: "goodbye", "aria-labelledby": "goodbye-heading", hidden: "" });
    goodbye.append(
        flame(),
        element("h2", { id: "goodbye-heading", tabindex: "-1" }),
        element("p", { id: "goodbye-note" }),
        element("dl", { id: "goodbye-stats", class: "goodbye-stats" }),
        element("p", { id: "goodbye-own", class: "goodbye-own", hidden: "" }),
        element("button", { id: "goodbye-retry", type: "button", class: "primary", hidden: "" }, t("Try again")),
        element("button", { id: "goodbye-about", type: "button", class: "wide soft", "aria-haspopup": "dialog" }, t("About Karustoke")),
        element("small", { id: "goodbye-build", class: "goodbye-build" }),
    );
    document.body.prepend(strip);
    document.body.append(sheet, goodbye);
    return { sheet, build, version, facts, copy, download, wordingNotesList, toggle, strip, goodbye, brand, row };
}

export function createAbout({ t, pick, authorizationHeaders, showNotice, onRetry }) {
    const { sheet, build, version, facts, copy, download, wordingNotesList, toggle, strip, goodbye, brand, row } = buildParts(t, pick);
    const wording = wordingNotes(t);
    wordingNotesList.replaceChildren(...wording.notes.map(note => element("li", {}, note)));
    wordingNotesList.hidden = !wording.notes.length;
    download.addEventListener("click", saveWordingFile);
    let about = null;
    let view = null;
    let role = null;
    let pageBuild = null;
    let serverBuild = null;
    let ticker = null;
    let ended = false;

    async function load() {
        try {
            const response = await fetch("/about", { headers: authorizationHeaders(), cache: "no-store" });
            if (!response.ok) return;
            const facts = await response.json();
            if (typeof facts?.version === "string") about = facts;
        } catch {
            // The sheet keeps the build that the welcome named.
        }
        render();
    }

    function render() {
        const line = buildLine(about) ?? serverBuild ?? t("Waiting for the session");
        build.textContent = line;
        version.textContent = serverBuild ?? t("Waiting for the session");
        pick("goodbye-build").textContent = serverBuild ?? "";
        facts.replaceChildren(...setupRows({ about, view, nowMs: Date.now(), wording }).map(([label, value]) => {
            const row = element("div");
            row.append(element("dt", {}, t(label)), element("dd", {}, t(value)));
            return row;
        }));
        renderStrip();
    }

    function renderStrip() {
        const on = toggle.checked && role === "host" && !ended;
        strip.hidden = !on;
        document.body.classList.toggle("with-strip", on);
        clearInterval(ticker);
        ticker = null;
        if (!on) return;
        const draw = () => {
            const parts = stripParts({ serverBuild, view, nowMs: Date.now() });
            const left = element("span");
            left.append(element("b", {}, parts.build), ` · ${parts.tv}`);
            strip.replaceChildren(left, element("span", {}, parts.time));
        };
        draw();
        ticker = setInterval(draw, STRIP_TICK_MS);
    }

    function open() {
        render();
        if (!sheet.open) sheet.showModal();
        void load();
    }

    toggle.checked = readStrip();
    toggle.addEventListener("change", () => {
        saveStrip(toggle.checked);
        renderStrip();
    });
    copy.addEventListener("click", async () => {
        const text = detailsText({
            about, view, role, pageBuild, serverBuild,
            screen: `${innerWidth}x${innerHeight}`, nowMs: Date.now(),
        });
        try {
            await navigator.clipboard.writeText(text);
            copy.textContent = t("Copied");
            setTimeout(() => { copy.textContent = t("Copy details"); }, 2000);
        } catch {
            showNotice(t("Copying was blocked. Long-press the setup rows to copy them instead."));
        }
    });
    row.addEventListener("click", open);
    brand.addEventListener("click", open);
    pick("goodbye-about").addEventListener("click", open);
    pick("goodbye-retry").addEventListener("click", () => {
        ended = false;
        goodbye.hidden = true;
        renderStrip();
        onRetry();
    });

    function showGoodbye(night) {
        ended = true;
        for (const dialog of document.querySelectorAll("dialog[open]")) dialog.close();
        const lost = night === null;
        pick("goodbye-heading").textContent = lost ? t("The session seems to have ended") : t("Thanks for singing");
        pick("goodbye-note").textContent = lost
            ? t("Karustoke stopped answering. It may be restarting.")
            : t("The host ended tonight's session.");
        const stats = pick("goodbye-stats");
        stats.hidden = lost;
        stats.replaceChildren(...(lost ? [] : nightStats(night)).map(([value, label]) => {
            const item = element("div");
            item.append(element("dt", {}, t(label)), element("dd", {}, value));
            return item;
        }));
        const own = pick("goodbye-own");
        own.hidden = lost || !night.yourSongs;
        if (!own.hidden) {
            own.textContent = night.yourSongs === 1
                ? t("You sang 1 song")
                : t("You sang {count} songs", { count: night.yourSongs });
        }
        pick("goodbye-retry").hidden = !lost;
        renderStrip();
        goodbye.hidden = false;
        pick("goodbye-heading").focus();
    }

    return {
        /// The build that the server named in its welcome.
        setBuild(next) {
            pageBuild ??= next;
            serverBuild = next;
            render();
            if (sheet.open) void load();
        },
        setView(next, nextRole) {
            view = next;
            role = nextRole;
            if (sheet.open) render();
            else renderStrip();
        },
        ended: night => showGoodbye(night),
        lost: () => showGoodbye(null),
    };
}
