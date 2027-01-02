// With KARAOKE_HOST_PIN set, Show Host controls asks for the PIN, and the server gives the
// Host page only to a phone that entered it.
import assert from "node:assert/strict";

import { live, openSession } from "./guest-page.mjs";

const pinSheet = "document.querySelector('#host-pin')?.open";
const onHostPage = `location.pathname === '/host' && ${live} && document.body.dataset.role === 'host'`;

export async function checkHostPin(open, guestBind) {
    const guest = await open(guestBind);
    await guest.viewport(320, 568);
    await openSession(guest);
    await guest.tap("#host-access a");
    await guest.wait(pinSheet);
    assert.equal(await guest.js("location.pathname"), "/", "the PIN is asked for before the Host page opens");
    assert.equal(await guest.js("document.querySelector('#host-pin-submit').disabled"), true,
        "Open Host controls waits for 4 digits");
    assert.equal(await guest.js("document.querySelector('#host-pin-field').type"), "password", "the PIN is masked");
    assert(await guest.js("document.documentElement.scrollWidth <= innerWidth"), "the PIN sheet fits a small phone");

    await guest.fill("#host-pin-field", "1111");
    assert.equal(await guest.js("document.querySelector('#host-pin-submit').disabled"), false);
    await guest.tap("#host-pin-submit");
    await guest.wait("document.querySelector('#host-pin-note')?.textContent === 'That PIN isn’t right. Try again.'");
    assert.equal(await guest.js(pinSheet), true, "a wrong PIN keeps the sheet open");
    assert.equal(await guest.js("document.querySelector('#host-pin-field').value"), "", "the wrong PIN is cleared");

    // Skipping the sheet does not help: the server keeps this phone a guest.
    await guest.call("Page.navigate", { url: guestBind + "/host" });
    await guest.wait(`location.pathname === '/' && ${live}`);
    assert.equal(await guest.js("document.body.dataset.role"), "guest", "the Host page sent the phone back");

    await openSession(guest);
    await guest.tap("#host-access a");
    await guest.wait(pinSheet);
    await guest.fill("#host-pin-field", "2580");
    await guest.tap("#host-pin-submit");
    await guest.wait(onHostPage);

    // Back in Guest mode, this phone is not asked again tonight.
    await openSession(guest);
    await guest.tap("#return-guest");
    await guest.wait(`location.pathname === '/' && ${live}`);
    await openSession(guest);
    await guest.tap("#host-access a");
    await guest.wait(onHostPage);
    assert.equal(await guest.js("document.querySelector('#host-pin')"), null, "no PIN sheet the second time");

    // Another phone still needs the PIN.
    const other = await open(guestBind);
    await openSession(other);
    await other.tap("#host-access a");
    await other.wait(pinSheet);
}
