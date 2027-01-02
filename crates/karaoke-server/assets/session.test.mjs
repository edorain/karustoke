import assert from "node:assert/strict";
import test from "node:test";

import { applyRevision, createSessionClient, installSnapshot, TOKEN_KEY } from "./session.mjs";
import { audioSwitch, autoSwitched, formatSize, instrumentalStatus, jobForEntry, lyricQueryParts, lyricQueryText, lyricRetryChoices, rankLyricCandidates, separatorCounts, songVideoId, spareSongs, tuningResetStep, unqueuedJobs } from "./format.mjs";
import { barCount, resamplePeaks } from "./waveform.mjs";
import { artistGroups, compactViews, feedRows, initials, matchesFilter, sungDate, tone } from "./feed.mjs";
import { blendFrames, pillFrame, removedEntries, rollDirection } from "./motion.mjs";
import { createYoutube } from "./youtube.mjs";
import { NAME_KEY, defaultName, queueTarget, rememberSinger, rememberedSinger, sameName, savableName, singerChoices, waitingCount } from "./singers.mjs";
import { clockPosition, lyricLimit, lyricRows, rowAt, tapEstimate } from "./lyric-sync.mjs";
import { buildLine, detailsText, duration, nightStats, setupRows, stripParts } from "./about.mjs";
import { createHostPin, pinOutcome, pinReady } from "./host-pin.mjs";

const first = { entry_id: 1, song_id: "一.MP4", title: "一 🎤", singer_id: 9 };
const second = { entry_id: 2, song_id: "Café.mp4", title: "Café", singer_id: 9 };
const third = { entry_id: 3, song_id: "三.mp4", title: "三", singer_id: 4 };
const snapshot = (revision, pending = []) => ({
    type: "snapshot", protocol_version: 1, revision,
    state: { playback: { type: "idle" }, volume: 100, pending, singers: [] },
});
const batch = (revision, ...events) => ({ type: "event", protocol_version: 1, revision, events });

test("promotion applies in one batch and keeps the input snapshot intact", () => {
    const initial = installSnapshot(snapshot(2));
    const update = applyRevision(initial, batch(3,
        { type: "entry_added", entry: first },
        { type: "playback_loading", entry: first },
    ));
    assert.equal(update.status, "applied");
    assert.deepEqual(update.model.state.playback, { type: "loading", entry: first });
    assert.deepEqual(update.model.state.pending, []);
    assert.deepEqual(initial.state.playback, { type: "idle" });
    assert.equal(initial.revision, 2);
});

test("stable IDs reorder and remove, and singer changes survive across loads", () => {
    const initial = installSnapshot(snapshot(2, [first, second, third]));
    const update = applyRevision(initial, batch(3,
        { type: "entry_reordered", entry_id: 3, after: null },
        { type: "entry_removed", entry_id: 2 },
        { type: "singer_changed", singer: { client_id: 9, name: "Renée" } },
        { type: "catalog_replaced" },
    ));
    assert.equal(update.status, "applied");
    assert.deepEqual(update.model.state.pending, [third, first]);
    assert.deepEqual(update.model.state.singers, [{ client_id: 9, name: "Renée" }]);
    assert.equal(update.catalogChanged, true);
    assert.deepEqual(initial.state.pending, [first, second, third]);
});

test("a download becomes playable in place and can load in the same revision", () => {
    const downloading = { entry_id: 1, title: "YouTube video abcdefghij0", singer_id: 9, downloading: true };
    const initial = installSnapshot(snapshot(2, [second, downloading, third]));
    const events = [{ type: "catalog_replaced" }, { type: "entry_ready", entry: first }];
    const ready = applyRevision(initial, batch(3, ...events));
    assert.equal(ready.status, "applied");
    assert.deepEqual(ready.model.state.pending, [second, first, third]);
    assert.equal(ready.catalogChanged, true);
    assert.deepEqual(initial.state.pending, [second, downloading, third]);
    const loading = applyRevision(initial, batch(3, ...events, { type: "playback_loading", entry: first }));
    assert.deepEqual(loading.model.state.playback, { type: "loading", entry: first });
    assert.deepEqual(loading.model.state.pending, [second, third]);
    assert.equal(applyRevision(initial, batch(3, { type: "entry_ready", entry: second })).status, "resync");
});

test("stale revisions are ignored, while gaps and invalid batches request a snapshot", () => {
    const initial = installSnapshot(snapshot(4, [first]));
    assert.equal(applyRevision(initial, batch(4)).status, "ignored");
    assert.equal(applyRevision(initial, batch(6)).status, "resync");
    const invalid = applyRevision(initial, batch(5,
        { type: "entry_added", entry: second },
        { type: "entry_removed", entry_id: 88 },
    ));
    assert.equal(invalid.status, "resync");
    assert.deepEqual(initial.state.pending, [first]);
});

test("playback state follows ready, pause, position, resume and failure", () => {
    const initial = installSnapshot(snapshot(1));
    const started = applyRevision(initial, batch(2,
        { type: "entry_added", entry: first },
        { type: "playback_loading", entry: first },
        { type: "playback_started" },
    )).model;
    const paused = applyRevision(started, batch(3,
        { type: "playback_paused" },
        { type: "playback_position", position_ms: 3600 },
    )).model;
    assert.deepEqual(paused.state.playback, { type: "paused", entry: first, position_ms: 3600 });
    const resumed = applyRevision(paused, batch(4, { type: "playback_resumed" })).model;
    assert.equal(resumed.state.playback.type, "playing");
    assert.equal(resumed.state.playback.position_ms, 3600);
    const failed = applyRevision(resumed, batch(5,
        { type: "playback_failed", reason: "source_unavailable" },
        { type: "playback_idle" },
    ));
    assert.equal(failed.failure, "source_unavailable");
    assert.deepEqual(failed.model.state.playback, { type: "idle" });
});

class Socket extends EventTarget {
    sent = [];
    open() { this.dispatchEvent(new Event("open")); }
    send(frame) { this.sent.push(JSON.parse(frame)); }
    receive(frame) { this.dispatchEvent(new MessageEvent("message", { data: JSON.stringify(frame) })); }
    close() { this.dispatchEvent(new Event("close")); }
}

function testClient(token, options = {}) {
    const sockets = [];
    const scheduled = [];
    const states = [];
    const notices = [];
    const statuses = [];
    const values = new Map([[TOKEN_KEY, token]]);
    const storage = {
        getItem: key => values.get(key) ?? null,
        setItem: (key, value) => values.set(key, value),
        removeItem: key => values.delete(key),
    };
    const client = createSessionClient({
        makeSocket: () => {
            const socket = new Socket();
            sockets.push(socket);
            return socket;
        },
        schedule: callback => scheduled.push(callback),
        storage,
        onState: (model, identity) => states.push({ model, identity }),
        onNotice: notice => notices.push(notice),
        onStatus: status => statuses.push(status),
        ...options,
    });
    client.start();
    return { client, sockets, scheduled, states, values, notices, statuses };
}

