export const TOKEN_KEY = "karaoke.session-token.v1";

function isRevision(value) {
    return Number.isSafeInteger(value) && value >= 0;
}

export function installSnapshot(frame) {
    const state = frame.state;
    if (!isRevision(frame.revision) || !state?.playback || !Array.isArray(state.pending)
        || !Array.isArray(state.singers)) {
        return null;
    }
    return { revision: frame.revision, state };
}

function moveEntry(pending, id, after) {
    const entry = pending.find(item => item.entry_id === id);
    if (!entry || id === after) return null;

    const next = pending.filter(item => item.entry_id !== id);
    const anchor = after === null ? -1 : next.findIndex(item => item.entry_id === after);
    if (after !== null && anchor === -1) return null;
    next.splice(anchor + 1, 0, entry);
    return next;
}

function applyEvent(state, event) {
    const playback = state.playback;
    switch (event.type) {
        case "entry_added":
            if (playback.entry?.entry_id === event.entry.entry_id
                || state.pending.some(entry => entry.entry_id === event.entry.entry_id)) return null;
            return { ...state, pending: [...state.pending, event.entry] };
        case "entry_ready": {
            const ready = event.entry;
            if (!ready?.song_id || ready.downloading ||
                !state.pending.some(entry => entry.entry_id === ready.entry_id && entry.downloading)) return null;
            return { ...state, pending: state.pending.map(entry => entry.entry_id === ready.entry_id ? ready : entry) };
        }
        case "entry_removed":
            if (!state.pending.some(entry => entry.entry_id === event.entry_id)) return null;
            return { ...state, pending: state.pending.filter(entry => entry.entry_id !== event.entry_id) };
        case "entry_reordered": {
            const pending = moveEntry(state.pending, event.entry_id, event.after);
            return pending ? { ...state, pending } : null;
        }
        case "pending_cleared":
            return { ...state, pending: [] };
        case "entry_singer_changed":
            if (!state.pending.some(entry => entry.entry_id === event.entry_id)) return null;
            return {
                ...state,
                pending: state.pending.map(entry => entry.entry_id === event.entry_id ? { ...entry, singer_id: event.singer_id } : entry),
            };
        case "singer_removed":
            return { ...state, singers: state.singers.filter(singer => singer.client_id !== event.singer_id) };
        case "playback_loading":
            if (playback.entry?.entry_id !== event.entry.entry_id
                && !state.pending.some(entry => entry.entry_id === event.entry.entry_id)) return null;
            return {
                ...state,
                playback: { type: "loading", entry: event.entry },
                pending: state.pending.filter(entry => entry.entry_id !== event.entry.entry_id),
            };
        case "playback_started":
            if (playback.type !== "loading") return null;
            return { ...state, playback: { ...playback, type: "playing", position_ms: 0 } };
        case "playback_paused":
            if (playback.type !== "playing") return null;
            return { ...state, playback: { ...playback, type: "paused" } };
        case "playback_resumed":
            if (playback.type !== "paused") return null;
            return { ...state, playback: { ...playback, type: "playing" } };
        case "playback_idle":
            return { ...state, playback: { type: "idle" }, streak: null, ...(state.join_qr === undefined ? {} : { join_qr: false }) };
        case "playback_position":
            if (playback.type !== "paused" && playback.type !== "playing") return null;
            return { ...state, playback: { ...playback, position_ms: event.position_ms } };
        case "volume_changed":
            return { ...state, volume: event.volume };
        case "join_qr_changed":
            return { ...state, join_qr: event.visible };
        case "singer_changed":
            return {
                ...state,
                singers: [...state.singers.filter(singer => singer.client_id !== event.singer.client_id), event.singer],
            };
        case "catalog_replaced":
        case "playback_failed":
            return state;
        default:
            return null;
    }
}

