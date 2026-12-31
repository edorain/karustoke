// LYR-TAP: tap the line being sung to set the lyric timing. A live five-line preview sits at the
// top of Lyric timing; it and the Sync by tapping button open a sheet with the whole song, the
// current line kept in the middle and filling up as it plays. A tap says "this line starts now".
// The server works out the timing, so the phone only sends which line and where the song was.
import { describeOffset } from "./format.mjs";
import { motionAllowed } from "./motion.mjs";
import { element } from "./sheets.mjs";

/** One tap moving the lyrics further than this suggests the lyrics are for another version. */
export const BIG_MOVE_MS = 15000;
/** A break of this length between two cues shows as a music row. */
export const GAP_MS = 4000;
/** The phone takes this off a playing tap, as the server does, to check the limit. */
export const REACTION_MS = 150;
/** Lyric timing goes no further than this while the song's length is not yet known. */
export const UNKNOWN_LENGTH_LIMIT_MS = 15000;
const LINE_MS = 4000;
const AHEAD_MS = 5000;
const STEPS = [["−1 s", -1000, "Move lyrics earlier by 1 s"], ["−50 ms", -50, "Move lyrics earlier by 50 ms"],
    ["+50 ms", 50, "Move lyrics later by 50 ms"], ["+1 s", 1000, "Move lyrics later by 1 s"]];

/** The rows shown for a track's lines: an intro, the lines, breaks and the end. */
export function lyricRows(lines) {
    if (!lines?.length) return [];
    const rows = [{ kind: "intro", start: 0, end: lines[0].start_ms, line: null }];
    lines.forEach((line, index) => {
        const next = lines[index + 1]?.start_ms ?? null;
        const end = line.end_ms ?? next ?? line.start_ms + LINE_MS;
        rows.push({ kind: line.text ? "line" : "gap", text: line.text, start: line.start_ms, end, line: line.text ? index : null });
        if (line.text && line.end_ms !== null && next !== null && next - line.end_ms >= GAP_MS) {
            rows.push({ kind: "gap", start: line.end_ms, end: next, line: null });
        }
    });
    const last = rows.at(-1);
    rows.push({ kind: "end", start: last.end, end: Infinity, line: null });
    return rows;
}

/** The row playing at a time in the lyric file, which is the song position minus the timing. */
export function rowAt(rows, fileMs) {
    let found = rows.length ? 0 : -1;
    rows.forEach((row, index) => {
        if (index > 0 && fileMs >= row.start) found = index;
    });
    return found;
}

/**
 * How far lyric timing may go either way: the song's length, as the server
 * holds it, so the lyrics never all fall before or after the song.
 */
export function lyricLimit(durationMs) {
    return Number.isFinite(durationMs) && durationMs > 0 ? durationMs : UNKNOWN_LENGTH_LIMIT_MS;
}

/** The timing a tap alone implies, or null when it needs more than the limit. */
export function tapEstimate(positionMs, lineStartMs, paused, limitMs = UNKNOWN_LENGTH_LIMIT_MS) {
    const estimate = positionMs - (paused ? 0 : REACTION_MS) - lineStartMs;
    return Math.abs(estimate) <= limitMs + 24 ? estimate : null;
}

/** The song position now, counted on from the last report at the current tempo. */
export function clockPosition(base, now, tempoPercent = 100) {
    if (!base) return 0;
    if (!base.playing) return base.position;
    return base.position + Math.min(AHEAD_MS, Math.max(0, now - base.at)) * tempoPercent / 100;
}

