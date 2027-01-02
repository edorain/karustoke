import { element, sheetHead } from "./sheets.mjs";

// Host controls for the other singers in the room: the list in Your session, the
// "Adding songs for" choice and the "Sung by" choice on a waiting song.

// Singers as choices, the host first as "Me", the others in join order.
const plain = (text, values = {}) => text.replace(/\{(\w+)\}/g, (match, key) => values[key] ?? match);

export function singerChoices(singers, self, t = plain) {
    const sorted = [...singers].sort((a, b) => a.client_id - b.client_id);
    const me = sorted.find(singer => singer.client_id === self);
    const others = sorted.filter(singer => singer.client_id !== self);
    return [
        ...(me ? [{ id: me.client_id, label: t("Me ({name})", { name: me.name }) }] : []),
        ...others.map(singer => ({ id: singer.client_id, label: singer.name })),
    ];
}

// How many of a singer's songs are still waiting, for the removal question.
export function waitingCount(pending, singer) {
    return pending.filter(entry => entry.singer_id === singer).length;
}

// The chosen singer for new songs, back to the host when that singer has left.
export function queueTarget(chosen, singers, self) {
    return chosen !== self && singers.some(singer => singer.client_id === chosen) ? chosen : self;
}

export function fillSelect(select, choices, value) {
    const current = [...select.options].map(option => `${option.value}:${option.textContent}`).join("|");
    const next = choices.map(choice => `${choice.id}:${choice.label}`).join("|");
    if (current !== next) {
        select.replaceChildren(...choices.map(choice => {
            const option = document.createElement("option");
            option.value = String(choice.id);
            option.textContent = choice.label;
            return option;
        }));
    }
    select.value = String(value);
}

// One row per singer. The host's own row has no buttons; the singer on the mic keeps a
// disabled Remove, so the host sees why it is unavailable.
export function renderSingerRows(list, { singers, self, onMic, live, t, onRename, onRemove }) {
    const rows = [...singers].sort((a, b) => a.client_id - b.client_id).map(singer => {
        const item = document.createElement("li");
        item.className = "row singer-row";
        item.dataset.singerId = String(singer.client_id);
        const text = document.createElement("span");
        text.className = "row-text";
        const name = document.createElement("strong");
        name.textContent = singer.name;
        text.append(name);
        const note = singer.client_id === self ? t("You") : singer.client_id === onMic ? t("On the mic")
            : singer.no_phone ? t("No phone") : "";
        if (note) {
            const small = document.createElement("small");
            small.textContent = note;
            text.append(small);
        }
        const actions = document.createElement("span");
        actions.className = "row-actions";
        if (singer.client_id !== self) {
            const rename = document.createElement("button");
            rename.type = "button";
            rename.textContent = t("Rename");
            rename.disabled = !live;
            rename.setAttribute("aria-label", t("Rename {name}", { name: singer.name }));
            rename.setAttribute("aria-haspopup", "dialog");
            rename.addEventListener("click", () => onRename(singer));
            const remove = document.createElement("button");
            remove.type = "button";
            remove.textContent = t("Remove");
            remove.disabled = !live || singer.client_id === onMic;
            remove.setAttribute("aria-label", t("Remove {name}", { name: singer.name }));
            remove.setAttribute("aria-haspopup", "dialog");
            remove.addEventListener("click", () => onRemove(singer));
            actions.append(rename, remove);
        }
        item.append(text, actions);
        return item;
    });
    list.replaceChildren(...rows);
}

// The Rename and Remove sheets, built here to keep the page under its size budget.
export function buildSingerDialogs(t) {
    const rename = element("dialog", { id: "rename-singer-dialog", class: "sheet", "aria-labelledby": "rename-singer-heading" });
    const form = element("form", { id: "rename-singer-form", method: "dialog" });
    const label = element("label", { for: "rename-singer-name" }, t("Name shown in the queue and on the TV"));
    const field = element("input", { id: "rename-singer-name", name: "name", type: "text", maxlength: "160", required: "" });
    const close = element("button", { id: "cancel-rename-singer", type: "button", class: "close", "aria-label": t("Close") }, "✕");
    form.append(sheetHead("rename-singer-heading", t("Rename singer"), close), label, field,
        element("button", { id: "save-singer-name", class: "primary", type: "submit" }, t("Rename")));
    rename.append(form);
    const remove = element("dialog", {
        id: "remove-singer-dialog", class: "sheet",
        "aria-labelledby": "remove-singer-heading", "aria-describedby": "remove-singer-description",
    });
    remove.append(
        sheetHead("remove-singer-heading", t("Remove singer?"),
            element("button", { type: "button", class: "close", "aria-label": t("Close"), "data-close": "" }, "✕")),
        element("p", { id: "remove-singer-description" }),
        element("button", { id: "confirm-remove-singer", type: "button", class: "primary" }, t("Remove singer")),
    );
    document.body.append(rename, remove);
    return { rename, remove, field, description: remove.querySelector("p"), heading: remove.querySelector("h2") };
}