export function applyRevision(model, frame) {
    if (!model || !isRevision(frame.revision)) return { status: "resync" };
    if (frame.revision <= model.revision) return { status: "ignored" };
    if (frame.revision !== model.revision + 1 || !Array.isArray(frame.events)) return { status: "resync" };

    let state = model.state;
    let catalogChanged = false;
    let failure = null;
    for (const event of frame.events) {
        state = applyEvent(state, event);
        if (!state) return { status: "resync" };
        if (event.type === "catalog_replaced") catalogChanged = true;
        if (event.type === "playback_failed") failure = event.reason;
    }
    return { status: "applied", model: { state, revision: frame.revision }, catalogChanged, failure };
}

const rejectionText = {
    forbidden: "This connection cannot do that.",
    stale: "The session changed. Try again after it reconnects.",
    conflict: "The request ID was already used. Try again.",
    busy: "The server is busy. Try again shortly.",
    invalid_command: "The request was invalid.",
    unknown_song: "That song is no longer in the library.",
    entry_not_pending: "That request is no longer in the queue.",
    unknown_singer: "That singer has left the session.",
    singer_on_mic: "That singer is on the mic. Try again once their song ends.",
    self_anchor: "That request cannot move to its own position.",
    audio_unavailable: "The requested audio is unavailable for this song.",
    invalid_playback_state: "That control is unavailable right now.",
    download_unavailable: "Downloads are unavailable.",
    download_client_busy: "Wait for your current download to finish.",
    download_queue_full: "The download queue is full. Try again in a moment.",
    download_not_active: "That download has already ended.",
    downloads_blocked: "YouTube is blocking downloads from this server for now. Try again later.",
    library_unavailable: "The library is unavailable.",
    song_in_use: "This song is playing or queued. Try again once the requests have cleared.",
    library_name_conflict: "A video or subtitle name is already in use.",
    library_delete_failed: "Could not delete the song. Check subtitle ownership and library write permissions.",
    library_rename_failed: "Could not rename the song. Check the library files and write permissions.",
    internal: "The server could not complete the request.",
};

const failureText = {
    source_unavailable: "A song file could not be opened.",
    engine_exited: "The player exited unexpectedly.",
    engine_operation: "A playback operation failed.",
};

function browserSocket(path) {
    const scheme = globalThis.location.protocol === "https:" ? "wss:" : "ws:";
    return new WebSocket(`${scheme}//${globalThis.location.host}${path}`);
}

function randomCommandId() {
    const words = crypto.getRandomValues(new Uint32Array(2));
    // JSON numbers can represent all 53 bits exactly. Random IDs keep tabs independent.
    return (words[0] & 0x1fffff) * 0x100000000 + words[1];
}

// About a minute of retries: 0.5, 1, 2 and 4 seconds, then every 5 seconds.
const LOST_AFTER_ATTEMPTS = 15;

function count(value) {
    return Number.isSafeInteger(value) && value >= 0 ? value : 0;
}