const welcome = (role = "guest", token = null) => ({
    type: "welcome", protocol_version: 1, client_id: 9, role, token,
});

test("join QR preference is shared, restored on reconnect, and cleared by idle", () => {
    const { sockets, scheduled, states } = testClient("saved");
    sockets[0].open();
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(3, [first]));
    sockets[0].receive({ type: "join_qr", protocol_version: 1, visible: false });
    sockets[0].receive(batch(4, { type: "playback_loading", entry: first }, { type: "join_qr_changed", visible: true }));
    assert.equal(states.at(-1).model.state.join_qr, true);
    sockets[0].close();
    scheduled.shift()();
    sockets[1].open();
    sockets[1].receive(welcome());
    sockets[1].receive(snapshot(4));
    sockets[1].receive({ type: "join_qr", protocol_version: 1, visible: true });
    assert.equal(states.at(-1).model.state.join_qr, true);
    sockets[1].receive(batch(5, { type: "playback_idle" }));
    assert.equal(states.at(-1).model.state.join_qr, false);
});

test("a song's streak reaches the state and clears when the room goes idle", () => {
    const { sockets, states } = testClient("saved");
    sockets[0].open();
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(3, [first]));
    const streak = { play_token: 2, singer_id: 9, kind: "run", number: 2, hot: false };
    sockets[0].receive({ type: "streak", protocol_version: 1, streak });
    assert.deepEqual(states.at(-1).model.state.streak, streak);
    sockets[0].receive(batch(4, { type: "playback_idle" }));
    assert.equal(states.at(-1).model.state.streak, null);
    sockets[0].receive({ type: "streak", protocol_version: 1, streak: null });
    assert.equal(states.at(-1).model.state.streak, null);
});

test("the host's streak counter switch reaches the state", () => {
    const { sockets, states } = testClient("saved");
    sockets[0].open();
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(3, [first]));
    assert.equal(states.at(-1).model.state.streak_counter, undefined);
    sockets[0].receive({ type: "streak_counter", protocol_version: 1, shown: false });
    assert.equal(states.at(-1).model.state.streak_counter, false);
    sockets[0].receive(batch(4, { type: "playback_idle" }));
    assert.equal(states.at(-1).model.state.streak_counter, false, "it holds for the night");
});

test("reconnect sends the saved token and last revision, then replaces state after a gap", () => {
    const { sockets, scheduled, states } = testClient("saved");
    sockets[0].open();
    assert.equal(sockets[0].sent[0].token, "saved");
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(3, [first]));
    sockets[0].receive(batch(5));
    assert.equal(scheduled.length, 1);
    scheduled.shift()();
    sockets[1].open();
    assert.deepEqual(sockets[1].sent[0], {
        type: "hello", protocol_version: 1, token: "saved", last_revision: 3,
    });
    sockets[1].receive(welcome("host"));
    sockets[1].receive(snapshot(5, [second]));
    assert.deepEqual(states.at(-1).model.state.pending, [second]);
    assert.equal(states.at(-1).identity.role, "host");
});

test("invalid tokens are cleared and uncertain commands are not replayed", () => {
    const { client, sockets, scheduled, values, notices } = testClient("invalid");
    sockets[0].open();
    assert.equal(client.command({ type: "skip" }), false);
    sockets[0].receive({ type: "error", protocol_version: 1, code: "invalid_session" });
    assert.equal(values.has(TOKEN_KEY), false);
    scheduled.shift()();
    sockets[1].open();
    assert.equal(sockets[1].sent[0].token, null);
    sockets[1].receive(welcome("guest", "fresh"));
    sockets[1].receive(snapshot(1));
    assert.equal(values.get(TOKEN_KEY), "fresh");
    assert.equal(client.command({ type: "skip" }), true);
    sockets[1].close();
    assert.ok(notices.some(notice => notice.includes("Check the queue")));
    scheduled.shift()();
    sockets[2].open();
    sockets[2].receive(welcome());
    sockets[2].receive(snapshot(2));
    assert.equal(sockets[2].sent.length, 1);
});

test("an accepted receipt reports the intent it confirmed, once", () => {
    const accepted = [];
    const { client, sockets } = testClient("saved", { onAccepted: intent => accepted.push(intent) });
    sockets[0].open();
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(1));
    assert.equal(client.command({ type: "add_to_queue", song_id: "一.MP4" }), true);
    const { command_id } = sockets[0].sent.at(-1);
    sockets[0].receive({ type: "accepted", protocol_version: 1, command_id, revision: 1 });
    sockets[0].receive({ type: "accepted", protocol_version: 1, command_id, revision: 1 });
    assert.deepEqual(accepted, [{ type: "add_to_queue", song_id: "一.MP4" }]);
});

test("invitation is required to start a guest session and removed after admission", () => {
    const missing = testClient(null, { requiresInvitation: true });
    assert.equal(missing.sockets.length, 0);
    assert.equal(missing.statuses.at(-1), "Join required");
    let admitted = 0;
    const { client, sockets, scheduled, statuses } = testClient(null, {
        requiresInvitation: true, invitation: "invitation", onAdmitted: () => admitted++,
    });
    sockets[0].open();
    assert.equal(sockets[0].sent[0].invitation, "invitation");
    sockets[0].receive(welcome("guest", "fresh"));
    sockets[0].receive(snapshot(1));
    assert.equal(admitted, 1);
    assert.deepEqual(client.authorizationHeaders(), { Authorization: "Bearer fresh" });
    sockets[0].close();
    scheduled.shift()();
    sockets[1].open();
    assert.equal(sockets[1].sent[0].token, "fresh");
    assert.equal(sockets[1].sent[0].invitation, undefined);
    sockets[1].receive({ type: "error", protocol_version: 1, code: "invalid_session" });
    scheduled.shift()();
    assert.equal(sockets.length, 2);
    assert.equal(statuses.at(-1), "Join required");
});

test("a current invitation recovers an expired saved identity and a rejected invitation stops joining", () => {
    const { sockets, scheduled, statuses } = testClient("expired", {
        requiresInvitation: true, invitation: "current",
    });
    sockets[0].open();
    assert.equal(sockets[0].sent[0].token, "expired");
    sockets[0].receive({ type: "error", protocol_version: 1, code: "invalid_session" });
    scheduled.shift()();
    sockets[1].open();
    assert.equal(sockets[1].sent[0].token, null);
    assert.equal(sockets[1].sent[0].invitation, "current");
    sockets[1].receive({ type: "error", protocol_version: 1, code: "invalid_session" });
    scheduled.shift()();
    assert.equal(sockets.length, 2);
    assert.equal(statuses.at(-1), "Join required");
});

