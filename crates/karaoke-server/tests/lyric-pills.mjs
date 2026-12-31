// Find lyrics from the human's 2026-12-30 pick: the video title as pills that turn words of the
// search on or off, with the field still open for a hand-typed search.
import assert from "node:assert/strict";
import { closeSheet, showControls } from "./guest-page.mjs";

const pills = "Array.from(document.querySelectorAll('#lyric-parts .lyric-part'))";
const pressedText = `${pills}.filter(pill => pill.getAttribute('aria-pressed') === 'true').map(pill => pill.textContent).join(' ')`;
const query = "document.querySelector('#lyric-query').value";
const edited = "document.querySelector('#lyric-query-edited').getClientRects().length > 0";

// Needs a song playing with no lyric track, as checkNoLyricsState leaves it.
export async function checkLyricPills(client) {
    await showControls(client, 2);
    await client.tap("#find-lyrics-empty");
    await client.wait(`document.querySelector('#lyrics-dialog').open && ${pills}.length > 0`, "the title's pills");
    // Opening searches by itself (the human's 2026-12-31 pick). Wait for that search to end, and
    // open the search again if results folded it away.
    await client.wait("!document.querySelector('#lyric-query').disabled", "the search made on opening finishes", 20000);
    if (await client.js("document.querySelector('#lyric-search-summary').getClientRects().length > 0")) {
        await client.tap("#lyric-search-edit");
    }
    const title = await client.js("document.querySelector('#current-title').textContent");
    assert.equal(await client.js(query), await client.js(pressedText), "the search starts from the pills that are on");
    assert(await client.js(`${query}.length > 0 && ${query}.length <= 128`), `a search for ${title}`);
    assert(!await client.js(edited), "Use pills again waits until the search is typed by hand");

    await client.tap("#lyric-parts .lyric-part");
    await client.wait(`${pills}[0].getAttribute('aria-pressed') === 'false' && ${query} === ${pressedText}`,
        "tapping a pill leaves its word out");
    if (!await client.js(`${query}.trim()`)) {
        assert(await client.js("document.querySelector('#find-lyrics').disabled"), "Search waits for a word");
    }
    await client.tap("#lyric-parts .lyric-part");
    await client.wait(`${pills}[0].getAttribute('aria-pressed') === 'true' && ${query} === ${pressedText}`,
        "tapping it again brings the word back");

    await client.fill("#lyric-query", "Hand typed search");
    await client.wait(`${edited} && document.querySelector('#lyric-parts').classList.contains('paused') &&
        !document.querySelector('#find-lyrics').disabled`, "a hand-typed search pauses the pills");
    await client.tap("#lyric-parts-reset");
    await client.wait(`!(${edited}) && ${query} === ${pressedText}`, "Use pills again brings their search back");
    assert(await client.js("document.documentElement.scrollWidth <= innerWidth"), "the pills fit the phone's width");
    await closeSheet(client, "lyrics-dialog");
    console.log("PASS lyric search pills");
}
