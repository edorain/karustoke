import { createSessionClient } from "./session.mjs";
import { createAbout } from "./about.mjs";
import { initializeLocalization } from "./localization.mjs";
import { createToast } from "./toast.mjs";
import { createQueueDrag } from "./queue-drag.mjs";
import { buildNormalizationRows } from "./normalization-controls.mjs";
import { createLyricStyleControl } from "./lyric-style.mjs";
import { createLyricSync, lyricLimit } from "./lyric-sync.mjs";
import { SETTINGS } from "./settings.mjs";
import { audioSwitch, autoSwitched, describeOffset, downloadVideoId, formatPosition, formatSize, instrumentalStatus, jobForEntry, lyricQueryParts, lyricQueryText, lyricRetryChoices, rankLyricCandidates, separatorCounts, songVideoId, spareSongs, tuningResetStep, unqueuedJobs } from "./format.mjs";
import { createYoutube, youtubeLink } from "./youtube.mjs";
import { compactViews, createFeed, songArtist, songTitle, sungDate } from "./feed.mjs";
import { barCount, resamplePeaks } from "./waveform.mjs";
import { buildConfirmSheet } from "./sheets.mjs";
import { createHostPin } from "./host-pin.mjs";
import { buildNameSheets, buildSingerDialogs, defaultName, fillSelect, forgetSinger, queueTarget, rememberSinger, rememberedSinger, renderSingerRows, sameName, sameNameText, savableName, singerChoices, waitingCount } from "./singers.mjs";
import { createPill, flashAdded, leave, motionAllowed, removedEntries, ring, roll, rollDirection, slideIn } from "./motion.mjs";

const t = initializeLocalization();

const pick = id => document.getElementById(id);
const connection = pick("connection");
const playerLabel = pick("now-playing-label");
const currentTitle = pick("current-title");
const currentSinger = pick("current-singer");
const idleNotes = document.querySelectorAll("[data-idle]");
const playbackGroup = pick("playback-group");
const loopGroup = pick("loop-group");
const tuningGroup = pick("tuning-group");
const lyricTrackGroup = pick("lyric-track-group");
const lyricTrackHead = pick("lyric-track-head");
const lyricTimingGroup = pick("lyric-timing-group");
const videoTimingGroup = pick("video-timing-group");
const lineTicket = pick("line-ticket");
const time = pick("time");
const seek = pick("seek");
const seekDuration = pick("seek-duration");
const seekBack = pick("seek-back");
const seekForward = pick("seek-forward");
const sound = pick("sound");
const region = pick("region");
const wave = pick("wave");
const seekBubble = pick("seek-bubble");
const loopButton = pick("loop");
const loopBounds = pick("bounds");
const loopStart = pick("loop-start");
const loopEnd = pick("loop-end");
const loopStartTime = pick("loop-start-time");
const loopEndTime = pick("loop-end-time");
const pitchValue = pick("pitch");
const tempoValue = pick("tempo");
const pitchDown = pick("pitch-down");
const pitchUp = pick("pitch-up");
const tuningReset = pick("tuning-reset");
const tempoDown = pick("tempo-down");
const tempoUp = pick("tempo-up");
const normalizationControl = pick("normalization-control");
const normalizationToggle = pick("normalization");
const normalizationStatus = pick("normalization-status");
const subtitleSelect = pick("subtitles");
const subtitleEmpty = pick("subtitle-empty");
const openFindLyrics = pick("open-find-lyrics");
const findLyricsEmpty = pick("find-lyrics-empty");
const lyricsDialog = pick("lyrics-dialog");
const lyricQuery = pick("lyric-query");
const lyricPartsControl = pick("lyric-parts-control");
const lyricPartList = pick("lyric-parts");
const lyricQueryEdited = pick("lyric-query-edited");
const lyricPartsReset = pick("lyric-parts-reset");
const findLyrics = pick("find-lyrics");
const lyricSearchStatus = pick("lyric-search-status");
const lyricCandidateControl = pick("lyric-candidate-control");
const lyricCandidates = pick("lyric-candidates");
const chooseLyrics = pick("choose-lyrics");
const lyricSearchForm = pick("lyric-search-form");
const lyricSearchSummary = pick("lyric-search-summary");
const lyricSearched = pick("lyric-searched");
const lyricSearchEdit = pick("lyric-search-edit");
const lyricRetry = pick("lyric-retry");
const lyricOffset = pick("lyric-offset");
const lyricSteps = [["lyric-earlier-second", -1000], ["lyric-earlier", -50], ["lyric-later", 50], ["lyric-later-second", 1000]]
    .map(([id, step]) => [pick(id), step]);
const lyricReset = pick("lyric-reset");
const videoOffset = pick("video-offset");
const videoEarlier = pick("video-earlier");
const videoLater = pick("video-later");
const videoReset = pick("video-reset");
const pause = pick("pause");
const pauseIcon = pause.querySelector("use");
const restart = pick("restart");
const skip = pick("skip");
const volume = pick("volume");
const volumeValue = pick("volume-value");
const rescan = pick("rescan");
const sessionSheet = pick("session-sheet");
const profileButton = pick("profile");
const profileRole = pick("profile-role");
const nameForm = pick("name-form");
const nameField = pick("singer-name");
const saveName = pick("save-name");
const profileName = pick("profile-name");
const profilePicture = pick("profile-picture");
const joinQr = pick("join-qr");
const profileAvatar = pick("profile-avatar");
const currentAvatar = pick("current-avatar");
const pictureChoices = document.querySelectorAll(".picture-choice");
const notice = pick("notice");
const noticeText = pick("notice-text");
const noticeAction = pick("notice-action");
const noticeClose = pick("notice-close");
const songTitles = new Map();
let skippedTitle = "";
const queueRows = pick("queue-entries");
const queueCount = pick("queue-count");
const queueEmpty = pick("queue-empty");
const entryDialog = pick("entry-dialog");
const entryTitle = pick("entry-title");
const entryUp = pick("entry-up");
const entryDown = pick("entry-down");
const entryRemove = pick("entry-remove");
const entryCancelDownload = pick("entry-cancel-download");
const clearQueue = pick("clear-queue");
const clearQueueDialog = pick("clear-queue-dialog");
const search = pick("search");
const searchClear = pick("search-clear");
const librarySort = pick("library-sort");
const libraryFolder = pick("library-folder");
const libraryCount = pick("library-count");
const librarySummary = pick("library-summary");
const songs = pick("songs");
const deleteSongDialog = pick("delete-song-dialog");
const deleteSongTarget = pick("delete-song-target");
const renameSongDialog = pick("rename-song-dialog");
const singersSection = pick("singers");
const streakCounter = pick("streak-counter");
const singersAlone = pick("singers-alone");
const singerList = pick("singer-list");
const queueFor = pick("queue-for");
const queueForSinger = pick("queue-for-singer");
const entrySingerControl = pick("entry-singer-control");
const entrySinger = pick("entry-singer");
const singerDialogs = buildSingerDialogs(t);
const redownloadSheet = buildConfirmSheet("redownload-dialog", t, t("Download again"));
const renameSingerDialog = singerDialogs.rename;
const renameSingerName = singerDialogs.field;
const removeSingerDialog = singerDialogs.remove;
const removeSingerDescription = singerDialogs.description;
const nameSheets = buildNameSheets(t);
const namePrompt = nameSheets.welcome;
const addSinger = nameSheets.add;
// The quiet line under Your session's name field when someone here already has that name.
const nameSame = document.createElement("small");
nameSame.id = "singer-name-same";
nameSame.className = "hint same-name";
nameSame.setAttribute("role", "status");
nameSame.hidden = true;
nameForm.querySelector(".pair").after(nameSame);
// The fix for a room with no one else in it, and for guests who have no phone at all.
const addPhoneless = document.createElement("button");
addPhoneless.id = "add-phoneless";
addPhoneless.type = "button";
addPhoneless.className = "wide soft";
addPhoneless.textContent = t("Add someone without a phone");
singerList.after(addPhoneless);
const NEW_SINGER = "new";
// The host's Rename waits for a change too, with the same shared-name line.
const saveSingerName = pick("save-singer-name");
const renameSame = document.createElement("small");
renameSame.id = "rename-singer-same";
renameSame.className = "hint same-name";
renameSame.setAttribute("role", "status");
renameSame.hidden = true;
renameSingerName.after(renameSame);
// A guest can leave tonight and have this phone forget their name.
const leaveSession = document.createElement("button");
leaveSession.id = "leave-session";
leaveSession.type = "button";
leaveSession.className = "wide soft";
leaveSession.textContent = t("Leave and forget me");
sessionSheet.querySelector(".language-choice").before(leaveSession);
const leaveSheet = buildConfirmSheet("leave-dialog", t, t("Leave and forget me"));
leaveSheet.heading.textContent = t("Leave tonight?");
leaveSheet.text.textContent = t("Your waiting songs come out of the queue, and this phone forgets your name. You can join again from the QR on the TV.");
// What the phone remembered before a leave, put back if the server says no.
let leavingMemory = null;
const songDetailsDialog = pick("song-details-dialog");
const songDetailsTitle = pick("song-details-title");
const songDetailsArtist = pick("song-details-artist");
const refreshSongDetails = pick("refresh-song-details");
// Built here rather than in the page, which keeps the page small.
function built(tag, attributes, text = "") {
    const element = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
    element.textContent = text;
    return element;
}
const reparseSongTitle = built("button", { id: "reparse-song-title", type: "button", class: "soft", hidden: "" }, t("Ask the AI again"));
refreshSongDetails.after(reparseSongTitle);
const titleParserPanel = built("div", { id: "title-parser", class: "title-parser", "data-host": "", hidden: "" });
const titleParserStatus = built("p", { id: "title-parser-status", class: "hint", role: "status" });
const titleParserPause = built("button", { id: "title-parser-pause", type: "button", class: "soft", disabled: "" }, t("Pause AI titles"));
titleParserPanel.append(titleParserStatus, titleParserPause);
pick("library-summary").after(titleParserPanel);
// Where the local title parser stands, once the host turned it on.
let titleParser = null;
const renameSongTitle = pick("rename-song-title");
const libraryStatus = pick("library-status");
const instrumentalAvailability = pick("instrumental-availability");
const instrumentalSpace = pick("instrumental-space");
const librarySpaceSection = pick("library-space");
const librarySpaceSummary = pick("library-space-summary");
const librarySpaceSongs = pick("library-space-songs");
const queueSeparator = pick("queue-separator");
const currentInstrumental = pick("current-instrumental");
const originalAudio = pick("audio-original");
const instrumentalAudio = pick("audio-instrumental");
const audioBand = pick("audio-band");
const instrumentalAudioStatus = pick("audio-instrumental-status");
const instrumentalShortLabels = {
    waiting: t("Waiting"),
    preparing: t("Preparing"),
    failed: t("Couldn’t prepare"),
    no_room: t("No room"),
    armed: t("Switches when ready"),
};
const instrumentalLabels = {
    waiting: t("Waiting to prepare"),
    preparing: t("Preparing instrumental"),
    ready: t("Instrumental ready"),
    failed: t("Couldn’t prepare instrumental"),
    no_room: t("No room for instrumental"),
    when_queued: t("Instrumental made when queued"),
};
const more = pick("load-more");
const youtube = pick("youtube");
const youtubeHeading = pick("youtube-heading");
const youtubeTerm = pick("youtube-term");
const youtubeAvailability = pick("youtube-availability");
const youtubeSearch = pick("youtube-search");
const youtubeStatus = pick("youtube-status");
const youtubeResults = pick("youtube-results");
const downloadQuality = pick("download-quality");
const downloadCaptions = pick("download-captions");
const downloadQualityNames = { best: t("Best available"), up_to_720p: t("Up to 720p"), up_to_360p: t("Up to 360p") };
const downloadForm = pick("download-form");
const downloadSubmit = pick("download-submit");
const downloadDetails = pick("download-details");
const downloadDescription = pick("download-description");
const retryDownload = pick("retry-download");
const downloadJobs = pick("download-jobs");
const librarySkeleton = pick("library-skeleton");
// UI08: the coral pill behind Original or Instrumental slides to the room's choice.
const audioPill = createPill(pick("audio-selection"), () => pick("audio-selection").querySelector("button[aria-pressed=true]"));
// Queue rows that were downloading at the last render, so a finished download can show its line filling.
let downloadingEntries = new Set();
// The Instrumental note last shown for the current song, so the moment it becomes ready is visible.
let audioNote = null;
let skeletonTimer = null;
const downloadMessages = {
    pending: t("Download queued."),
    running: t("Downloading…"),
    succeeded: t("Download added to the song library."),
    failed: t("Download failed."),
    cancelled: t("Download cancelled by the host."),
    timed_out: t("Download timed out. Try again."),
    blocked: t("YouTube is blocking downloads from this server for now. Try again later."),
};
const downloadIssues = new Set(["failed", "timed_out", "cancelled", "blocked"]);
const downloadRejectionMessages = {
    download_queue_full: t("The download queue is full. Try again in a moment."),
    busy: t("The server is busy. Try again shortly."),
    download_client_busy: t("Wait for your current download to finish."),
    download_unavailable: t("Downloads are unavailable on this host."),
    invalid_command: t("Enter a valid YouTube video link."),
};
pick("foreground-handle").dataset.closeLabel = t("Return to Songs and Queue");

