//! Slow, idle-only filling of `YouTube` details for songs downloaded before
//! downloads kept them.
//!
//! The worker asks the actor for one video at a time, and the actor answers
//! only while no download is running or waiting and no instrumental is being
//! prepared. Requests are an hour apart, and a block from `YouTube`, on a
//! fetch or on any download, pauses the worker for six hours, so filling in
//! adds little traffic on an address `YouTube` may be watching.

use std::{sync::Arc, time::Duration};

use karaoke_jobs::{DownloadWork, JobId, JobStatus, Transfer, VideoId, YtDlp};
use tokio::{
    runtime::Handle,
    sync::{Notify, mpsc, oneshot},
};
use tokio_util::sync::CancellationToken;

use crate::actor::{DetailsMessage, DetailsTurn, Message};

/// Time between asks while a host's refresh waits for downloads to finish,
/// and the least time between two fetches when a host asks for one.
pub(crate) const SHORT_PAUSE: Duration = Duration::from_secs(30);

pub(crate) fn run(
    downloader: &YtDlp,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
    (runtime, wake): (&Handle, &Arc<Notify>),
) {
    // The time between fetches, also before the first one after start, and the
    // time to wait after YouTube turned a fetch or a download away.
    let settings = crate::settings::get();
    let (refresh, blocked_pause) = (settings.details_refresh, settings.details_blocked_pause);
    let (mut pause, mut blocked) = (refresh, false);
    // A host's refresh wakes the worker early, but never during a block's pause
    // and never sooner than the short pause after the last fetch.
    while wait(
        pause,
        (!blocked).then_some(wake.as_ref()),
        shutdown,
        runtime,
    ) {
        (pause, blocked) = (refresh, false);
        let (reply, answer) = oneshot::channel();
        if actor
            .blocking_send(Message::Details(DetailsMessage::Next(reply)))
            .is_err()
        {
            break;
        }
        let video = match answer.blocking_recv() {
            Ok(DetailsTurn::Fetch(video)) => video,
            Ok(DetailsTurn::BackOff) => {
                tracing::info!("a download was blocked; pausing details fetches");
                (pause, blocked) = (blocked_pause, true);
                continue;
            }
            Ok(DetailsTurn::Soon) => {
                pause = SHORT_PAUSE;
                continue;
            }
            Ok(DetailsTurn::Wait) | Err(_) => continue,
        };
        let work = DownloadWork {
            id: JobId::new(0),
            video,
            cancel: CancellationToken::new(),
        };
        let result = Transfer::new(&work, shutdown, runtime)
            .ok_or(JobStatus::Failed)
            .and_then(|transfer| downloader.fetch_details(&transfer));
        if result == Err(JobStatus::Blocked) {
            tracing::info!(
                video = work.video.as_str(),
                "details fetch blocked; pausing"
            );
            (pause, blocked) = (blocked_pause, true);
        } else if let Err(status) = result {
            tracing::debug!(video = work.video.as_str(), ?status, "details fetch failed");
        }
        if actor
            .blocking_send(Message::Details(DetailsMessage::Fetched(result.is_ok())))
            .is_err()
        {
            break;
        }
    }
}

/// Sleeps unless shutdown comes first or, after the short pause, a host asks
/// for a refresh; returns whether to go on.
fn wait(
    pause: Duration,
    wake: Option<&Notify>,
    shutdown: &CancellationToken,
    runtime: &Handle,
) -> bool {
    runtime.block_on(async {
        let woken = async {
            match wake {
                Some(wake) => {
                    tokio::time::sleep(SHORT_PAUSE.min(pause)).await;
                    wake.notified().await;
                }
                None => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            () = shutdown.cancelled() => false,
            () = tokio::time::sleep(pause) => true,
            () = woken => true,
        }
    })
}

/// The video to fill in next, given what the library already knows.
pub(crate) fn candidate<'a>(
    videos: impl Iterator<Item = &'a str>,
    known: impl Fn(&str) -> bool,
    tried: &std::collections::BTreeSet<String>,
) -> Option<VideoId> {
    videos
        .filter(|video| !known(video) && !tried.contains(*video))
        .find_map(|video| VideoId::from_url(&format!("https://youtu.be/{video}")))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::candidate;

    #[test]
    fn the_candidate_skips_known_tried_and_invalid_videos() {
        let tried = BTreeSet::from(["abcdefghij1".to_owned()]);
        let next = candidate(
            ["abcdefghij0", "abcdefghij1", "bad", "abcdefghij2"].into_iter(),
            |video| video == "abcdefghij0",
            &tried,
        );
        assert_eq!(
            next.map(|video| video.as_str().to_owned()).as_deref(),
            Some("abcdefghij2"),
            "the first untried, unknown video"
        );
    }
}