test("phone locale prefers a saved supported language and otherwise detects Chinese", async () => {
    const { resolveLocale, createTranslator } = await import("./localization.mjs");
    assert.equal(resolveLocale("en", ["zh-CN"]), "en");
    assert.equal(resolveLocale("zh-CN", ["en-US"]), "zh-CN");
    assert.equal(resolveLocale(null, ["zh-TW"]), "zh-CN");
    assert.equal(resolveLocale("fr", ["fr-FR", "en-US"]), "en");
    assert.equal(resolveLocale(null, ["fr-FR", "zh-HK"]), "zh-CN");
    const chinese = createTranslator("zh-CN");
    const english = createTranslator("en");
    assert.equal(chinese("Queue"), "队列");
    assert.equal(english("Queue"), "Queue");
    assert.equal(chinese("Add {title}", { title: "Queue" }), "添加 Queue");
    assert.equal(chinese("Unknown message"), "Unknown message");
});

test("waveform outlines reach the seek handler without closing the connection", () => {
    const outlines = [];
    const { sockets, scheduled } = testClient("saved", { onSeek: frame => outlines.push(frame) });
    sockets[0].open();
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(3, [first]));
    const outline = { type: "waveform", protocol_version: 1, play_token: 7, mode: "original", peaks: [0, 50, 100] };
    sockets[0].receive(outline);
    assert.deepEqual(outlines, [outline]);
    assert.equal(scheduled.length, 0);
});

test("seek bars keep the loudest point they cover and repeat a short outline", () => {
    assert.deepEqual(resamplePeaks([0, 40, 10, 90, 30, 20], 3), [40, 90, 30]);
    assert.deepEqual(resamplePeaks([10, 80], 4), [10, 10, 80, 80]);
    assert.deepEqual(resamplePeaks([], 4), []);
    assert.equal(barCount(330), 66);
    assert.equal(barCount(40), 24);
});

test("the separator line counts only songs that still need work", () => {
    assert.deepEqual(separatorCounts([]), []);
    assert.deepEqual(separatorCounts(["ready", "ready"]), [], "nothing to say when every song is ready");
    assert.deepEqual(separatorCounts(["waiting"]), [{ status: "waiting", count: 1 }]);
    assert.deepEqual(separatorCounts(["failed", "ready", "waiting", "preparing", "waiting", "unknown"]), [
        { status: "preparing", count: 1 },
        { status: "waiting", count: 2 },
        { status: "failed", count: 1 },
    ], "preparing, waiting, then failed; ready and unknown statuses are left out");
});

test("a queued download shows on its queue row, not in the host download list", () => {
    const queued = { job_id: 7, video_id: "abcdefghij0", title: "Chanson", entries: [3, 5] };
    const library = { job_id: 8, video_id: "abcdefghij1" };
    const jobs = [queued, library];
    assert.deepEqual(unqueuedJobs(jobs, [3, 5]), [library]);
    assert.deepEqual(unqueuedJobs(jobs, [5]), [library], "one remaining row is enough");
    assert.deepEqual(unqueuedJobs(jobs, []), jobs, "a job whose rows were all removed goes back to the list");
    assert.equal(jobForEntry(jobs, 5), queued);
    assert.equal(jobForEntry(jobs, 4), null);
});

test("lyric search pills keep the song and artist on and the video tags off", () => {
    const parts = title => lyricQueryParts(title).map(({ text, on }) => [text, on]);
    assert.deepEqual(parts("Daughtry - Over You (Official Video)"),
        [["Daughtry", true], ["Over You", true], ["Official Video", false]]);
    assert.deepEqual(parts("奋不顾身 萧敬腾 (歌词版)"),
        [["奋不顾身", true], ["萧敬腾", true], ["歌词版", false]]);
    assert.deepEqual(parts("Bon Iver - Holocene (Lyrics)"),
        [["Bon Iver", true], ["Holocene", true], ["Lyrics", false]]);
    assert.deepEqual(parts("Artist - Song ft. Someone Else [4K]"),
        [["Artist", true], ["Song", true], ["ft. Someone Else", false], ["4K", false]]);
    assert.deepEqual(parts("Song (feat. Guest) | Official Music Video HD"),
        [["Song", true], ["feat. Guest", false], ["Official Music Video HD", false]]);
    assert.deepEqual(parts("萧敬腾 Jam Hsiao《王妃》Official MV"),
        [["萧敬腾", true], ["Jam Hsiao", true], ["王妃", true], ["Official MV", false]]);
    assert.deepEqual(parts("【动态歌词】周杰伦 - 晴天"),
        [["动态歌词", false], ["周杰伦", true], ["晴天", true]]);
    assert.deepEqual(parts("First"), [["First", true]]);
    assert.deepEqual(parts("  "), []);
});

test("lyric search pills keep at least one word on and join within the field limit", () => {
    assert.deepEqual(lyricQueryParts("(Official Video) [Lyrics]").map(part => part.on), [true, true]);
    const parts = lyricQueryParts(`${"A".repeat(100)} - ${"B".repeat(100)}`);
    assert.equal(lyricQueryText(parts).length, 128);
    assert.equal(lyricQueryText([{ text: "One", on: true }, { text: "Two", on: false }, { text: "Three", on: true }]), "One Three");
});

test("lyric search pills split Chinese and English words and keep a song name in 【】 on", () => {
    const parts = title => lyricQueryParts(title).map(({ text, on }) => [text, on]);
    assert.deepEqual(parts("林憶蓮 Sandy Lam【傷痕 Scar】Official Music Video"),
        [["林憶蓮", true], ["Sandy Lam", true], ["傷痕", true], ["Scar", true], ["Official Music Video", false]]);
    assert.deepEqual(parts("周杰伦Jay Chou - 晴天Sunny Day"),
        [["周杰伦", true], ["Jay Chou", true], ["晴天", true], ["Sunny Day", true]]);
    assert.deepEqual(parts("王妃MV"), [["王妃", true], ["MV", false]]);
    assert.deepEqual(parts("Song (Live 现场版)"), [["Song", true], ["Live", false], ["现场版", false]]);
});

const now = 1_800_000_000;
const day = 24 * 60 * 60;
const libraryEntry = (id, title, artist, script, extra = {}) => ({
    song_id: `${id}.mp4`, title, parsed: { title, artist, script, sure: Boolean(artist) }, ...extra,
});
const feedSongs = [
    libraryEntry("a", "晴天", "周杰倫", "han", { added: now - day, youtube: { views: 720_000_000 } }),
    libraryEntry("b", "告白氣球", "周杰倫", "han", { added: now - 30 * day, youtube: { views: 410_000_000 } }),
    libraryEntry("c", "Someone Like You", "Adele", "latin", { added: now - 2 * day, youtube: { views: 2_100_000_000 } }),
    libraryEntry("d", "Perfect", "Ed Sheeran", "latin", { added: now - 40 * day }),
    libraryEntry("e", "First", undefined, "latin"),
];

test("the feed lists new songs, artists, more like the last add and popular videos in order", () => {
    const rows = feedRows(feedSongs, { now, lastAdded: "a.mp4" });
    assert.deepEqual(rows.map(row => row.id), ["new", "artists", "more", "popular"]);
    assert.deepEqual(rows[0].items.map(song => song.song_id), ["a.mp4", "c.mp4"], "newest first, within a week");
    assert.deepEqual(rows[1].items.map(group => [group.name, group.songs.length]), [["周杰倫", 2], ["Adele", 1], ["Ed Sheeran", 1]]);
    assert.deepEqual(rows[2].items.map(song => song.song_id), ["b.mp4"], "the same artist, then the same script");
    assert.equal(rows[2].title, "晴天", "the row names the last add");
    assert.deepEqual(rows[3].items.map(song => song.song_id), ["c.mp4", "a.mp4", "b.mp4"], "most viewed first");
});

