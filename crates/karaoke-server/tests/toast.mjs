// LAY04: one toast. Added closes after 8 s and offers Undo, errors offer Close and stay 8 s.
import assert from "node:assert/strict";
import { add, closeSheet, openSession, showCard } from "./guest-page.mjs";

const shown = "!document.querySelector('#notice').hidden";
const hidden = "document.querySelector('#notice').hidden";
const state = `({
    text: document.querySelector('#notice-text').textContent,
    error: document.querySelector('#notice').classList.contains('error'),
    queue: !document.querySelector('#notice-action').hidden,
    close: !document.querySelector('#notice-close').hidden,
    count: document.querySelectorAll('#notice').length,
})`;
const watch = `{
    window.toastTimes = [];
    const notice = document.querySelector('#notice');
    window.toastObserver?.disconnect();
    window.toastObserver = new MutationObserver(() => window.toastTimes.push([notice.hidden, performance.now()]));
    window.toastObserver.observe(notice, { attributes: true, attributeFilter: ['hidden'] });
}`;
const lifetime = `(() => {
    const appeared = window.toastTimes.findLast(([hidden]) => !hidden);
    const closed = window.toastTimes.findLast(([hidden]) => hidden);
    return closed[1] - appeared[1];
})()`;

async function failName(client) {
    await openSession(client);
    await client.fill("#singer-name", "x".repeat(81));
    await client.tap("#save-name");
    await client.wait(`${shown} && document.querySelector('#notice').classList.contains('error')`);
}

export async function checkToast(client, title) {
    await client.js(watch);
    await add(client, title);
    await client.wait(`${shown} && document.querySelector('#notice-text').textContent === 'Added · ${title}'`);
    assert.deepEqual(await client.js(state),
        { text: `Added · ${title}`, error: false, queue: true, close: false, count: 1 });
    assert.equal(await client.js("document.querySelector('#notice-action').textContent"), "Undo", "Added offers Undo");
    await client.wait(hidden, "Added closes by itself", 11000);
    const added = await client.js(lifetime);
    assert(added >= 7900 && added < 10000, `Added stays 8 s, got ${added}`);

    // A song is playing here, so each Add waits in the queue as its own request.
    const queued = `Array.from(document.querySelectorAll('#queue-entries .row-text strong'))
        .filter(row => row.textContent === ${JSON.stringify(title)}).length`;
    const before = await client.js(queued);
    await add(client, title);
    await client.wait(`${shown} && document.querySelector('#notice-action').textContent === 'Undo' && ${queued} === ${before + 1}`);
    await client.tap("#notice-action");
    await client.wait(`${queued} === ${before}`, "Undo takes this phone's new request back out of the queue");
    // Add it once more, so the queue is left as the later checks expect.
    await add(client, title);
    await client.wait(`${queued} === ${before + 1}`);

    await failName(client);
    assert.deepEqual(await client.js(state),
        { text: "Enter a name of 1–80 characters.", error: true, queue: false, close: true, count: 1 });
    await closeSheet(client, "session-sheet");
    await client.tap("#notice-close");
    await client.wait(hidden, "errors can be closed");

    await client.js(watch);
    await failName(client);
    await closeSheet(client, "session-sheet");
    await client.wait(hidden, "errors close by themselves", 11000);
    const error = await client.js(lifetime);
    assert(error >= 7900 && error < 10000, `errors stay 8 s, got ${error}`);

    await failName(client);
    await closeSheet(client, "session-sheet");
    await showCard(client, "find");
    await client.tap(`#songs button[aria-label="Add ${title}"]`);
    await client.wait(`${shown} && !document.querySelector('#notice').classList.contains('error') &&
        document.querySelector('#notice-text').textContent === 'Added · ${title}'`, "a new command replaces the error");
    console.log("PASS one toast for additions and errors, Undo of an add, Close and both lifetimes");
}
