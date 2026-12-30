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
        const note = singer.client_id === self ? t("You") : singer.client_id === onMic ? t("On the mic") : "";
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

function element(tag, attributes = {}, text = "") {
    const node = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
    if (text) node.textContent = text;
    return node;
}

function sheetHead(id, title, close) {
    const head = element("div", { class: "between" });
    head.append(element("h2", { id }, title), close);
    return head;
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
