// The host's TV lyric size and position (Lyrics tab). Only host connections receive the
// lyric_style frame, so the group stays hidden for guests. Values arrive from the server and
// a tap sends the whole style; the pressed button changes once the server confirms it.

export function createLyricStyleControl(group, send) {
    const sizes = group ? Array.from(group.querySelectorAll("[data-size]")) : [];
    const positions = group ? Array.from(group.querySelectorAll("[data-position]")) : [];
    let style = null;
    let live = false;

    function render() {
        if (!group) return;
        group.hidden = !style;
        for (const button of sizes) {
            button.disabled = !live || !style;
            button.setAttribute("aria-pressed", String(style?.size === button.dataset.size));
        }
        for (const button of positions) {
            button.disabled = !live || !style;
            button.setAttribute("aria-pressed", String(style?.position === button.dataset.position));
        }
    }

    for (const button of sizes) {
        button.addEventListener("click", () => {
            if (style && style.size !== button.dataset.size) send({ size: button.dataset.size, position: style.position });
        });
    }
    for (const button of positions) {
        button.addEventListener("click", () => {
            if (style && style.position !== button.dataset.position) send({ size: style.size, position: button.dataset.position });
        });
    }

    return {
        update(frame) {
            style = frame ? { size: frame.size, position: frame.position } : null;
            render();
        },
        setLive(value) {
            live = value;
            render();
        },
        render,
    };
}
