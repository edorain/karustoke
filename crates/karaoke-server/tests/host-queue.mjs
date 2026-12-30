// The host Queue tab from the human's 2026-12-30 screenshot: a quiet room's top bar, one row per
// queued download with its Cancel in the Edit sheet, and the Up next heading on one line.
import assert from "node:assert/strict";
import { editEntry, showCard } from "./guest-page.mjs";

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
