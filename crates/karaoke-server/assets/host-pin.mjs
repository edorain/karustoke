// The host PIN sheet. When the host set KARAOKE_HOST_PIN, Show Host controls asks for the
// PIN before it opens the Host page. The server decides: the Host page joins as a guest, and
// goes back here, until this participant entered the PIN during this server session.
import { element, sheetHead } from "./sheets.mjs";

// What the server accepts as a PIN: 4 to 12 digits.
export function pinReady(value) {
    return /^\d{4,12}$/.test(value);
}

// What the sheet does with the server's answer to POST /host/access.
export function pinOutcome(answer, t) {
    switch (answer?.access) {
    case "pin_needed":
        return { ask: true, note: "" };
    case "wrong_pin":
        return { ask: true, note: t("That PIN isn’t right. Try again.") };
    case "paused": {
        const seconds = Math.max(1, Math.ceil(Number(answer.retry_after_secs) || 60));
        return { ask: true, note: t("Too many wrong tries. Try again in {seconds} seconds.", { seconds }) };
    }
    default:
        // Open, or an answer this page doesn't know: the Host page asks the server itself.
        return { ask: false, note: "" };
    }
}

function buildSheet(t) {
    const id = "host-pin";
    const dialog = element("dialog", { id, class: "sheet", "aria-labelledby": `${id}-heading` });
    const form = element("form", { id: `${id}-form`, method: "dialog" });
    const close = element("button", { type: "button", class: "close", "aria-label": t("Close"), "data-close": "" }, "✕");
    const field = element("input", {
        id: `${id}-field`,
        name: "pin",
        type: "password",
        inputmode: "numeric",
        autocomplete: "off",
        maxlength: "12",
        class: "pin-field",
        "aria-label": t("Host PIN"),
        required: "",
    });
    const note = element("small", { id: `${id}-note`, class: "hint", role: "status" });
    note.hidden = true;
    const submit = element("button", { id: `${id}-submit`, class: "primary", type: "submit" }, t("Open Host controls"));
    submit.disabled = true;
    form.append(
        sheetHead(`${id}-heading`, t("Enter the host PIN"), close),
        element("p", { class: "hint" }, t("The host set a PIN for Host controls. You only enter it once tonight.")),
        field,
        note,
        submit,
    );
    dialog.append(form);
    document.body.append(dialog);
    close.addEventListener("click", () => dialog.close());
    return { dialog, form, field, note, submit };
}

// `headers` gives this phone's participant token; `go` opens the Host page.
export function createHostPin({ t, headers, go, request = fetch }) {
    let sheet = null;
    let busy = false;

    async function ask(pin) {
        try {
            const response = await request("/host/access", {
                method: "POST",
                headers: { ...headers(), "Content-Type": "application/json" },
                body: JSON.stringify(pin === undefined ? {} : { pin }),
                cache: "no-store",
            });
            return response.ok ? await response.json() : null;
        } catch {
            return null;
        }
    }

    function show(note) {
        sheet ??= wire(buildSheet(t));
        sheet.note.textContent = note;
        sheet.note.hidden = !note;
        sheet.field.value = "";
        sheet.submit.disabled = true;
        if (!sheet.dialog.open) sheet.dialog.showModal();
        sheet.field.focus();
    }

    function wire(parts) {
        parts.field.addEventListener("input", () => {
            parts.submit.disabled = busy || !pinReady(parts.field.value);
        });
        parts.form.addEventListener("submit", async event => {
            event.preventDefault();
            if (busy || !pinReady(parts.field.value)) return;
            busy = true;
            parts.submit.disabled = true;
            const outcome = pinOutcome(await ask(parts.field.value), t);
            busy = false;
            if (outcome.ask) {
                show(outcome.note);
                return;
            }
            parts.dialog.close();
            go();
        });
        return parts;
    }

    return {
        // Show Host controls was tapped.
        async open() {
            if (busy) return;
            busy = true;
            const outcome = pinOutcome(await ask(), t);
            busy = false;
            if (outcome.ask) show(outcome.note);
            else go();
        },
    };
}