let live = false;
let view = null;
let member = null;
let revision = null;
let nextOffset = null;
let libraryRevision = null;
let instrumentals = null;
// The server said preparation stopped because the instrumental cache is full.
let instrumentalCacheFull = false;
// The host's latest library size against KARAOKE_LIBRARY_LIMIT_GB, with the least-sung songs.
let librarySpace = null;
const librarySongs = new Map();
let feedFilter = () => true;
const feed = createFeed({
    t,
    root: pick("feed"),
    page: pick("feed-page"),
    coverHeaders: () => session.authorizationHeaders(),
    add: song => dispatch({ type: "add_to_queue", song_id: song.song_id }),
    songState,
    ready: song => instrumentals?.get(song) === "ready",
    onFilter(matches) {
        feedFilter = matches;
        applyFeedFilter();
    },
});
let audioSelection = null;
let seekRange = null;
let confirmedTuning = null;
// The load whose key and tempo are being put back, step by step.
let resettingTuning = null;
let confirmedLoop = null;
let confirmedSubtitles = null;
let confirmedLyrics = null;
// LYR-TAP01: the selected track's timed lines, for the preview and Sync by tapping.
let lyricLines = null;
let lyricRetrieval = null;
let lyricQueryToken = null;
let lyricParts = [];
let lyricQueryTyped = false;
// The results the search last folded for, so "Change search" keeps it open until new results come.
let lyricFoldedFor = null;
let lyricSearchFolded = false;
// The play token Find lyrics last searched by itself on opening, and the status last drawn, so a
// finished Use lyrics can close the sheet.
let lyricAutoSearched = null;
let lyricLastStatus = null;
let downloadsAvailable = false;
let selectedEntry = null;
// The singer a host is adding songs for; null means the host themself.
let queueForChoice = null;
// A new server session gave this phone a new singer number, so greet it once it is live.
let joinedFresh = false;
// The name the host just added for someone without a phone, to pick it for new songs.
let addedSinger = null;
// The name saved from Your session, so its acceptance says where it shows.
let announcedName = null;
// Whether lyric timing applies to the selected track of the current song.
let lyricsEditable = false;
// Active download jobs from the host list, each naming the queue entries waiting for it.
let hostJobs = [];

let normalization = null;
let normalizationSettings = null;
const normalizationAdvanced = pick("normalization-advanced");
const normalizationReset = pick("normalization-reset");
const normalizationParameters = pick("normalization-parameters");
const normalizationRows = buildNormalizationRows(normalizationParameters, {
    t,
    send: (parameter, value) => dispatch({ type: "set_normalization_parameter", parameter, value }),
});

function renderNormalizationSettings() {
    if (!normalizationAdvanced) return;
    normalizationAdvanced.hidden = !normalizationSettings;
    normalizationReset.disabled = !live || !normalizationSettings;
    for (const [parameter, { slider, show }] of normalizationRows) {
        slider.disabled = !live || !normalizationSettings;
        if (normalizationSettings) slider.value = normalizationSettings[parameter];
        show();
    }
}
normalizationReset?.addEventListener("click", () => dispatch({type: "reset_normalization"}));
const lyricStyle = createLyricStyleControl(pick("lyric-style-group"), style => dispatch({ type: "set_lyric_style", ...style }));
const lyricSync = createLyricSync({
    t,
    dispatch,
    preview: pick("lyric-preview"),
    open: pick("open-lyric-sync"),
    seekBack: position => seekTo(position - 5000),
    togglePause: () => dispatch({ type: view?.playback.type === "paused" ? "resume" : "pause" }),
    findOther: () => openFindLyricsSheet(true),
    limit: lyricLimitMs,
});

/** Lyric timing goes at most the playing song's length either way, as the server holds it. */
function lyricLimitMs() {
    return lyricLimit(seekRange?.duration_ms);
}

// Keeps the lyric preview and the Sync by tapping sheet in step with the song.
function syncLyrics() {
    const token = confirmedSubtitles?.play_token ?? null;
    lyricSync.update({
        lines: lyricLines,
        timing: lyricsEditable ? confirmedLyrics : null,
        token,
        track: confirmedSubtitles?.selected ?? 0,
        editable: lyricsEditable && live && !subtitleSelect.disabled,
        playback: playable() ? view.playback : null,
        tempo: confirmedTuning?.play_token === token ? confirmedTuning?.tempo_percent : 100,
    });
}

let loudness = null;
// Host-only stream details of library songs, filled from library pages and live updates.
const qualities = new Map();
let seekGesture = null;
// Loudness outlines of the current load by audio variant, from the server.
let waveforms = null;
let waveSource = null;
let waveBars = [];
let searchTimer = null;
// The keyboard's search key was pressed before the library answered; YouTube waits for that answer.
let searchOnResults = false;
let browseRequest = null;
let committedName = "";
let downloadProgress = null;
let downloadCopy = null;
let rejectedDownload = null;
let rejectionCount = 0;
let downloadRetryIntent = null;
// A download outcome is shown once in the toast. The tab remembers the last outcome the
// participant has seen (a success that was shown, or a failure they closed), so reconnects and
// reloads do not repeat it.
const seenDownloadKey = "karaoke.seenDownload";
let seenDownload = null;
let shownDownload = null;
try {
    seenDownload = sessionStorage.getItem(seenDownloadKey);
} catch {
    // Keep the memory in this page when browser storage is unavailable.
}


function write(element, value) {
    if (element.textContent !== value) element.textContent = value;
}

const showNotice = createToast({
    notice,
    text: noticeText,
    action: noticeAction,
    close: noticeClose,
    actions: {
        queue: { label: t("Queue"), go: "line", ms: 4500 },
        changeName: { label: t("Change"), run: () => { showNotice(""); sessionSheet.showModal(); nameField.focus(); nameField.select(); }, ms: 8000 },
        undoAdd: { label: t("Undo"), run: () => { showNotice(""); undoAdd(); }, ms: 8000 },
        undoSkip: { label: t("Undo"), run: () => { showNotice(""); dispatch({ type: "undo_skip" }); }, ms: 8000 },
        undoInstrumental: { label: t("Undo"), run: () => { showNotice(""); selectAudio("original"); }, ms: 8000 },
        reload: { label: t("Reload"), run: () => location.reload(), ms: null },
        downloadAdded: { label: t("Queue"), go: "line", ms: 4500 },
        downloadIssue: {
            label: t("Details"),
            tone: "error",
            run: () => downloadDetails.showModal(),
            onClose: () => rememberDownloadSeen(downloadKey()),
            ms: null,
        },
    },
});

// Undo takes back this phone's newest request for the song it just added.
let undoSong = null;
let undoSinger = null;
function undoAdd() {
    const singer = undoSinger ?? member?.clientId;
    const own = view?.pending.filter(entry => entry.song_id === undoSong && entry.singer_id === singer) ?? [];
    undoSong = null;
    undoSinger = null;
    const newest = own.reduce((latest, entry) => (!latest || entry.entry_id > latest.entry_id ? entry : latest), null);
    if (!newest) return;
    if (singer === member?.clientId) dispatch({ type: "remove_own_entry", entry: newest.entry_id });
    else dispatch({ type: "remove_any_entry", entry: newest.entry_id });
}

// Songs waiting in the queue show ✓ on their round Add buttons and cover badges.
// The song on now shows ▶, which wins over ✓; a tap on either still adds the song again.
function songState(songId) {
    if (view?.playback.entry?.song_id === songId) return "playing";
    return (view?.pending ?? []).some(entry => entry.song_id === songId) ? "queued" : null;
}

function markQueued() {
    for (const control of document.querySelectorAll("[data-add-song]")) {
        const state = songState(control.dataset.addSong);
        control.toggleAttribute("data-queued", state === "queued");
        control.toggleAttribute("data-playing", state === "playing");
        const mark = control.matches(".feed-cover") ? control.querySelector(".feed-badge") : control;
        const text = { playing: "▶", queued: "✓" }[state] ?? "+";
        if (mark && mark.textContent !== text) mark.textContent = text;
    }
}

function showAccepted(intent) {
    if (intent.type === "add_to_queue" || intent.type === "add_to_queue_for") {
        const title = songTitles.get(intent.song_id) ?? intent.song_id;
        undoSong = intent.song_id;
        undoSinger = intent.singer ?? null;
        showNotice(intent.singer === undefined
            ? t("Added · {title}", { title })
            : t("Added for {singer} · {title}", { singer: singerName(intent.singer), title }), "undoAdd");
        flashAdded(intent.song_id, t("✓ Added"));
    } else if (intent.type === "rename_self") {
        rememberSinger(localStorage, { name: intent.name });
        if (intent.name === announcedName) {
            announcedName = null;
            showNotice(t("Saved. The TV shows you as {name}.", { name: intent.name }));
        }
    } else if (intent.type === "select_picture") {
        rememberSinger(localStorage, { picture: intent.picture });
    } else if (intent.type === "add_singer") {
        // The new singer's event can arrive before this acceptance, so pick them now.
        addedSinger = intent.name;
        renderSingers();
        showNotice(t("{name} can sing now. Pick their songs with Adding songs for.", { name: intent.name }));
    } else if (intent.type === "redownload_song") {
        showNotice(t("Downloading a better copy · {title}", { title: songTitles.get(intent.song_id) ?? intent.song_id }));
    } else if (intent.type === "request_download_and_queue") {
        showNotice(t("Downloading · In queue"), "queue");
    } else if (intent.type === "edit_song_details") {
        showNotice(t("Song details saved"), "queue");
        void browse();
    } else if (intent.type === "pause_title_parser") {
        void browse();
    } else if (intent.type === "reparse_title") {
        showNotice(t("Asking the AI again. The name follows when it answers."), "queue");
        void browse();
    } else if (intent.type === "refresh_song_details") {
        showNotice(t("Asked YouTube again. The cover and views follow when YouTube allows."), "queue");
    } else if (intent.type === "skip") {
        showNotice(skippedTitle ? t("Skipped · {title}", { title: skippedTitle }) : t("Skipped"), "undoSkip");
    }
}


function dispatch(intent, expectedRevision = null) {
    const forSinger = intent.type === "add_to_queue" && isHost() ? addingFor() : null;
    const command = intent.type === "download_and_queue" ? {
        ...intent,
        type: "request_download_and_queue",
        quality: downloadQuality.value,
        captions: downloadCaptions.checked,
    } : forSinger !== null ? { type: "add_to_queue_for", song_id: intent.song_id, singer: forSinger } : intent;
    const sent = session.command(command, expectedRevision);
    if (sent) showNotice("");
    if (sent && intent.type === "add_to_queue") feed.noteAdded(intent.song_id);
    // A requested download leaves the search empty, ready for the next song.
    if (sent && intent.type === "download_and_queue") setSearch("");
    return sent;
}

function describeDownloadCopy(copy) {
    return [
        copy.title || (copy.video_id && t("YouTube video {id}", { id: copy.video_id })),
        downloadQualityNames[copy.quality],
        copy.captions ? t("Creator captions") : t("Captions off"),
    ].filter(Boolean).join(" · ");
}


function downloadKey() {
    if (rejectedDownload) return rejectedDownload.key;
    return downloadProgress ? `${downloadProgress.job_id}:${downloadProgress.status}` : null;
}

function renderDownload() {
    const status = downloadProgress?.status;
    const message = rejectedDownload?.message ?? downloadMessages[status] ?? "";
    const copy = rejectedDownload?.copy ?? downloadCopy;
    const hasIssue = Boolean(rejectedDownload || downloadIssues.has(status));
    const succeeded = !rejectedDownload && status === "succeeded";
    downloadRetryIntent = rejectedDownload ? rejectedDownload.retry : null;
    if (!rejectedDownload && copy && ["failed", "timed_out", "blocked"].includes(status)) {
        downloadRetryIntent = {
            type: "request_download_and_queue",
            url: `https://youtu.be/${copy.video_id}`,
            quality: copy.quality,
            captions: copy.captions,
        };
    }
    write(downloadDescription, copy ? `${message} ${describeDownloadCopy(copy)}` : message);
    if (!hasIssue && downloadDetails.open) downloadDetails.close();
    const key = downloadKey();
    if ((succeeded || hasIssue) && key !== shownDownload && key !== seenDownload) {
        shownDownload = key;
        showNotice(message, succeeded ? "downloadAdded" : "downloadIssue");
        if (succeeded) rememberDownloadSeen(key);
    }
    syncDownloadControls();
}

function rememberDownloadSeen(key) {
    if (!key || key.startsWith("rejected:")) return;
    seenDownload = key;
    try {
        sessionStorage.setItem(seenDownloadKey, key);
    } catch {
        // The current page still remembers it.
    }
}

function syncDownloadControls() {
    const active = ["pending", "running"].includes(downloadProgress?.status);
    const disabled = !live || !downloadsAvailable || active;
    downloadSubmit.disabled = disabled;
    retryDownload.disabled = disabled || !downloadRetryIntent;
    for (const action of youtubeResults.querySelectorAll("button")) action.disabled = disabled;
}


function singerName(id) {
    return view?.singers.find(singer => singer.client_id === id)?.name ?? "";
}

function singerPicture(id) {
    return view?.singers.find(singer => singer.client_id === id)?.picture ?? 0;
}

function showPicture(avatar, picture) {
    avatar.dataset.picture = String(picture);
    avatar.querySelector("use").setAttribute("href", picture ? `#picture-${picture}` : "#i-person");
}

// A small picture of the singer, decoration beside their name (picture layout B).
function miniAvatar(id) {
    const avatar = document.createElement("span");
    avatar.className = "avatar mini";
    avatar.setAttribute("aria-hidden", "true");
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.append(document.createElementNS("http://www.w3.org/2000/svg", "use"));
    avatar.append(svg);
    showPicture(avatar, singerPicture(id));
    return avatar;
}

function isHost() {
    return member?.role === "host";
}


function playable() {
    return live && ["playing", "paused"].includes(view?.playback.type);
}

