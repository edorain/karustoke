// Pure formatting helpers shared by the phone page.

export function formatPosition(milliseconds) {
    if (!Number.isFinite(milliseconds) || milliseconds < 0) return "";
    const seconds = Math.floor(milliseconds / 1000);
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export function describeOffset(offset, t) {
    if (offset === 0) return t("0 ms");
    const size = Math.abs(offset);
    const amount = size % 1000 === 0 ? t("{seconds} s", { seconds: size / 1000 }) : t("{offset} ms", { offset: size });
    return offset < 0 ? t("{amount} earlier", { amount }) : t("{amount} later", { amount });
}

export function downloadVideoId(url) {
    try {
        const link = new URL(url.trim());
        const id = link.hostname === "youtu.be" ? link.pathname.slice(1)
            : ["youtube.com", "www.youtube.com", "m.youtube.com"].includes(link.hostname)
                ? link.searchParams.get("v")
                : null;
        return /^[\w-]{11}$/.test(id ?? "") ? id : "";
    } catch {
        return "";
    }
}

// Instrumental work still to do for the queue: non-zero counts of preparing, waiting and failed
// songs, in that order. Ready songs need nothing, so an all-ready queue gives an empty list.
export function separatorCounts(statuses) {
    const counts = { preparing: 0, waiting: 0, failed: 0 };
    for (const status of statuses) {
        if (status in counts) counts[status] += 1;
    }
    return Object.entries(counts)
        .filter(([, count]) => count > 0)
        .map(([status, count]) => ({ status, count }));
}

// Host download jobs with no queue row left to show them: library-only requests, and queued
// downloads whose rows were all removed.
export function unqueuedJobs(jobs, pendingEntryIds) {
    const queued = new Set(pendingEntryIds);
    return jobs.filter(job => !(job.entries ?? []).some(entry => queued.has(entry)));
}

// The job a downloading queue entry waits for, if the host list names one.
export function jobForEntry(jobs, entryId) {
    return jobs.find(job => (job.entries ?? []).includes(entryId)) ?? null;
}
