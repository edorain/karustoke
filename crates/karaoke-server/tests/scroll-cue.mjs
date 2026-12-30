// LAY06: the human's report, 2026-12-30. The control pages scroll on smaller screens, but looked
// fixed: the same colour as the screen and cut off flat at the card. Each page now sits on a
// lighter sheet that runs under the tucked card while there is more, and shows its rounded lower
// edge above the card at the end, or straight away on a page that fits (the human's option E).
import assert from "node:assert/strict";
import { showControls } from "./guest-page.mjs";

const panel = "document.querySelector('#player-panel')";
const page = index => `document.querySelector('#control-panel-${index}')`;
const sheet = index => `document.querySelector('#control-panel-${index} .control-sheet')`;
const cardTop = "document.querySelector('#foreground').getBoundingClientRect().top";
const sheetBottom = index => `${sheet(index)}.getBoundingClientRect().bottom`;

export async function checkScrollCue(host) {
    const [width, height] = await host.js("[innerWidth, innerHeight]");
    await host.viewport(390, 640);
    await showControls(host, 2);
    await host.js(`${page(2)}.scrollTop = 0`);
    assert.equal(await host.js("document.querySelector('#player-more')"), null, "no More below button");
    assert(await host.js(`getComputedStyle(${sheet(2)}).backgroundColor !== getComputedStyle(document.querySelector('#player')).backgroundColor`),
        "the sheet is a different colour from the Now Playing surface");
    assert(await host.js(`${panel}.getBoundingClientRect().bottom > ${cardTop} + 20`), "the panel reaches under the tucked card");
    await host.wait(`${sheetBottom(2)} > ${cardTop} + 20 && !${panel}.hasAttribute('data-scrolled')`,
        "a long Lyrics sheet runs on under the card");

    await host.js(`{ const lyrics = ${page(2)}; lyrics.scrollTop = lyrics.scrollHeight; }`);
    await host.wait(`${panel}.hasAttribute('data-scrolled')`, "the top shows that the page was scrolled");
    const end = await host.js(`${cardTop} - ${sheetBottom(2)}`);
    assert(end >= 2 && end <= 24, `at the end the sheet's lower edge rests just above the card (${end} px)`);
    assert(await host.js(`(() => {
        const parts = [...${sheet(2)}.children].filter(part => part.getClientRects().length);
        return Math.max(...parts.map(part => part.getBoundingClientRect().bottom)) <= ${cardTop};
    })()`), "the last control scrolls fully clear of the card");
    await host.js(`${page(2)}.scrollTop = 0`);
    await host.wait(`!${panel}.hasAttribute('data-scrolled')`, "back at the top the shadow goes");

    // A page that fits shows its whole sheet, lower edge included, above the card.
    await host.viewport(390, 844);
    await showControls(host, 0);
    await host.wait(`${sheetBottom(0)} < ${cardTop} - 2`, "the Playback sheet ends above the card");
    await host.viewport(width, height);
    await host.js("dispatchEvent(new Event('resize'))");
    console.log("PASS control pages show when they scroll: a sheet that runs under the card, and a top shadow");
}