function syncControls() {
    const phase = view?.playback.type;
    joinQr.hidden = view?.join_qr === undefined;
    joinQr.disabled = !live || joinQr.hidden || phase === "idle";
    joinQr.setAttribute("aria-pressed", String(phase === "idle" || view?.join_qr === true));
    joinQr.title = phase === "idle" ? t("The join QR is shown while the TV is idle.") : t("Show join code on TV");
    renderAudio();
    renderTuning();
    renderSubtitles();
    renderNormalization();
    renderSeek();
    pause.disabled = !live || (phase !== "playing" && phase !== "paused");
    restart.disabled = !live || !phase || phase === "idle";
    skip.disabled = restart.disabled;
    volume.disabled = !live;
    nameField.disabled = !live;
    saveName.disabled = !live || !savableName(nameField.value, committedName);
    showSameName(nameSame, nameField.value);
    addPhoneless.disabled = !live;
    // Hidden on host pages; dimmed while the singer's own song is on the mic.
    leaveSession.hidden = isHost();
    leaveSession.disabled = !live || (Boolean(member) && view?.playback.entry?.singer_id === member.clientId);
    if (leaveSession.disabled && leaveSheet.dialog.open) leaveSheet.dialog.close();
    for (const choice of pictureChoices) choice.disabled = !live;
    renderSingers();
    streakCounter.hidden = !isHost() || typeof view?.streak_counter !== "boolean";
    streakCounter.disabled = !live || streakCounter.hidden;
    streakCounter.setAttribute("aria-pressed", String(view?.streak_counter === true));
    rescan.hidden = !isHost();
    rescan.disabled = !live;
    clearQueue.disabled = !live || !view?.pending.length;
    if (clearQueue.disabled && clearQueueDialog.open) clearQueueDialog.close();
    search.disabled = !live;
    librarySort.disabled = !live;
    libraryFolder.disabled = !live;
    more.disabled = !live || browseRequest !== null;
    syncDownloadControls();
    if (!live) {
        queueDrag.cancel();
        for (const handle of queueRows.querySelectorAll(".queue-drag-handle")) handle.draggable = false;
        for (const dialog of [renameSongDialog, songDetailsDialog, deleteSongDialog, entryDialog, lyricsDialog, renameSingerDialog, removeSingerDialog, redownloadSheet.dialog]) {
            if (dialog.open) dialog.close();
        }
        for (const action of document.querySelectorAll(".row-actions button")) action.disabled = true;
    }
}

function loopActive() {
    return Boolean(confirmedLoop?.range) && confirmedLoop.play_token === seekRange?.play_token;
}

function currentPeaks() {
    if (!seekRange || waveforms?.play_token !== seekRange.play_token) return null;
    const mode = audioSelection?.play_token === seekRange.play_token ? audioSelection.mode : "original";
    return waveforms.modes.get(mode) ?? null;
}

function layoutWave(peaks) {
    if (!peaks) {
        wave.hidden = true;
        delete sound.dataset.wave;
        waveSource = null;
        waveBars = [];
        return;
    }
    const count = barCount(sound.clientWidth || 330);
    if (peaks !== waveSource || count !== waveBars.length) {
        waveBars = resamplePeaks(peaks, count).map(height => {
            const bar = document.createElement("i");
            bar.style.height = `${8 + 0.9 * height}%`;
            return bar;
        });
        wave.replaceChildren(...waveBars);
        waveSource = peaks;
    }
    wave.hidden = false;
    sound.dataset.wave = "";
}

// Played bars, then those a drag would skip ahead over or back across.
function paintWave(position, shown, duration) {
    const count = waveBars.length;
    waveBars.forEach((bar, index) => {
        const at = (index + 0.5) * duration / count;
        const state = at < Math.min(position, shown) ? "played" : at < shown ? "ahead" : at < position ? "behind" : "";
        if (bar.className !== state) bar.className = state;
    });
}

function renderSeek() {
    syncLyrics();
    const ranged = playable() && Boolean(seekRange);
    seek.disabled = !ranged;
    seekBack.disabled = !ranged;
    seekForward.disabled = !ranged;
    write(seekDuration, ranged ? formatPosition(seekRange.duration_ms) : "");
    const position = view?.playback.position_ms ?? 0;
    const shown = seekGesture === null ? position : seek.valueAsNumber;
    write(time, view?.playback.type === "loading" ? t("Loading") : formatPosition(shown) || "0:00");
    seekBubble.hidden = !ranged || seekGesture === null;
    if (!ranged) {
        sound.style.setProperty("--head", "0%");
        layoutWave(null);
        region.hidden = true;
        loopBounds.hidden = true;
        loopButton.disabled = true;
        loopButton.setAttribute("aria-pressed", "false");
        write(loopButton, t("Loop last 10s"));
        return;
    }
    const duration = seekRange.duration_ms;
    const max = duration - 1;
    seek.step = max >= 1000 ? "1000" : "1";
    seek.max = String(max);
    if (seekGesture === null) {
        seek.value = String(position);
        seek.setAttribute("aria-valuetext", formatPosition(seek.valueAsNumber));
    }
    sound.style.setProperty("--head", `${Math.min(100, 100 * shown / duration)}%`);
    layoutWave(currentPeaks());
    paintWave(position, shown, duration);
    const looping = loopActive();
    const changing = Boolean(confirmedLoop?.changing) || Boolean(confirmedTuning?.changing);
    loopButton.disabled = changing || (!looping && duration < 1000);
    loopButton.setAttribute("aria-pressed", String(looping));
    write(loopButton, looping ? t("End loop") : t("Loop last 10s"));
    region.hidden = !looping;
    loopBounds.hidden = !looping;
    if (looping) {
        const { start_ms: start, end_ms: end } = confirmedLoop.range;
        region.style.left = `${100 * start / duration}%`;
        region.style.width = `${100 * (end - start) / duration}%`;
        for (const [slider, value, label] of [[loopStart, start, loopStartTime], [loopEnd, end, loopEndTime]]) {
            slider.max = String(duration);
            slider.step = "1000";
            slider.disabled = changing;
            if (document.activeElement !== slider) slider.value = String(value);
            write(label, formatPosition(Number(slider.value)));
        }
    }
}

function seekTo(position) {
    if (!playable() || !seekRange) return false;
    const target = Math.max(0, Math.min(Math.round(position), seekRange.duration_ms - 1));
    return dispatch({ type: "seek", play_token: seekRange.play_token, position_ms: target });
}

function setLoop(start, end) {
    if (!playable() || !seekRange) return;
    const duration = seekRange.duration_ms;
    const last = Math.max(0, Math.min(Math.round(end), duration));
    const first = Math.max(0, Math.min(Math.round(start), last - 1000));
    if (last - first < 1000) {
        showNotice(t("A practice loop needs at least one second."));
        renderSeek();
        return;
    }
    dispatch({ type: "set_practice_loop", play_token: seekRange.play_token, start_ms: first, end_ms: last });
}

// Queue's ticket: your turn, your countdown to your next song, who is on the mic, or an invitation
// to pick the first song while the room is quiet.
function ticket(element, current) {
    const ready = view.pending.filter(entry => !entry.downloading);
    const mine = ready.findIndex(entry => entry.singer_id === member.clientId);
    element.dataset.go = current ? "sing" : "find";
    let label;
    let title = current?.title;
    let detail;
    let stamp = null;
    if (current && current.singer_id === member.clientId) {
        [label, detail] = [t("Your turn"), t("Adjust this song ›")];
    } else if (mine >= 0) {
        label = t("Your next song");
        title = ready[mine].title;
        detail = mine ? t("After {singer}", { singer: singerName(ready[mine - 1].singer_id) }) : t("Get ready to sing");
        stamp = [mine ? String(mine) : t("Next"), mine ? t("ahead") : t("up")];
    } else if (current) {
        const paused = view.playback.type === "paused";
        [label, detail] = [`${paused ? t("Paused") : t("On the mic")} · ${singerName(current.singer_id)}`, t("Adjust ›")];
    } else {
        [label, title, detail] = [t("On the mic"), t("Room is quiet"), t("Pick the first song")];
    }
    const text = document.createElement("span");
    text.className = "grow";
    const labelElement = document.createElement("span");
    labelElement.className = "label";
    labelElement.textContent = label;
    const titleElement = document.createElement("strong");
    titleElement.textContent = title;
    const detailElement = document.createElement("small");
    detailElement.textContent = detail;
    text.append(labelElement, titleElement, detailElement);
    element.replaceChildren(text);
    if (stamp) {
        const stampElement = document.createElement("span");
        stampElement.className = "stamp";
        const number = document.createElement("b");
        number.textContent = stamp[0];
        stampElement.append(number, stamp[1]);
        element.append(stampElement);
    }
}

/** The current singer, and their streak when this song earns one (STK05). */
function singerLine(current) {
    const line = t("{singer} on the mic", { singer: singerName(current.singer_id) });
    const streak = view.streak?.singer_id === current.singer_id ? view.streak : null;
    if (!streak) return line;
    const run = t("{count} in a row", { count: streak.number });
    return `${line} · ${streak.kind === "total" ? t("{count} songs tonight", { count: streak.number }) : run}`;
}

function render(model, identity) {
    const previous = view;
    const previousMember = member;
    view = model.state;
    member = identity;
    revision = model.revision;
    document.body.dataset.role = identity.role;
    about.setView(view, identity.role);
    write(profileRole, identity.role === "host" ? t("Host") : t("Guest"));
    if (clearQueueDialog.open && previous?.pending !== view.pending) {
        clearQueueDialog.close();
        showNotice(t("The queue changed. Review it before clearing."));
    }
    if (entryDialog.open && !view.pending.some(entry => entry.entry_id === selectedEntry)) entryDialog.close();
    const current = view.playback.entry;
    void refreshFeed(current?.entry_id ?? null);
    feed.setDownloading(view.pending.filter(entry => entry.downloading));
    markQueued();
    const loading = view.playback.type === "loading";
    const paused = view.playback.type === "paused";
    write(playerLabel, !current ? t("Room is quiet") : loading ? t("Loading") : paused ? t("Paused") : t("Now playing"));
    write(currentTitle, current?.title ?? t("Ready to sing?"));
    write(currentSinger, current ? singerLine(current) : t("Pick a song"));
    // UI08: the tile's level bars move while a song plays and rest while it is paused or loading.
    pick("player").dataset.playback = current ? view.playback.type : "idle";
    if (previous && previous.playback.entry?.entry_id !== current?.entry_id) slideIn(currentTitle.parentElement, 0, 10, 220);
    currentAvatar.hidden = !current;
    if (current) showPicture(currentAvatar, singerPicture(current.singer_id));
    currentInstrumental.dataset.instrumentalSong = current?.song_id ?? "";
    renderInstrumental(currentInstrumental);
    // With nothing playing, each Now Playing page shows one line and a way to Songs.
    for (const note of idleNotes) note.hidden = Boolean(current);
    playbackGroup.hidden = !current;
    loopGroup.hidden = !current;
    tuningGroup.hidden = !current;
    videoTimingGroup.hidden = !current;
    if (!current || (loading && previous?.playback !== view.playback)) {
        seekRange = null;
        confirmedTuning = null;
        confirmedLoop = null;
        confirmedSubtitles = null;
        confirmedLyrics = null;
        lyricLines = null;
        lyricRetrieval = null;
        lyricQueryToken = null;
    }
    // Nothing to pause while the room is quiet, so the disabled button shows Play.
    const pauseLabel = paused ? t("Resume") : current ? t("Pause") : t("Play");
    pause.setAttribute("aria-label", pauseLabel);
    pauseIcon.setAttribute("href", paused || !current ? "#i-play" : "#i-pause");

    if (previous?.volume !== view.volume) {
        if (view.volume !== null) volume.value = String(view.volume);
        write(volumeValue, view.volume === null ? "—" : `${view.volume}%`);
    }

    const name = singerName(identity.clientId);
    if (name !== committedName || previousMember?.clientId !== identity.clientId) {
        committedName = name;
        // A default Singer N waits as a hint, so typing a name needs no clearing first.
        nameField.value = defaultName(name, identity.clientId) ? "" : name;
        nameField.placeholder = name;
        write(profileName, name);
    }
    const picture = singerPicture(identity.clientId);
    for (const avatar of [profilePicture, profileAvatar]) showPicture(avatar, picture);
    for (const choice of pictureChoices) choice.setAttribute("aria-pressed", String(Number(choice.dataset.picture) === picture));

    // The ticket lives on Queue only.
    lineTicket.hidden = false;
    ticket(lineTicket, current);

    if (previous?.pending !== view.pending || previous?.singers !== view.singers || previousMember?.role !== member.role
        || previousMember?.clientId !== member.clientId) {
        renderQueue();
    }
    if (previousMember && previousMember.role !== member.role) void browse();
    syncControls();
    greetNewPhone();
}

function button(label, intent, description = "", extraClass = "") {
    const element = document.createElement("button");
    element.type = "button";
    element.className = extraClass;
    element.textContent = label;
    element.disabled = !live;
    if (description) element.setAttribute("aria-label", description);
    element.addEventListener("click", () => dispatch(intent));
    return element;
}

// Whether the song is playing or queued, so the worker reaches it even while the cache is full.
function isQueued(song) {
    return view?.playback.entry?.song_id === song || (view?.pending ?? []).some(entry => entry.song_id === song);
}

// Past the host's size limit, the least-sung songs that are not playing or queued, each with
// Delete, which asks first. Nothing is deleted without the host's tap.
function renderLibrarySpace() {
    const queued = new Set([view?.playback.entry?.song_id, ...(view?.pending ?? []).map(entry => entry.song_id)]);
    const songs = live && isHost() ? spareSongs(librarySpace, queued) : null;
    librarySpaceSection.hidden = songs === null;
    if (songs === null) return;
    const sizes = { used: formatSize(librarySpace.used_bytes), limit: formatSize(librarySpace.limit_bytes) };
    write(librarySpaceSummary, songs.length
        ? t("{used} of {limit}. Deleting these least-sung songs brings it back under. A deleted song has to be downloaded again, and YouTube may block that.", sizes)
        : t("{used} of {limit}. Every song left to choose from is playing or queued.", sizes));
    librarySpaceSongs.replaceChildren(...songs.map(song => {
        const row = document.createElement("li");
        row.className = "row";
        const text = document.createElement("div");
        const title = document.createElement("span");
        title.textContent = song.title;
        const detail = document.createElement("small");
        detail.textContent = `${formatSize(song.size_bytes)} · ${song.last_sung
            ? t("Last sung {date}", { date: sungDate(song.last_sung) }) : t("Never sung")}`;
        text.append(title, detail);
        row.append(text, deleteButton(song));
        return row;
    }));
}

function renderInstrumental(element) {
    const song = element.dataset.instrumentalSong;
    const status = instrumentals && song ? instrumentalStatus(instrumentals, song, instrumentalCacheFull, isQueued(song)) : "";
    element.hidden = !status;
    write(element, instrumentalLabels[status] ?? "");
}


