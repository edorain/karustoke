// UI08: short motion on the phone pages. Everything here moves only position, scale and opacity,
// and nothing runs when the phone asks for reduced motion.
const noPreference = globalThis.matchMedia?.("(prefers-reduced-motion: no-preference)");
export const EASE = "cubic-bezier(.22,.82,.24,1)";

export function motionAllowed() {
    return Boolean(noPreference?.matches);
}

/** The entry ids that were shown before and are gone now, in their old order. */
export function removedEntries(previousIds, nextIds) {
    const next = new Set(nextIds);
    return previousIds.filter(id => !next.has(id));
}

/** +1 when a shown number went up, -1 when it went down, 0 when it did not change or is not a number. */
export function rollDirection(previous, next) {
    const before = Number.parseFloat(previous);
    const after = Number.parseFloat(next);
    if (!Number.isFinite(before) || !Number.isFinite(after) || before === after) return 0;
    return after > before ? 1 : -1;
}

/** Where a selection pill sits inside its group, for the button `rect` in the group `box`. */
export function pillFrame(rect, box) {
    return { x: rect.left - box.left, y: rect.top - box.top, width: rect.width, height: rect.height };
}

/** Between two frames, `amount` of the way (0 to 1), for a pill that follows a swipe. */
export function blendFrames(from, to, amount) {
    const mix = key => from[key] + (to[key] - from[key]) * amount;
    return { x: mix("x"), y: mix("y"), width: mix("width"), height: mix("height") };
}

// One pill behind the selected button of a group: the bottom bar, the Now Playing tabs, or
// Original and Instrumental. The buttons keep their state attributes; the group only gains
// data-pill once the pill is in place, so without script the buttons look as before.
export function createPill(group, selected) {
    const pill = document.createElement("span");
    pill.className = "select-pill";
    pill.setAttribute("aria-hidden", "true");
    group.prepend(pill);
    // A pill is placed inside the group's border, so the border is taken off.
    const frameOf = button => {
        const frame = pillFrame(button.getBoundingClientRect(), group.getBoundingClientRect());
        return { ...frame, x: frame.x - group.clientLeft, y: frame.y - group.clientTop };
    };
    function place(frame) {
        pill.style.width = `${frame.width}px`;
        pill.style.height = `${frame.height}px`;
        pill.style.transform = `translate(${frame.x}px, ${frame.y}px)`;
    }
    function update() {
        const button = selected();
        pill.hidden = !button;
        if (!button) return;
        // The first placement and a resize jump; only a change of choice slides.
        const ready = group.hasAttribute("data-pill");
        if (!ready) pill.style.transition = "none";
        place(frameOf(button));
        if (!ready) {
            void pill.offsetWidth;
            pill.style.transition = "";
            group.setAttribute("data-pill", "");
        }
    }
    // Follows a swipe between two buttons, `amount` of the way from one to the other.
    function follow(fromButton, toButton, amount) {
        pill.style.transition = "none";
        place(blendFrames(frameOf(fromButton), frameOf(toButton), amount));
    }
    function release() {
        pill.style.transition = "";
    }
    const resize = new ResizeObserver(() => {
        pill.style.transition = "none";
        update();
        void pill.offsetWidth;
        pill.style.transition = "";
    });
    resize.observe(group);
    return { update, follow, release };
}

// Slides an element in from `dx` pixels to one side while it fades in.
export function slideIn(element, dx, dy = 0, duration = 180) {
    if (!motionAllowed() || !element) return;
    element.animate([{ opacity: 0, transform: `translate(${dx}px, ${dy}px)` }, { opacity: 1, transform: "none" }],
        { duration, easing: EASE });
}

export function fadeIn(element, duration = 200) {
    if (!motionAllowed() || !element) return;
    element.animate([{ opacity: 0 }, { opacity: 1 }], { duration, easing: "ease-out" });
}

// A copy of a row that has just left the list: it slides aside, or lifts towards the player when the
// song has started, then goes. The copy has no ids and is hidden from assistive technology.
export function leave(row, holder, lift) {
    if (!motionAllowed()) return;
    const ghost = document.createElement("div");
    ghost.className = `${row.className} leaving`;
    ghost.setAttribute("aria-hidden", "true");
    ghost.inert = true;
    for (const child of row.children) ghost.append(child.cloneNode(true));
    // The copy is only a picture of the row: no ids, labels or data, and its drag handle is not one,
    // so anything that looks for the page's handles, buttons or rows finds only the real ones.
    for (const element of ghost.querySelectorAll("*")) {
        for (const name of [...element.getAttributeNames()]) if (name !== "class") element.removeAttribute(name);
        if (element.classList.contains("queue-drag-handle")) element.className = "queue-drag-copy";
    }
    const box = holder.getBoundingClientRect();
    const rect = row.getBoundingClientRect();
    if (!rect.height) return;
    Object.assign(ghost.style, { top: `${rect.top - box.top}px`, left: `${rect.left - box.left}px`, width: `${rect.width}px` });
    holder.append(ghost);
    const away = lift ? "translateY(-28px) scale(.97)" : "translateX(48px)";
    ghost.animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: away }], { duration: lift ? 240 : 200, easing: "ease-in" })
        .finished.finally(() => ghost.remove());
}

// The Add button that was just accepted reads "✓ Added" for a moment. Its own text stays, so
// labels and tests keep reading "+ Add".
const ADDED_MS = 1200;
export function flashAdded(songId, label) {
    for (const button of document.querySelectorAll("button[data-add-song]")) {
        if (button.dataset.addSong !== songId) continue;
        button.dataset.done = label;
        button.classList.add("added");
        clearTimeout(button.addedTimer);
        button.addedTimer = setTimeout(() => button.classList.remove("added"), ADDED_MS);
    }
}

// A ring that closes round a button once, as when an armed Instrumental becomes ready.
export function ring(button) {
    if (!motionAllowed()) return;
    const halo = document.createElement("span");
    halo.className = "ready-ring";
    halo.setAttribute("aria-hidden", "true");
    button.append(halo);
    halo.animate([
        { opacity: 0, transform: "scale(.94)" },
        { opacity: 1, transform: "scale(1)", offset: .35 },
        { opacity: 0, transform: "scale(1.05)" },
    ], { duration: 600, easing: "ease-out" }).finished.finally(() => halo.remove());
}

// A number that changed rolls in from below when it went up and from above when it went down.
export function roll(element, direction) {
    if (!direction || !motionAllowed()) return;
    element.animate([{ opacity: 0, transform: `translateY(${direction * 9}px)` }, { opacity: 1, transform: "none" }],
        { duration: 180, easing: EASE });
}
