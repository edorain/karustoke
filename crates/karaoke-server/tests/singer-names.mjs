// Singer names: a new guest is asked for a name, the phone remembers it for the next night,
// saving waits for a change, a shared name gets a quiet line, and the host adds someone
// without a phone.
import assert from "node:assert/strict";
import { closeSheet, live, openSession } from "./guest-page.mjs";

const shown = id => `document.querySelector('#${id}').open`;
const hidden = id => `document.querySelector('#${id}').hidden`;
const disabled = id => `document.querySelector('#${id}').disabled`;
const notice = text => `document.querySelector('#notice-text').textContent === ${JSON.stringify(text)}`;
const rows = "Array.from(document.querySelectorAll('#singer-list li'), row => row.querySelector('.row-text').textContent)";

const named = name => `${rows}.filter(row => row.startsWith(${JSON.stringify(name)})).length`;

async function removeSinger(host, name) {
    const before = await host.js(named(name));
    await host.tap(`#singer-list button[aria-label="Remove ${name}"]`);
    await host.wait(shown("remove-singer-dialog"));
    await host.tap("#confirm-remove-singer");
    await host.wait(`!${shown("remove-singer-dialog")} && ${named(name)} === ${before - 1}`);
}

export async function checkSingerNames(openNewGuest, invitation, host) {
    const guest = await openNewGuest();
    await guest.viewport(320, 568);
    await guest.wait(shown("name-prompt"));
    assert(await guest.js(disabled("name-prompt-submit")), "Start singing waits for a name");
    assert.match(await guest.js("document.querySelector('#name-prompt-name').placeholder"), /^Singer \d+$/);
    await guest.fill("#name-prompt-name", " maya");
    await guest.wait(`!${hidden("name-prompt-same")}`, "a name someone here uses gets a quiet line");
    assert(!await guest.js(disabled("name-prompt-submit")), "a shared name can still be used");
    await guest.fill("#name-prompt-name", "Robin");
    await guest.wait(`${hidden("name-prompt-same")} && !${disabled("name-prompt-submit")}`);
    await guest.tap('#name-prompt .picture-choice[data-picture="3"]');
    await guest.tap("#name-prompt-submit");
    await guest.wait(`!${shown("name-prompt")} && document.querySelector('#profile-name').textContent === 'Robin'`);
    await guest.wait("document.querySelector('#profile-avatar').dataset.picture === '3'");
    await guest.wait(`JSON.parse(localStorage.getItem('karaoke.singer-name.v1'))?.picture === 3`);

    // Editing a name: Save waits for a change and says where the new name shows.
    await openSession(guest);
    assert.equal(await guest.js("document.querySelector('#singer-name').value"), "Robin");
    assert(await guest.js(disabled("save-name")), "nothing to save until the name changes");
    await guest.fill("#singer-name", "Maya");
    await guest.wait(`!${hidden("singer-name-same")} && !${disabled("save-name")}`);
    await guest.fill("#singer-name", "Robin K");
    await guest.wait(`${hidden("singer-name-same")} && !${disabled("save-name")}`);
    await guest.tap("#save-name");
    await guest.wait(notice("Saved. The TV shows you as Robin K."));
    await guest.wait(disabled("save-name"));
    await closeSheet(guest, "session-sheet");
    await host.wait(`${rows}.includes('Robin K')`);

    // A new night: the server forgot this phone, which rejoins under its last name and picture.
    await guest.js("localStorage.removeItem('karaoke.session-token.v1')");
    await guest.call("Page.navigate", { url: await invitation() });
    await guest.wait(live);
    await guest.wait(`document.querySelector('#profile-name').textContent === 'Robin K' && ${notice("You’re Robin K again tonight")}`);
    await guest.wait("document.querySelector('#profile-avatar').dataset.picture === '3'");
    assert(!await guest.js(shown("name-prompt")), "a remembered phone is not asked again");
    await guest.tap("#notice-action");
    await guest.wait(`${shown("session-sheet")} && document.activeElement?.id === 'singer-name'`, "Change goes straight to the name");
    await closeSheet(guest, "session-sheet");

    // The host adds someone without a phone and queues for them.
    await openSession(host);
    await host.wait(`!${disabled("add-phoneless")}`);
    await host.tap("#add-phoneless");
    await host.wait(shown("add-singer"));
    assert(await host.js(disabled("add-singer-submit")), "Add singer waits for a name");
    await host.fill("#add-singer-name", "Grandma");
    await host.tap('#add-singer .picture-choice[data-picture="4"]');
    await host.tap("#add-singer-submit");
    await host.wait(`!${shown("add-singer")} && ${rows}.includes('GrandmaNo phone')`);
    await host.wait(`document.querySelector('#queue-for-singer').selectedOptions[0]?.textContent === 'Grandma'`,
        "new songs go to the singer just added");
    // The host's Rename waits for a change and shows the shared-name line too.
    await host.tap('#singer-list button[aria-label="Rename Grandma"]');
    await host.wait(shown("rename-singer-dialog"));
    assert(await host.js(disabled("save-singer-name")), "nothing to rename until the name changes");
    await host.fill("#rename-singer-name", "maya");
    await host.wait(`!${hidden("rename-singer-same")} && !${disabled("save-singer-name")}`);
    await host.tap("#cancel-rename-singer");
    await host.wait(`!${shown("rename-singer-dialog")}`);
    await removeSinger(host, "Grandma");
    await closeSheet(host, "session-sheet");

    // Leave and forget me: the guest leaves tonight and the phone forgets the name.
    // The phone's first identity stays for tonight as Robin K too, as any old identity does.
    assert.equal(await host.js(named("Robin K")), 2);
    await openSession(guest);
    await guest.tap("#leave-session");
    await guest.wait(shown("leave-dialog"));
    await guest.tap("#leave-dialog-confirm");
    await guest.wait("document.querySelector('#join-prompt')?.open", "a guest who left sees the join prompt");
    assert.equal(await guest.js("localStorage.getItem('karaoke.singer-name.v1')"), null, "the phone forgot the name");
    await openSession(host);
    await host.wait(`${named("Robin K")} === 1`);
    await removeSinger(host, "Robin K");
    await closeSheet(host, "session-sheet");
    console.log("PASS a new guest names themself, the phone remembers the name, the host adds someone without a phone, and a guest leaves and is forgotten");
}
