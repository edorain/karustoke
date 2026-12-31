// The Songs home feed: rows of cards above the full list (layout A, LIB15).
// The model below is pure so the node tests can check it; createFeed draws it.
import { fadeIn, slideIn } from "./motion.mjs";
import { SETTINGS } from "./settings.mjs";

export const RAIL_LIMIT = 12;
const DAY = 24 * 60 * 60;
// New this week and Not sung in a while, a week and a month unless the host changed them.
const WEEK = SETTINGS.newDays * DAY;
const RECENT_LIMIT = 10;
const POPULAR_MINIMUM = 3;
const FAVOURITE_MINIMUM = 5;
const AWHILE = SETTINGS.notSungDays * DAY;
const AWHILE_MINIMUM = 3;

/** The song title to show: the server's parsed guess, else the display title. */
export function songTitle(song) {
    return song.parsed?.title || song.title;
}

export function songArtist(song) {
    return song.parsed?.artist ?? "";
}

function artistKey(name) {
    return name.normalize("NFKC").toLocaleLowerCase().replace(/\s+/g, " ").trim();
}

/** Whether a song passes the chip that is on. */
export function matchesFilter(song, filter, ready = () => false) {
    switch (filter?.kind) {
        case "script": return song.parsed?.script === filter.value;
        case "ready": return ready(song.song_id);
        case "artist": return artistKey(songArtist(song)) === artistKey(filter.value);
        default: return true;
    }
}

/** Artists by how many songs they have, then by name. */
export function artistGroups(songs) {
    const groups = new Map();
    for (const song of songs) {
        const name = songArtist(song);
        if (!name) continue;
        const key = artistKey(name);
        const group = groups.get(key) ?? { name, songs: [] };
        group.songs.push(song);
        groups.set(key, group);
    }
    return [...groups.values()].sort((left, right) =>
        right.songs.length - left.songs.length || left.name.localeCompare(right.name));
}

/**
 * The feed's rows, top to bottom, for the songs that pass the chip. A row with
 * nothing to show is left out. Rows that need play history come later.
 */
export function feedRows(songs, { now, lastAdded = null, filter = null, ready = () => false, tonight = [], downloading = [] }) {
    const shown = songs.filter(song => matchesFilter(song, filter, ready));
    const rows = [];
    const dated = shown.filter(song => Number.isFinite(song.added)).sort((left, right) => right.added - left.added);
    const recent = dated.filter(song => song.added >= now - WEEK);
    // Songs still downloading for the queue lead New this week; no chip can sort them yet.
    const arriving = filter ? [] : downloading.map(entry => ({ downloading: true, entry_id: entry.entry_id, title: entry.title }));
    if (recent.length || arriving.length) rows.push({ id: "new", items: [...arriving, ...recent] });
    else if (dated.length) rows.push({ id: "recent", items: dated.slice(0, RECENT_LIMIT) });
    if (filter?.kind !== "artist") {
        const artists = artistGroups(shown);
        if (artists.length >= 2) rows.push({ id: "artists", items: artists });
    }
    const sung = tonight.map(id => shown.find(song => song.song_id === id)).filter(Boolean);
    if (sung.length) rows.push({ id: "tonight", items: sung });
    const last = lastAdded && songs.find(song => song.song_id === lastAdded);
    if (last) {
        const artist = artistKey(songArtist(last));
        const others = shown.filter(song => song.song_id !== last.song_id);
        const sameArtist = artist ? others.filter(song => artistKey(songArtist(song)) === artist) : [];
        const sameScript = others.filter(song => !sameArtist.includes(song) && song.parsed?.script === last.parsed?.script);
        const items = [...sameArtist, ...sameScript];
        if (items.length) rows.push({ id: "more", title: songTitle(last), items });
    }
    const favourites = shown.filter(song => song.plays >= SETTINGS.favouritePlays).sort((left, right) => right.plays - left.plays);
    if (favourites.length >= FAVOURITE_MINIMUM) rows.push({ id: "favourites", items: favourites });
    const popular = shown.filter(song => Number.isFinite(song.youtube?.views)).sort((left, right) => right.youtube.views - left.youtube.views);
    if (popular.length >= POPULAR_MINIMUM) rows.push({ id: "popular", items: popular });
    // Songs the room once sang but has left for a while (30 days by default), most sung first.
    const resting = shown.filter(song => Number.isFinite(song.last_sung) && song.last_sung < now - AWHILE)
        .sort((left, right) => (right.plays ?? 0) - (left.plays ?? 0) || left.last_sung - right.last_sung);
    if (resting.length >= AWHILE_MINIMUM) rows.push({ id: "awhile", items: resting });
    return rows;
}

