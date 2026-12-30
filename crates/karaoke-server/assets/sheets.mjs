// Sheets that host controls build at run time, which keeps the page under its size budget.

export function element(tag, attributes = {}, text = "") {
    const node = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
    if (text) node.textContent = text;
    return node;
}

export function sheetHead(id, title, close) {
    const head = element("div", { class: "between" });
    head.append(element("h2", { id }, title), close);
    return head;
}

// A confirmation sheet: a heading, one line and one button. It returns the parts that
// change with each question.
export function buildConfirmSheet(id, t, action) {
    const dialog = element("dialog", { id, class: "sheet", "aria-labelledby": `${id}-heading`, "aria-describedby": `${id}-text` });
    const heading = element("h2", { id: `${id}-heading` });
    const head = element("div", { class: "between" });
    head.append(heading, element("button", { type: "button", class: "close", "aria-label": t("Close"), "data-close": "" }, "✕"));
    const text = element("p", { id: `${id}-text` });
    const confirm = element("button", { id: `${id}-confirm`, type: "button", class: "primary" }, action);
    dialog.append(head, text, confirm);
    document.body.append(dialog);
    return { dialog, heading, text, confirm };
}
