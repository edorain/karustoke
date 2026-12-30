import assert from "node:assert/strict";
import { live, showControls } from "./guest-page.mjs";

const pressed = (kind, value) =>
    `document.querySelector('#lyric-style-group [data-${kind}="${value}"]').getAttribute('aria-pressed') === 'true'`;
const style = (size, position) => `!document.querySelector('#lyric-style-group').hidden &&
    !document.querySelector('#lyric-style-group [data-size="small"]').disabled &&
    ${pressed("size", size)} && ${pressed("position", position)}`;
const hiddenFor = "document.querySelector('#lyric-style-group').getClientRects().length";

// The host chooses the TV lyric size and position in the Lyrics tab. Guests never see it,
// and a new host tab shows the style the server kept.
export async function checkLyricStyle(alex, host) {
    await showControls(host, 2);
    await showControls(alex, 2);
    assert.equal(await alex.js(hiddenFor), 0, "the TV lyric style is host-only");
    await host.wait(style("medium", "bottom"), "Medium at the bottom by default");
    assert(await host.js(`(() => {
        const rows = ['#lyric-size', '#lyric-position'].map(row =>
            Array.from(document.querySelectorAll(row + ' button'), button => button.getBoundingClientRect()));
        return rows.every(buttons => buttons.every(rect => rect.height >= 44 && rect.left >= 0 &&
            rect.right <= innerWidth && Math.abs(rect.top - buttons[0].top) < 1));
    })()`), "each choice is a 44 px target and each row fits on one line");
    await host.tap('#lyric-size [data-size="extra_large"]');
    await host.wait(style("extra_large", "bottom"));
    await host.tap('#lyric-position [data-position="top"]');
    await host.wait(style("extra_large", "top"));
    const tab = await host.openTab(await host.js("location.origin + location.pathname"));
    await tab.wait(live);
    await showControls(tab, 2);
    await tab.wait(style("extra_large", "top"), "a new host tab shows the kept style");
    await tab.tap('#lyric-size [data-size="medium"]');
    await host.wait(style("medium", "top"), "other host tabs follow");
    await host.tap('#lyric-position [data-position="bottom"]');
    await tab.wait(style("medium", "bottom"));
    assert.equal(await alex.js(hiddenFor), 0, "guests still see no lyric style");
    console.log("PASS host-only TV lyric size and position, synchronized and kept for a new tab");
}
