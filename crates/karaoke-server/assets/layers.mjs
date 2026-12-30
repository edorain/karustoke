// Layered karaoke-night chrome: the Songs and Queue card moves over the Now Playing surface.
import { createPill, slideIn } from "./motion.mjs";

const pick = id => document.getElementById(id);
const player = pick("player");
const foreground = pick("foreground");
const foregroundContent = pick("foreground-content");
const controls = pick("player-controls");
const panel = pick("player-panel");
const more = pick("player-more");
const tabs = [...pick("player-pages").querySelectorAll("[role=tab]")];
const pages = { find: pick("find"), line: pick("line") };
const nav = document.querySelector("nav");
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");
// The tucked card leaves a full-width strip this tall above the bar, so it is easy to grab.
const TUCKED_STRIP = 48;
let playerOpen = false;
let reveal = 0;
// Sound (key, tempo, audio, volume) is the page people reach for most, so it opens first.
const DEFAULT_CONTROL_PAGE = 1;
let controlIndex = DEFAULT_CONTROL_PAGE;
// UI08: one gold pill in the bar slides to what is in front, and one in the tabs follows the pages
// as they slide, during a swipe too.
const navPill = createPill(nav, () => nav.querySelector("[aria-current]"));
const tabPill = createPill(pick("player-pages"), () => tabs[controlIndex]);
function followTabs() {
    const at = controls.scrollLeft / (controls.clientWidth || 1);
    const from = Math.max(0, Math.min(Math.floor(at), tabs.length - 1));
    const to = Math.min(from + 1, tabs.length - 1);
    tabPill.follow(tabs[from], tabs[to], Math.max(0, Math.min(at - from, 1)));
}
controls.addEventListener("scroll", event => { if (event.target === controls) followTabs(); }, { passive: true });

function cardPositions() {
    const collapsed = pick("player-footer").offsetHeight;
    const landscape = matchMedia("(min-width:500px) and (orientation:landscape)").matches;
    const expanded = landscape ? innerHeight - 32 : nav.getBoundingClientRect().top - TUCKED_STRIP;
    return { collapsed, expanded: Math.max(collapsed, expanded) };
}

// The list scrolls natively, so it keeps the browser's momentum. Only a downward pull that starts
// with the list at its top is left to script, where it reveals Now Playing.
const pullFromTop = globalThis.CSS?.supports?.("touch-action", "pan-down") ? "pan-down" : "pan-y";
// Sideways rows inside the list scroll on their own, and a browser takes the touch-action of the
// nearest scroller, not the list's. They copy the list's vertical rule beside pan-x, so a pull down
// from the top over a row still reaches script instead of being taken and cancelled by the browser.
function updateContentTouch() {
    const vertical = playerOpen ? "none" : foregroundContent.scrollTop > 0 ? "pan-y" : pullFromTop;
    foregroundContent.style.touchAction = vertical;
    foregroundContent.style.setProperty("--row-touch", vertical === "none" ? "none" : "pan-x " + vertical);
}
foregroundContent.addEventListener("scroll", updateContentTouch, { passive: true });

function setReveal(amount) {
    const { collapsed, expanded } = cardPositions();
    reveal = Math.max(0, Math.min(amount, expanded - collapsed));
    playerOpen = reveal > 0;
    foreground.style.setProperty("--card-top", collapsed + reveal + "px");
    // The panel ends 8 px above the tucked card, so its rounded lower edge stays in view (LAY06).
    panel.style.height = Math.max(0, expanded - panel.getBoundingClientRect().top - 8) + "px";
    const handle = pick("foreground-handle");
    handle.setAttribute("aria-expanded", String(playerOpen));
    handle.setAttribute("aria-label", playerOpen ? handle.dataset.closeLabel : handle.dataset.openLabel);
    pick("player-toggle").setAttribute("aria-expanded", String(playerOpen));
    foreground.toggleAttribute("data-exposed", playerOpen && reveal >= expanded - collapsed - 1);
    foregroundContent.inert = playerOpen;
    markNavigation();
    updateContentTouch();
    controls.inert = !playerOpen;
    panel.inert = !playerOpen;
    pick("player-pages").inert = !playerOpen;
    pick("audio-band").inert = !playerOpen;
}

