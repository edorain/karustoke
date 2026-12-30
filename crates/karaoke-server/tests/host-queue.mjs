// The host Queue tab from the human's 2026-12-30 screenshot: a quiet room's top bar, one row per
// queued download with its Cancel in the Edit sheet, and the Up next heading on one line.
import assert from "node:assert/strict";
import { editEntry, showCard, showControls } from "./guest-page.mjs";

const shown = selector => `document.querySelector('${selector}').getClientRects().length > 0`;

// With nothing playing, Play and Skip stay where they will be, disabled, and Play replaces Pause.
export async function checkQuietRoomBar(client) {
    await client.wait("document.querySelector('#now-playing-label').textContent === 'Room is quiet'");
    for (const control of ["#pause", "#skip"]) {
        assert(await client.js(shown(control)), `${control} keeps its place while the room is quiet`);
        assert(await client.js(`document.querySelector('${control}').disabled`), `${control} is disabled while the room is quiet`);
    }
    assert.equal(await client.js("document.querySelector('#pause use').getAttribute('href')"), "#i-play");
    assert.equal(await client.js("document.querySelector('#pause').getAttribute('aria-label')"), "Play");
    console.log("PASS quiet room top bar");
}

const downloadingRows = `Array.from(document.querySelectorAll('#queue-entries li'))
    .filter(row => row.querySelector('.row-text small')?.textContent.includes('Downloading'))`;

// One downloading queue row is the only row for its download, and its Edit sheet cancels it.
// Leaves the sheet open on the row and returns the row's title.
export async function checkQueuedDownloadRow(host) {
    await showCard(host, "line");
    await host.wait(`${downloadingRows}.length === 1`);
    const title = await host.js(`${downloadingRows}[0].querySelector('.row-text strong').textContent`);
    await editEntry(host, title);
    await host.wait(`${shown("#entry-cancel-download")} && !document.querySelector('#entry-cancel-download').disabled`,
        "the host can cancel the download from its queue row");
    assert.equal(await host.js("document.querySelector('#entry-cancel-download').textContent"), "Cancel download");
    assert.equal(await host.js("document.querySelector('#download-jobs').hidden"), true,
        "a queued download has no second row in the download list");
    assert.equal(await host.js(`Array.from(document.querySelectorAll('#line li'))
        .filter(row => row.textContent.includes(${JSON.stringify(title)})).length`), 1, "one row per song");
    const heading = await host.js(`(() => {
        const heading = document.querySelector('#queue-count').closest('h2');
        const box = heading.getBoundingClientRect();
        const count = document.querySelector('#queue-count').getBoundingClientRect();
        const find = heading.parentElement.querySelector('[data-go="find"]').getBoundingClientRect();
        return {
            text: heading.textContent,
            oneLine: Math.abs(count.top - box.top) < 6 && box.height < 1.5 * parseFloat(getComputedStyle(heading).lineHeight),
            beside: find.left >= box.right && find.top < box.bottom && find.bottom > box.top,
        };
    })()`);
    assert.match(heading.text, /^Up next · \d+$/);
    assert(heading.oneLine, "the queue count stays on the Up next line");
    assert(heading.beside, "+ Find songs sits beside the heading");
    console.log("PASS queued download row and Up next heading");
    return title;
}

// With nothing playing, each Now Playing page replaces its song controls with one line and Pick a
// song (the human's rule, revised 2026-12-30); Room volume stays on Sound.
export async function checkQuietRoomControls(client) {
    const pages = [
        [0, ["#seek", "#restart", "#loop"]],
        [1, ["#pitch-down", "#tempo-up"]],
        [2, ["#subtitles", "#open-find-lyrics", "#lyric-later", "#video-reset"]],
    ];
    for (const [page, controls] of pages) {
        await showControls(client, page);
        const note = `#control-panel-${page} [data-idle]`;
        assert(await client.js(shown(note)), `page ${page} says nothing is playing`);
        assert.equal(await client.js(`document.querySelector('${note} .hint').textContent`), "Nothing playing");
        assert.equal(await client.js(`document.querySelector('${note} button[data-go="find"]').textContent`), "Pick a song");
        for (const control of controls) {
            assert(!await client.js(shown(control)), `${control} gives way to the empty state while the room is quiet`);
        }
    }
    assert(await client.js(shown("#volume")), "Room volume stays while the room is quiet");
    console.log("PASS quiet room Now Playing empty states");
}

// A playing song with no lyric track: one line and Find lyrics, no empty list or timing panel.
export async function checkNoLyricsState(client) {
    await showControls(client, 2);
    await client.wait(`${shown("#subtitle-empty")} && !document.querySelector('#find-lyrics-empty').disabled`,
        "the no-lyrics line and Find lyrics");
    assert.equal(await client.js("document.querySelector('#subtitle-empty .hint').textContent"), "No lyrics for this song yet");
    for (const control of ["#subtitles", "#lyric-timing-control", "#open-find-lyrics"]) {
        assert(!await client.js(shown(control)), `${control} waits for a lyric track`);
    }
    assert(await client.js(shown("#video-timing-control")), "video timing stays for the song");
    await client.tap("#find-lyrics-empty");
    await client.wait("document.querySelector('#lyrics-dialog').open");
    await client.tap("#lyrics-dialog .close");
    await client.wait("!document.querySelector('#lyrics-dialog').open");
    console.log("PASS no-lyrics state");
}
