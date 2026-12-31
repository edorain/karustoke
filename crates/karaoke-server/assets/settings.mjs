// The host's limits from the server's configuration (KARAOKE_* in .env).
// The server serves this module with the host's values. This copy holds
// the defaults, for the tests that import it from disk.
export const SETTINGS = Object.freeze({
    lyricOffsetLimitMs: 15000,
    videoOffsetLimitMs: 2000,
    pitchLimit: 6,
    tempoMin: 75,
    tempoMax: 125,
    newDays: 7,
    notSungDays: 30,
    favouritePlays: 2,
});
