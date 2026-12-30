// The YouTube half of the one Songs search (LAY04): a pasted link is previewed for
// Download and queue, and any other term searches YouTube through the server.

export function youtubeLink(text) {
    return /youtu\.be|youtube\.com/i.test(text) ? text.trim() : "";
}

// How long typing must pause, with no library match, before YouTube is searched without a tap.
export const AUTO_SEARCH_DELAY = 1200;

export function createYoutube({ t, elements, search, isLive, downloadsAvailable, libraryHasResults, authorizationHeaders, resultRow, afterResults, setTimer = setTimeout, clearTimer = clearTimeout }) {
    const { youtube, heading, term: termLabel, availability, searchButton, status, results, downloadForm, downloadSubmit } = elements;
    let request = null;
    let autoTimer = null;
    // Each term is searched by itself once. After YouTube is busy or fails, searching waits for a tap.
    let autoSearched = null;
    let autoPaused = false;

    function showStatus(message) {
        if (status.textContent !== message) status.textContent = message;
        status.hidden = !message;
    }

    function render() {
        const term = search.value.trim();
        youtube.hidden = !term || !isLive();
        if (youtube.hidden) return;
        const link = youtubeLink(term);
        heading.textContent = libraryHasResults() ? t("Looking for another version?") : t("No library match");
        termLabel.textContent = `“${term}”`;
        availability.hidden = downloadsAvailable();
        availability.textContent = t("Offline · YouTube is unavailable. Library songs still work.");
        searchButton.hidden = !downloadsAvailable() || results.children.length > 0;
        searchButton.textContent = link ? t("Preview YouTube link") : t("Search YouTube");
        downloadForm.hidden = !downloadsAvailable() || (!link && results.children.length === 0);
        downloadSubmit.hidden = !link;
    }

    function reset() {
        clearTimer(autoTimer);
        autoTimer = null;
        request?.abort();
        request = null;
        results.replaceChildren();
        showStatus("");
        render();
    }

    async function searchNow() {
        if (!isLive() || !downloadsAvailable()) return;
        const term = search.value.trim();
        request?.abort();
        request = null;
        results.replaceChildren();
        if (youtubeLink(term)) {
            searchButton.hidden = true;
            downloadForm.hidden = false;
            showStatus(t("Downloads join the karaoke queue immediately."));
            return;
        }
        if (!term || [...term].length > 128) {
            showStatus(t("Enter a search of 1–128 characters."));
            return;
        }
        const current = new AbortController();
        request = current;
        showStatus(t("Searching YouTube…"));
        try {
            const params = new URLSearchParams({ q: term });
            const response = await fetch(`/youtube/search?${params}`, {
                method: "POST", signal: current.signal, cache: "no-store", headers: authorizationHeaders(),
            });
            if (request !== current) return;
            if (response.status === 429) {
                autoPaused = true;
                showStatus(t("YouTube search is busy. Try again shortly."));
                return;
            }
            if (response.status === 504) {
                autoPaused = true;
                showStatus(t("YouTube search timed out. Try again."));
                return;
            }
            if (!response.ok) throw new Error("YouTube search failed");
            const found = await response.json();
            if (request !== current) return;
            results.replaceChildren(...found.map(resultRow));
            showStatus(found.length ? t("Downloads join the karaoke queue immediately.") : t("No YouTube results found."));
            render();
            afterResults();
        } catch {
            if (request === current) {
                autoPaused = true;
                showStatus(t("YouTube search unavailable. Try again."));
            }
        } finally {
            if (request === current) request = null;
        }
    }

    // Called after the library answered a search: with no match, YouTube is asked once typing pauses.
    function searchIfNoMatch() {
        clearTimer(autoTimer);
        autoTimer = null;
        const term = search.value.trim();
        if (!term || youtubeLink(term) || [...term].length < 2 || [...term].length > 128 || libraryHasResults()
            || autoPaused || autoSearched === term || results.children.length || request) return;
        autoTimer = setTimer(() => {
            autoTimer = null;
            if (search.value.trim() !== term || libraryHasResults() || !isLive() || !downloadsAvailable()
                || request || results.children.length) return;
            autoSearched = term;
            void searchNow();
        }, AUTO_SEARCH_DELAY);
    }

    // A tap searches whatever the term, and lets later terms search by themselves again.
    async function searchByTap() {
        clearTimer(autoTimer);
        autoTimer = null;
        autoPaused = false;
        await searchNow();
    }

    return { render, reset, search: searchByTap, searchIfNoMatch };
}