function setPlayer(open, animate = true, snap = false) {
    foreground.toggleAttribute("data-snap", snap);
    foreground.toggleAttribute("data-animate", animate);
    const { collapsed, expanded } = cardPositions();
    setReveal(open ? expanded - collapsed : 0);
    // The page width is only known once laid out, so line the selected page up again on open.
    if (open) setControlPage(controlIndex);
    // Keep keyboard focus out of whichever layer just became inert.
    const focused = document.activeElement;
    if (open && foregroundContent.contains(focused)) tabs[controlIndex].focus({ preventScroll: true });
    else if (!open && [panel, pick("player-pages"), pick("audio-band")].some(layer => layer.contains(focused))) {
        pick("player-toggle").focus({ preventScroll: true });
    }
}

function setControlPage(index, animate = false) {
    const panels = [...controls.children];
    controlIndex = Math.max(0, Math.min(index, panels.length - 1));
    const smooth = animate && !reducedMotion.matches;
    controls.scrollTo({ left: controlIndex * controls.clientWidth, behavior: smooth ? "smooth" : "instant" });
    tabs.forEach((tab, i) => {
        tab.setAttribute("aria-selected", String(i === controlIndex));
        tab.tabIndex = i === controlIndex ? 0 : -1;
    });
    panels.forEach((page, i) => { page.inert = i !== controlIndex; });
    // A smooth scroll carries the pill with it; otherwise it is placed at once.
    if (!smooth) tabPill.update();
    updateScrollCue();
}

// LAY06: the panel shows when the control page on screen scrolls. A shadow under its top edge once
// scrolled, and a fade with More below while there is more; both go at the end.
function updateScrollCue() {
    const pages = controls.children;
    const page = pages[Math.max(0, Math.min(Math.round(controls.scrollLeft / (controls.clientWidth || 1)), pages.length - 1))];
    if (!page) return;
    // Only content counts: the page keeps room at its bottom so its last part clears More below,
    // and that room alone is nothing to show.
    const parts = [...page.children].filter(part => part.getClientRects().length);
    const end = Math.max(0, ...parts.map(part => part.getBoundingClientRect().bottom));
    const below = parts.length > 0 && end - page.getBoundingClientRect().bottom > 2;
    panel.toggleAttribute("data-scrolled", page.scrollTop > 2);
    panel.toggleAttribute("data-more", below);
    if (!below && document.activeElement === more) tabs[controlIndex].focus({ preventScroll: true });
    more.hidden = !below;
}

controls.addEventListener("scroll", updateScrollCue, { capture: true, passive: true });
more.addEventListener("click", () => {
    const page = controls.children[controlIndex];
    page.scrollBy({ top: Math.round(page.clientHeight * .7), behavior: reducedMotion.matches ? "instant" : "smooth" });
});
// Groups appear, hide and open (Advanced) as the song changes, which changes what is below.
if (globalThis.ResizeObserver) {
    const contentSize = new ResizeObserver(updateScrollCue);
    for (const part of controls.querySelectorAll(".control-page, .control-page > *")) contentSize.observe(part);
}

// The bar marks what is in front: the player once the card is tucked down, otherwise the card's page.
function markNavigation() {
    const shown = playerOpen ? "sing" : Object.keys(pages).find(key => !pages[key].hidden);
    for (const button of document.querySelectorAll("nav [data-go]")) {
        if (button.dataset.go === shown) button.setAttribute("aria-current", "page");
        else button.removeAttribute("aria-current");
    }
    navPill.update();
}

function showPage(name, moveFocus) {
    const active = pages[name] ? name : "find";
    const before = Object.keys(pages).find(key => !pages[key].hidden);
    for (const [key, section] of Object.entries(pages)) section.hidden = key !== active;
    // Songs sits left of Queue in the bar, so each page comes in from its own side.
    if (before && before !== active) slideIn(pages[active], active === "line" ? 16 : -16);
    markNavigation();
    if (moveFocus) {
        foregroundContent.scrollTop = 0;
        pages[active].querySelector("h1").focus({ preventScroll: true });
    }
}