function renderTuning() {
    const active = playable() && Boolean(confirmedTuning);
    const disabled = !active || confirmedTuning.changing;
    const semitones = confirmedTuning?.semitones ?? 0;
    const tempo = confirmedTuning?.tempo_percent ?? 100;
    const pitchText = semitones > 0 ? `+${semitones}` : String(semitones);
    const tempoText = `${tempo}%`;
    const pitchTurn = rollDirection(pitchValue.textContent, pitchText);
    const tempoTurn = rollDirection(tempoValue.textContent, tempoText);
    write(pitchValue, pitchText);
    write(tempoValue, tempoText);
    roll(pitchValue, pitchTurn);
    roll(tempoValue, tempoTurn);
    pitchDown.disabled = disabled || semitones <= -SETTINGS.pitchLimit;
    pitchUp.disabled = disabled || semitones >= SETTINGS.pitchLimit;
    tempoDown.disabled = disabled || tempo <= SETTINGS.tempoMin;
    tempoUp.disabled = disabled || tempo >= SETTINGS.tempoMax;
    tuningReset.hidden = !active || (semitones === 0 && tempo === 100);
    tuningReset.disabled = disabled || resettingTuning !== null;
    const offset = confirmedTuning?.video_offset_ms ?? 0;
    videoEarlier.disabled = disabled || offset <= -SETTINGS.videoOffsetLimitMs;
    videoLater.disabled = disabled || offset >= SETTINGS.videoOffsetLimitMs;
    videoReset.disabled = disabled || offset === 0;
    write(videoOffset, describeOffset(offset, t));
}

function renderSubtitles() {
    renderLyricRetrieval();
    const known = playable() && Boolean(confirmedSubtitles);
    const active = known && confirmedSubtitles.tracks.length > 0;
    // No track: one line and Find lyrics, no empty list or timing. Timing appears with a track.
    lyricTrackGroup.hidden = !view?.playback.entry;
    lyricTrackHead.hidden = known && !active;
    subtitleSelect.hidden = !active;
    subtitleEmpty.hidden = !known || active;
    lyricTimingGroup.hidden = !active;
    subtitleSelect.disabled = !active || confirmedSubtitles.changing;
    const lyricsActive = active && confirmedLyrics && confirmedSubtitles.selected !== 0
        && confirmedLyrics.play_token === confirmedSubtitles.play_token
        && confirmedLyrics.track_id === confirmedSubtitles.selected;
    lyricsEditable = Boolean(lyricsActive);
    const offset = confirmedLyrics?.offset_ms ?? 0;
    for (const [control, step] of lyricSteps) {
        control.disabled = !lyricsActive || subtitleSelect.disabled || (step < 0 ? offset + step < -lyricLimitMs() : offset + step > lyricLimitMs());
    }
    lyricReset.disabled = !lyricsActive || subtitleSelect.disabled || offset === 0;
    write(lyricOffset, describeOffset(offset, t));
    syncLyrics();
    if (!active) {
        // Disabled with no stale tracks from an earlier song.
        if (subtitleSelect.options.length) subtitleSelect.replaceChildren();
        return;
    }
    const options = [{ id: 0, label: t("Off") }, ...confirmedSubtitles.tracks.map(track => {
        const prefix = ["Embedded", "Local"].find(source => track.label.startsWith(source + ": "));
        return prefix ? { ...track, label: t(prefix + ": {label}", { label: track.label.slice(prefix.length + 2) }) } : track;
    })];
    if (subtitleSelect.options.length !== options.length
        || options.some((track, index) => subtitleSelect.options[index]?.value !== String(track.id)
            || subtitleSelect.options[index]?.textContent !== track.label)) {
        subtitleSelect.replaceChildren(...options.map(track => {
            const option = document.createElement("option");
            option.value = String(track.id);
            option.textContent = track.label;
            return option;
        }));
    }
    subtitleSelect.value = String(confirmedSubtitles.selected);
}

function row(title, subtitle, actions, song, subtitleClass = "") {
    const item = document.createElement("li");
    item.className = "row";
    const text = document.createElement("span");
    text.className = "row-text";
    const heading = document.createElement("strong");
    heading.textContent = title;
    text.append(heading);
    if (subtitle) {
        const details = document.createElement("small");
        details.textContent = subtitle;
        if (subtitleClass) details.className = subtitleClass;
        text.append(details);
    }
    if (song) {
        const status = document.createElement("small");
        status.className = "preparation";
        status.dataset.instrumentalSong = song;
        renderInstrumental(status);
        text.append(status);
    }
    const controls = document.createElement("span");
    controls.className = "row-actions";
    controls.append(...actions);
    item.append(text, controls);
    return item;
}

// The video title as pills the singer turns on or off. Typing in the field pauses them until
// a pill is tapped or "Use pills again" brings the pills' search back.
function renderLyricParts(busy) {
    lyricPartsControl.hidden = lyricParts.length === 0;
    lyricPartList.classList.toggle("paused", lyricQueryTyped);
    lyricQueryEdited.hidden = !lyricQueryTyped;
    lyricPartsReset.disabled = busy;
    findLyrics.disabled = busy || !lyricQuery.value.trim();
    const buttons = lyricPartList.children;
    if (buttons.length !== lyricParts.length || lyricParts.some((part, index) => buttons[index].dataset.text !== part.text)) {
        lyricPartList.replaceChildren(...lyricParts.map((part, index) => {
            const button = document.createElement("button");
            button.type = "button";
            button.className = "lyric-part";
            button.dataset.text = part.text;
            button.textContent = part.text;
            button.addEventListener("click", () => {
                lyricParts[index].on = !lyricParts[index].on;
                useLyricParts();
            });
            return button;
        }));
    }
    lyricParts.forEach((part, index) => {
        buttons[index].setAttribute("aria-pressed", String(part.on));
        buttons[index].disabled = busy;
    });
}

function useLyricParts() {
    lyricQueryTyped = false;
    lyricQuery.value = lyricQueryText(lyricParts);
    renderLyricParts(lyricQuery.disabled);
}

function renderLyricRetrieval() {
    const token = confirmedSubtitles?.play_token;
    const active = live && token != null && ["playing", "paused"].includes(view?.playback.type);
    openFindLyrics.disabled = !active;
    findLyricsEmpty.disabled = !active;
    if (!active) {
        if (lyricsDialog.open) lyricsDialog.close();
        return;
    }
    if (lyricQueryToken !== token) {
        lyricQueryToken = token;
        lyricParts = lyricQueryParts(view.playback.entry?.title ?? "");
        lyricQueryTyped = false;
        lyricQuery.value = lyricQueryText(lyricParts);
        lyricCandidates.replaceChildren();
        lyricFoldedFor = null;
        lyricSearchFolded = false;
    }
    const result = lyricRetrieval?.play_token === token ? lyricRetrieval : null;
    const busy = ["searching", "installing"].includes(result?.status);
    lyricQuery.disabled = busy;
    renderLyricParts(busy);
    const messages = { searching: t("Finding synchronized lyrics…"), results: t("Choose the matching recording."), empty: t("No synchronized lyrics found."), failed: t("Couldn’t reach LRCLIB. Try again."), timeout: t("LRCLIB took too long. Try again."), invalid_response: t("LRCLIB returned unusable data. Try again."), rate_limited: t("LRCLIB is busy. Try again later."), installing: t("Saving lyrics…"), selected: t("Lyrics selected."), installation_failed: t("Couldn’t activate lyrics. Try again.") };
    write(lyricSearchStatus, result?.status === "results" && result.duration_ms ? t("Choose the matching recording · video {duration}", { duration: formatPosition(result.duration_ms) }) : messages[result?.status] ?? "");
    const candidates = result?.candidates ?? [];
    lyricCandidateControl.hidden = candidates.length === 0 || result?.status === "selected";
    const shown = Array.from(lyricCandidates.querySelectorAll("input"), input => input.value);
    if (shown.length !== candidates.length || candidates.some(candidate => !shown.includes(String(candidate.id)))) {
        lyricCandidates.replaceChildren(...rankLyricCandidates(candidates, result?.duration_ms).map((candidate, index) => {
            const label = document.createElement("label");
            label.className = "lyric-candidate";
            const input = document.createElement("input");
            input.type = "radio";
            input.name = "lyric-candidate";
            input.value = String(candidate.id);
            input.checked = index === 0;
            const length = document.createElement("span");
            length.className = "candidate-length";
            length.textContent = formatPosition(candidate.duration_ms);
            if (candidate.matches) {
                const match = document.createElement("small");
                match.textContent = t("Matches");
                length.append(match);
            }
            const text = document.createElement("span");
            text.className = "candidate-text";
            const title = document.createElement("strong");
            title.textContent = candidate.title;
            const details = document.createElement("small");
            details.textContent = [candidate.artist, candidate.album].filter(Boolean).join(" · ");
            text.append(title, details);
            if (candidate.first_line) {
                const line = document.createElement("small");
                line.className = "candidate-line";
                line.textContent = `“${candidate.first_line}”`;
                text.append(line);
            }
            label.append(input, length, text);
            return label;
        }));
    }
    for (const input of lyricCandidates.querySelectorAll("input")) input.disabled = busy;
    const resultsKey = result?.status === "results" ? candidates.map(candidate => candidate.id).join(",") : null;
    if (resultsKey && resultsKey !== lyricFoldedFor) {
        lyricFoldedFor = resultsKey;
        lyricSearchFolded = true;
    }
    if (!candidates.length || result?.status === "selected") lyricSearchFolded = false;
    lyricSearchForm.hidden = lyricSearchFolded;
    lyricSearchSummary.hidden = !lyricSearchFolded;
    lyricSearched.textContent = lyricQuery.value.trim();
    lyricSearchEdit.disabled = busy;
    renderLyricRetry(result?.status === "empty" && !lyricQueryTyped, busy);
    renderChooseLyrics(busy);
    const status = result?.status ?? null;
    if (status === "selected" && lyricLastStatus === "installing" && lyricsDialog.open) lyricsDialog.close();
    lyricLastStatus = status;
}

// Nothing found: each word that was on gets a one-tap search of its own.
function renderLyricRetry(empty, busy) {
    const choices = empty ? lyricRetryChoices(lyricParts) : [];
    lyricRetry.hidden = choices.length === 0;
    const key = choices.map(choice => choice.text).join("\n");
    if (lyricRetry.dataset.key !== key) {
        lyricRetry.dataset.key = key;
        lyricRetry.replaceChildren(...choices.map(choice => {
            const button = document.createElement("button");
            button.type = "button";
            button.className = "soft";
            button.textContent = t("Only “{word}”", { word: choice.text });
            button.addEventListener("click", () => {
                lyricParts.forEach((part, index) => { part.on = index === choice.index; });
                useLyricParts();
                findLyrics.click();
            });
            return button;
        }));
    }
    for (const button of lyricRetry.children) button.disabled = busy;
}

// Opens Find lyrics. The first time for a song it searches with the pills straight away; from
// Sync by tapping it opens on the search, since the lyrics chosen there were the wrong ones.
function openFindLyricsSheet(fromSync = false) {
    renderLyricRetrieval();
    if (openFindLyrics.disabled) return;
    if (fromSync) {
        lyricSearchFolded = false;
        lyricSearchForm.hidden = false;
        lyricSearchSummary.hidden = true;
    }
    lyricsDialog.showModal();
    const token = confirmedSubtitles?.play_token;
    const searched = lyricRetrieval?.play_token === token && lyricRetrieval?.status;
    if (lyricAutoSearched !== token && !searched && !findLyrics.disabled) {
        lyricAutoSearched = token;
        findLyrics.click();
    }
}

function renderChooseLyrics(busy) {
    const picked = lyricCandidates.querySelector("input:checked");
    const length = picked?.closest("label").querySelector(".candidate-length")?.firstChild?.textContent;
    chooseLyrics.textContent = length ? t("Use lyrics · {duration}", { duration: length }) : t("Use lyrics");
    chooseLyrics.disabled = busy || !picked || confirmedSubtitles?.changing;
}


function audioState() {
    const current = view?.playback.entry;
    return audioSwitch({
        connected: live,
        loaded: view?.playback.type === "playing" || view?.playback.type === "paused",
        selection: audioSelection,
        status: current ? instrumentals?.get(current.song_id) ?? "waiting" : "",
    });
}

function renderAudio() {
    const state = audioState();
    // Hidden only on a host without the vocal separator; otherwise shown, disabled when idle.
    audioBand.hidden = instrumentals === null;
    originalAudio.disabled = state.originalDisabled;
    instrumentalAudio.disabled = state.instrumentalDisabled;
    originalAudio.setAttribute("aria-pressed", String(state.originalPressed));
    instrumentalAudio.setAttribute("aria-pressed", String(state.instrumentalPressed));
    // Armed: the room chose Instrumental before it was ready, and the session switches once it is.
    instrumentalAudio.classList.toggle("armed", state.armed);
    instrumentalAudioStatus.hidden = !state.note;
    write(instrumentalAudioStatus, instrumentalShortLabels[state.note] ?? "");
    // UI08: when the song's Instrumental finishes, armed or not, a ring closes round it once.
    const song = view?.playback.entry?.song_id ?? null;
    if (song && audioNote?.song === song && ["armed", "waiting", "preparing"].includes(audioNote.note) && !state.note
        && !state.instrumentalDisabled) ring(instrumentalAudio);
    audioNote = { song, note: state.note };
    audioPill.update();
}

function selectAudio(mode) {
    if (!audioSelection) return;
    // Instrumental is already the room's choice and switches over once it is ready.
    if (mode === "instrumental" && audioState().armed) return;
    if (mode === "original" || audioSelection.mode !== mode) {
        dispatch({ type: "select_audio", mode, play_token: audioSelection.play_token });
    }
}

function renderQueueSeparator() {
    if (!isHost() || !live || !view) {
        queueSeparator.hidden = true;
        return;
    }
    if (instrumentals === null) {
        write(queueSeparator, t("Vocal separator unavailable on this host"));
        queueSeparator.hidden = false;
        return;
    }
    // Only what still needs the separator; nothing when every queued song is ready.
    const labels = {
        preparing: "{count} preparing", waiting: "{count} waiting to prepare",
        no_room: "{count} with no room for an instrumental", failed: "{count} failed to prepare",
    };
    const parts = separatorCounts(view.pending.map(entry => instrumentals.get(entry.song_id) ?? "waiting"))
        .map(({ status, count }) => {
            const part = document.createElement("span");
            part.textContent = t(labels[status], { count });
            if (status === "failed" || status === "no_room") part.className = "accent";
            return part;
        });
    const text = parts.map(part => part.textContent).join(" · ");
    if (queueSeparator.textContent !== text) {
        queueSeparator.replaceChildren(...parts.flatMap((part, index) => index ? [" · ", part] : [part]));
    }
    queueSeparator.hidden = parts.length === 0;
}