// Singer names (option A of the singer names proposal): a new phone is asked for a name,
// the phone remembers the last name and picture for the next night, a shared name gets a
// quiet line, and the host can add someone without a phone.

// The server forgets singers when it stops, so the phone keeps its own last name and picture.
export const NAME_KEY = "karaoke.singer-name.v1";

export function rememberedSinger(storage) {
    try {
        const saved = JSON.parse(storage.getItem(NAME_KEY) ?? "null");
        const name = typeof saved?.name === "string" && saved.name.trim() && [...saved.name].length <= 80 ? saved.name : null;
        const picture = Number.isInteger(saved?.picture) && saved.picture >= 0 && saved.picture <= 4 ? saved.picture : 0;
        return name ? { name, picture } : null;
    } catch {
        return null;
    }
}

export function rememberSinger(storage, change) {
    try {
        const saved = rememberedSinger(storage) ?? { name: null, picture: 0 };
        const next = { ...saved, ...change };
        if (next.name) storage.setItem(NAME_KEY, JSON.stringify(next));
    } catch {
        // Storage is off; the name lasts for tonight only.
    }
}

export function forgetSinger(storage) {
    try {
        storage.removeItem(NAME_KEY);
    } catch {
        // Storage is off, so nothing was kept.
    }
}

export const defaultName = (name, id) => name === `Singer ${id}`;

// A name worth saving has visible text and differs from the one in use.
export const savableName = (value, current) => value.trim() !== "" && value !== current;

// Another singer already using this name, ignoring case and outer spaces.
export function sameName(singers, self, name) {
    const wanted = name.trim().toLocaleLowerCase();
    if (!wanted) return null;
    return singers.find(singer => singer.client_id !== self && singer.name.trim().toLocaleLowerCase() === wanted) ?? null;
}

export function sameNameText(t, name) {
    return t("Someone here is already called {name}. An initial helps the TV tell you apart.", { name: name.trim() });
}

const PICTURES = [["Default", "#i-person"], ["Cat", "#picture-1"], ["Fox", "#picture-2"], ["Bear", "#picture-3"], ["Owl", "#picture-4"]];

function picturePicker(t) {
    const fieldset = element("fieldset", { class: "picture-picker" });
    fieldset.append(element("legend", {}, t("Profile picture")));
    const options = element("div", { class: "picture-options" });
    const buttons = PICTURES.map(([label, symbol], picture) => {
        const choice = element("button", { type: "button", class: "picture-choice", "data-picture": String(picture), "aria-label": t(label), "aria-pressed": String(picture === 0) });
        const avatar = element("span", { class: "avatar" });
        const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        svg.setAttribute("aria-hidden", "true");
        const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
        use.setAttribute("href", symbol);
        svg.append(use);
        avatar.append(svg);
        choice.append(avatar);
        choice.addEventListener("click", () => select(picture));
        options.append(choice);
        return choice;
    });
    let chosen = 0;
    function select(picture) {
        chosen = picture;
        for (const button of buttons) button.setAttribute("aria-pressed", String(Number(button.dataset.picture) === picture));
    }
    fieldset.append(options);
    return { fieldset, select, value: () => chosen };
}

// One name sheet: a heading, a line, the name field, the shared-name line, a picture row and
// the buttons. The submit button stays dimmed until the name has visible text.
function nameSheet(id, t, { heading, line, submit, close }) {
    const dialog = element("dialog", { id, class: "sheet", "aria-labelledby": `${id}-heading` });
    const form = element("form", { id: `${id}-form`, method: "dialog" });
    const head = close
        ? sheetHead(`${id}-heading`, heading, element("button", { type: "button", class: "close", "aria-label": t("Close"), "data-close": "" }, "✕"))
        : element("h2", { id: `${id}-heading` }, heading);
    const field = element("input", { id: `${id}-name`, name: "name", type: "text", maxlength: "160", autocomplete: "nickname", "aria-label": t("Singer name"), required: "" });
    const same = element("small", { id: `${id}-same`, class: "hint same-name", role: "status" });
    same.hidden = true;
    const pictures = picturePicker(t);
    const button = element("button", { id: `${id}-submit`, class: "primary", type: "submit" }, submit);
    button.disabled = true;
    form.append(head, element("p", { class: "hint" }, line), field, same, pictures.fieldset, button);
    dialog.append(form);
    document.body.append(dialog);
    return { dialog, form, field, same, pictures, button };
}

export function buildNameSheets(t) {
    const welcome = nameSheet("name-prompt", t, {
        heading: t("What should the TV call you?"),
        line: t("It shows in the queue and on the TV when it’s your turn."),
        submit: t("Start singing"),
        close: false,
    });
    welcome.pictures.fieldset.before(element("small", { class: "hint" }, t("You can change it later from your name at the top right.")));
    const later = element("button", { id: "name-prompt-later", type: "button", class: "wide soft" }, t("Not now"));
    welcome.form.append(later);
    const add = nameSheet("add-singer", t, {
        heading: t("Add a singer without a phone"),
        line: t("You add songs for them. The TV uses this name."),
        submit: t("Add singer"),
        close: true,
    });
    return { welcome: { ...welcome, later }, add };
}