export function createLyricSync({ t, dispatch, preview, open, seekBack, togglePause, findOther = () => {}, limit = () => UNKNOWN_LENGTH_LIMIT_MS }) {
    let lines = null;
    let timing = null;
    let track = 0;
    let token = null;
    let editable = false;
    let base = null;
    let tempo = 100;
    let rows = [];
    let frame = null;
    let follow = true;
    let undo = null;
    let pendingTap = null;
    let toastTimer = null;
    let previewKey = "";
    let sheetKey = "";

    // The preview: a fixed window of five rows. The track inside slides to keep the current row in the middle.
    const previewTrack = element("span", { class: "lyric-preview-track" });
    preview.append(previewTrack);

    const dialog = element("dialog", { id: "lyric-sync-sheet", class: "sheet lyric-sync", "aria-labelledby": "lyric-sync-heading" });
    const head = element("div", { class: "between" });
    head.append(element("h2", { id: "lyric-sync-heading" }, t("Sync by tapping")),
        element("button", { type: "button", class: "close", "aria-label": t("Close"), "data-close": "" }, "✕"));
    const hint = element("p", { class: "hint", id: "lyric-sync-hint" });
    // Wrong lyrics are fixed by finding others, not by timing, so the way back is always here.
    const other = element("button", { type: "button", class: "soft lyric-sync-other", id: "lyric-sync-other" }, t("Find other lyrics"));
    other.addEventListener("click", () => {
        dialog.close();
        findOther();
    });
    const list = element("div", { class: "lyric-sync-list", id: "lyric-sync-list", role: "list", "aria-label": t("Lyrics") });
    const back = element("button", { type: "button", class: "lyric-sync-back", id: "lyric-sync-back" }, t("Back to now"));
    back.hidden = true;
    const toast = element("div", { class: "lyric-sync-toast", id: "lyric-sync-toast", role: "status" });
    const toastText = element("span");
    const toastUndo = element("button", { type: "button", id: "lyric-sync-undo" }, t("Undo"));
    toast.append(toastText, toastUndo);
    toast.hidden = true;
    const float = element("div", { class: "lyric-sync-float" });
    float.append(back, toast);
    const nudge = element("div", { class: "lyric-sync-nudge", id: "lyric-sync-nudge" });
    const steps = element("div", { class: "increments" });
    const stepButtons = STEPS.map(([label, step, aria]) => {
        const button = element("button", { type: "button", "aria-label": t(aria) }, label);
        button.addEventListener("click", () => setOffset((timing?.offset_ms ?? 0) + step));
        steps.append(button);
        return [button, step];
    });
    const reset = element("button", { type: "button", class: "reset" }, t("Reset timing"));
    reset.addEventListener("click", () => setOffset(0));
    nudge.append(steps, reset);
    nudge.hidden = true;
    const foot = element("div", { class: "lyric-sync-foot" });
    const rewind = element("button", { type: "button", id: "lyric-sync-rewind", class: "soft" }, t("−5s"));
    const pause = element("button", { type: "button", id: "lyric-sync-pause", class: "soft lyric-sync-pause", "aria-label": t("Pause") });
    const readout = element("span", { class: "lyric-sync-readout" });
    const offsetText = element("b", { id: "lyric-sync-offset" });
    const offsetNote = element("small");
    readout.append(offsetText, offsetNote);
    const nudgeToggle = element("button", { type: "button", class: "soft", id: "lyric-sync-nudge-toggle", "aria-expanded": "false", "aria-controls": "lyric-sync-nudge" }, t("Nudge"));
    foot.append(rewind, pause, readout, nudgeToggle);
    const dock = element("div", { class: "lyric-sync-dock" });
    dock.append(float, nudge, foot);
    dialog.append(head, hint, other, list, dock);
    document.body.append(dialog);

    function setOffset(offset) {
        if (!editable || token === null) return;
        const bounded = Math.max(-limit(), Math.min(limit(), offset));
        dispatch({ type: "set_lyric_offset", play_token: token, track_id: track, offset_ms: bounded });
    }

    function showToast(message, canUndo) {
        toastText.textContent = message;
        toastUndo.hidden = !canUndo;
        toast.hidden = false;
        clearTimeout(toastTimer);
        toastTimer = setTimeout(() => {
            toast.hidden = true;
            undo = null;
        }, 8000);
    }

    function position() {
        return clockPosition(base, performance.now(), tempo);
    }

    function current() {
        return rowAt(rows, position() - (timing?.offset_ms ?? 0));
    }

    function label(row, active) {
        if (row.kind === "line") return row.text;
        if (row.kind === "intro") {
            if (!active) return t("Intro");
            const seconds = Math.max(0, Math.ceil((row.end - (position() - (timing?.offset_ms ?? 0))) / 1000));
            return t("Lyrics start in {time}", { time: `0:${String(Math.min(59, seconds)).padStart(2, "0")}` });
        }
        if (row.kind === "end") return t("End of lyrics");
        if (!active) return "♪";
        const seconds = Math.max(1, Math.ceil((row.end - (position() - (timing?.offset_ms ?? 0))) / 1000));
        return `♪ ${t("Next line in {seconds} s", { seconds })}`;
    }

    function build(container, rowTag) {
        container.replaceChildren(...rows.map((row, index) => {
            const tappable = row.line !== null;
            const node = element(tappable ? "button" : rowTag, tappable ? { type: "button", "data-line": String(row.line), role: "listitem" } : { role: "listitem" });
            node.className = `lyric-row ${row.kind}`;
            node.dataset.row = String(index);
            node.append(element("span", { class: "lyric-words" }), element("i", { class: "lyric-fill", "aria-hidden": "true" }));
            return node;
        }));
    }

    function paint(container, active, fileMs) {
        for (const node of container.children) {
            const index = Number(node.dataset.row);
            const row = rows[index];
            const on = index === active;
            node.classList.toggle("now", on);
            node.classList.toggle("past", index < active);
            node.hidden = row.kind === "end" && !on;
            const words = label(row, on);
            if (node.firstChild.textContent !== words) node.firstChild.textContent = words;
            const share = on && Number.isFinite(row.end) && row.end > row.start ? Math.min(1, Math.max(0, (fileMs - row.start) / (row.end - row.start))) : 0;
            node.lastChild.style.transform = `scaleX(${share})`;
        }
    }

    /** How far down `container` must scroll, or `node` move up, for `node` to sit in its middle. */
    function centre(container, node) {
        if (!node) return null;
        return node.offsetTop + node.offsetHeight / 2 - container.clientHeight / 2;
    }

    function tick() {
        frame = null;
        const showing = !preview.hidden || dialog.open;
        if (!showing || !rows.length) return;
        const active = current();
        const fileMs = position() - (timing?.offset_ms ?? 0);
        if (!preview.hidden) {
            paint(previewTrack, active, fileMs);
            const node = previewTrack.children[active];
            const target = centre(preview, node);
            if (target !== null) {
                const value = `translateY(${Math.round(-target)}px)`;
                if (previewTrack.style.transform !== value) previewTrack.style.transform = value;
            }
        }
        if (dialog.open) {
            paint(list, active, fileMs);
            if (follow) {
                const target = centre(list, list.children[active]);
                if (target !== null) {
                    const gap = target - list.scrollTop;
                    list.scrollTop = !motionAllowed() || Math.abs(gap) < 1 ? target : list.scrollTop + gap * 0.18;
                }
            }
        }
        frame = requestAnimationFrame(tick);
    }

    function schedule() {
        if (frame === null) frame = requestAnimationFrame(tick);
    }

    function renderStatic() {
        const paused = base ? !base.playing : true;
        hint.textContent = paused ? t("Paused. Tap the line that starts right here, for exact timing") : t("Tap a line as the singer starts it");
        pause.setAttribute("aria-label", paused ? t("Play") : t("Pause"));
        pause.textContent = paused ? "▶" : "❚❚";
        const offset = timing?.offset_ms ?? 0;
        offsetText.textContent = describeOffset(offset, t);
        offsetNote.textContent = t("Lyric timing");
        for (const [button, step] of stepButtons) {
            button.disabled = !editable || (step < 0 ? offset + step < -limit() : offset + step > limit());
        }
        reset.disabled = !editable || offset === 0;
        rewind.disabled = !editable;
        pause.disabled = !editable;
        for (const node of list.querySelectorAll("button.lyric-row")) node.disabled = !editable;
    }

    list.addEventListener("click", event => {
        const node = event.target.closest("button.lyric-row");
        if (!node || !editable || token === null) return;
        const line = Number(node.dataset.line);
        const at = Math.round(position());
        if (tapEstimate(at, lines[line].start_ms, !base?.playing, limit()) === null) {
            showToast(t("These lyrics may be for another version of the song"), false);
            return;
        }
        pendingTap = { offset: timing?.offset_ms ?? 0, token, track };
        if (dispatch({ type: "sync_lyric_line", play_token: token, track_id: track, line, position_ms: at })) {
            follow = true;
            back.hidden = true;
            node.classList.remove("tapped");
            void node.offsetWidth;
            node.classList.add("tapped");
        } else {
            pendingTap = null;
        }
    });
    for (const type of ["wheel", "touchmove"]) {
        list.addEventListener(type, () => {
            follow = false;
            back.hidden = false;
        }, { passive: true });
    }
    back.addEventListener("click", () => {
        follow = true;
        back.hidden = true;
        schedule();
    });
    toastUndo.addEventListener("click", () => {
        if (undo && undo.token === token && undo.track === track) setOffset(undo.offset);
        undo = null;
        toast.hidden = true;
    });
    nudgeToggle.addEventListener("click", () => {
        nudge.hidden = !nudge.hidden;
        nudgeToggle.setAttribute("aria-expanded", String(!nudge.hidden));
    });
    rewind.addEventListener("click", () => seekBack(position()));
    pause.addEventListener("click", togglePause);
    preview.addEventListener("click", () => openSheet());
    open.addEventListener("click", () => openSheet());
    dialog.addEventListener("close", () => {
        toast.hidden = true;
        undo = null;
    });

    function openSheet() {
        if (!rows.length) return;
        follow = true;
        back.hidden = true;
        dialog.showModal();
        const node = list.children[current()];
        const target = centre(list, node);
        if (target !== null) list.scrollTop = target;
        schedule();
    }

    return {
        /** Lines, timing, the selected track, the playback and the tempo, as the phone has them. */
        update(next) {
            const known = next.lines && next.lines.play_token === next.token && next.lines.track_id === next.track;
            lines = known ? next.lines.lines : null;
            const changedTiming = timing?.offset_ms !== next.timing?.offset_ms;
            if (changedTiming && pendingTap && next.timing && pendingTap.token === next.token && pendingTap.track === next.track) {
                undo = pendingTap;
                const moved = next.timing.offset_ms - pendingTap.offset;
                // Timing may now go as far as the song's length, so a big jump from one tap is the hint
                // that the lyrics belong to another version.
                const message = moved === 0 ? t("Timing already matches")
                    : Math.abs(moved) > BIG_MOVE_MS ? t("Big move: these lyrics may be for another version")
                        : t("Lyrics now {offset}", { offset: describeOffset(next.timing.offset_ms, t) });
                showToast(message, true);
                pendingTap = null;
            }
            timing = next.timing;
            token = next.token;
            track = next.track;
            editable = next.editable;
            tempo = next.tempo ?? 100;
            const playing = next.playback?.type === "playing";
            const reported = next.playback?.position_ms ?? 0;
            if (!base || base.position !== reported || base.playing !== playing) base = { position: reported, at: performance.now(), playing };
            const key = `${token}:${track}:${lines?.length ?? 0}`;
            if (key !== previewKey) {
                previewKey = key;
                rows = lyricRows(lines);
                build(previewTrack, "span");
            }
            if (key !== sheetKey) {
                sheetKey = key;
                build(list, "div");
            }
            const usable = rows.length > 0;
            preview.hidden = !usable;
            open.hidden = !usable;
            preview.disabled = !usable;
            if (!usable && dialog.open) dialog.close();
            renderStatic();
            schedule();
        },
        /** Whether the selected track has lines to tap. */
        usable() {
            return rows.length > 0;
        },
    };
}