export function createSessionClient({
    socketPath = "/ws",
    makeSocket = () => browserSocket(socketPath),
    schedule = setTimeout,
    storage,
    requiresInvitation = false,
    invitation = null,
    onAdmitted = () => {},
    onState = () => {},
    onStatus = () => {},
    onNotice = () => {},
    onRejected = () => false,
    onAccepted = () => {},
    onNewSession = () => {},
    onCatalog = () => {},
    onDownload = () => {},
    onInstrumental = () => {},
    onAudio = () => {},
    onSeek = () => {},
    onTuning = () => {},
    onSubtitles = () => {},
    onLoudness = () => {},
    onLibrarySpace = () => {},
    onBuild = () => {},
    onUpdated = () => {},
    onEnded = () => {},
    onLost = () => {},
} = {}) {
    let socket = null;
    let ready = false;
    let started = false;
    let reconnectScheduled = false;
    let model = null;
    let identity = null;
    let rememberedToken = null;
    let authenticatedToken = null;
    let retryDelay = 500;
    // The server build this page first met. Another build after a reconnect means the server
    // was updated while this page stayed open.
    let firstBuild = null;
    // The night ended, or the server stopped answering: no more reconnecting until asked.
    let stopped = false;
    let failedAttempts = 0;
    const pending = new Map();

    function savedToken() {
        try {
            return (storage ?? globalThis.localStorage).getItem(TOKEN_KEY);
        } catch {
            return rememberedToken;
        }
    }

    function saveToken(token) {
        rememberedToken = token;
        try {
            const store = storage ?? globalThis.localStorage;
            if (token === null) store.removeItem(TOKEN_KEY);
            else store.setItem(TOKEN_KEY, token);
        } catch {
            // The current tab can still reconnect when browser storage is unavailable.
        }
    }

    function send(connection, frame) {
        connection.send(JSON.stringify({ protocol_version: 1, ...frame }));
    }

    function reconnect() {
        if (!started || reconnectScheduled || stopped) return;
        ready = false;
        identity = null;
        authenticatedToken = null;
        failedAttempts += 1;
        if (failedAttempts > LOST_AFTER_ATTEMPTS) {
            stopped = true;
            onStatus("Ended");
            onLost();
            return;
        }
        reconnectScheduled = true;
        onStatus("Reconnecting");
        if (pending.size) {
            onNotice("Connection interrupted. Check the queue after reconnecting before trying again.");
            pending.clear();
        }
        schedule(() => {
            reconnectScheduled = false;
            connect();
        }, retryDelay);
        retryDelay = Math.min(retryDelay * 2, 5000);
    }

    function receive(connection, submittedToken, data) {
        let frame;
        try {
            frame = JSON.parse(data);
            if (frame?.protocol_version !== 1) throw new Error("Unsupported protocol version");
            switch (frame.type) {
                case "welcome":
                    if (identity || !isRevision(frame.client_id) || !["host", "guest"].includes(frame.role)) {
                        throw new Error("Invalid welcome");
                    }
                    identity = { clientId: frame.client_id, role: frame.role };
                    authenticatedToken = frame.token ?? submittedToken;
                    if (typeof frame.build === "string") {
                        firstBuild ??= frame.build;
                        onBuild(frame.build);
                        if (frame.build !== firstBuild) onUpdated(frame.build);
                    }
                    if (frame.token) {
                        saveToken(frame.token);
                        onNewSession();
                    }
                    break;
                case "snapshot":
                    if (!identity) throw new Error("Snapshot before welcome");
                    model = installSnapshot(frame);
                    if (!model) throw new Error("Invalid snapshot");
                    ready = true;
                    failedAttempts = 0;
                    if (invitation) {
                        invitation = null;
                        onAdmitted();
                    }
                    retryDelay = 500;
                    onStatus("Live");
                    onState(model, identity);
                    onCatalog();
                    break;
                case "event": {
                    if (!ready) throw new Error("Event before snapshot");
                    const update = applyRevision(model, frame);
                    if (update.status === "resync") throw new Error("Revision gap");
                    if (update.status === "ignored") break;
                    model = update.model;
                    onState(model, identity);
                    if (update.catalogChanged) onCatalog();
                    if (update.failure) onNotice(failureText[update.failure] ?? "Playback failed.");
                    break;
                }
                case "audio_selection":
                case "audio_switch_failed":
                    if (ready) onAudio(frame);
                    break;
                case "streak":
                    // STK05: the streak the current song earns for its singer, or null.
                    if (ready) {
                        model = { ...model, state: { ...model.state, streak: frame.streak } };
                        onState(model, identity);
                    }
                    break;
                case "streak_counter":
                    // STK11: whether the TV shows the streak counter tonight, for the host's switch.
                    if (ready) {
                        model = { ...model, state: { ...model.state, streak_counter: frame.shown } };
                        onState(model, identity);
                    }
                    break;
                case "join_qr":
                    if (ready) {
                        model = { ...model, state: { ...model.state, join_qr: frame.visible } };
                        onState(model, identity);
                    }
                    break;
                case "subtitles":
                case "lyric_timing":
                case "lyric_lines":
                case "lyrics":
                case "lyric_style":
                    if (ready) onSubtitles(frame);
                    break;
                case "pitch_tempo":
                case "pitch_tempo_failed":
                case "practice_loop":
                    if (ready) onTuning(frame);
                    break;
                case "loudness_catalog":
                case "loudness_changed":
                case "media_quality_changed":
                case "normalization_settings":
                case "normalization":
                    if (ready) onLoudness(frame);
                    break;
                case "library_space":
                    if (ready) onLibrarySpace(frame);
                    break;
                case "seek_range":
                case "seek_failed":
                case "waveform":
                    if (ready) onSeek(frame);
                    break;
                case "instrumentals":
                case "instrumental_changed":
                case "instrumental_cache_full":
                    if (!ready) throw new Error("Instrumental update before snapshot");
                    onInstrumental(frame);
                    break;
                case "downloads_available":
                case "download_status":
                case "download_details":
                case "download_queue":
                case "download_queue_with_options":
                    if (!ready) throw new Error("Download update before snapshot");
                    onDownload(frame);
                    break;
                case "accepted": {
                    const intent = pending.get(frame.command_id);
                    pending.delete(frame.command_id);
                    if (model && frame.revision > model.revision) throw new Error("Receipt before revision");
                    if (intent) onAccepted(intent);
                    break;
                }
                case "rejected": {
                    const intent = pending.get(frame.command_id);
                    pending.delete(frame.command_id);
                    if (!onRejected(frame.reason, intent)) {
                        onNotice(rejectionText[frame.reason] ?? "The request was rejected.");
                    }
                    if (frame.reason === "stale") connection.close();
                    break;
                }
                case "pong":
                    break;
                case "session_ended":
                    stopped = true;
                    onStatus("Ended");
                    onEnded({
                        songs: count(frame.songs), singers: count(frame.singers),
                        minutes: count(frame.minutes), yourSongs: count(frame.your_songs),
                    });
                    connection.close();
                    break;
                case "error":
                    if (frame.code === "invalid_session") {
                        if (savedToken() === submittedToken) saveToken(null);
                        if (requiresInvitation && !submittedToken) invitation = null;
                    }
                    connection.close();
                    break;
                default:
                    throw new Error("Unknown server message");
            }
        } catch {
            connection.close();
        }
    }

    function connect() {
        const submittedToken = savedToken();
        if (requiresInvitation && !submittedToken && !invitation) {
            onStatus("Join required");
            return;
        }
        let connection;
        try {
            connection = makeSocket();
        } catch {
            reconnect();
            return;
        }
        socket = connection;
        connection.addEventListener("open", () => {
            if (socket !== connection) return;
            try {
                send(connection, {
                    type: "hello", token: submittedToken, last_revision: model?.revision ?? null,
                    ...(invitation ? { invitation } : {}),
                });
            } catch {
                connection.close();
            }
        });
        connection.addEventListener("message", ({ data }) => {
            if (socket === connection) receive(connection, submittedToken, data);
        });
        connection.addEventListener("close", () => {
            if (socket === connection) reconnect();
        });
    }

    return {
        start() {
            if (started) return;
            started = true;
            onStatus("Connecting");
            connect();
        },
        authorizationHeaders() {
            return authenticatedToken ? { Authorization: `Bearer ${authenticatedToken}` } : {};
        },
        resync() {
            if (ready) socket.close();
        },
        // After the night ended or the server stopped answering: try once more, on request.
        retry() {
            if (!stopped) return;
            stopped = false;
            failedAttempts = 0;
            retryDelay = 500;
            onStatus("Connecting");
            connect();
        },
        command(intent, expectedRevision = null) {
            if (!ready || !socket) return false;
            if (pending.size >= 40) {
                onNotice("Requests are still in progress. Try again shortly.");
                return false;
            }
            let commandId = randomCommandId();
            while (pending.has(commandId)) commandId = randomCommandId();
            pending.set(commandId, intent);
            try {
                send(socket, { type: "command", command_id: commandId, expected_revision: expectedRevision, command: intent });
                return true;
            } catch {
                socket.close();
                return false;
            }
        },
    };
}