/** A compact view count such as 2.1B or 640K. */
export function compactViews(views, locale) {
    return new Intl.NumberFormat(locale, { notation: "compact", maximumFractionDigits: 1 }).format(views);
}

/** A day such as "Nov 2" for when a song was last sung. */
export function sungDate(seconds, locale) {
    return new Intl.DateTimeFormat(locale, { month: "short", day: "numeric" }).format(new Date(seconds * 1000));
}

/** Two letters or characters for a song without a cover. */
export function initials(text) {
    const characters = Array.from(text.replace(/[\s\p{P}]/gu, ""));
    return characters.slice(0, 2).join("") || "♪";
}

/** A steady colour pair for a song, so it keeps its tile between visits. */
export function tone(key) {
    let hash = 0;
    for (const character of key) hash = (hash * 31 + character.codePointAt(0)) >>> 0;
    return hash % 8;
}

const SCRIPT_CHIPS = [
    { kind: "all", label: "All" },
    { kind: "script", value: "han", label: "中文" },
    { kind: "script", value: "latin", label: "English" },
    { kind: "ready", label: "Ready to sing" },
];

export function createFeed({ t, root, page, coverHeaders, add, onFilter, ready, songState = () => null }) {
    let songs = [];
    let tonight = [];
    let downloading = [];
    let filter = null;
    let lastAdded = null;
    let live = false;
    let pageRow = null;
    let feedScroll = 0;
    const covers = new Map();
    const chips = root.querySelector("#feed-chips");
    const rows = root.querySelector("#feed-rows");
    const pageTitle = page.querySelector("#feed-page-title");
    const pageFind = page.querySelector("#feed-page-find");
    const pageItems = page.querySelector("#feed-page-items");

    const rowTitles = {
        new: () => t("New this week"),
        recent: () => t("Recently added"),
        artists: () => t("Artists"),
        more: row => t("More like {title}", { title: row.title }),
        tonight: () => t("Sung tonight"),
        favourites: () => t("Room favourites"),
        popular: () => t("Popular on YouTube"),
        awhile: () => t("Not sung in a while"),
    };

    function element(tag, className, text) {
        const node = document.createElement(tag);
        if (className) node.className = className;
        if (text !== undefined) node.textContent = text;
        return node;
    }

    function art(song, big) {
        const box = element("span", `feed-art tone-${tone(song.song_id)}${big ? " big" : ""}`);
        box.setAttribute("aria-hidden", "true");
        box.append(element("span", "feed-initials", initials(songTitle(song))));
        const video = song.song_id.match(/ \[([A-Za-z0-9_-]{11})(?: [^\]]*)?\]\.mp4$/i)?.[1];
        if (video && song.youtube) void cover(video).then(url => {
            if (!url) return;
            const image = element("img");
            image.alt = "";
            image.src = url;
            box.replaceChildren(image);
            // UI08: a cover fades in when it arrives instead of popping over the initials.
            fadeIn(image);
        });
        return box;
    }

    async function cover(video) {
        if (!covers.has(video)) {
            covers.set(video, fetch(`/art/cover?${new URLSearchParams({ video })}`, { headers: coverHeaders() })
                .then(response => response.ok ? response.blob() : null)
                .then(blob => blob ? URL.createObjectURL(blob) : null)
                .catch(() => null));
        }
        const url = await covers.get(video);
        if (!url) covers.delete(video);
        return url;
    }

    // The cover is the Add button; its corner badge reads +, ✓ while the song waits in the queue,
    // or ▶ while it plays.
    function coverButton(song, big) {
        const control = element("button", "feed-cover");
        control.type = "button";
        control.disabled = !live;
        control.dataset.addSong = song.song_id;
        control.setAttribute("aria-label", t("Add {title}", { title: songTitle(song) }));
        const state = songState(song.song_id);
        const badge = element("span", "feed-badge", { playing: "▶", queued: "✓" }[state] ?? "+");
        badge.setAttribute("aria-hidden", "true");
        control.toggleAttribute("data-queued", state === "queued");
        control.toggleAttribute("data-playing", state === "playing");
        control.append(art(song, big), badge);
        control.addEventListener("click", () => add(song));
        return control;
    }

    // A song on its way: it is already in the queue, so its cover is no button and its badge turns.
    function arrivingCard(entry, big) {
        const item = element("li", `feed-card arriving${big ? " big" : ""}`);
        item.dataset.entryId = String(entry.entry_id);
        const box = element("span", `feed-art tone-${tone(entry.title)}${big ? " big" : ""}`);
        box.setAttribute("aria-hidden", "true");
        box.append(element("span", "feed-initials", initials(entry.title)), element("span", "feed-badge busy"));
        item.append(box, element("strong", "", entry.title), element("small", "", t("Downloading…")));
        return item;
    }

    function card(song, big, detail) {
        if (song.downloading) return arrivingCard(song, big);
        const item = element("li", `feed-card${big ? " big" : ""}`);
        item.dataset.songId = song.song_id;
        item.append(coverButton(song, big), element("strong", "", songTitle(song)), element("small", "", detail ?? songArtist(song)));
        return item;
    }

    function artistTile(group) {
        const item = element("li", "feed-artist");
        const control = element("button", "");
        control.type = "button";
        control.disabled = !live;
        control.setAttribute("aria-label", t("Show songs by {artist}", { artist: group.name }));
        const picture = element("span", `feed-art round tone-${tone(group.name)}`);
        picture.setAttribute("aria-hidden", "true");
        picture.append(element("span", "feed-initials", initials(group.name)));
        control.append(picture, element("span", "", group.name));
        control.addEventListener("click", () => chooseArtist(group.name));
        item.append(control);
        return item;
    }

    function items(row, limit) {
        const shown = limit ? row.items.slice(0, limit) : row.items;
        if (row.id === "artists") return shown.map(artistTile);
        if (row.id === "popular") return shown.map(song => card(song, false, t("{views} views", { views: compactViews(song.youtube.views) })));
        if (row.id === "favourites") return shown.map(song => card(song, false, t("Sung {count} times", { count: song.plays })));
        if (row.id === "awhile") return shown.map(song => card(song, false, t("Last sung {date}", { date: sungDate(song.last_sung) })));
        return shown.map(song => card(song, row.id === "new" || row.id === "recent"));
    }

    function rail(row) {
        const section = element("section", "feed-rail");
        section.dataset.row = row.id;
        const head = element("div", "between");
        const heading = element("h2", "", rowTitles[row.id](row));
        head.append(heading);
        if (row.items.length > RAIL_LIMIT) {
            const all = element("button", "soft feed-see-all", t("See all"));
            all.type = "button";
            all.setAttribute("aria-label", t("See all: {row}", { row: heading.textContent }));
            all.addEventListener("click", () => openPage(row));
            head.append(all);
        }
        const track = element("ul", `feed-track${row.id === "artists" ? " artists" : ""}`);
        track.setAttribute("aria-label", heading.textContent);
        track.append(...items(row, RAIL_LIMIT));
        section.append(head, track);
        return section;
    }

    function chip(label, active, onClick, extra = "") {
        const control = element("button", `feed-chip${extra}`, label);
        control.type = "button";
        control.disabled = !live;
        control.setAttribute("aria-pressed", String(active));
        control.addEventListener("click", onClick);
        return control;
    }

    function renderChips() {
        const controls = [];
        if (filter?.kind === "artist") controls.push(chip(`${filter.value} ✕`, true, () => setFilter(null), " artist"));
        for (const option of SCRIPT_CHIPS) {
            const active = option.kind === "all" ? !filter : filter?.kind === option.kind && filter.value === option.value;
            controls.push(chip(t(option.label), active, () => setFilter(option.kind === "all" || active ? null : option)));
        }
        chips.replaceChildren(...controls);
    }

    function render() {
        renderChips();
        const shown = feedRows(songs, { now: Date.now() / 1000, lastAdded, filter, ready, tonight, downloading });
        // Redrawing keeps each row where the singer had swiped it.
        const scrolled = new Map(Array.from(rows.querySelectorAll(".feed-rail"), section =>
            [section.dataset.row, section.querySelector(".feed-track").scrollLeft]));
        rows.replaceChildren(...shown.map(rail));
        for (const section of rows.querySelectorAll(".feed-rail")) {
            section.querySelector(".feed-track").scrollLeft = scrolled.get(section.dataset.row) ?? 0;
        }
        if (pageRow) openPage(shown.find(row => row.id === pageRow.id) ?? pageRow, false);
    }

    function setFilter(next) {
        filter = next;
        render();
        onFilter(song => matchesFilter(song, filter, ready));
    }

    function chooseArtist(name) {
        if (pageRow) history.back();
        setFilter({ kind: "artist", value: name });
        root.scrollIntoView({ block: "start" });
    }

    function renderPage() {
        const text = pageFind.value.trim().toLocaleLowerCase();
        const row = pageRow;
        const matched = text && row.id === "artists"
            ? { ...row, items: row.items.filter(group => group.name.toLocaleLowerCase().includes(text)) }
            : row;
        pageItems.className = `feed-grid${row.id === "artists" ? " artists" : ""}`;
        pageItems.replaceChildren(...items(matched));
    }

    function openPage(row, push = true) {
        pageRow = row;
        pageTitle.textContent = rowTitles[row.id](row);
        pageFind.hidden = row.id !== "artists";
        if (push) {
            pageFind.value = "";
            history.pushState({ feedPage: row.id }, "", location.href);
        }
        renderPage();
        const opening = page.hidden;
        page.hidden = false;
        root.closest("section").classList.add("feed-page-open");
        // A See all page comes in from the right, and Back returns the feed from the left.
        if (opening && push) slideIn(page, 24);
        if (push) {
            // It opens at its own top, with the back row first; Back returns the feed where it was.
            const list = root.closest("#foreground-content");
            if (opening) feedScroll = list?.scrollTop ?? 0;
            list?.scrollTo({ top: 0 });
            page.querySelector("button").focus({ preventScroll: true });
        }
    }

    function closePage() {
        if (!pageRow) return;
        pageRow = null;
        page.hidden = true;
        root.closest("section").classList.remove("feed-page-open");
        root.closest("#foreground-content")?.scrollTo({ top: feedScroll });
        slideIn(root.closest("section"), -24);
    }

    const back = page.querySelector("#feed-page-back");
    back.setAttribute("aria-label", t("Back"));
    pageFind.placeholder = t("Find an artist");
    pageFind.setAttribute("aria-label", t("Find an artist"));
    chips.setAttribute("aria-label", t("Filter songs"));
    back.addEventListener("click", () => history.back());
    pageFind.addEventListener("input", renderPage);
    window.addEventListener("popstate", closePage);

    return {
        /** Shows the feed for the whole library, or hides it while searching. */
        visible() {
            return !root.hidden;
        },
        show(next, sung = []) {
            songs = next;
            tonight = sung;
            if (filter?.kind === "artist" && !songs.some(song => matchesFilter(song, filter))) filter = null;
            root.hidden = false;
            render();
            onFilter(song => matchesFilter(song, filter, ready));
        },
        hide() {
            root.hidden = true;
            if (pageRow) history.back();
            onFilter(() => true);
        },
        noteAdded(songId) {
            lastAdded = songId;
            if (!root.hidden) render();
        },
        /** Queue entries waiting for their download; they lead New this week. */
        setDownloading(entries) {
            const next = entries.map(entry => ({ entry_id: entry.entry_id, title: entry.title }));
            if (JSON.stringify(next) === JSON.stringify(downloading)) return;
            downloading = next;
            if (!root.hidden) render();
        },
        setLive(next) {
            live = next;
            for (const control of [...root.querySelectorAll("button"), ...page.querySelectorAll("#feed-page-items button")]) control.disabled = !live;
        },
        /** Instrumental readiness changed; only the Ready to sing chip depends on it. */
        readinessChanged() {
            if (!root.hidden && filter?.kind === "ready") {
                render();
                onFilter(song => matchesFilter(song, filter, ready));
            }
        },
        clear() {
            for (const pending of covers.values()) void pending.then(url => url && URL.revokeObjectURL(url));
            covers.clear();
        },
    };
}
