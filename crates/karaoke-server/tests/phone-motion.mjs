// UI08: the motion pass on the phone pages (docs/design/phone-motion.html). Selection pills sit on the
// chosen button, the tile's bars move while a song plays, Add answers with a tick, a removed row slides
// away, toasts show their time, sheets close with a transition, and reduced motion stops all of it.
import assert from "node:assert/strict";
import { add, closeSheet, openSession, queueTitles, removeEntry, search, showCard, showControls, waitQueue } from "./guest-page.mjs";

const over = (pill, button) => `(() => {
    const a = document.querySelector(${JSON.stringify(pill)})?.getBoundingClientRect();
    const b = document.querySelector(${JSON.stringify(button)})?.getBoundingClientRect();
    return Boolean(a && b && b.width) && Math.abs(a.left - b.left) < 1.5 && Math.abs(a.top - b.top) < 1.5 &&
        Math.abs(a.width - b.width) < 1.5 && Math.abs(a.height - b.height) < 1.5;
})()`;
const style = (selector, property) => `getComputedStyle(document.querySelector(${JSON.stringify(selector)})).${property}`;

async function checkPills(client) {
    await showCard(client, "line");
    await client.wait(over("nav .select-pill", "nav [aria-current]"), "the bar's pill sits under Queue");
    assert(await client.js("document.querySelector('nav').hasAttribute('data-pill')"), "the bar has its pill");
    await showCard(client, "find");
    await client.wait(over("nav .select-pill", 'nav [data-go="find"]'), "the bar's pill slides to Songs");
    await showControls(client, 2);
    await client.wait(over("#player-pages .select-pill", "#control-tab-2"), "the tabs' pill follows the pages to Lyrics");
    await showControls(client, 0);
    await client.wait(over("#player-pages .select-pill", "#control-tab-0"), "and back to Playback");
    await client.wait(over("nav .select-pill", 'nav [data-go="sing"]'), "the bar's pill is under Playing while Now Playing is open");
    if (!await client.js("document.querySelector('#audio-band').hidden")) {
        await client.wait(over("#audio-selection .select-pill", "#audio-selection button[aria-pressed=true]"),
            "the coral pill sits under the room's audio");
    }
}

async function checkLevel(client) {
    await client.wait("document.querySelector('#player').dataset.playback === 'playing'");
    assert.equal(await client.js("document.querySelector('.player-icon > svg').getClientRects().length"), 0,
        "the note gives way to the flame while a song plays");
    assert.equal(await client.js(style(".player-icon .flame", "display")), "block", "the pilot light burns while a song plays");
    assert.equal(await client.js(style(".player-icon .flame-still", "display")), "none", "and the still mark waits");
}

async function checkAddAndLeave(adder, watcher) {
    const before = await queueTitles(watcher);
    await add(adder, "First");
    await adder.wait(`document.querySelector('#songs button[aria-label="Add First"]')?.classList.contains('added') &&
        getComputedStyle(document.querySelector('#songs button[aria-label="Add First"]'), '::after').content.includes('✓')`,
    "the accepted round Add button shows ✓");
    await adder.wait(`!document.querySelector('#songs button[aria-label="Add First"]')?.classList.contains('added')`,
        "the flash goes after a moment");
    await adder.wait(`(() => {
        const button = document.querySelector('#songs button[aria-label="Add First"]');
        const mark = button.hasAttribute('data-playing') ? '▶' : button.hasAttribute('data-queued') ? '✓' : '+';
        return button.textContent === mark;
    })()`, "the button then reads ▶ while the song plays, ✓ while it waits in the queue, + otherwise");
    await search(adder, "");
    await watcher.wait(`(() => {
        const shown = Array.from(document.querySelectorAll('#queue-entries .row-text strong'), title => title.textContent);
        return shown.length === ${before.length + 1} && shown.includes('First');
    })()`, "the new request reaches the other phone");
    await showCard(watcher, "line");
    await watcher.js(`{
        window.sawLeaving = false;
        window.leavingObserver = new MutationObserver(() => {
            if (document.querySelector('#line > .row.leaving[aria-hidden="true"]')) window.sawLeaving = true;
        });
        window.leavingObserver.observe(document.querySelector('#line'), { childList: true });
    }`);
    await removeEntry(adder, "First");
    await waitQueue(watcher, before);
    await watcher.wait("window.sawLeaving", "a removed row slides away as a copy");
    await watcher.wait("!document.querySelector('#line > .row.leaving')", "the copy goes once it has slid away");
    await watcher.js("window.leavingObserver.disconnect()");
}

async function checkToastTime(client) {
    await openSession(client);
    await client.fill("#singer-name", "x".repeat(81));
    await client.tap("#save-name");
    await client.wait(`!document.querySelector('#notice').hidden && !document.querySelector('.notice-time').hidden &&
        document.querySelector('.notice-time').getAnimations().length === 1`, "a timed toast shows its time draining");
    assert.match(await client.js(style("#session-sheet", "transitionDuration")), /0\.16s/, "sheets close with a transition");
    await closeSheet(client, "session-sheet");
    await client.tap("#notice-close");
    await client.wait("document.querySelector('#notice').hidden", "the toast goes once it has slid away");
}

async function checkReduced(client) {
    await client.motion("reduce");
    await showCard(client, "line");
    await client.wait(over("nav .select-pill", "nav [aria-current]"), "with reduced motion the pill still marks the page");
    assert.equal(await client.js(style("nav .select-pill", "transitionDuration")), "0s", "reduced motion: the pill jumps");
    assert.equal(await client.js(style(".player-icon .flame", "display")), "none", "reduced motion: the flame stands still");
    assert.equal(await client.js(style("#session-sheet", "transitionDuration")), "0s", "reduced motion: sheets close at once");
    await client.motion("no-preference");
}

export async function checkPhoneMotion(guest, other) {
    await checkPills(guest);
    await checkLevel(guest);
    await checkAddAndLeave(other, guest);
    await checkToastTime(guest);
    await checkReduced(guest);
    await showCard(guest, "find");
    console.log("PASS selection pills, playing flame, Add tick, row exit, toast time and sheet close, with reduced motion");
}