function refreshInstrumentals(song) {
    feed.readinessChanged();
    renderQueueSeparator();
    instrumentalAvailability.hidden = !live || instrumentals !== null;
    // Only the host can make room, so only the host sees why preparation stopped and how to fix it.
    instrumentalSpace.hidden = !live || !isHost() || instrumentals === null || !instrumentalCacheFull;
    renderAudio();
    for (const element of document.querySelectorAll("[data-instrumental-song]")) {
        if (song === undefined || song === element.dataset.instrumentalSong) renderInstrumental(element);
    }
    refreshRowTools(song);
}

// The host's fixes for one song sit in its row only while they apply, so a row
// normally shows just Edit, Rename and Delete.
function refreshRowTools(song) {
    for (const tools of songs.querySelectorAll("[data-tools-song]")) {
        if (song === undefined || song === tools.dataset.toolsSong) syncRowTools(tools);
    }
}

function syncRowTools(tools) {
    const id = tools.dataset.toolsSong;
    const song = librarySongs.get(id);
    const quality = qualities.get(id);
    const fixes = [
        ["retry-instrumental", instrumentals?.get(id) === "failed", retryInstrumentalButton],
        ["retry-loudness", [loudness?.original.get(id), loudness?.instrumental.get(id)]
            .some(analysis => analysis?.status === "failed"), retryLoudnessButton],
        ["redownload", Boolean(quality) && describeQuality(quality).low && Boolean(songVideoId(id)), redownloadButton],
    ];
    for (const [kind, applies, make] of fixes) {
        const shown = tools.querySelector(`[data-fix="${kind}"]`);
        if (applies && !shown && song) {
            const control = make(song);
            control.dataset.fix = kind;
            tools.append(control);
        } else if (!applies && shown) {
            shown.remove();
        }
    }
}

function redownloadButton(song) {
    const control = document.createElement("button");
    control.type = "button";
    control.disabled = !live;
    control.textContent = t("Download again in HD");
    control.setAttribute("aria-haspopup", "dialog");
    control.setAttribute("aria-label", t("Download {title} again in HD", { title: song.title }));
    control.addEventListener("click", () => {
        redownloadSheet.dialog.dataset.songId = song.song_id;
        write(redownloadSheet.heading, t("Download {title} again?", { title: songTitle(song) }));
        write(redownloadSheet.text, t("A copy up to 1080p replaces this one once it finishes. Its lyrics stay. One song at a time, so YouTube is less likely to block this server."));
        redownloadSheet.dialog.showModal();
    });
    return control;
}

function retryLoudnessButton(song) {
    return button(t("Check loudness again"), { type: "retry_loudness", song_id: song.song_id },
        t("Check the loudness of {title} again", { title: song.title }));
}

function retryInstrumentalButton(song) {
    return button(t("Try instrumental again"), { type: "retry_instrumental", song_id: song.song_id },
        t("Try the instrumental for {title} again", { title: song.title }));
}


const queueDrag = createQueueDrag({
    rows: queueRows,
    t,
    isLive: () => live,
    pending: () => view?.pending ?? [],
    reorder: (entry, after) => dispatch({ type: "reorder", entry, after }, revision),
});


// The singer that a host's Add buttons queue for, or null for the host themself.
function addingFor() {
    if (!view || !member) return null;
    const target = queueTarget(queueForChoice, view.singers, member.clientId);
    return target === member.clientId ? null : target;
}

function renderSingers() {
    const host = isHost() && Boolean(view) && Boolean(member);
    singersSection.hidden = !host;
    const alone = !host || view.singers.length < 2;
    queueFor.hidden = alone;
    entrySingerControl.hidden = alone;
    if (!host) return;
    const self = member.clientId;
    singersAlone.hidden = !alone;
    singerList.hidden = alone;
    renderSingerRows(singerList, {
        singers: view.singers,
        self,
        onMic: view.playback.entry?.singer_id ?? null,
        live,
        t,
        onRename: openRenameSinger,
        onRemove: openRemoveSinger,
    });
    const choices = singerChoices(view.singers, self, t);
    const added = addedSinger === null ? null : view.singers.filter(singer => singer.no_phone && singer.name === addedSinger).at(-1);
    if (added) {
        queueForChoice = added.client_id;
        addedSinger = null;
    }
    queueForChoice = queueTarget(queueForChoice, view.singers, self);
    fillSelect(queueForSinger, [...choices, { id: NEW_SINGER, label: t("+ Someone without a phone") }], queueForChoice);
    queueForSinger.disabled = !live;
    const entry = view.pending.find(pending => pending.entry_id === selectedEntry);
    if (entry) fillSelect(entrySinger, choices, entry.singer_id);
    entrySinger.disabled = !live || !entry;
    for (const dialog of [renameSingerDialog, removeSingerDialog]) {
        const id = Number(dialog.dataset.singerId);
        if (dialog.open && !view.singers.some(singer => singer.client_id === id)) dialog.close();
    }
    if (removeSingerDialog.open) describeRemoval(Number(removeSingerDialog.dataset.singerId));
}

// Shows the quiet shared-name line under a name field, for a name someone else here uses.
function showSameName(line, value, self = member?.clientId) {
    const other = view && self !== undefined ? sameName(view.singers, self, value) : null;
    line.hidden = !other;
    if (other) write(line, sameNameText(t, value));
}

function sendName(field, name) {
    if (name.trim() && [...name].length <= 80) return true;
    field.setCustomValidity(t("Enter a name of 1–80 characters."));
    field.reportValidity();
    return false;
}

function openNameSheet(sheet, picture) {
    sheet.field.value = "";
    sheet.field.setCustomValidity("");
    sheet.button.disabled = true;
    sheet.same.hidden = true;
    sheet.pictures.select(picture);
    sheet.dialog.showModal();
}

function openAddSinger() {
    if (!live || !isHost()) return;
    openNameSheet(addSinger, 0);
    addSinger.field.focus();
}

// A phone that got a new singer number joins under the name it used last time, or, for a
// guest, is asked once for a name. Not now keeps Singer N.
function greetNewPhone() {
    if (!joinedFresh || !live || !view || !member) return;
    joinedFresh = false;
    const saved = rememberedSinger(localStorage);
    if (saved) {
        dispatch({ type: "rename_self", name: saved.name });
        if (saved.picture) dispatch({ type: "select_picture", picture: saved.picture });
        showNotice(t("You’re {name} again tonight", { name: saved.name }), "changeName");
        return;
    }
    if (isHost()) return;
    namePrompt.field.placeholder = committedName;
    openNameSheet(namePrompt, singerPicture(member.clientId));
}

function openRenameSinger(singer) {
    renameSingerName.setCustomValidity("");
    renameSingerName.value = singer.name;
    renameSingerDialog.dataset.singerId = String(singer.client_id);
    saveSingerName.disabled = true;
    renameSame.hidden = true;
    renameSingerDialog.showModal();
    renameSingerName.select();
}

function describeRemoval(id) {
    const count = waitingCount(view?.pending ?? [], id);
    const name = singerName(id);
    write(removeSingerDescription, count
        ? t("{name}'s {count} waiting songs leave the queue too. They can join again by scanning the QR on the TV.", { name, count })
        : t("{name} has no waiting songs. They can join again by scanning the QR on the TV.", { name }));
}

function openRemoveSinger(singer) {
    removeSingerDialog.dataset.singerId = String(singer.client_id);
    write(singerDialogs.heading, t("Remove {name}?", { name: singer.name }));
    describeRemoval(singer.client_id);
    removeSingerDialog.showModal();
}

function openEntry(entry) {
    selectedEntry = entry.entry_id;
    write(entryTitle, entry.title);
    const index = view.pending.findIndex(pending => pending.entry_id === entry.entry_id);
    renderSingers();
    entryUp.disabled = !live || index < 1;
    entryDown.disabled = !live || index + 1 >= view.pending.length;
    renderEntryDownload();
    entryDialog.showModal();
}

function renderQueue() {
    const previousPositions = queueDrag.positions();
    const focused = document.activeElement;
    const focusedRow = focused?.closest("li[data-entry-id]");
    const restoreFocus = focusedRow && queueRows.contains(focusedRow);
    const focusedIndex = restoreFocus ? [...queueRows.children].indexOf(focusedRow) : -1;
    queueDrag.cancel();
    const pending = view.pending;
    const first = pending.findIndex(entry => !entry.downloading);
    // UI08: a row that left slides aside, or lifts towards the player when its song started.
    const shownRows = [...queueRows.children];
    const gone = new Set(removedEntries(shownRows.map(item => item.dataset.entryId), pending.map(entry => String(entry.entry_id))));
    const started = String(view.playback.entry?.entry_id ?? "");
    if (gone.size <= 8) {
        for (const item of shownRows) if (gone.has(item.dataset.entryId)) leave(item, queueRows.parentElement, item.dataset.entryId === started);
    }
    const wasDownloading = downloadingEntries;
    downloadingEntries = new Set(pending.filter(entry => entry.downloading).map(entry => entry.entry_id));
    const entries = pending.map((entry, index) => {
        const edit = document.createElement("button");
        edit.type = "button";
        edit.className = "soft";
        edit.textContent = t("Edit");
        edit.disabled = !live;
        edit.setAttribute("aria-haspopup", "dialog");
        edit.setAttribute("aria-label", t("Edit {title}", { title: entry.title }));
        edit.addEventListener("click", () => openEntry(entry));
        const actions = [edit];
        const own = entry.singer_id === member.clientId;
        const item = row(entry.title, queueSubtitle(entry), actions, entry.song_id, own ? "mine" : "");
        const subtitle = item.querySelector(".row-text small");
        subtitle.classList.add("with-avatar");
        subtitle.prepend(miniAvatar(entry.singer_id));
        const number = document.createElement("span");
        number.className = "num";
        number.textContent = String(index + 1);
        item.prepend(number);
        if (index === first) {
            const label = document.createElement("span");
            label.className = "label";
            label.textContent = t("Next to sing");
            item.querySelector(".row-text").prepend(label);
        }
        item.dataset.entryId = String(entry.entry_id);
        if (entry.downloading) item.querySelector(".row-text").append(busyLine());
        else if (wasDownloading.has(entry.entry_id)) item.querySelector(".row-text").append(busyLine(true));
        if (pending.length > 1) queueDrag.enable(item, entry);
        return item;
    });
    queueRows.replaceChildren(...entries);
    queueDrag.animate(entries, previousPositions);
    if (restoreFocus) {
        const sameRow = entries.find(item => item.dataset.entryId === focusedRow.dataset.entryId);
        const target = sameRow ?? entries[Math.min(focusedIndex, entries.length - 1)];
        (target?.querySelector("button:enabled") ?? pick("queue-heading")).focus();
    }
    write(queueCount, pending.length ? `· ${pending.length}` : "");
    write(queueEmpty, t("The queue is empty."));
    queueEmpty.hidden = pending.length > 0;
    renderQueueSeparator();
    renderDownloadJobs();
    renderLibrarySpace();
    // A full cache labels unqueued songs differently, so library rows follow the queue.
    if (instrumentalCacheFull) {
        for (const element of document.querySelectorAll("[data-instrumental-song]")) renderInstrumental(element);
    }
}

// A short line that runs under a row while its download is going. A finished one fills, then fades.
function busyLine(done = false) {
    const line = document.createElement("span");
    line.className = done ? "busy-line done" : "busy-line";
    line.setAttribute("aria-hidden", "true");
    line.append(document.createElement("i"));
    if (done) {
        if (!motionAllowed()) return document.createDocumentFragment();
        line.animate([{ opacity: 1 }, { opacity: 1, offset: .5 }, { opacity: 0 }], { duration: 420, easing: "ease-out" })
            .finished.finally(() => line.remove());
    }
    return line;
}

function jobTitle(job) {
    return job.title || t("YouTube video {id}", { id: job.video_id });
}

// A download that has a queue row shows there only, with Cancel in its Edit sheet. This list keeps
// downloads with no row left: library-only requests, and queued ones whose rows were removed.
function renderDownloadJobs() {
    const unqueued = unqueuedJobs(hostJobs, (view?.pending ?? []).map(entry => entry.entry_id));
    downloadJobs.replaceChildren(...unqueued.map(job => {
        const title = jobTitle(job);
        const quality = downloadQualityNames[job.quality];
        const details = quality ? `${quality} · ${job.captions ? t("Creator captions") : t("Captions off")}` : "";
        const item = row(title, details, [
            button(t("Cancel"), { type: "cancel_download", job_id: job.job_id },
                t("Cancel download for {title}", { title: [title, details].filter(Boolean).join(", ") })),
        ]);
        item.querySelector(".row-text").append(busyLine());
        return item;
    }));
    downloadJobs.hidden = unqueued.length === 0;
    if (entryDialog.open) renderEntryDownload();
}

function renderEntryDownload() {
    const entry = view?.pending.find(pending => pending.entry_id === selectedEntry);
    const job = entry?.downloading && isHost() ? jobForEntry(hostJobs, entry.entry_id) : null;
    entryCancelDownload.hidden = !job;
    entryCancelDownload.disabled = !live || !job;
    entryCancelDownload.dataset.jobId = job ? String(job.job_id) : "";
}

function queueSubtitle(entry) {
    const singer = entry.singer_id === member.clientId ? t("You") : singerName(entry.singer_id);
    return entry.downloading ? `${singer} · ${t("Downloading")}` : singer;
}


function updateFolders(folders) {
    const selected = libraryFolder.value;
    const options = folders.map(folder => new Option(folder || t("Library root"), folder || "/"));
    libraryFolder.replaceChildren(new Option(t("All folders"), ""), ...options);
    if (selected && !options.some(option => option.value === selected)) return false;
    libraryFolder.value = selected;
    return true;
}

function describeLoudness(analysis) {
    if (!analysis) return t("Waiting for analysis");
    if (analysis.status === "analyzing") return t("Analyzing…");
    if (analysis.status === "failed") return t("Analysis unavailable");
    return `${(analysis.integrated_tenths / 10).toFixed(1)} LUFS`;
}