function go(target) {
    for (const dialog of document.querySelectorAll("dialog.sheet[open]")) {
        if (dialog.id !== "join-prompt") dialog.close();
    }
    if (target === "sing") {
        setPlayer(true);
        return;
    }
    if (location.hash !== "#" + target) history.replaceState(null, "", "#" + target);
    showPage(target, true);
    setPlayer(false, true);
}

document.addEventListener("click", event => {
    const target = event.target.closest("[data-go], [data-close], #player-toggle, #foreground-handle, [role=tab]");
    if (!target || !document.contains(target)) return;
    if (target.matches("[data-close]")) target.closest("dialog")?.close();
    else if (target.matches("#player-toggle, #foreground-handle")) setPlayer(!playerOpen);
    else if (target.matches("[role=tab]")) setControlPage(tabs.indexOf(target), true);
    else go(target.dataset.go);
});

let drag = null;
let ignoreClickUntil = 0;
const PULL_KNEE = 60;
const PULL_COMMIT = 100;
const tension = x => x < PULL_KNEE ? x * .5 : PULL_KNEE * .5 + (x - PULL_KNEE);

function startDrag(event) {
    const surface = event.currentTarget;
    if (event.button !== 0 || event.target.closest("select, textarea, dialog")
        || (surface === player && event.target.closest("input, label"))) return;
    // From the bar only an upward swipe counts, and only while the card is tucked down.
    if (surface === nav && !playerOpen) return;
    drag = {
        id: event.pointerId, surface, startX: event.clientX, startY: event.clientY, lastX: event.clientX, lastY: event.clientY,
        startReveal: reveal, startScroll: controls.scrollLeft, startIndex: controlIndex, axis: null,
        onHandle: Boolean(event.target.closest("#foreground-handle")),
    };
    ignoreClickUntil = 0;
}

function moveDrag(event) {
    if (!drag || drag.id !== event.pointerId) return;
    const dx = event.clientX - drag.startX;
    const dy = event.clientY - drag.startY;
    if (!drag.axis) {
        // On the bar a swipe needs a little more travel, so a slightly moving tap still switches tabs.
        if (Math.max(Math.abs(dx), Math.abs(dy)) < (drag.surface === nav ? 10 : 7)) return;
        drag.axis = Math.abs(dx) > Math.abs(dy) ? "horizontal" : "vertical";
        if (drag.surface === nav && (drag.axis !== "vertical" || dy > 0)) {
            drag = null;
            return;
        }
        // The Now Playing surface is a fixed stage: a vertical drag there scrolls the control page,
        // and only the card, its grip, the mini player tap, keys and the wheel on the card move the card.
        if ((drag.axis === "horizontal" && drag.surface === foreground)
            || (drag.axis === "vertical" && drag.surface === player)) {
            drag = null;
            return;
        }
        if (drag.axis === "vertical") {
            const actual = foreground.getBoundingClientRect().top - cardPositions().collapsed;
            foreground.removeAttribute("data-animate");
            setReveal(actual);
            drag.startReveal = reveal;
            drag.raw = reveal;
            drag.listScroll = foregroundContent.scrollTop;
        } else {
            controls.scrollTo({ left: controls.scrollLeft, behavior: "instant" });
            drag.startScroll = controls.scrollLeft;
            drag.startIndex = Math.round(drag.startScroll / controls.clientWidth);
        }
        if (event.isTrusted) drag.surface.setPointerCapture(event.pointerId);
    }
    if (drag.axis === "horizontal") {
        if (drag.surface === player) controls.scrollLeft = drag.startScroll - dx;
    } else {
        let delta = event.clientY - drag.lastY;
        if (drag.surface === foreground && !playerOpen && !drag.onHandle) {
            // Keep the fractional touch distance even when scrollTop is rounded by the browser.
            const maxScroll = foregroundContent.scrollHeight - foregroundContent.clientHeight;
            const old = Math.min(drag.listScroll, maxScroll);
            drag.listScroll = Math.max(0, Math.min(old - delta, maxScroll));
            foregroundContent.scrollTop = drag.listScroll;
            delta = Math.max(0, delta - old);
        }
        if (delta !== 0) {
            const { collapsed, expanded } = cardPositions();
            drag.raw = Math.max(0, Math.min(drag.raw + delta, expanded - collapsed));
            // Opening from rest follows at half speed for the first 60 px, then catches up.
            setReveal(drag.startReveal === 0 ? tension(drag.raw) : drag.raw);
        }
    }
    drag.lastX = event.clientX;
    drag.lastY = event.clientY;
    event.preventDefault();
}

