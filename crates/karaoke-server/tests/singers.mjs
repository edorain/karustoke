// Host controls for the other singers: the list in Your session and renaming a guest.
import assert from "node:assert/strict";
import { closeSheet, openSession } from "./guest-page.mjs";

const rowNames = "Array.from(document.querySelectorAll('#singer-list li strong')).map(name => name.textContent)";

async function renameSinger(host, from, to) {
    await host.tap(`#singer-list button[aria-label="Rename ${from}"]`);
    await host.wait("document.querySelector('#rename-singer-dialog').open");
    await host.fill("#rename-singer-name", to);
    await host.tap("#save-singer-name");
    await host.wait(`!document.querySelector('#rename-singer-dialog').open && ${rowNames}.includes('${to}')`);
}

export async function checkSingers(host, maya) {
    assert(await maya.js("document.querySelector('#singers').getClientRects().length === 0"),
        "guests have no singers list");
    await openSession(host);
    await host.wait(`${rowNames}.includes('Alex') && ${rowNames}.includes('Maya')`);
    assert(await host.js("document.querySelector('#singers-alone').hidden"), "the alone line hides once guests join");
    assert.equal(await host.js(`document.querySelectorAll('#singer-list li button').length`),
        2 * (await host.js("document.querySelectorAll('#singer-list li').length") - 1),
        "every singer but the host has Rename and Remove");
    await renameSinger(host, "Maya", "Mia");
    await maya.wait("document.querySelector('#profile-name').textContent === 'Mia'");
    await renameSinger(host, "Mia", "Maya");
    await maya.wait("document.querySelector('#profile-name').textContent === 'Maya'");
    await closeSheet(host, "session-sheet");
    assert(await host.js("!document.querySelector('#queue-for').hidden"), "the host can add songs for others");
    console.log("PASS the host sees the singers in the room and renames a guest");
}
