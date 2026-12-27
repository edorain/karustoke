// The header's profile button shows the singer's picture, and the name row in Your session lines up.
import assert from "node:assert/strict";
import { closeSheet, openSession } from "./guest-page.mjs";

const avatar = "document.querySelector('#profile-avatar')";

export async function checkProfileButton(alex, maya) {
    const [width, height] = await alex.js("[innerWidth, innerHeight]");
    assert.equal(await alex.js(`${avatar}.dataset.picture`), "0", "the default picture starts on the button");
    await openSession(alex);
    await alex.tap('.picture-choice[data-picture="3"]');
    await alex.wait(`${avatar}.dataset.picture === '3' &&
        ${avatar}.querySelector('use').getAttribute('href') === '#picture-3'`);
    assert.equal(await maya.js(`${avatar}.dataset.picture`), "0", "each singer sees their own picture");

    for (const width of [320, 390]) {
        await alex.viewport(width, 740);
        const [field, save] = await alex.js(`['#singer-name', '#save-name'].map(selector => {
            const rect = document.querySelector(selector).getBoundingClientRect();
            return { top: rect.top, bottom: rect.bottom, right: rect.right };
        })`);
        assert(Math.abs(field.top - save.top) < 1 && Math.abs(field.bottom - save.bottom) < 1,
            `the name field and Save share a top edge and height at ${width} px`);
        assert(field.right < save.right, `Save sits after the field at ${width} px`);
    }
    await alex.tap('.picture-choice[data-picture="0"]');
    await alex.wait(`${avatar}.dataset.picture === '0'`);
    await closeSheet(alex, "session-sheet");

    // This server has no LAN join QR overlay, so the header offers no switch for it.
    assert(await alex.js("document.querySelector('#join-qr').hidden"), "no QR switch without a TV overlay");
    await alex.viewport(320, 568);
    assert(await alex.js(`(() => {
        const name = document.querySelector('#profile-name');
        const button = document.querySelector('#profile').getBoundingClientRect();
        return name.scrollWidth <= name.clientWidth && button.right <= innerWidth &&
            getComputedStyle(${avatar}).display !== 'none';
    })()`), "the picture and the full short name fit the 320 px header");
    await alex.viewport(width, height);
    console.log("PASS the profile button shows the singer's picture and the name row lines up");
}

// Picture layout B (the human's pick, 2026-12-27): a small picture by each queued singer's name and
// a badge on the Now Playing tile for the singer on the mic. Alex sings First; Maya waits with Second.
export async function checkQueuePictures(alex, maya) {
    const badge = "document.querySelector('#current-avatar')";
    const rowPicture = "document.querySelector('#queue-entries li .row-text small .avatar')";
    const choose = async (client, picture) => {
        await openSession(client);
        await client.tap(`.picture-choice[data-picture="${picture}"]`);
        await client.wait(`document.querySelector('#profile-avatar').dataset.picture === '${picture}'`);
        await closeSheet(client, "session-sheet");
    };
    await alex.wait(`${rowPicture}?.dataset.picture === '0'`);
    assert.equal(await alex.js("document.querySelector('#queue-entries li .row-text small').textContent"), "Maya",
        "the picture adds no text to the singer's name");
    await maya.wait(`!${badge}.hidden && ${badge}.dataset.picture === '0'`);
    await choose(maya, "2");
    await alex.wait(`${rowPicture}.dataset.picture === '2' &&
        ${rowPicture}.querySelector('use').getAttribute('href') === '#picture-2'`);
    await choose(alex, "4");
    await maya.wait(`${badge}.dataset.picture === '4' && ${badge}.querySelector('use').getAttribute('href') === '#picture-4'`);
    await choose(maya, "0");
    await choose(alex, "0");
    console.log("PASS queue rows and Now Playing show the singer's picture");
}
