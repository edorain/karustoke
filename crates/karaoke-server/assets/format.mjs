// Pure formatting helpers shared by the phone page.

export function formatPosition(milliseconds) {
    if (!Number.isFinite(milliseconds) || milliseconds < 0) return "";
    const seconds = Math.floor(milliseconds / 1000);
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export function describeOffset(offset, t) {
    if (offset === 0) return t("0 ms");
    const size = Math.abs(offset);
    const amount = size % 1000 === 0 ? t("{seconds} s", { seconds: size / 1000 }) : t("{offset} ms", { offset: size });
    return offset < 0 ? t("{amount} earlier", { amount }) : t("{amount} later", { amount });
}

export function downloadVideoId(url) {
    try {
        const link = new URL(url.trim());
        const id = link.hostname === "youtu.be" ? link.pathname.slice(1)
            : ["youtube.com", "www.youtube.com", "m.youtube.com"].includes(link.hostname)
                ? link.searchParams.get("v")
                : null;
        return /^[\w-]{11}$/.test(id ?? "") ? id : "";
    } catch {
        return "";
    }
}

// A song's instrumental status as phones show it. The server lists only songs with a status of
// their own; the rest wait for the worker. While the cache is full the library sweep stops, so a
// song that is neither playing nor queued gets its instrumental only once it is queued.
export function instrumentalStatus(statuses, song, cacheFull, queued = false) {
    return statuses.get(song) ?? (cacheFull && !queued ? "when_queued" : "waiting");
}

// Instrumental work still to do for the queue: non-zero counts of preparing, waiting, songs
// with no room in the cache and failed songs, in that order. Ready songs need nothing, so an
// all-ready queue gives an empty list.
export function separatorCounts(statuses) {
    const counts = { preparing: 0, waiting: 0, no_room: 0, failed: 0 };
    for (const status of statuses) {
        if (status in counts) counts[status] += 1;
    }
    return Object.entries(counts)
        .filter(([, count]) => count > 0)
        .map(([status, count]) => ({ status, count }));
}

// The Original and Instrumental switch (VOC04). Instrumental can be tapped while it is still being
// made: that makes it the room's choice, the switch shows it armed, and the session switches by
// itself once it is ready. Both sides stay in place, disabled, while nothing can change (LAY00).
export function audioSwitch({ connected, loaded, selection, status }) {
    const blocked = !connected || !loaded || !selection || selection.switching;
    const mode = selection?.mode ?? "original";
    const making = status === "waiting" || status === "preparing";
    const armed = Boolean(loaded && selection && making && mode === "original" && selection.preference === "instrumental");
    return {
        originalDisabled: Boolean(blocked),
        originalPressed: mode === "original",
        instrumentalDisabled: Boolean(blocked) || !status || ["failed", "no_room", "when_queued"].includes(status),
        instrumentalPressed: mode === "instrumental",
        armed,
        note: armed ? "armed" : making || status === "failed" || status === "no_room" ? status : "",
    };
}

// Whether the session moved to Instrumental by itself: the same song, which the room was waiting
// to hear as Instrumental, now plays it.
export function autoSwitched(before, after) {
    return Boolean(before && after && before.play_token === after.play_token && before.mode === "original" &&
        before.preference === "instrumental" && after.mode === "instrumental");
}

// Host download jobs with no queue row left to show them: library-only requests, and queued
// downloads whose rows were all removed.
export function unqueuedJobs(jobs, pendingEntryIds) {
    const queued = new Set(pendingEntryIds);
    return jobs.filter(job => !(job.entries ?? []).some(entry => queued.has(entry)));
}

// The job a downloading queue entry waits for, if the host list names one.
export function jobForEntry(jobs, entryId) {
    return jobs.find(job => (job.entries ?? []).includes(entryId)) ?? null;
}

// Splits a video title into the words a lyrics search can use: artist, song and the video's own tags.
// Song and artist start on and tags start off. The singer can turn any part on or off, so a wrong
// guess costs a tap and nothing is lost.
const brackets = { "(": ")", "[": "]", "（": "）", "【": "】", "〔": "〕", "《": "》", "「": "」", "『": "』" };
// These quote a song's name in Chinese and Japanese titles rather than tagging the video.
const songBrackets = new Set(["《", "「", "『"]);
// These hold either the song's name or a tag such as 动态歌词, so their words start on unless they look like a tag.
const nameOrTagBrackets = new Set(["【", "〔"]);
const tagWords = new Set(["official", "music", "video", "videos", "lyric", "lyrics", "audio", "hd", "hq", "uhd", "mv", "m", "v",
    "visualizer", "visualiser", "karaoke", "with", "full", "remaster", "remastered", "explicit", "clean", "new", "pinyin", "sub",
    "subs", "subtitles", "subtitled", "eng", "english"]);
const tagCharacters = /动态|動態|歌词|歌詞|官方|完整|高清|高音质|高音質|字幕|中文|拼音|无损|無損|伴奏|纯享|純享|版/g;
const featuring = /^(?:ft|feat|featuring|prod)\.?(?:\s|$)/i;
const cjk = "[\\p{Script=Han}\\p{Script=Hiragana}\\p{Script=Katakana}\\p{Script=Hangul}]";
// Chinese, Japanese or Korean words and Latin words become separate parts, with or without a space
// between them, so "傷痕 Scar" offers 傷痕 and Scar on their own.
const scriptBreak = new RegExp(`(?<=${cjk})\\s*(?=\\p{Script=Latin})|(?<=\\p{Script=Latin})\\s*(?=${cjk})|(?<=${cjk})\\s+|\\s+(?=${cjk})`, "u");

function isTag(text) {
    if (featuring.test(text)) return true;
    const words = text.toLowerCase().replace(tagCharacters, " ").split(/[\s/\-_.,:·]+/).filter(Boolean);
    return words.every(word => tagWords.has(word) || /^\d{3,4}p$/.test(word) || /^\d+k$/.test(word) || /^(?:19|20)\d\d$/.test(word));
}

function plainParts(text) {
    const parts = [];
    for (const segment of text.split(/\s+[-–—~]\s+|\s*[|｜]\s*/)) {
        const feat = segment.search(/\s(?:ft|feat|featuring|prod)\.?\s/i);
        const head = feat < 0 ? segment : segment.slice(0, feat);
        for (const word of head.split(scriptBreak)) parts.push({ text: word, on: !isTag(word) });
        if (feat >= 0) parts.push({ text: segment.slice(feat), on: false });
    }
    return parts;
}

export function lyricQueryParts(title) {
    const raw = [];
    let plain = "";
    const characters = Array.from(title ?? "");
    for (let index = 0; index < characters.length; index += 1) {
        const opener = characters[index];
        const close = Object.hasOwn(brackets, opener) ? characters.indexOf(brackets[opener], index + 1) : -1;
        if (close < 0) {
            plain += opener;
            continue;
        }
        raw.push(...plainParts(plain));
        plain = "";
        for (const word of characters.slice(index + 1, close).join("").split(scriptBreak)) {
            raw.push({ text: word, on: songBrackets.has(opener) || (nameOrTagBrackets.has(opener) && !isTag(word)) });
        }
        index = close;
    }
    raw.push(...plainParts(plain));
    const seen = new Set();
    const parts = [];
    for (const part of raw) {
        const text = part.text.replace(/^[\s"'“”‘’:：,，.]+|[\s"'“”‘’:：,，]+$/gu, "");
        const key = text.toLowerCase();
        if (!text || seen.has(key)) continue;
        seen.add(key);
        parts.push({ text, on: part.on });
    }
    if (!parts.some(part => part.on)) for (const part of parts) part.on = true;
    return parts;
}

export function lyricQueryText(parts) {
    return Array.from(parts.filter(part => part.on).map(part => part.text).join(" ")).slice(0, 128).join("").trim();
}

// Lyric recordings, closest to the video's length first, each marked when within 3 seconds of it.
export function rankLyricCandidates(candidates, videoMs) {
    const gap = candidate => videoMs ? Math.abs(candidate.duration_ms - videoMs) : 0;
    return candidates
        .map((candidate, index) => ({ ...candidate, matches: Boolean(videoMs) && gap(candidate) <= 3000, index }))
        .sort((a, b) => gap(a) - gap(b) || a.index - b.index)
        .map(({ index, ...candidate }) => candidate);
}

// The next step of putting the key and tempo back: the key first, then the tempo, one
// change at a time because the server takes one tuning change at once.
export function tuningResetStep(tuning) {
    if (!tuning || tuning.changing) return null;
    if (tuning.semitones !== 0) return { type: "set_pitch", semitones: 0 };
    if (tuning.tempo_percent !== 100) return { type: "set_tempo", percent: 100 };
    return null;
}

// The YouTube video a downloaded song came from, read from its "Title [id].mp4" name.
export function songVideoId(songId) {
    return /\[([A-Za-z0-9_-]{11})(?: [^\]]*)?\]\.mp4$/i.exec(songId)?.[1] ?? null;
}

// A file size for people: megabytes below one gigabyte, otherwise gigabytes with one decimal
// (1 GB = 1,000,000,000 bytes, as KARAOKE_LIBRARY_LIMIT_GB counts them).
export function formatSize(bytes) {
    if (bytes < 1e9) return `${Math.max(1, Math.round(bytes / 1e6))} MB`;
    return `${(bytes / 1e9).toFixed(1)} GB`;
}

// The songs the host is offered while the library is over its size limit: the least sung ones
// the server listed, leaving out songs that are playing or queued, until deleting them would
// bring the library back under. Null when the library is within the limit.
export function spareSongs(space, queued) {
    if (!space || space.used_bytes <= space.limit_bytes) return null;
    const songs = [];
    let used = space.used_bytes;
    for (const song of space.songs) {
        if (used <= space.limit_bytes) break;
        if (queued.has(song.song_id)) continue;
        songs.push(song);
        used -= song.size_bytes;
    }
    return songs;
}

// When a lyrics search finds nothing, one-tap searches for each word that was on, alone (at most three).
export function lyricRetryChoices(parts) {
    const on = parts.flatMap((part, index) => part.on ? [index] : []);
    return on.length < 2 ? [] : on.slice(0, 3).map(index => ({ index, text: parts[index].text }));
}
