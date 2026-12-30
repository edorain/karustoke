// The tucked card is easy to bring back (the human's request, 2026-12-30): a full-width strip at
// least 48 px tall above the bar, which a tap or an upward swipe opens, and an upward swipe that
// starts on the bar itself. A tap on the bar still switches pages.
import assert from "node:assert/strict";
import { showCard } from "./guest-page.mjs";

const revealed = "document.querySelector('#player-toggle').getAttribute('aria-expanded') === 'true'";
const still = "!document.querySelector('#foreground').getAnimations().length";
const open = `${revealed} && ${still}`;
const closed = `!(${revealed}) && ${still}`;
const current = "document.querySelector('nav [aria-current]')?.dataset.go";

async function tuck(client) {
    await client.tap('nav [data-go="sing"]');
    await client.wait(open, "Playing tucks the card");
}

export async function checkTuckedCard(client) {
    await client.viewport(390, 844);
    await showCard(client, "find");
    await tuck(client);
    const strip = await client.js(`(() => {
        const card = document.querySelector('#foreground').getBoundingClientRect();
        const handle = document.querySelector('#foreground-handle').getBoundingClientRect();
        const nav = document.querySelector('nav').getBoundingClientRect();
        return { height: nav.top - card.top, handle: handle.height, wide: handle.width >= card.width - 2,
            left: card.left, top: card.top };
    })()`);
    assert(strip.height >= 47.5, `the tucked strip is at least 48 px tall (${strip.height})`);
    assert(strip.handle >= 47.5 && strip.wide, "the whole strip is the handle");

    // A tap near the strip's edge, away from the grip line, brings the card back.
    const edge = { x: strip.left + 24, y: strip.top + strip.height - 8 };
    for (const type of ["mousePressed", "mouseReleased"]) {
        await client.call("Input.dispatchMouseEvent", { type, ...edge, button: "left", clickCount: 1 });
    }
    await client.wait(closed, "a tap anywhere on the strip returns the card");
    await tuck(client);
    await client.swipe(edge, 0, -300);
    await client.wait(closed, "an upward swipe on the strip's edge returns the card");

    // An upward swipe that starts on the bar returns the card without switching page.
    await tuck(client);
    await client.swipe(await client.point('nav [data-go="line"]'), 0, -300);
    await client.wait(closed, "an upward swipe from the bar returns the card");
    assert.equal(await client.js(current), "find", "the swipe did not press the Queue button");
    assert.equal(await client.js("document.getElementById('line').hidden"), true);

    // A downward or sideways swipe on the bar does nothing, and a tap still switches pages.
    await tuck(client);
    await client.swipe(await client.point('nav [data-go="line"]'), 0, 40);
    await client.wait(still);
    assert(await client.js(revealed), "a downward swipe on the bar leaves the card tucked");
    await client.swipe(await client.point('nav [data-go="line"]'), -120, 0);
    await client.wait(still);
    assert(await client.js(revealed), "a sideways swipe on the bar leaves the card tucked");
    await client.tap('nav [data-go="line"]');
    await client.wait(`${closed} && !document.getElementById('line').hidden`, "a tap on Queue still opens Queue");
    assert.equal(await client.js(current), "line");
    await showCard(client, "find");
    await client.viewport(320, 568);
    console.log("PASS tucked card strip, tap and upward swipes from the strip and the bar");
}