test("the feed falls back to recently added and leaves out rows with too little in them", () => {
    const old = feedSongs.map(song => ({ ...song, added: song.added && song.added - 60 * day }));
    const rows = feedRows(old.slice(0, 2), { now });
    assert.deepEqual(rows.map(row => row.id), ["recent"], "one artist and two view counts make no row");
    assert.deepEqual(feedRows([], { now }), [], "an empty library has no rows");
});

test("feed chips narrow every row and an artist chip drops the artists row", () => {
    const chinese = feedRows(feedSongs, { now, filter: { kind: "script", value: "han" } });
    assert.deepEqual(chinese.map(row => row.id), ["new"], "only Chinese songs, one artist, two views");
    const adele = feedRows(feedSongs, { now, filter: { kind: "artist", value: "adele" } });
    assert.deepEqual(adele.map(row => row.id), ["new"], "artist names match without case");
    const ready = feedRows(feedSongs, { now, filter: { kind: "ready" }, ready: id => id === "d.mp4" });
    assert.deepEqual(ready.map(row => row.id), ["recent"]);
    assert(matchesFilter(feedSongs[4], null), "no chip shows everything");
    assert(!matchesFilter(feedSongs[4], { kind: "artist", value: "Adele" }), "songs without an artist leave an artist chip");
});

test("feed tiles have steady colours, short initials and compact view counts", () => {
    assert.equal(tone("a.mp4"), tone("a.mp4"), "the same song keeps its colour");
    assert(tone("a.mp4") >= 0 && tone("a.mp4") < 8);
    assert.equal(initials("Someone Like You"), "So");
    assert.equal(initials("晴天"), "晴天");
    assert.equal(initials("!!!"), "♪", "a title of punctuation gets a note");
    assert.equal(compactViews(2_100_000_000, "en"), "2.1B");
    assert.deepEqual(artistGroups([feedSongs[4]]), [], "songs without an artist are not grouped");
});

test("the feed shows tonight's songs and room favourites once there are enough", () => {
    const sung = feedSongs.map((song, index) => ({ ...song, plays: [5, 4, 3, 2, 2][index] }));
    const rows = feedRows(sung, { now, tonight: ["c.mp4", "gone.mp4", "a.mp4"] });
    assert.deepEqual(rows.map(row => row.id), ["new", "artists", "tonight", "favourites", "popular"]);
    assert.deepEqual(rows[2].items.map(song => song.song_id), ["c.mp4", "a.mp4"], "latest first, missing songs left out");
    assert.deepEqual(rows[3].items.map(song => song.plays), [5, 4, 3, 2, 2], "most sung first");
    const few = feedRows(feedSongs.map(song => ({ ...song, plays: 3 })).slice(0, 4), { now });
    assert(!few.some(row => row.id === "favourites"), "four favourites make no row");
});

test("the feed brings back songs nobody has sung in 30 days, most sung first", () => {
    const day = 24 * 60 * 60;
    const sung = feedSongs.map((song, index) => ({ ...song, plays: [1, 4, 2, 6, 3][index], last_sung: now - [40, 31, 45, 29, 60][index] * day }));
    const rows = feedRows(sung, { now });
    const awhile = rows.find(row => row.id === "awhile");
    assert.equal(rows.at(-1), awhile, "the last row");
    assert.deepEqual(awhile.items.map(song => song.plays), [4, 3, 2, 1], "sung 29 days ago is left out");
    const two = feedRows(sung.slice(0, 2), { now });
    assert(!two.some(row => row.id === "awhile"), "two songs make no row");
    const unknown = feedRows(feedSongs.map(song => ({ ...song, plays: 2 })), { now });
    assert(!unknown.some(row => row.id === "awhile"), "songs with no last time are left out");
    assert.equal(sungDate(Date.UTC(2026, 10, 2, 12) / 1000, "en"), "Nov 2");
});

test("Instrumental can be tapped while it is being made, which arms it for the room (VOC04)", () => {
    const playing = { connected: true, loaded: true };
    const selection = (mode, preference, switching = false) => ({ mode, preference, switching, play_token: 7 });
    const state = (status, sel) => audioSwitch({ ...playing, status, selection: sel });

    const preparing = state("preparing", selection("original", "original"));
    assert.equal(preparing.instrumentalDisabled, false, "Instrumental can be tapped before it is ready");
    assert.equal(preparing.armed, false);
    assert.equal(preparing.note, "preparing");
    assert.equal(state("waiting", selection("original", "original")).note, "waiting");

    const armed = state("preparing", selection("original", "instrumental"));
    assert.equal(armed.armed, true, "the room's Instrumental choice arms the switch");
    assert.equal(armed.note, "armed");
    assert.equal(armed.originalPressed, true, "Original keeps playing until Instrumental is ready");
    assert.equal(armed.instrumentalPressed, false);
    assert.equal(state("waiting", selection("original", "instrumental")).armed, true);

    const ready = state("ready", selection("original", "original"));
    assert.deepEqual([ready.instrumentalDisabled, ready.armed, ready.note], [false, false, ""]);
    const playingInstrumental = state("ready", selection("instrumental", "instrumental"));
    assert.deepEqual([playingInstrumental.instrumentalPressed, playingInstrumental.originalPressed, playingInstrumental.armed],
        [true, false, false]);
    assert.equal(state("ready", selection("original", "instrumental")).armed, false,
        "a ready instrumental the session failed to open is a plain choice again");

    const failed = state("failed", selection("original", "original"));
    assert.deepEqual([failed.instrumentalDisabled, failed.armed, failed.note], [true, false, "failed"]);
    assert.equal(state("", selection("original", "original")).instrumentalDisabled, true);
});

test("a full instrumental cache says which songs wait to be queued and which have no room (VOC09)", () => {
    const statuses = new Map([["a.mp4", "ready"], ["b.mp4", "failed"], ["d.mp4", "no_room"]]);
    assert.equal(instrumentalStatus(statuses, "c.mp4", false), "waiting");
    assert.equal(instrumentalStatus(statuses, "c.mp4", true), "when_queued", "the library sweep has stopped");
    assert.equal(instrumentalStatus(statuses, "c.mp4", true, true), "waiting", "queued songs still get room");
    assert.equal(instrumentalStatus(statuses, "a.mp4", true), "ready");
    assert.equal(instrumentalStatus(statuses, "d.mp4", true, true), "no_room");

    const sel = { mode: "original", preference: "instrumental", switching: false, play_token: 2 };
    const full = audioSwitch({ connected: true, loaded: true, status: "no_room", selection: sel });
    assert.deepEqual([full.instrumentalDisabled, full.armed, full.note], [true, false, "no_room"],
        "Instrumental stays as a disabled landmark that says why, and is not armed for a wait that never ends");

    assert.deepEqual(separatorCounts(["no_room", "waiting", "failed", "no_room"]), [
        { status: "waiting", count: 1 },
        { status: "no_room", count: 2 },
        { status: "failed", count: 1 },
    ]);
});

