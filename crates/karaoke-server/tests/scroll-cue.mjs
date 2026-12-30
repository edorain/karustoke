// LAY06: the human's report, 2026-12-30. The control pages scroll on smaller screens, but looked
// fixed: the same colour as the screen and cut off flat at the card. They now sit in a lighter
// panel, with a fade and More below while there is more, and a shadow under the top once scrolled.
import assert from "node:assert/strict";
import { showControls } from "./guest-page.mjs";

const panel = "document.querySelector('#player-panel')";
const more = "document.querySelector('#player-more')";
const page = index => `document.querySelector('#control-panel-${index}')`;
const cue = (below, scrolled) => `${panel}.hasAttribute('data-more') === ${below} && ${more}.hidden === ${!below} &&
    ${panel}.hasAttribute('data-scrolled') === ${scrolled}`;

export async function checkScrollCue(host) {
    const [width, height] = await host.js("[innerWidth, innerHeight]");
    await host.viewport(390, 640);
    await showControls(host, 2);
    await host.js(`${page(2)}.scrollTop = 0`);
    await host.wait(`${page(2)}.scrollHeight > ${page(2)}.clientHeight + 40 && ${cue(true, false)}`,
        "a Lyrics page taller than the panel shows More below");
    assert(await host.js(`getComputedStyle(${panel}).backgroundColor !== getComputedStyle(document.querySelector('#player')).backgroundColor`),
        "the panel is a different colour from the Now Playing surface");
    assert(await host.js(`(() => {
        const button = ${more}.getBoundingClientRect();
        const box = ${panel}.getBoundingClientRect();
        const card = document.querySelector('#foreground').getBoundingClientRect();
        return button.height >= 44 && button.left >= box.left && button.right <= box.right &&
            button.bottom <= box.bottom && box.bottom <= card.top;
    })()`), "More below is a 44 px target inside the panel, above the tucked card");

    await host.tap("#player-more");
    await host.wait(`${page(2)}.scrollTop > 0 && ${panel}.hasAttribute('data-scrolled')`,
        "More below scrolls the page, and the top shows it was scrolled");
    await host.js(`{ const lyrics = ${page(2)}; lyrics.scrollTop = lyrics.scrollHeight; }`);
    await host.wait(cue(false, true), "at the end the fade and More below go");
    await host.js(`${page(2)}.scrollTop = 0`);
    await host.wait(cue(true, false), "back at the top the cue returns");

    // The cue follows the page on screen, so a page that fits shows none.
    await host.viewport(390, 844);
    await showControls(host, 0);
    await host.wait(`${page(0)}.scrollHeight <= ${page(0)}.clientHeight + 2 ? ${cue(false, false)} : ${cue(true, false)}`,
        "the Playback page's cue matches its own length");
    await host.viewport(width, height);
    console.log("PASS control pages show when they scroll: panel, fade, More below and top shadow");
}