function finishDrag(event) {
    if (!drag || drag.id !== event.pointerId) return;
    if (drag.axis) {
        ignoreClickUntil = performance.now() + 400;
        if (drag.axis === "horizontal" && drag.surface === player) {
            const dx = drag.lastX - drag.startX;
            setControlPage(drag.startIndex + (Math.abs(dx) > 45 ? Math.sign(-dx) : 0), true);
        } else if (drag.axis === "vertical" && (reveal > 0 || drag.startReveal > 0)) {
            const opening = drag.startReveal === 0;
            const commit = opening ? drag.raw > PULL_COMMIT : (reveal > drag.startReveal + 15 || (reveal === drag.startReveal && reveal > 0));
            setPlayer(commit, true, opening && !commit);
        }
    }
    drag = null;
}

for (const surface of [player, foreground, nav]) {
    surface.addEventListener("pointerdown", startDrag);
    surface.addEventListener("pointermove", moveDrag);
    surface.addEventListener("pointerup", finishDrag);
    surface.addEventListener("pointercancel", finishDrag);
    surface.addEventListener("click", event => {
        if (event.detail && performance.now() < ignoreClickUntil) {
            event.preventDefault();
            event.stopPropagation();
        }
    }, true);
}

let wheelTimer;
player.addEventListener("wheel", event => {
    if (event.target.closest("select")) return;
    if (Math.abs(event.deltaX) > Math.abs(event.deltaY) || event.shiftKey) {
        event.preventDefault();
        controls.scrollLeft += event.deltaX || event.deltaY;
        clearTimeout(wheelTimer);
        wheelTimer = setTimeout(() => setControlPage(Math.round(controls.scrollLeft / controls.clientWidth), true), 100);
    }
}, { passive: false });
foreground.addEventListener("wheel", event => {
    if (event.target.closest("select")) return;
    if (playerOpen || (event.deltaY < 0 && foregroundContent.scrollTop === 0)) {
        event.preventDefault();
        setPlayer(event.deltaY < 0);
    }
}, { passive: false });

window.addEventListener("resize", () => {
    setPlayer(playerOpen, false);
    setControlPage(controlIndex);
});
// The audio switch grows when its status line appears, which moves the tabs and shrinks the pages.
if (globalThis.ResizeObserver) new ResizeObserver(() => setReveal(reveal)).observe(pick("audio-band"));
document.addEventListener("keydown", event => {
    if (document.querySelector("dialog[open]")) return;
    if (event.key === "Escape" && playerOpen) setPlayer(false);
    if (playerOpen && event.target.closest("#player") && !event.target.matches("input, select")) {
        const onTab = event.target.matches("[role=tab]");
        const tabKeys = { ArrowRight: controlIndex + 1, ArrowLeft: controlIndex - 1, Home: 0, End: tabs.length - 1 };
        if (event.key in tabKeys && (onTab || event.key.startsWith("Arrow"))) {
            event.preventDefault();
            setControlPage(tabKeys[event.key], true);
            if (onTab) tabs[controlIndex].focus({ preventScroll: true });
        } else if (event.key === "ArrowUp") {
            event.preventDefault();
            setPlayer(false);
        }
    }
});

const handle = pick("foreground-handle");
handle.dataset.openLabel = handle.getAttribute("aria-label");
handle.dataset.closeLabel = handle.dataset.closeLabel ?? "Return to Songs and Queue";
window.addEventListener("hashchange", () => showPage(location.hash.slice(1), true));
showPage(location.hash.slice(1), false);
setControlPage(DEFAULT_CONTROL_PAGE);
setPlayer(false, false);