test("past the library limit the host is offered just enough least-sung songs, never queued ones (LIB10)", () => {
    const songs = [
        { song_id: "never.mp4", size_bytes: 30 },
        { song_id: "queued.mp4", size_bytes: 50 },
        { song_id: "old.mp4", size_bytes: 20 },
        { song_id: "recent.mp4", size_bytes: 40 },
    ];
    assert.equal(spareSongs({ used_bytes: 90, limit_bytes: 100, songs: [] }, new Set()), null, "within the limit");
    assert.equal(spareSongs(null, new Set()), null);
    assert.deepEqual(spareSongs({ used_bytes: 140, limit_bytes: 100, songs }, new Set(["queued.mp4"])).map(song => song.song_id),
        ["never.mp4", "old.mp4"], "30 + 20 brings 140 under 100 once the queued song is left out");
    assert.deepEqual(spareSongs({ used_bytes: 140, limit_bytes: 100, songs: [songs[1]] }, new Set(["queued.mp4"])), [],
        "over the limit with nothing to offer");
    assert.equal(formatSize(850e6), "850 MB");
    assert.equal(formatSize(52.34e9), "52.3 GB");
});

test("the Original and Instrumental switch is a disabled landmark while nothing can change", () => {
    const sel = { mode: "original", preference: "instrumental", switching: false, play_token: 1 };
    for (const blocked of [
        { connected: false, loaded: true, status: "preparing", selection: sel },
        { connected: true, loaded: false, status: "preparing", selection: sel },
        { connected: true, loaded: true, status: "preparing", selection: null },
        { connected: true, loaded: true, status: "preparing", selection: { ...sel, switching: true } },
    ]) {
        const state = audioSwitch(blocked);
        assert.equal(state.originalDisabled, true);
        assert.equal(state.instrumentalDisabled, true);
    }
    assert.equal(audioSwitch({ connected: true, loaded: false, status: "", selection: null }).armed, false);
});

test("a switch to Instrumental is the session's own when the room was waiting for it", () => {
    const before = { play_token: 3, mode: "original", preference: "instrumental" };
    assert.equal(autoSwitched(before, { ...before, mode: "instrumental" }), true);
    assert.equal(autoSwitched({ ...before, preference: "original" }, { ...before, mode: "instrumental" }), false,
        "a tap on a ready Instrumental is not announced");
    assert.equal(autoSwitched(before, { ...before, play_token: 4, mode: "instrumental" }), false,
        "a new song that starts on Instrumental is not announced");
    assert.equal(autoSwitched(null, { ...before, mode: "instrumental" }), false);
    assert.equal(autoSwitched(before, before), false);
});

test("UI08: rows that left the queue are found in their old order, and kept rows are not", () => {
    assert.deepEqual(removedEntries(["1", "2", "3", "4"], ["1", "3"]), ["2", "4"]);
    assert.deepEqual(removedEntries(["1", "2"], ["2", "1", "5"]), []);
    assert.deepEqual(removedEntries([], ["1"]), []);
});

test("UI08: a shown number rolls up when it rose, down when it fell, and not otherwise", () => {
    assert.equal(rollDirection("0", "+1"), 1);
    assert.equal(rollDirection("+2", "-1"), -1);
    assert.equal(rollDirection("100%", "95%"), -1);
    assert.equal(rollDirection("95%", "95%"), 0);
    assert.equal(rollDirection("", "0"), 0);
    assert.equal(rollDirection("—", "100%"), 0);
});

test("UI08: a selection pill sits over its button and moves part of the way during a swipe", () => {
    const box = { left: 20, top: 100 };
    const sound = pillFrame({ left: 140, top: 104, width: 110, height: 44 }, box);
    assert.deepEqual(sound, { x: 120, y: 4, width: 110, height: 44 });
    const lyrics = pillFrame({ left: 254, top: 104, width: 110, height: 44 }, box);
    assert.deepEqual(blendFrames(sound, lyrics, 0), sound);
    assert.deepEqual(blendFrames(sound, lyrics, 1), lyrics);
    assert.deepEqual(blendFrames(sound, lyrics, .5), { x: 177, y: 4, width: 110, height: 44 });
});

test("the keyboard's search key asks YouTube only with no library match or for a link", async () => {
    const node = () => ({ hidden: false, textContent: "", children: [], replaceChildren(...items) { this.children = items; } });
    const elements = Object.fromEntries(["youtube", "heading", "term", "availability", "searchButton", "status", "results",
        "downloadForm", "downloadSubmit"].map(name => [name, node()]));
    const search = { value: "" };
    let libraryMatch = false;
    let available = true;
    const fetched = [];
    const realFetch = globalThis.fetch;
    globalThis.fetch = async url => {
        fetched.push(String(url));
        return { ok: true, status: 200, json: async () => [{ title: "Found", url: "https://youtu.be/abcdefghij0" }] };
    };
    const view = createYoutube({
        t: (text, values = {}) => text.replace(/\{(\w+)\}/g, (_, key) => values[key]),
        elements, search, isLive: () => true, downloadsAvailable: () => available, libraryHasResults: () => libraryMatch,
        authorizationHeaders: () => ({}), resultRow: item => item.title, afterResults() {},
    });

    search.value = "Nothing here";
    await view.searchIfNoMatch();
    assert.equal(fetched.length, 1, "no library match: the search key asks YouTube");
    assert.deepEqual(elements.results.children, ["Found"]);

    view.reset();
    search.value = "First";
    libraryMatch = true;
    assert.equal(view.searchIfNoMatch(), null, "library matches: the search key only closes the keyboard");
    search.value = "https://youtu.be/abcdefghij1";
    await view.searchIfNoMatch();
    assert.equal(fetched.length, 1, "a link is previewed without a YouTube search");
    assert.equal(elements.downloadForm.hidden, false, "and its download form shows");

    view.reset();
    libraryMatch = false;
    available = false;
    search.value = "Offline term";
    assert.equal(view.searchIfNoMatch(), null, "without downloads nothing is asked");
    globalThis.fetch = realFetch;
});

test("songs downloading for the queue lead New this week until a chip narrows the feed", () => {
    const downloading = [{ entry_id: 7, title: "Arriving song" }];
    const rows = feedRows(feedSongs, { now, downloading });
    assert.equal(rows[0].id, "new");
    assert.deepEqual(rows[0].items[0], { downloading: true, entry_id: 7, title: "Arriving song" }, "the download comes first");
    assert.equal(rows[0].items.length, 1 + feedRows(feedSongs, { now })[0].items.length, "and the new songs follow");
    const old = feedSongs.map(song => ({ ...song, added: now - 30 * day }));
    assert.deepEqual(feedRows(old, { now, downloading })[0].items.map(item => item.title), ["Arriving song"],
        "a download alone still makes New this week");
    assert(!feedRows(feedSongs, { now, downloading, filter: { kind: "script", value: "han" } })
        .some(row => row.items.some(item => item.downloading)), "a chip leaves downloads out");
});

