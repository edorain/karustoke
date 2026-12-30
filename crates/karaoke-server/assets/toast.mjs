// One toast for every notice on the phone page.
// A notice with a success action (such as Queue or Undo) uses the success colour and closes after
// the action's own time. A notice with an error action (such as a download's Details) uses the
// error colour, offers Close and can stay until closed. Any other notice is a warning or error:
// error colour, Close, 8 seconds.
// UI08: a line along the bottom edge drains over the toast's time, and the toast slides away the way
// it rose in. With reduced motion neither moves.
import { motionAllowed } from "./motion.mjs";

const NOTICE_LONG_MS = 8000;
const LEAVE_MS = 160;

export function createToast({ notice, text, action, close, actions }) {
    let timer = null;
    let run = null;
    let closed = null;
    let leaving = null;
    const time = document.createElement("i");
    time.className = "notice-time";
    time.setAttribute("aria-hidden", "true");
    time.hidden = true;
    notice.append(time);

    function stopLeaving() {
        leaving?.cancel();
        leaving = null;
        notice.classList.remove("leaving");
    }

    function hide() {
        run = null;
        closed = null;
        stopLeaving();
        for (const animation of time.getAnimations()) animation.cancel();
        if (notice.hidden || !motionAllowed()) {
            notice.hidden = true;
            return;
        }
        // The toast keeps its words while it slides away; nothing on it answers a tap any more.
        notice.classList.add("leaving");
        const animation = notice.animate([{ opacity: 1, translate: "0 0" }, { opacity: 0, translate: "0 12px" }],
            { duration: LEAVE_MS, easing: "ease-in" });
        leaving = animation;
        animation.finished.then(() => {
            if (leaving !== animation) return;
            leaving = null;
            notice.classList.remove("leaving");
            notice.hidden = true;
        }, () => {});
    }

    function show(message, actionName = null) {
        const chosen = actions[actionName] ?? null;
        const error = !chosen || chosen.tone === "error";
        clearTimeout(timer);
        if (!message) {
            hide();
            return;
        }
        stopLeaving();
        if (text.textContent !== message) text.textContent = message;
        action.hidden = !chosen;
        close.hidden = !error;
        if (chosen) {
            action.textContent = chosen.label;
            if (chosen.go) action.dataset.go = chosen.go;
            else delete action.dataset.go;
        }
        run = chosen?.run ?? null;
        closed = chosen?.onClose ?? null;
        notice.classList.toggle("error", error);
        notice.hidden = false;
        const ms = chosen ? chosen.ms : NOTICE_LONG_MS;
        for (const animation of time.getAnimations()) animation.cancel();
        time.hidden = !ms || !motionAllowed();
        if (ms) {
            timer = setTimeout(hide, ms);
            if (!time.hidden) time.animate([{ transform: "scaleX(1)" }, { transform: "scaleX(0)" }], { duration: ms, easing: "linear" });
        }
    }

    action.addEventListener("click", () => {
        if (!run) return;
        const chosen = run;
        chosen();
    });
    close.addEventListener("click", () => {
        const onClose = closed;
        show("");
        onClose?.();
    });
    return show;
}