function renderLoudnessRow(element) {
    const song = element.dataset.loudnessSong;
    const original = loudness?.original.get(song);
    const instrumental = loudness?.instrumental.get(song);
    const hasInstrumental = instrumental || instrumentals?.get(song) === "ready";
    element.hidden = !loudness;
    write(element, `${t("Original")}: ${describeLoudness(original)}${hasInstrumental ? ` · ${t("Instrumental")}: ${describeLoudness(instrumental)}` : ""}`);
}


function renderNormalization() {
    if (!normalizationControl) return;
    normalizationControl.hidden = !normalization;
    normalizationToggle.disabled = !live || !normalization;
    if (!live) renderNormalizationSettings();
    if (!normalization) return;
    normalizationToggle.checked = normalization.enabled;
    const current = view?.playback.entry;
    const mode = audioSelection?.mode ?? "original";
    const analysis = loudness?.[mode]?.get(current?.song_id);
    const label = !normalization.enabled ? t("Bypassed for this session") : normalization.active ? t("Leveling active") : !current ? t("Enabled") : analysis?.status === "ready" ? t("Leveling unconfirmed") : analysis?.status === "failed" ? t("Analysis unavailable; playing unprocessed audio") : t("Waiting for analysis; playing unprocessed audio");
    const details = analysis?.status === "ready" ? ` · ${describeLoudness(analysis)} · ${analysis.peak_tenths === null ? t("Silent") : `${(analysis.peak_tenths / 10).toFixed(1)} dBTP`} · ${(analysis.range_tenths / 10).toFixed(1)} LU` : "";
    write(normalizationStatus, label + details);
}

function refreshLoudness(song) {
    for (const element of songs.querySelectorAll("[data-loudness-song]")) {
        if (song === undefined || song === element.dataset.loudnessSong) renderLoudnessRow(element);
    }
    refreshRowTools(song);
    renderNormalization();
}


const codecNames = { h264: "H.264", hevc: "HEVC", vp9: "VP9", av1: "AV1", aac: "AAC", opus: "Opus", mp3: "MP3", vorbis: "Vorbis", flac: "FLAC" };

function codecName(codec) {
    return codecNames[codec] ?? codec.toUpperCase();
}

/** Picture size by its shorter side, as video sites name it. Below 480p reads as low quality. */
function describeQuality(quality) {
    const video = quality.video;
    const audio = quality.audio;
    const lines = [];
    if (video) lines.push(`${Math.min(video.width, video.height)}p ${codecName(video.codec)}`);
    if (audio) lines.push(audio.kbps ? `${codecName(audio.codec)} ${audio.kbps} kbps` : codecName(audio.codec));
    const low = Boolean(video) && Math.min(video.width, video.height) < 480;
    return { text: lines.join(" · "), low };
}

// The host sees what the local title parser does, and can pause it.
function renderTitleParser(status) {
    titleParser = status ?? null;
    titleParserPanel.hidden = !titleParser;
    if (!titleParser) return;
    const counts = t("{split} split, {waiting} waiting", { split: titleParser.split, waiting: titleParser.waiting });
    let text;
    if (titleParser.paused) text = t("AI titles paused · {counts}", { counts });
    else if (Number.isFinite(titleParser.retry_at)) {
        const time = new Intl.DateTimeFormat(document.documentElement.lang || undefined, { hour: "numeric", minute: "2-digit" })
            .format(new Date(titleParser.retry_at * 1000));
        text = t("AI titles can't reach Ollama. Trying again at {time}.", { time });
    } else text = t("AI titles · {model} · {counts}", { model: titleParser.model, counts });
    if (titleParser.unsplit) text += ` · ${t("{count} kept as they were", { count: titleParser.unsplit })}`;
    write(titleParserStatus, text);
    titleParserPause.textContent = titleParser.paused ? t("Resume AI titles") : t("Pause AI titles");
    titleParserPause.disabled = !live;
}

// The host sees how popular each song is: its YouTube views and how often the room sang it.
function countsLine(song) {
    const parts = [];
    // A name the local model guessed says so, so the host knows to check it.
    if (song.ai_guess) parts.push(t("AI guess"));
    if (Number.isFinite(song.youtube?.views)) parts.push(t("{views} views", { views: compactViews(song.youtube.views) }));
    if (song.plays === 1) parts.push(t("Sung once"));
    else if (song.plays >= 2) parts.push(t("Sung {count} times", { count: song.plays }));
    const line = document.createElement("small");
    line.className = "song-counts";
    line.hidden = parts.length === 0;
    line.textContent = parts.join(" · ");
    return line;
}

function renderQualityRow(element) {
    const quality = qualities.get(element.dataset.qualitySong);
    element.hidden = !quality;
    if (!quality) return;
    const { text, low } = describeQuality(quality);
    element.dataset.low = String(low);
    write(element, low ? `${text} · ${t("Low quality")}` : text);
}

function refreshQuality(song) {
    for (const element of songs.querySelectorAll("[data-quality-song]")) {
        if (song === element.dataset.qualitySong) renderQualityRow(element);
    }
    refreshRowTools(song);
}

// A sticky letter heads each run of songs that share one in title order.
function letterHeading(letter) {
    const heading = document.createElement("li");
    heading.className = "letter-heading";
    heading.dataset.letterHeading = letter;
    heading.setAttribute("aria-hidden", "true");
    heading.textContent = letter;
    return heading;
}

function songRows() {
    return songs.querySelectorAll(".row");
}

function renderLibrary(page, offset) {
    let lastLetter = offset === 0 ? null : songs.lastElementChild?.dataset.letter ?? null;
    const entries = page.songs.flatMap(song => {
        songTitles.set(song.song_id, song.title);
        if (song.quality) qualities.set(song.song_id, song.quality);
        const add = button("+", { type: "add_to_queue", song_id: song.song_id }, t("Add {title}", { title: song.title }), "add-song add round-add");
        add.dataset.addSong = song.song_id;
        const actions = [add];
        // The parsed song title leads, with the artist under it once the title names one.
        librarySongs.set(song.song_id, song);
        const item = row(songTitle(song), songArtist(song), actions, song.song_id);
        item.dataset.songId = song.song_id;
        item.dataset.letter = song.letter;
        if (isHost()) {
            const text = item.querySelector(".row-text");
            const quality = document.createElement("small");
            quality.className = "quality";
            quality.dataset.qualitySong = song.song_id;
            renderQualityRow(quality);
            const details = document.createElement("small");
            details.dataset.loudnessSong = song.song_id;
            renderLoudnessRow(details);
            // Rename and Delete sit under the details so the title keeps the row's width on phones.
            const tools = document.createElement("span");
            tools.className = "row-actions row-tools";
            tools.dataset.toolsSong = song.song_id;
            tools.append(detailsButton(song), renameButton(song), deleteButton(song));
            syncRowTools(tools);
            text.append(countsLine(song), quality, details, tools);
        }
        if (song.letter === lastLetter) return [item];
        lastLetter = song.letter;
        return [letterHeading(song.letter), item];
    });
    if (offset === 0) songs.replaceChildren(...entries);
    else songs.append(...entries);
    applyFeedFilter();
    libraryRevision = page.catalog_revision;
    if (offset === 0) renderTitleParser(page.title_parser);
    nextOffset = page.next_offset;
    more.hidden = nextOffset === null;
    librarySummary.hidden = songRows().length === 0;
    writeLibraryCount();
    if (page.status === "failed") write(libraryStatus, t("The latest scan failed. Previous results are still available."));
    else if (page.status === "starting") write(libraryStatus, t("Scanning the library…"));
    else if (page.status === "not_configured") write(libraryStatus, t("The host has yet to set a song folder."));
    else if (page.warning_count) write(libraryStatus, t("{count} paths skipped during the scan.", { count: page.warning_count }));
    else write(libraryStatus, songRows().length ? "" : search.value.trim() ? t("No library match") : t("No songs found."));
}


// The host sets how a song shows on the Songs page, apart from its file name.
function detailsButton(song) {
    const control = document.createElement("button");
    control.type = "button";
    control.disabled = !live;
    control.textContent = t("Edit");
    control.setAttribute("aria-label", t("Edit details of {title}", { title: song.title }));
    control.setAttribute("aria-haspopup", "dialog");
    control.addEventListener("click", () => {
        songDetailsTitle.value = songTitle(song);
        songDetailsArtist.value = songArtist(song) ?? "";
        songDetailsDialog.dataset.songId = song.song_id;
        // Only downloads have a YouTube video to ask about.
        reparseSongTitle.hidden = !titleParser;
        refreshSongDetails.hidden = !downloadVideoId(`https://youtu.be/${song.song_id.match(/ \[([A-Za-z0-9_-]{11})(?: [^\]]*)?\]\.mp4$/i)?.[1] ?? ""}`);
        songDetailsDialog.showModal();
        songDetailsTitle.select();
    });
    return control;
}

function renameButton(song) {
    const control = document.createElement("button");
    control.type = "button";
    control.disabled = !live;
    control.textContent = t("Rename");
    control.setAttribute("aria-label", t("Rename {title}", { title: song.title }));
    control.setAttribute("aria-haspopup", "dialog");
    control.addEventListener("click", () => {
        renameSongTitle.setCustomValidity("");
        renameSongTitle.value = song.title;
        renameSongDialog.dataset.songId = song.song_id;
        renameSongDialog.showModal();
        renameSongTitle.select();
    });
    return control;
}

function deleteButton(song) {
    const control = document.createElement("button");
    control.type = "button";
    control.disabled = !live;
    control.textContent = t("Delete");
    control.setAttribute("aria-label", t("Delete {title}", { title: song.title }));
    control.setAttribute("aria-haspopup", "dialog");
    control.addEventListener("click", () => {
        deleteSongDialog.dataset.songId = song.song_id;
        write(deleteSongTarget, song.song_id);
        deleteSongDialog.showModal();
    });
    return control;
}




// Chips narrow the full list too, so rows they leave out are set aside, not removed.
function applyFeedFilter() {
    for (const item of songRows()) {
        const song = librarySongs.get(item.dataset.songId);
        item.toggleAttribute("data-feed-hidden", Boolean(song) && !feedFilter(song));
    }
    // A letter with no song left under it goes too.
    for (const heading of songs.querySelectorAll(".letter-heading")) {
        let next = heading.nextElementSibling;
        while (next?.hasAttribute("data-feed-hidden")) next = next.nextElementSibling;
        heading.toggleAttribute("data-feed-hidden", !next?.classList.contains("row"));
    }
    writeLibraryCount();
}

function writeLibraryCount() {
    const shown = Array.from(songRows()).filter(item => !item.hasAttribute("data-feed-hidden")).length;
    write(libraryCount, t("{count} songs", { count: shown }) + (nextOffset === null ? "" : "+"));
}

// The feed shows the whole library while nothing narrows the list: no search,
// the default order and every folder.
function showFeed(page) {
    const browsing = !search.value.trim() && librarySort.value === "title_asc" && !libraryFolder.value;
    if (!browsing || page.next_offset !== null || !page.songs.length) {
        feed.hide();
        return;
    }
    feed.show(page.songs, page.sung_tonight ?? []);
}

// When a song ends, the Sung tonight and Room favourites rows change. Refresh
// only the feed, so the list under it keeps its place.
let feedSong = null;
async function refreshFeed(entry) {
    if (entry === feedSong) return;
    const ended = feedSong !== null;
    feedSong = entry;
    if (!ended || !live || !feed.visible() || browseRequest) return;
    try {
        const params = new URLSearchParams({ q: "", offset: "0", sort: "title_asc" });
        const response = await fetch(`/library?${params}`, { cache: "no-store", headers: session.authorizationHeaders() });
        if (!response.ok || browseRequest) return;
        const page = await response.json();
        if (page.catalog_revision === libraryRevision && feed.visible()) {
            showFeed(page);
            markQueued();
        }
    } catch {
        // The next browse redraws the feed.
    }
}

function endSkeleton() {
    clearTimeout(skeletonTimer);
    librarySkeleton.hidden = true;
}

async function browse(offset = 0) {
    clearTimeout(searchTimer);
    searchTimer = null;
    if (!live) return;
    browseRequest?.abort();
    const request = new AbortController();
    browseRequest = request;
    if (offset === 0) {
        nextOffset = null;
        more.hidden = true;
        songs.replaceChildren();
        write(libraryStatus, t("Loading songs…"));
        // UI08: placeholder rows only when the library takes a moment, so a quick search never flickers.
        clearTimeout(skeletonTimer);
        skeletonTimer = setTimeout(() => { librarySkeleton.hidden = false; }, 150);
    }
    more.disabled = true;
    const params = new URLSearchParams({ q: search.value, offset: String(offset), sort: librarySort.value });
    if (libraryFolder.value) params.set("folder", libraryFolder.value === "/" ? "" : libraryFolder.value);

    try {
        const response = await fetch(`/library?${params}`, { signal: request.signal, cache: "no-store", headers: session.authorizationHeaders() });
        if (!response.ok) throw new Error("Search failed");
        const page = await response.json();
        if (browseRequest !== request || request.signal.aborted) return;
        if (offset === 0 ? !updateFolders(page.folders) : page.catalog_revision !== libraryRevision) {
            void browse();
            return;
        }
        const waited = offset === 0 && !librarySkeleton.hidden;
        if (offset === 0) endSkeleton();
        renderLibrary(page, offset);
        if (waited && motionAllowed()) {
            [...songs.children].slice(0, 8).forEach((item, index) => item.animate(
                [{ opacity: 0, transform: "translateY(6px)" }, { opacity: 1, transform: "none" }],
                { duration: 200, delay: index * 40, easing: "ease-out", fill: "backwards" }));
        }
        if (offset === 0) showFeed(page);
        markQueued();
        renderYoutube();
        if (offset === 0 && searchOnResults) {
            searchOnResults = false;
            void youtubeView.searchIfNoMatch()?.then(syncDownloadControls);
        }
    } catch {
        if (!request.signal.aborted) write(libraryStatus, t("Search unavailable. Try again."));
    } finally {
        if (browseRequest === request) {
            endSkeleton();
            browseRequest = null;
            more.disabled = !live;
        }
    }
}