test("lyric candidates put the recordings closest to the video's length first and mark close ones", () => {
    const candidates = [
        { id: 1, duration_ms: 200_000 },
        { id: 2, duration_ms: 316_000 },
        { id: 3, duration_ms: 312_500 },
        { id: 4, duration_ms: 340_000 },
    ];
    assert.deepEqual(rankLyricCandidates(candidates, 315_000).map(({ id, matches }) => [id, matches]),
        [[2, true], [3, true], [4, false], [1, false]]);
    assert.deepEqual(rankLyricCandidates(candidates, null).map(({ id, matches }) => [id, matches]),
        [[1, false], [2, false], [3, false], [4, false]]);
    assert.equal(candidates[0].matches, undefined, "the input stays as it was");
});

test("a host hands a waiting song to another singer and removes a singer with their songs", () => {
    const initial = installSnapshot(snapshot(2, [first, second, third]));
    initial.state.singers = [{ client_id: 9, name: "Ean" }, { client_id: 4, name: "Singer 4" }];
    const handed = applyRevision(initial, batch(3, { type: "entry_singer_changed", entry_id: 2, singer_id: 4 }));
    assert.equal(handed.status, "applied");
    assert.deepEqual(handed.model.state.pending.map(entry => entry.singer_id), [9, 4, 4]);
    const removed = applyRevision(handed.model, batch(4,
        { type: "entry_removed", entry_id: 2 },
        { type: "entry_removed", entry_id: 3 },
        { type: "singer_removed", singer_id: 4 },
    ));
    assert.equal(removed.status, "applied");
    assert.deepEqual(removed.model.state.pending, [first]);
    assert.deepEqual(removed.model.state.singers, [{ client_id: 9, name: "Ean" }]);
    assert.equal(applyRevision(initial, batch(3, { type: "entry_singer_changed", entry_id: 8, singer_id: 4 })).status, "resync");
});

test("host singer choices put the host first and fall back to the host when a singer leaves", () => {
    const singers = [{ client_id: 7, name: "Mei" }, { client_id: 2, name: "Ean" }, { client_id: 5, name: "Singer 5" }];
    assert.deepEqual(singerChoices(singers, 2), [
        { id: 2, label: "Me (Ean)" },
        { id: 5, label: "Singer 5" },
        { id: 7, label: "Mei" },
    ]);
    assert.equal(queueTarget(7, singers, 2), 7);
    assert.equal(queueTarget(3, singers, 2), 2, "a singer who left falls back to the host");
    assert.equal(queueTarget(null, singers, 2), 2);
    assert.equal(waitingCount([first, second, third], 9), 2);
});

test("putting the key and tempo back takes the key first, one change at a time", () => {
    const tuning = { play_token: 3, semitones: -2, tempo_percent: 90, changing: false };
    assert.deepEqual(tuningResetStep(tuning), { type: "set_pitch", semitones: 0 });
    assert.equal(tuningResetStep({ ...tuning, changing: true }), null, "waits while a change is under way");
    assert.deepEqual(tuningResetStep({ ...tuning, semitones: 0 }), { type: "set_tempo", percent: 100 });
    assert.equal(tuningResetStep({ ...tuning, semitones: 0, tempo_percent: 100 }), null);
    assert.equal(tuningResetStep(null), null);
});

test("a downloaded song's video comes from its name, with or without a copy suffix", () => {
    assert.equal(songVideoId("Over You [abcdefghij0].mp4"), "abcdefghij0");
    assert.equal(songVideoId("folder/搁浅 [abc_ef-hij0 360p cc].mp4"), "abc_ef-hij0");
    assert.equal(songVideoId("Home Video.mp4"), null);
    assert.equal(songVideoId("Bracket [not an id].mp4"), null);
});

test("tap-to-sync rows add an intro, cue breaks and an end, and find the playing row", () => {
    const rows = lyricRows([
        { start_ms: 5000, end_ms: 7000, text: "One" },
        { start_ms: 12000, end_ms: 14000, text: "Two" },
        { start_ms: 14500, end_ms: null, text: "" },
        { start_ms: 20000, end_ms: null, text: "Three" },
    ]);
    assert.deepEqual(rows.map(row => [row.kind, row.start, row.end, row.line]), [
        ["intro", 0, 5000, null],
        ["line", 5000, 7000, 0],
        ["gap", 7000, 12000, null],
        ["line", 12000, 14000, 1],
        ["gap", 14500, 20000, null],
        ["line", 20000, 24000, 3],
        ["end", 24000, Infinity, null],
    ], "a long cue break and an LRC break are music rows, and only words are tappable");
    assert.equal(rowAt(rows, -800), 0, "before the first line the intro plays");
    assert.equal(rowAt(rows, 6000), 1);
    assert.equal(rowAt(rows, 9000), 2, "between cues the break plays");
    assert.equal(rowAt(rows, 30000), 6, "after the last line the end shows");
    assert.deepEqual(lyricRows([]), [], "no lines, no rows");
});

test("a tap mirrors the server's range check and the clock follows the tempo", () => {
    assert.equal(tapEstimate(44450, 42000, false), 2300, "a playing tap allows for reaction time");
    assert.equal(tapEstimate(12000, 10000, true), 2000, "a paused tap is exact");
    assert.equal(tapEstimate(70000, 50000, true), null, "more than 15 s is refused");
    assert.equal(tapEstimate(25020, 10000, true), 15020, "a tap that rounds onto the limit is kept");
    const base = { position: 10000, at: 1000, playing: true };
    assert.equal(clockPosition(base, 2000, 100), 11000);
    assert.equal(clockPosition(base, 2000, 80), 10800, "a slower tempo counts slower");
    assert.equal(clockPosition(base, 60000, 100), 15000, "the clock never runs far past a report");
    assert.equal(clockPosition({ ...base, playing: false }, 9000), 10000, "paused stays put");
});

test("lyric timing goes as far as the song is long", () => {
    assert.equal(lyricLimit(213000), 213000, "the song's length is the limit");
    assert.equal(lyricLimit(undefined), 15000, "an unknown length keeps 15 s");
    assert.equal(lyricLimit(0), 15000, "an empty length keeps 15 s");
    assert.equal(tapEstimate(90000, 10000, true, 213000), 80000, "a long intro gap is kept");
    assert.equal(tapEstimate(250000, 10000, true, 213000), null, "past the song's length is refused");
});

