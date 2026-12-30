//! Slow, idle-only filling of `YouTube` details for songs downloaded before
//! downloads kept them.
//!
//! The worker asks the actor for one video at a time, and the actor answers
//! only while no download is running or waiting and no instrumental is being
//! prepared. Requests are an hour apart, and a block from `YouTube`, on a
//! fetch or on any download, pauses the worker for six hours, so filling in
//! adds little traffic on an address `YouTube` may be watching.

use std::time::Duration;

use karaoke_jobs::{DownloadWork, JobId, JobStatus, Transfer, VideoId, YtDlp};
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
};
use tokio_util::sync::CancellationToken;

use crate::actor::{DetailsMessage, DetailsTurn, Message};

/// Time between fetches, and before the first one after start.
pub(crate) const PAUSE: Duration = Duration::from_secs(60 * 60);
/// Time to wait after `YouTube` turned a fetch or a download away.
pub(crate) const BLOCKED_PAUSE: Duration = Duration::from_secs(6 * 60 * 60);

pub(crate) fn run(
    downloader: &YtDlp,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
    runtime: &Handle,
) {
    let mut pause = PAUSE;
    while wait(pause, shutdown, runtime) {
        pause = PAUSE;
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
                pause = BLOCKED_PAUSE;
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
            pause = BLOCKED_PAUSE;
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

/// Sleeps unless shutdown comes first; returns whether to go on.
fn wait(pause: Duration, shutdown: &CancellationToken, runtime: &Handle) -> bool {
    runtime.block_on(async {
        tokio::select! {
            () = shutdown.cancelled() => false,
            () = tokio::time::sleep(pause) => true,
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