const youtubeView = createYoutube({
    t,
    search,
    elements: {
        youtube,
        heading: youtubeHeading,
        term: youtubeTerm,
        availability: youtubeAvailability,
        searchButton: youtubeSearch,
        status: youtubeStatus,
        results: youtubeResults,
        downloadForm,
        downloadSubmit,
    },
    isLive: () => live,
    downloadsAvailable: () => downloadsAvailable,
    libraryHasResults: () => songRows().length > 0,
    authorizationHeaders: () => session.authorizationHeaders(),
    resultRow: ({ title, url }) => row(title, "YouTube", [
        button(t("Download & queue"), { type: "download_and_queue", url }, t("Download {title} and add it to the queue", { title }), "add"),
    ]),
    afterResults: () => syncControls(),
});

function renderYoutube() {
    youtubeView.render();
    syncDownloadControls();
}

function resetYoutube() {
    youtubeView.reset();
    syncDownloadControls();
}


const lanHost = location.pathname === "/host";
const localHost = document.body.classList.contains("local-host");
const joinPrompt = lanHost || document.body.classList.contains("guest-phone") ? pick("join-prompt") : null;
const hostAccess = pick("host-access");
// With a host PIN set, Show Host controls asks for it first; the server still decides.
const hostPin = createHostPin({
    t,
    headers: () => session.authorizationHeaders(),
    go: () => location.assign("/host"),
});
hostAccess.querySelector("a").addEventListener("click", event => {
    event.preventDefault();
    hostPin.open();
});
pick("return-guest").hidden = !lanHost;
function invitationFromFragment() {
    const value = new URLSearchParams(location.hash.slice(1)).get("invite");
    return /^[0-9a-f]{32}$/i.test(value ?? "") ? value : null;
}
joinPrompt?.addEventListener("cancel", event => event.preventDefault());
window.addEventListener("hashchange", () => {
    if (joinPrompt && invitationFromFragment()) location.reload();
});
const session = createSessionClient({
    socketPath: lanHost ? "/host/ws" : "/ws",
    requiresInvitation: Boolean(joinPrompt),
    invitation: joinPrompt ? invitationFromFragment() : null,
    onAdmitted() {
        if (invitationFromFragment()) history.replaceState(null, "", location.pathname + location.search);
    },
    onState(model, identity) {
        if (lanHost && identity.role === "guest") {
            location.replace("/");
            return;
        }
        render(model, identity);
    },
    onStatus(status) {
        live = status === "Live";
        feed.setLive(live);
        lyricStyle.setLive(live);
        hostAccess.hidden = !live || lanHost || localHost;
        if (joinPrompt && status === "Join required" && !joinPrompt.open) joinPrompt.showModal();
        if (live && joinPrompt?.open) joinPrompt.close();
        connection.dataset.live = String(live);
        write(connection, t(status));
        if (!live) {
            instrumentals = null;
            instrumentalCacheFull = false;
            librarySpace = null;
            audioSelection = null;
            seekRange = null;
            confirmedTuning = null;
            confirmedLoop = null;
            confirmedSubtitles = null;
            confirmedLyrics = null;
            lyricRetrieval = null;
            lyricQueryToken = null;
            normalization = null;
            normalizationSettings = null;
            renderNormalizationSettings();
            lyricStyle.update(null);
            loudness = null;
            qualities.clear();
            refreshLoudness();
            seekGesture = null;
            browseRequest?.abort();
            hostJobs = [];
            if (downloadJobs) downloadJobs.hidden = true;
        }
        refreshInstrumentals();
        resetYoutube();
        syncControls();
    },
    onNotice: message => showNotice(t(message)),
    onBuild: build => about.setBuild(build),
    // This page is older than the server now; new controls and fixes need a reload.
    onUpdated: () => showNotice(t("Karustoke was updated"), "reload"),
    onEnded: night => about.ended(night),
    onLost: () => about.lost(),
    onAccepted: showAccepted,
    onNewSession() {
        joinedFresh = true;
        // Job IDs start again in a new server session.
        seenDownload = null;
        shownDownload = null;
        try {
            sessionStorage.removeItem(seenDownloadKey);
        } catch {
            // Nothing stored.
        }
        downloadProgress = null;
        downloadCopy = null;
        rejectedDownload = null;
        renderDownload();
    },
    onRejected(reason, intent) {
        if (intent?.type === "leave_session") {
            if (leavingMemory) rememberSinger(localStorage, leavingMemory);
            leavingMemory = null;
            showNotice(reason === "singer_on_mic" ? t("You can leave once your song ends.") : t("Couldn’t leave just now. Try again."));
            return true;
        }
        if (["set_normalization_parameter", "reset_normalization"].includes(intent?.type)) renderNormalizationSettings();
        if (["seek", "set_practice_loop", "clear_practice_loop"].includes(intent?.type)) renderSeek();
        if (["select_subtitle", "set_lyric_offset"].includes(intent?.type)) renderSubtitles();
        if (intent?.type === "select_audio") renderAudio();
        if (intent?.type === "undo_skip") {
            showNotice(t("Couldn’t undo the skip. The next song has already moved on."));
            return true;
        }
        if (["set_pitch", "set_tempo", "set_video_offset"].includes(intent?.type)) renderTuning();
        if (intent?.type !== "request_download_and_queue") return false;
        rejectedDownload = {
            key: `rejected:${++rejectionCount}`,
            message: downloadRejectionMessages[reason] ?? t("Couldn’t request the download."),
            copy: { ...intent, video_id: downloadVideoId(intent.url) },
            retry: ["download_queue_full", "busy", "conflict"].includes(reason) ? intent : null,
        };
        renderDownload();
        return true;
    },
    onCatalog() {
        if (deleteSongDialog.open) {
            deleteSongDialog.close();
            showNotice(t("The library changed. Review the song before deleting."));
        }
        return browse();
    },
    onLoudness(frame) {
        if (frame.type === "normalization_settings") {
            normalizationSettings = frame.settings;
            renderNormalizationSettings();
        } else if (frame.type === "normalization") {
            normalization = frame;
            renderNormalization();
        } else if (frame.type === "loudness_catalog") {
            loudness = { original: new Map(Object.entries(frame.original)), instrumental: new Map(Object.entries(frame.instrumental)) };
            refreshLoudness();
        } else if (frame.type === "media_quality_changed") {
            qualities.set(frame.song_id, frame.quality);
            refreshQuality(frame.song_id);
        } else if (loudness) {
            loudness[frame.mode].set(frame.song_id, frame.analysis);
            refreshLoudness(frame.song_id);
        }
    },
    onSubtitles(frame) {
        if (frame.type === "lyric_style") {
            lyricStyle.update(frame);
            return;
        }
        if (frame.type === "lyrics") lyricRetrieval = frame;
        else if (frame.type === "lyric_timing") confirmedLyrics = frame;
        else if (frame.type === "lyric_lines") lyricLines = frame;
        else confirmedSubtitles = frame;
        renderSubtitles();
    },
    onTuning(frame) {
        if (frame.type === "pitch_tempo") {
            confirmedTuning = frame;
            continueTuningReset();
            renderTuning();
            renderSeek();
        } else if (frame.type === "practice_loop") {
            confirmedLoop = frame;
            renderSeek();
        } else if (frame.play_token === confirmedTuning?.play_token) {
            showNotice(t("Couldn’t change the shared playback settings."));
        }
    },
    onSeek(frame) {
        if (frame.type === "seek_range") {
            seekRange = frame;
            renderSeek();
        } else if (frame.type === "waveform") {
            if (waveforms?.play_token !== frame.play_token) waveforms = { play_token: frame.play_token, modes: new Map() };
            waveforms.modes.set(frame.mode, frame.peaks);
            renderSeek();
        } else if (frame.play_token === seekRange?.play_token) {
            renderSeek();
            showNotice(t("Couldn’t seek in the current song."));
        }
    },
    onAudio(frame) {
        if (frame.type === "audio_selection") {
            // When the session moves to Instrumental by itself, say why the sound changed.
            if (autoSwitched(audioSelection, frame)) showNotice(t("Switched to Instrumental"), "undoInstrumental");
            audioSelection = frame;
            renderAudio();
            renderNormalization();
            renderSeek();
        } else if (frame.play_token === audioSelection?.play_token) {
            showNotice(t("Couldn’t switch the shared audio."));
        }
    },
    onLibrarySpace(frame) {
        librarySpace = frame;
        renderLibrarySpace();
    },
    onInstrumental(frame) {
        if (frame.type === "instrumentals") {
            instrumentals = new Map(Object.entries(frame.songs));
            // A snapshot starts from room in the cache; a full cache is sent right after it.
            instrumentalCacheFull = false;
            refreshInstrumentals();
            refreshLoudness();
        } else if (frame.type === "instrumental_cache_full") {
            instrumentalCacheFull = frame.full === true;
            refreshInstrumentals();
        } else if (instrumentals) {
            instrumentals.set(frame.song_id, frame.status);
            refreshInstrumentals(frame.song_id);
            refreshLoudness(frame.song_id);
        }
    },
    onDownload(frame) {
        switch (frame.type) {
            case "downloads_available":
                downloadsAvailable = true;
                renderYoutube();
                break;
            case "download_status":
                if (frame.job_id !== downloadProgress?.job_id || frame.status !== downloadProgress?.status) {
                    rejectedDownload = null;
                    downloadCopy = null;
                }
                downloadProgress = frame;
                renderDownload();
                break;
            case "download_details":
                if (frame.copy.job_id === downloadProgress?.job_id) {
                    downloadCopy = frame.copy;
                    renderDownload();
                }
                break;
            case "download_queue":
            case "download_queue_with_options":
                hostJobs = frame.jobs;
                renderDownloadJobs();
                break;
        }
    },
});

originalAudio.addEventListener("click", () => selectAudio("original"));
instrumentalAudio.addEventListener("click", () => selectAudio("instrumental"));

function setSearch(value) {
    search.value = value;
    search.dispatchEvent(new Event("input"));
}

search.addEventListener("input", () => {
    searchClear.hidden = !search.value;
    searchOnResults = false;
    clearTimeout(searchTimer);
    browseRequest?.abort();
    nextOffset = null;
    songs.replaceChildren();
    if (search.value.trim()) feed.hide();
    more.hidden = true;
    write(libraryStatus, t("Searching…"));
    resetYoutube();
    searchTimer = setTimeout(() => browse(), 180);
});
// With the keyboard up, the search hides the brand row, heading and tab bar so results get the room.
// A keyboard counts as up when the visible viewport has shrunk well below its tallest height. Showing
// them again waits a moment, so the layout does not move under a finger that just left the field.
let tallestViewport = 0;
let searchingTimer = null;
function updateSearching() {
    const viewport = globalThis.visualViewport;
    const height = viewport?.height ?? innerHeight;
    tallestViewport = Math.max(tallestViewport, height);
    const keyboard = viewport ? height < tallestViewport * 0.8 : true;
    const searching = document.activeElement === search && keyboard;
    clearTimeout(searchingTimer);
    if (searching) document.body.dataset.searching = "";
    else if ("searching" in document.body.dataset) searchingTimer = setTimeout(() => delete document.body.dataset.searching, 250);
}
search.addEventListener("focus", updateSearching);
search.addEventListener("blur", updateSearching);
globalThis.visualViewport?.addEventListener("resize", updateSearching);
addEventListener("orientationchange", () => { tallestViewport = 0; });
searchClear.addEventListener("click", () => {
    setSearch("");
    search.focus();
});
// The keyboard's search key closes the keyboard and, with no library match, searches YouTube.
// A search typed just before it waits for the library's answer first.
pick("search-form").addEventListener("submit", event => {
    event.preventDefault();
    search.blur();
    if (searchTimer !== null || browseRequest) {
        searchOnResults = true;
        return;
    }
    void youtubeView.searchIfNoMatch()?.then(syncDownloadControls);
});
librarySort.addEventListener("change", () => browse());
libraryFolder.addEventListener("change", () => browse());
more.addEventListener("click", () => {
    if (nextOffset !== null) browse(nextOffset);
});

for (const choice of pictureChoices) {
    choice.addEventListener("click", () => dispatch({ type: "select_picture", picture: Number(choice.dataset.picture) }));
}
profileButton.addEventListener("click", () => sessionSheet.showModal());
nameForm.addEventListener("submit", event => {
    event.preventDefault();
    const name = nameField.value;
    if (!name.trim() || [...name].length > 80) {
        showNotice(t("Enter a name of 1–80 characters."));
        return;
    }
    announcedName = name;
    dispatch({ type: "rename_self", name });
});
nameField.addEventListener("input", () => {
    saveName.disabled = !live || !savableName(nameField.value, committedName);
    showSameName(nameSame, nameField.value);
});

youtubeSearch.addEventListener("click", () => void youtubeView.search().then(syncDownloadControls));
downloadSubmit.addEventListener("click", () => {
    const link = youtubeLink(search.value);
    if (link) dispatch({ type: "download_and_queue", url: link });
});

retryDownload.addEventListener("click", () => {
    if (downloadRetryIntent && dispatch(downloadRetryIntent)) downloadDetails.close();
});

function tune(intent) {
    if (confirmedTuning && !confirmedTuning.changing && playable()) {
        dispatch({ ...intent, play_token: confirmedTuning.play_token });
    }
}
pitchDown.addEventListener("click", () => tune({ type: "set_pitch", semitones: confirmedTuning.semitones - 1 }));
pitchUp.addEventListener("click", () => tune({ type: "set_pitch", semitones: confirmedTuning.semitones + 1 }));
tempoDown.addEventListener("click", () => tune({ type: "set_tempo", percent: Math.max(SETTINGS.tempoMin, confirmedTuning.tempo_percent - 5) }));
tempoUp.addEventListener("click", () => tune({ type: "set_tempo", percent: Math.min(SETTINGS.tempoMax, confirmedTuning.tempo_percent + 5) }));
videoEarlier.addEventListener("click", () => tune({ type: "set_video_offset", offset_ms: confirmedTuning.video_offset_ms - 50 }));
videoLater.addEventListener("click", () => tune({ type: "set_video_offset", offset_ms: confirmedTuning.video_offset_ms + 50 }));
videoReset.addEventListener("click", () => tune({ type: "set_video_offset", offset_ms: 0 }));
function continueTuningReset() {
    if (resettingTuning === null) return;
    const step = confirmedTuning?.play_token === resettingTuning ? tuningResetStep(confirmedTuning) : null;
    if (step) tune(step);
    else if (!confirmedTuning?.changing) resettingTuning = null;
    renderTuning();
}
tuningReset.addEventListener("click", () => {
    if (!confirmedTuning || !playable()) return;
    resettingTuning = confirmedTuning.play_token;
    continueTuningReset();
});