test("a different server build after a reconnect offers a reload", () => {
    const updates = [];
    const builds = [];
    const { sockets, scheduled } = testClient("saved", {
        onUpdated: build => updates.push(build),
        onBuild: build => builds.push(build),
    });
    sockets[0].open();
    sockets[0].receive({ ...welcome(), build: "0.1.0+87 · 15f4519" });
    sockets[0].receive(snapshot(3));
    sockets[0].close();
    scheduled.shift()();
    sockets[1].open();
    sockets[1].receive({ ...welcome(), build: "0.1.0+87 · 15f4519" });
    assert.deepEqual(updates, [], "the same build reconnects quietly");
    sockets[1].receive(snapshot(3));
    sockets[1].close();
    scheduled.shift()();
    sockets[2].open();
    sockets[2].receive({ ...welcome(), build: "0.1.0+90 · 2b7e0c1" });
    assert.deepEqual(updates, ["0.1.0+90 · 2b7e0c1"], "a newer server is noticed");
    assert.deepEqual(builds.at(-1), "0.1.0+90 · 2b7e0c1");
});

test("the night's goodbye stops reconnecting until asked to try again", () => {
    const ended = [];
    const { client, sockets, scheduled, statuses } = testClient("saved", { onEnded: night => ended.push(night) });
    sockets[0].open();
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(3));
    sockets[0].receive({ type: "session_ended", protocol_version: 1, songs: 23, singers: 5, minutes: 161, your_songs: 4 });
    assert.deepEqual(ended, [{ songs: 23, singers: 5, minutes: 161, yourSongs: 4 }]);
    assert.equal(statuses.at(-1), "Ended");
    assert.equal(scheduled.length, 0, "no reconnect after the goodbye");
    client.retry();
    assert.equal(sockets.length, 2, "trying again opens a new socket");
    assert.equal(statuses.at(-1), "Connecting");
});

test("a server that stops answering for about a minute is reported as gone", () => {
    let lost = 0;
    const { client, sockets, scheduled, statuses } = testClient("saved", { onLost: () => { lost += 1; } });
    sockets[0].open();
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(3));
    for (let attempt = 0; attempt < 15; attempt += 1) {
        sockets.at(-1).close();
        scheduled.shift()();
    }
    assert.equal(lost, 0, "still retrying");
    sockets.at(-1).close();
    assert.equal(lost, 1, "reported once");
    assert.equal(scheduled.length, 0, "and no more retries");
    assert.equal(statuses.at(-1), "Ended");
    client.retry();
    sockets.at(-1).open();
    sockets.at(-1).receive(welcome());
    sockets.at(-1).receive(snapshot(3));
    assert.equal(statuses.at(-1), "Live", "Try again reconnects");
});

const aboutFacts = {
    version: "0.1.0+87", commit: "15f4519", built: "2026-12-31",
    instrumentals: "karaoke-demucs (htdemucs_8726e21a_torch28_cu126_v1)", downloader: "yt-dlp 2026.12.12",
    title_parser: null, started_at: 1_767_150_000,
};
const roomView = {
    playback: { type: "playing", entry: first }, volume: 100, pending: [second, third],
    singers: [{ client_id: 9, name: "Renée" }, { client_id: 4, name: "Ah Wai" }],
};

test("About names the build and the host's setup, leaving out what is missing", () => {
    assert.equal(buildLine(aboutFacts), "0.1.0+87 · 15f4519 · built 2026-12-31");
    assert.equal(buildLine({ version: "dev", commit: null, built: null }), "dev · commit unknown");
    const nowMs = (1_767_150_000 + 2 * 3600 + 14 * 60 + 5) * 1000;
    assert.deepEqual(setupRows({ about: aboutFacts, view: roomView, nowMs }), [
        ["Instrumentals", "karaoke-demucs (htdemucs_8726e21a_torch28_cu126_v1)"],
        ["Downloader", "yt-dlp 2026.12.12"],
        ["TV", "Playing"],
        ["Session", "Up 2 h 14 min"],
        ["Singers", "2"],
        ["In the queue", "2"],
    ]);
    assert.equal(duration(0), "under a minute");
    assert.equal(duration(45), "45 min");
    assert.equal(duration(120), "2 h");
});

test("copied details describe the setup without names or tokens", () => {
    const nowMs = (1_767_150_000 + 60) * 1000;
    const text = detailsText({
        about: aboutFacts, view: roomView, role: "host", pageBuild: "0.1.0+80 · 1a2b3c4",
        serverBuild: "0.1.0+87 · 15f4519", screen: "390x844", nowMs,
    });
    const lines = text.split("\n");
    assert.equal(lines[0], "Karustoke 0.1.0+87 (15f4519, built 2026-12-31)");
    assert(lines.includes("TV: Playing"));
    assert(lines.includes("This phone: host page, older page (0.1.0+80 · 1a2b3c4), reload to update, 390x844"));
    assert.match(lines.at(-1), /^At: \d{4}-\d{2}-\d{2} \d{2}:\d{2} \(UTC[+-]\d+(:\d{2})?\)$/);
    assert(!text.includes("Renée") && !text.includes("Ah Wai"), "no singer names");
    const same = detailsText({ about: null, view: null, role: "guest", pageBuild: "a", serverBuild: "a", nowMs });
    assert.equal(same.split("\n")[0], "Karustoke a");
    assert(same.includes("This phone: guest page, same build"));
    assert.equal(stripParts({ serverBuild: "0.1.0+87 · 15f4519", view: roomView, nowMs }).tv, "TV playing");
});

test("the goodbye counts the night", () => {
    assert.deepEqual(nightStats({ songs: 23, singers: 5, minutes: 161, yourSongs: 4 }),
        [["23", "songs"], ["5", "singers"], ["2:41", "hours"]]);
    assert.deepEqual(nightStats({ songs: 1, singers: 1, minutes: 45, yourSongs: 0 }),
        [["1", "song"], ["1", "singer"], ["45", "minutes"]]);
});

test("an empty lyrics search offers each word that was on as a search of its own", () => {
    const parts = lyricQueryParts("Daughtry - Over You (Official Video)");
    assert.deepEqual(lyricRetryChoices(parts), [{ index: 0, text: "Daughtry" }, { index: 1, text: "Over You" }]);
    assert.deepEqual(lyricRetryChoices(lyricQueryParts("First")), []);
    const many = [1, 2, 3, 4].map(n => ({ text: `W${n}`, on: true }));
    assert.equal(lyricRetryChoices(many).length, 3);
});

test("a phone remembers its singer name and picture for the next night", () => {
    const store = new Map();
    const storage = { getItem: key => store.get(key) ?? null, setItem: (key, value) => store.set(key, value) };
    assert.equal(rememberedSinger(storage), null, "nothing remembered yet");
    rememberSinger(storage, { picture: 2 });
    assert.equal(rememberedSinger(storage), null, "a picture alone is not a name to rejoin with");
    rememberSinger(storage, { name: "Mei" });
    rememberSinger(storage, { picture: 3 });
    assert.deepEqual(rememberedSinger(storage), { name: "Mei", picture: 3 });
    store.set(NAME_KEY, JSON.stringify({ name: " ", picture: 9 }));
    assert.equal(rememberedSinger(storage), null, "a blank name is ignored");
    store.set(NAME_KEY, "{not json");
    assert.equal(rememberedSinger(storage), null);
    const broken = { getItem() { throw new Error("off"); }, setItem() { throw new Error("off"); } };
    assert.equal(rememberedSinger(broken), null);
    rememberSinger(broken, { name: "Mei" });
});

test("names: default names, saving only changes, and shared names", () => {
    assert(defaultName("Singer 4", 4));
    assert(!defaultName("Singer 4", 5));
    assert(!savableName("  ", ""));
    assert(!savableName("Mei", "Mei"), "an unchanged name has nothing to save");
    assert(savableName("Mei L", "Mei"));
    const singers = [{ client_id: 1, name: "Ean" }, { client_id: 2, name: "Mei " }];
    assert.equal(sameName(singers, 3, " mei")?.client_id, 2, "case and outer spaces do not matter");
    assert.equal(sameName(singers, 2, "Mei"), null, "your own name is not a clash");
    assert.equal(sameName(singers, 3, "Mei L"), null);
    assert.equal(sameName(singers, 3, " "), null);
});

test("the host's wording wins over the built-in line, and a bad line keeps the built-in one", async () => {
    const { createTranslator } = await import("./localization.mjs");
    const lines = {
        en: { "Queue": "Line up", "Add {title}": "Put {title} on", "Remove {name}": "Kick {nmae}", "Setup": " " },
        "zh-CN": { "Queue": "排队" },
    };
    const english = createTranslator("en", lines);
    assert.equal(english("Queue"), "Line up");
    assert.equal(english("Add {title}", { title: "Café" }), "Put Café on");
    assert.equal(english("Remove {name}", { name: "Bo" }), "Remove Bo", "a slot the call does not fill");
    assert.equal(english("Setup"), "Setup", "an empty line");
    const chinese = createTranslator("zh-CN", lines);
    assert.equal(chinese("Queue"), "排队");
    assert.equal(chinese("Setup"), "设置信息", "English lines do not change Chinese phones");
    assert.equal(createTranslator("en")("Queue"), "Queue", "no file changes nothing");
});

test("the Setup screen names lines that match nothing or use a slot the app does not fill", async () => {
    const { wordingChecks } = await import("./localization.mjs");
    const { wordingNotes } = await import("./about.mjs");
    const lines = { en: { "Queue": "Line", "Qeueu": "typo", "Remove {name}": "Kick {nmae}", "Keep going": "One more" } };
    assert.deepEqual(wordingChecks(lines, ["Keep going"]), { changed: 4, unmatched: ["Qeueu"], badSlots: ["Remove {name}"] });
    const t = (line, values = {}) => line.replace(/\{(\w+)\}/g, (match, key) => values[key] ?? match);
    const { changed, notes } = wordingNotes(t, { lines, tv: ["Keep going"], problems: ["[fr] was skipped."] });
    assert.equal(changed, 4);
    assert.deepEqual(notes, [
        "[fr] was skipped.",
        "\"Qeueu\" matches no line in this build, so it is skipped.",
        "\"Remove {name}\" uses a slot Karustoke doesn't fill, so it keeps its built-in text.",
    ]);
    assert.deepEqual(setupRows({ about: null, view: null, nowMs: 0, wording: { changed, notes } }), [["Wording", "Your file needs a look"]]);
    assert.deepEqual(setupRows({ about: null, view: null, nowMs: 0, wording: { changed: 2, notes: [] } }), [["Wording", "From your file"]]);
    assert.deepEqual(setupRows({ about: null, view: null, nowMs: 0, wording: { changed: 0, notes: [] } }), []);
});

test("the offered wording file lists every line once, commented, with the host's own lines on", async () => {
    const { tomlString, wordingFile } = await import("./localization.mjs");
    const { WORDING } = await import("./wording.mjs");
    assert.equal(tomlString("say \"hi\"\\\n\tnow\u0001"), "\"say \\\"hi\\\"\\\\\\n\\tnow\\u0001\"");
    const text = wordingFile({ en: { "Queue": "Line up", "Gone line": "old" } }, WORDING.tv);
    const lines = text.split("\n");
    assert(lines.includes("[en]") && lines.includes("[zh-CN]"));
    assert(lines.includes("\"Queue\" = \"Line up\""), "the host's line is on");
    assert(lines.includes("# \"Setup\" = \"Setup\""), "other lines are commented");
    assert(lines.includes("# \"Setup\" = \"设置信息\""), "Chinese shows the built-in Chinese");
    assert(lines.includes("\"Gone line\" = \"old\""), "a stray line is kept");
    assert(lines.includes("# \"Phones show a goodbye and the TV goes\\nback to the desktop.\" = \"Phones show a goodbye and the TV goes\\nback to the desktop.\""));
    const english = lines.slice(lines.indexOf("[en]"), lines.indexOf("[zh-CN]"));
    const keys = english.filter(line => line.startsWith("# \"") || line.startsWith("\"")).map(line => line.replace(/^# /, "").split("\" = \"")[0]);
    assert.equal(new Set(keys).size, keys.length, "no line twice in a section");
    for (const line of WORDING.tv) assert(keys.includes(tomlString(line).slice(0, -1)), `TV line ${line}`);
});

test("the host PIN sheet takes 4 to 12 digits and explains each server answer", () => {
    for (const ready of ["0000", "2580", "123456789012"]) assert(pinReady(ready), `${ready} can be sent`);
    for (const waiting of ["", "123", "12a4", "1234567890123", " 1234"]) assert(!pinReady(waiting), `${waiting} cannot be sent`);
    const t = (line, values = {}) => line.replace(/\{(\w+)\}/g, (match, key) => values[key] ?? match);
    assert.deepEqual(pinOutcome({ access: "open" }, t), { ask: false, note: "" });
    assert.deepEqual(pinOutcome({ access: "pin_needed" }, t), { ask: true, note: "" });
    assert.deepEqual(pinOutcome({ access: "wrong_pin" }, t), { ask: true, note: "That PIN isn’t right. Try again." });
    assert.deepEqual(pinOutcome({ access: "paused", retry_after_secs: 42 }, t),
        { ask: true, note: "Too many wrong tries. Try again in 42 seconds." });
    assert.deepEqual(pinOutcome(null, t), { ask: false, note: "" }, "a failed request leaves the decision to the Host page");
});

test("with no PIN set, Show Host controls goes straight to the Host page", async () => {
    const calls = [];
    let opened = 0;
    const hostPin = createHostPin({
        t: line => line,
        headers: () => ({ Authorization: "Bearer abc" }),
        go: () => { opened += 1; },
        request: async (path, init) => {
            calls.push({ path, init });
            return { ok: true, json: async () => ({ access: "open" }) };
        },
    });
    await hostPin.open();
    assert.equal(opened, 1, "the Host page opens");
    assert.equal(calls.length, 1, "one question to the server");
    assert.equal(calls[0].path, "/host/access");
    assert.equal(calls[0].init.method, "POST");
    assert.equal(calls[0].init.headers.Authorization, "Bearer abc", "the participant token goes with it");
    assert.equal(calls[0].init.body, "{}", "no PIN is sent when none was typed");
});