for (const opener of [openFindLyrics, findLyricsEmpty]) {
    opener.addEventListener("click", () => openFindLyricsSheet());
}
findLyrics.addEventListener("click", () => {
    if (!findLyrics.disabled && confirmedSubtitles && lyricQuery.value.trim()) {
        dispatch({ type: "find_lyrics", play_token: confirmedSubtitles.play_token, query: lyricQuery.value.trim() });
    }
});
lyricQuery.addEventListener("input", () => {
    lyricQueryTyped = lyricQuery.value.trim() !== lyricQueryText(lyricParts);
    renderLyricParts(lyricQuery.disabled);
});
lyricPartsReset.addEventListener("click", useLyricParts);
lyricCandidates.addEventListener("change", () => renderChooseLyrics(lyricQuery.disabled));
lyricSearchEdit.addEventListener("click", () => {
    lyricSearchFolded = false;
    lyricSearchForm.hidden = false;
    lyricSearchSummary.hidden = true;
    lyricQuery.focus();
});
lyricQuery.addEventListener("keydown", event => {
    if (event.key === "Enter") { event.preventDefault(); findLyrics.click(); }
});
chooseLyrics.addEventListener("click", () => {
    if (!chooseLyrics.disabled && confirmedSubtitles) {
        dispatch({ type: "choose_lyrics", play_token: confirmedSubtitles.play_token, candidate_id: Number(lyricCandidates.querySelector("input:checked")?.value) });
    }
});
subtitleSelect.addEventListener("change", () => {
    if (!subtitleSelect.disabled && confirmedSubtitles) {
        dispatch({ type: "select_subtitle", play_token: confirmedSubtitles.play_token, track_id: Number(subtitleSelect.value) });
    }
    renderSubtitles();
});
function adjustLyrics(offset) {
    if (confirmedLyrics && lyricsEditable && !subtitleSelect.disabled) {
        dispatch({ type: "set_lyric_offset", play_token: confirmedLyrics.play_token,
            track_id: confirmedLyrics.track_id, offset_ms: Math.max(-lyricLimitMs(), Math.min(lyricLimitMs(), offset)) });
    }
}
for (const [control, step] of lyricSteps) {
    control.addEventListener("click", () => adjustLyrics(confirmedLyrics.offset_ms + step));
}
lyricReset.addEventListener("click", () => adjustLyrics(0));

seek.addEventListener("pointerdown", () => { seekGesture = seekRange?.play_token ?? null; });
seek.addEventListener("pointercancel", () => { seekGesture = null; renderSeek(); });
seek.addEventListener("pointerup", () => {
    // Native ranges may fire change after pointerup.
    requestAnimationFrame(() => {
        if (seekGesture === null) return;
        seekGesture = null;
        renderSeek();
    });
});
seek.addEventListener("keydown", () => { seekGesture = null; });
seek.addEventListener("input", () => {
    seek.setAttribute("aria-valuetext", formatPosition(seek.valueAsNumber));
    write(time, formatPosition(seek.valueAsNumber));
    if (!seekRange) return;
    sound.style.setProperty("--head", `${100 * seek.valueAsNumber / seekRange.duration_ms}%`);
    paintWave(view?.playback.position_ms ?? 0, seek.valueAsNumber, seekRange.duration_ms);
    seekBubble.hidden = seekGesture === null;
    write(seekBubble, formatPosition(seek.valueAsNumber));
});
if (typeof ResizeObserver === "function") new ResizeObserver(() => renderSeek()).observe(sound);
seek.addEventListener("change", () => {
    const token = seekGesture ?? seekRange?.play_token;
    const target = seek.valueAsNumber;
    seekGesture = null;
    if (!seek.disabled && token === seekRange?.play_token && seekTo(target)) return;
    renderSeek();
});
seekBack.addEventListener("click", () => seekTo((view?.playback.position_ms ?? 0) - 5000));
seekForward.addEventListener("click", () => seekTo((view?.playback.position_ms ?? 0) + 5000));
loopButton.addEventListener("click", () => {
    if (!seekRange || !playable()) return;
    if (loopActive()) {
        dispatch({ type: "clear_practice_loop", play_token: seekRange.play_token });
        return;
    }
    const end = Math.max(10000, Math.floor((view.playback.position_ms ?? 0) / 1000) * 1000);
    setLoop(Math.max(0, end - 10000), Math.min(end, seekRange.duration_ms));
});
for (const slider of [loopStart, loopEnd]) {
    slider.addEventListener("input", () => {
        write(slider === loopStart ? loopStartTime : loopEndTime, formatPosition(Number(slider.value)));
    });
    slider.addEventListener("change", () => {
        if (!loopActive()) return;
        const start = slider === loopStart ? Number(slider.value) : confirmedLoop.range.start_ms;
        const end = slider === loopEnd ? Number(slider.value) : confirmedLoop.range.end_ms;
        setLoop(start, end);
    });
}

pause.addEventListener("click", () => dispatch({ type: view.playback.type === "paused" ? "resume" : "pause" }));
restart.addEventListener("click", () => dispatch({ type: "restart" }));
skip.addEventListener("click", () => {
    skippedTitle = view?.playback.entry?.title ?? "";
    dispatch({ type: "skip" });
});

entryUp.addEventListener("click", () => {
    const pending = view.pending;
    const index = pending.findIndex(entry => entry.entry_id === selectedEntry);
    if (index < 1) return;
    entryDialog.close();
    dispatch({ type: "reorder", entry: selectedEntry, after: pending[index - 2]?.entry_id ?? null }, revision);
});
entryDown.addEventListener("click", () => {
    const pending = view.pending;
    const index = pending.findIndex(entry => entry.entry_id === selectedEntry);
    if (index < 0 || index + 1 >= pending.length) return;
    entryDialog.close();
    dispatch({ type: "reorder", entry: selectedEntry, after: pending[index + 1].entry_id }, revision);
});
entryCancelDownload.addEventListener("click", () => {
    const jobId = Number(entryCancelDownload.dataset.jobId);
    if (!live || !isHost() || !jobId) return;
    entryDialog.close();
    dispatch({ type: "cancel_download", job_id: jobId });
});
entryRemove.addEventListener("click", () => {
    const entry = view.pending.find(pending => pending.entry_id === selectedEntry);
    if (!entry) return;
    entryDialog.close();
    const own = entry.singer_id === member.clientId;
    dispatch({ type: own ? "remove_own_entry" : "remove_any_entry", entry: entry.entry_id });
});

pick("confirm-delete-song").addEventListener("click", () => {
    if (!live || !deleteSongDialog.open || !isHost()) return;
    deleteSongDialog.close();
    dispatch({ type: "delete_song", song_id: deleteSongDialog.dataset.songId }, revision);
});
pick("cancel-rename-song").addEventListener("click", () => renameSongDialog.close());
pick("rename-song-form").addEventListener("submit", event => {
    event.preventDefault();
    if (!live || !renameSongDialog.open || !isHost()) return;
    const title = renameSongTitle.value;
    if (!title.trim() || new TextEncoder().encode(title).length > 251) {
        renameSongTitle.setCustomValidity(t("Enter a shorter, nonempty title."));
        renameSongTitle.reportValidity();
        return;
    }
    renameSongDialog.close();
    dispatch({ type: "rename_song", song_id: renameSongDialog.dataset.songId, title });
});
renameSongTitle.addEventListener("input", () => renameSongTitle.setCustomValidity(""));
pick("cancel-rename-singer").addEventListener("click", () => renameSingerDialog.close());
pick("rename-singer-form").addEventListener("submit", event => {
    event.preventDefault();
    if (!live || !renameSingerDialog.open || !isHost()) return;
    const name = renameSingerName.value;
    if (!name.trim() || [...name].length > 80) {
        renameSingerName.setCustomValidity(t("Enter a name of 1–80 characters."));
        renameSingerName.reportValidity();
        return;
    }
    renameSingerDialog.close();
    dispatch({ type: "rename_singer", singer: Number(renameSingerDialog.dataset.singerId), name });
});
renameSingerName.addEventListener("input", () => renameSingerName.setCustomValidity(""));
pick("confirm-remove-singer").addEventListener("click", () => {
    if (!live || !removeSingerDialog.open || !isHost()) return;
    removeSingerDialog.close();
    dispatch({ type: "remove_singer", singer: Number(removeSingerDialog.dataset.singerId) }, revision);
});
redownloadSheet.confirm.addEventListener("click", () => {
    if (!live || !redownloadSheet.dialog.open || !isHost()) return;
    redownloadSheet.dialog.close();
    dispatch({ type: "redownload_song", song_id: redownloadSheet.dialog.dataset.songId }, revision);
});
queueForSinger.addEventListener("change", () => {
    if (queueForSinger.value === NEW_SINGER) {
        queueForSinger.value = String(queueForChoice ?? member?.clientId);
        openAddSinger();
        return;
    }
    queueForChoice = Number(queueForSinger.value);
});
addPhoneless.addEventListener("click", openAddSinger);
leaveSession.addEventListener("click", () => {
    if (live && !isHost()) leaveSheet.dialog.showModal();
});
leaveSheet.dialog.querySelector("[data-close]").addEventListener("click", () => leaveSheet.dialog.close());
leaveSheet.confirm.addEventListener("click", () => {
    if (!live || isHost() || !leaveSheet.dialog.open) return;
    leaveSheet.dialog.close();
    sessionSheet.close();
    leavingMemory = rememberedSinger(localStorage);
    forgetSinger(localStorage);
    if (!dispatch({ type: "leave_session" }) && leavingMemory) {
        rememberSinger(localStorage, leavingMemory);
        leavingMemory = null;
    }
});
renameSingerName.addEventListener("input", () => {
    saveSingerName.disabled = !live || !savableName(renameSingerName.value, singerName(Number(renameSingerDialog.dataset.singerId)));
    showSameName(renameSame, renameSingerName.value, Number(renameSingerDialog.dataset.singerId));
});
for (const sheet of [namePrompt, addSinger]) {
    sheet.field.addEventListener("input", () => {
        sheet.button.disabled = !live || !savableName(sheet.field.value, "");
        showSameName(sheet.same, sheet.field.value);
    });
}
namePrompt.later.addEventListener("click", () => namePrompt.dialog.close());
namePrompt.form.addEventListener("submit", event => {
    event.preventDefault();
    const name = namePrompt.field.value;
    if (!sendName(namePrompt.field, name)) return;
    namePrompt.dialog.close();
    dispatch({ type: "rename_self", name });
    const picture = namePrompt.pictures.value();
    if (picture !== singerPicture(member?.clientId)) dispatch({ type: "select_picture", picture });
});
addSinger.form.addEventListener("submit", event => {
    event.preventDefault();
    const name = addSinger.field.value;
    if (!live || !isHost() || !sendName(addSinger.field, name)) return;
    addSinger.dialog.close();
    dispatch({ type: "add_singer", name, picture: addSinger.pictures.value() });
});
addSinger.dialog.querySelector(".close").addEventListener("click", () => addSinger.dialog.close());
entrySinger.addEventListener("change", () => {
    if (!live || !isHost() || selectedEntry === null) return;
    dispatch({ type: "set_entry_singer", entry: selectedEntry, singer: Number(entrySinger.value) });
});
pick("cancel-song-details").addEventListener("click", () => songDetailsDialog.close());
function sendSongDetails(title, artist) {
    if (!live || !songDetailsDialog.open || !isHost()) return;
    songDetailsDialog.close();
    dispatch({ type: "edit_song_details", song_id: songDetailsDialog.dataset.songId, title, artist });
}
pick("song-details-form").addEventListener("submit", event => {
    event.preventDefault();
    sendSongDetails(songDetailsTitle.value, songDetailsArtist.value);
});
pick("reset-song-details").addEventListener("click", () => sendSongDetails("", ""));
reparseSongTitle.addEventListener("click", () => {
    if (!live || !songDetailsDialog.open || !isHost()) return;
    songDetailsDialog.close();
    dispatch({ type: "reparse_title", song_id: songDetailsDialog.dataset.songId });
});
titleParserPause.addEventListener("click", () => {
    if (!live || !titleParser || !isHost()) return;
    titleParserPause.disabled = true;
    dispatch({ type: "pause_title_parser", paused: !titleParser.paused });
});
refreshSongDetails.addEventListener("click", () => {
    if (!live || !songDetailsDialog.open || !isHost()) return;
    songDetailsDialog.close();
    dispatch({ type: "refresh_song_details", song_id: songDetailsDialog.dataset.songId });
});
normalizationToggle.addEventListener("change", () => dispatch({ type: "set_normalization", enabled: normalizationToggle.checked }));
joinQr.addEventListener("click", () => dispatch({ type: "set_join_qr", visible: view?.join_qr !== true }));
streakCounter.addEventListener("click", () => dispatch({ type: "show_streak_counter", shown: view?.streak_counter !== true }));
rescan.addEventListener("click", () => dispatch({ type: "rescan_library" }));
clearQueue.addEventListener("click", () => clearQueueDialog.showModal());
pick("confirm-clear-queue").addEventListener("click", () => {
    if (!clearQueueDialog.open || clearQueue.disabled) return;
    clearQueueDialog.close();
    dispatch({ type: "clear_queue" }, revision);
});
volume.addEventListener("input", () => write(volumeValue, `${volume.value}%`));
volume.addEventListener("change", () => dispatch({ type: "set_volume", percent: Number(volume.value) }));
window.addEventListener("online", () => session.resync());

const about = createAbout({
    t,
    pick,
    authorizationHeaders: () => session.authorizationHeaders(),
    showNotice,
    onRetry: () => session.retry(),
});
session.start();
