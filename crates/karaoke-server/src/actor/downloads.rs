use std::collections::{BTreeMap, BTreeSet, VecDeque};

use karaoke_core::{ClientId, Command, Ctx, EntryId, Event, Role, SongId, apply, discard_download};
use karaoke_jobs::{
    DownloadError, DownloadOptions, DownloadQuality, DownloadRequest, JobId, JobStatus, Jobs,
    RequestStatus, VideoId,
};
use karaoke_protocol::{
    Intent, ServerMessage, VERSION, WireDownloadCopy, WireDownloadJob, WireDownloadQuality,
    WireDownloadStatus, WireRejection, WireRole,
};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{DownloadTask, Outcome, Session};

#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod tests;

/// How many recently found video titles the actor keeps for queue labels.
pub(super) const SEARCH_TITLE_LIMIT: usize = 200;

#[derive(Default)]
pub(super) struct Downloads {
    jobs: Jobs,
    /// Titles of recently found videos, oldest first.
    titles: VecDeque<(VideoId, String)>,
    queue_entries: BTreeMap<JobId, BTreeSet<EntryId>>,
    worker: Option<mpsc::Sender<DownloadTask>>,
    running: Option<CancellationToken>,
    generation: Option<watch::Sender<u64>>,
    /// Whether `YouTube` blocked a download since the details worker last asked.
    blocked: bool,
}

impl Downloads {
    /// Whether no download is running or waiting.
    pub(super) fn idle(&self) -> bool {
        self.running.is_none() && self.jobs.active().next().is_none()
    }

    /// Whether `YouTube` blocked a download since the last call.
    pub(super) fn take_blocked(&mut self) -> bool {
        std::mem::take(&mut self.blocked)
    }

    pub(super) fn configure(&mut self, worker: mpsc::Sender<DownloadTask>) {
        self.worker = Some(worker);
    }

    pub(super) fn enable_scans(&mut self, generation: watch::Sender<u64>) {
        self.generation = Some(generation);
    }

    pub(super) const fn enabled(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn host_queue(&self) -> ServerMessage {
        if self
            .jobs
            .active()
            .any(|(_, request)| request.options != DownloadOptions::default())
        {
            return ServerMessage::DownloadQueueWithOptions {
                protocol_version: VERSION,
                jobs: self
                    .jobs
                    .active()
                    .map(|(id, request)| WireDownloadCopy {
                        job_id: id.get(),
                        video_id: request.video.as_str().to_owned(),
                        quality: wire_quality(request.options.quality),
                        captions: request.options.captions,
                        title: self.found_title(&request.video),
                        entries: self.entries_for(id),
                    })
                    .collect(),
            };
        }
        ServerMessage::DownloadQueue {
            protocol_version: VERSION,
            jobs: self
                .jobs
                .active()
                .map(|(id, request)| WireDownloadJob {
                    job_id: id.get(),
                    video_id: request.video.as_str().to_owned(),
                    title: self.found_title(&request.video),
                    entries: self.entries_for(id),
                })
                .collect(),
        }
    }

    /// Queue entries still waiting for a job, so a host sees one row per queued song.
    fn entries_for(&self, id: JobId) -> Vec<u64> {
        self.queue_entries
            .get(&id)
            .map_or_else(Vec::new, |entries| {
                entries.iter().map(|entry| entry.get()).collect()
            })
    }

    pub(super) fn latest(&self, singer: ClientId) -> impl Iterator<Item = ServerMessage> {
        self.jobs
            .latest(singer)
            .into_iter()
            .flat_map(|request| frames(request, self.found_title(&request.request.video)))
    }

    fn request(
        &mut self,
        singer: ClientId,
        url: &str,
        options: DownloadOptions,
    ) -> Result<JobId, WireRejection> {
        let request = self.validate_request(url, options)?;
        self.jobs
            .request_with_options(singer, request)
            .map_err(rejection)
    }

    fn validate_request(
        &self,
        url: &str,
        options: DownloadOptions,
    ) -> Result<DownloadRequest, WireRejection> {
        if self.worker.as_ref().is_none_or(mpsc::Sender::is_closed) {
            return Err(WireRejection::DownloadUnavailable);
        }
        let video = VideoId::from_url(url).ok_or(WireRejection::InvalidCommand)?;
        Ok(DownloadRequest { video, options })
    }

    /// Remembers the titles a search found, replacing older titles of the same videos.
    fn remember_titles(&mut self, found: Vec<(VideoId, String)>) {
        for (video, title) in found {
            self.titles.retain(|(known, _)| *known != video);
            if self.titles.len() >= SEARCH_TITLE_LIMIT {
                self.titles.pop_front();
            }
            self.titles.push_back((video, title));
        }
    }

    /// The title a recent search showed for this video, if any.
    fn found_title(&self, video: &VideoId) -> Option<String> {
        self.titles
            .iter()
            .rev()
            .find(|(known, _)| known == video)
            .map(|(_, title)| title.clone())
    }

    /// The label a queued download shows until its media is installed.
    fn provisional_title(&self, video: &VideoId) -> String {
        self.found_title(video)
            .unwrap_or_else(|| format!("YouTube video {}", video.as_str()))
    }

    fn cancel(&mut self, role: Role, id: JobId) -> Result<(), WireRejection> {
        if self.jobs.cancel(role, id).map_err(rejection)?
            && let Some(running) = &self.running
        {
            running.cancel();
        }
        Ok(())
    }

    pub(super) fn forget_removed_entries(&mut self, events: &[Event]) {
        for event in events {
            if let Event::EntryRemoved(entry) = event {
                self.queue_entries.retain(|_, entries| {
                    entries.remove(entry);
                    !entries.is_empty()
                });
            } else if matches!(event, Event::PendingCleared) {
                self.queue_entries.clear();
            }
        }
    }
}

impl Session {
    pub(super) fn search_titles(&mut self, found: Vec<(VideoId, String)>) {
        self.downloads.remember_titles(found);
    }

    fn request_download_and_queue(
        &mut self,
        singer: ClientId,
        role: Role,
        url: &str,
        options: DownloadOptions,
    ) -> Result<JobId, WireRejection> {
        let request = self.downloads.validate_request(url, options)?;
        let entry = self
            .last_entry
            .checked_add(1)
            .map(EntryId::new)
            .ok_or(WireRejection::Internal)?;
        let applied = apply(
            &self.state,
            Command::QueueDownload(self.downloads.provisional_title(&request.video)),
            &Ctx {
                client: singer,
                role,
                entry_id: Some(entry),
            },
        )?;
        // Publish only after both queue allocation and job admission succeed.
        let id = self
            .downloads
            .jobs
            .request_with_options(singer, request)
            .map_err(rejection)?;
        self.last_entry = entry.get();
        self.downloads
            .queue_entries
            .entry(id)
            .or_default()
            .insert(entry);
        self.publish(applied);
        tracing::debug!(
            job_id = id.get(),
            entry_id = entry.get(),
            client_id = singer.get(),
            "download queued"
        );
        Ok(id)
    }

    fn cancel_download(&mut self, role: Role, id: JobId) -> Result<JobId, WireRejection> {
        self.downloads.cancel(role, id).map(|()| {
            if !self.downloads.jobs.is_running(id) {
                self.remove_download_entries(id);
            }
            id
        })
    }

    pub(super) fn download_command(
        &mut self,
        singer: ClientId,
        role: Role,
        intent: &Intent,
    ) -> Option<Outcome> {
        let outcome = self.download_request(singer, role, intent)?;
        Some(self.download_outcome(outcome))
    }

    fn download_request(
        &mut self,
        singer: ClientId,
        role: Role,
        intent: &Intent,
    ) -> Option<Result<JobId, WireRejection>> {
        Some(match intent {
            Intent::RequestDownload { url } => {
                self.downloads
                    .request(singer, url, DownloadOptions::default())
            }
            Intent::RequestDownloadWithOptions {
                url,
                quality,
                captions,
            } => self
                .downloads
                .request(singer, url, download_options(*quality, *captions)),
            Intent::RequestDownloadAndQueue {
                url,
                quality,
                captions,
            } => self.request_download_and_queue(
                singer,
                role,
                url,
                download_options(*quality, *captions),
            ),
            Intent::CancelDownload { job_id } => self.cancel_download(role, JobId::new(*job_id)),
            Intent::AddToQueue { .. }
            | Intent::AddToQueueFor { .. }
            | Intent::SetEntrySinger { .. }
            | Intent::RenameSinger { .. }
            | Intent::RemoveSinger { .. }
            | Intent::RemoveOwnEntry { .. }
            | Intent::RemoveAnyEntry { .. }
            | Intent::Reorder { .. }
            | Intent::ClearQueue
            | Intent::RescanLibrary
            | Intent::RenameSong { .. }
            | Intent::DeleteSong { .. }
            | Intent::RenameSelf { .. }
            | Intent::SelectPicture { .. }
            | Intent::Skip
            | Intent::UndoSkip
            | Intent::Restart
            | Intent::Pause
            | Intent::Resume
            | Intent::Seek { .. }
            | Intent::SelectAudio { .. }
            | Intent::SetPitch { .. }
            | Intent::SetTempo { .. }
            | Intent::SetVideoOffset { .. }
            | Intent::SetLyricOffset { .. }
            | Intent::SetPracticeLoop { .. }
            | Intent::ClearPracticeLoop { .. }
            | Intent::SelectSubtitle { .. }
            | Intent::FindLyrics { .. }
            | Intent::ChooseLyrics { .. }
            | Intent::SetNormalizationParameter { .. }
            | Intent::ResetNormalization
            | Intent::SetLyricStyle { .. }
            | Intent::SetNormalization { .. }
            | Intent::SetJoinQr { .. }
            | Intent::SetVolume { .. } => return None,
        })
    }

    fn download_outcome(&mut self, outcome: Result<JobId, WireRejection>) -> Outcome {
        match outcome {
            Ok(id) => self.notify_download(id),
            Err(reason) => return Outcome::Rejected(reason),
        }
        self.dispatch_download();
        self.notify_download_host();
        Outcome::Accepted(self.state.revision().get())
    }

    pub(super) fn download_finished(&mut self, id: JobId, status: JobStatus) {
        if self.downloads.jobs.finish(id, status) {
            self.downloads.running = None;
            self.downloads.blocked |= status == JobStatus::Blocked;
            self.remove_download_entries(id);
            tracing::info!(job_id = id.get(), ?status, "download finished");
            self.notify_download(id);
            self.dispatch_download();
            self.notify_download_host();
        }
    }

    pub(super) fn download_installed(&mut self, id: JobId, song: SongId) {
        if !self.downloads.jobs.is_running(id) {
            return;
        }
        let entries = self.downloads.queue_entries.remove(&id).unwrap_or_default();
        let published = if entries.is_empty() {
            self.publish_download_song(song)
        } else {
            self.publish_queued_download_song(song, &entries)
        };
        let status = if published {
            if let Some(generation) = &self.downloads.generation {
                let next = generation.borrow().saturating_add(1);
                generation.send_replace(next);
            }
            // Replace any pending pre-install scan with one that sees the new file.
            if let Err(reason) = self.library.request()
                && reason != WireRejection::Busy
            {
                tracing::warn!(%reason, job_id = id.get(), "download catalog refresh unavailable");
            }
            JobStatus::Succeeded
        } else {
            self.discard_download_entries(id, &entries);
            JobStatus::Failed
        };
        self.download_finished(id, status);
    }

    fn remove_download_entries(&mut self, id: JobId) {
        if let Some(entries) = self.downloads.queue_entries.remove(&id) {
            self.discard_download_entries(id, &entries);
        }
    }

    fn discard_download_entries(&mut self, id: JobId, entries: &BTreeSet<EntryId>) {
        match discard_download(&self.state, entries) {
            Ok(applied) => self.publish(applied),
            Err(reason) => {
                tracing::warn!(job_id = id.get(), %reason, "download queue cleanup rejected");
            }
        }
    }

    pub(super) fn accepts_scan(&self, generation: u64) -> bool {
        self.downloads
            .generation
            .as_ref()
            .is_none_or(|current| generation >= *current.borrow())
    }

    fn notify_download_host(&mut self) {
        let frame = self.downloads.host_queue();
        self.connections.retain(|id, connection| {
            if connection.role != WireRole::Host
                || connection.outbound.try_send(frame.clone()).is_ok()
            {
                true
            } else {
                connection.cancelled.cancel();
                self.edits.disconnect(*id);
                false
            }
        });
    }

    fn dispatch_download(&mut self) {
        while let Some((id, request)) = self.downloads.jobs.start_next_with_options() {
            let cancel = CancellationToken::new();
            let work = DownloadTask {
                id,
                request,
                cancel: cancel.clone(),
            };
            if self
                .downloads
                .worker
                .as_ref()
                .is_some_and(|worker| worker.try_send(work).is_ok())
            {
                self.downloads.running = Some(cancel);
                tracing::info!(job_id = id.get(), "download started");
                self.notify_download(id);
                break;
            }
            if self.downloads.jobs.finish(id, JobStatus::Failed) {
                self.remove_download_entries(id);
                tracing::warn!(job_id = id.get(), "download dispatch failed");
                self.notify_download(id);
            }
        }
    }

    fn notify_download(&mut self, id: JobId) {
        self.connections.retain(|_, connection| {
            let Some(request) = self
                .downloads
                .jobs
                .latest(connection.singer)
                .filter(|request| request.id == id)
            else {
                return true;
            };
            let title = self.downloads.found_title(&request.request.video);
            if frames(request, title).all(|frame| connection.outbound.try_send(frame).is_ok()) {
                true
            } else {
                connection.cancelled.cancel();
                false
            }
        });
    }
}

const fn rejection(error: DownloadError) -> WireRejection {
    match error {
        DownloadError::ClientBusy => WireRejection::DownloadClientBusy,
        DownloadError::Full => WireRejection::DownloadQueueFull,
        DownloadError::Forbidden => WireRejection::Forbidden,
        DownloadError::Missing => WireRejection::DownloadNotActive,
        DownloadError::IdsExhausted => WireRejection::Internal,
    }
}

fn frames(request: &RequestStatus, title: Option<String>) -> impl Iterator<Item = ServerMessage> {
    let status = ServerMessage::DownloadStatus {
        protocol_version: VERSION,
        job_id: request.id.get(),
        status: match request.status {
            JobStatus::Pending => WireDownloadStatus::Pending,
            JobStatus::Running => WireDownloadStatus::Running,
            JobStatus::Cancelled => WireDownloadStatus::Cancelled,
            JobStatus::Succeeded => WireDownloadStatus::Succeeded,
            JobStatus::Failed => WireDownloadStatus::Failed,
            JobStatus::TimedOut => WireDownloadStatus::TimedOut,
            JobStatus::Blocked => WireDownloadStatus::Blocked,
        },
    };
    let details = match request.status {
        JobStatus::Cancelled | JobStatus::Failed | JobStatus::TimedOut | JobStatus::Blocked => {
            let copy = &request.request;
            Some(ServerMessage::DownloadDetails {
                protocol_version: VERSION,
                copy: WireDownloadCopy {
                    job_id: request.id.get(),
                    video_id: copy.video.as_str().to_owned(),
                    quality: wire_quality(copy.options.quality),
                    captions: copy.options.captions,
                    title,
                    entries: Vec::new(),
                },
            })
        }
        JobStatus::Pending | JobStatus::Running | JobStatus::Succeeded => None,
    };
    std::iter::once(status).chain(details)
}

const fn wire_quality(quality: DownloadQuality) -> WireDownloadQuality {
    match quality {
        DownloadQuality::Best => WireDownloadQuality::Best,
        DownloadQuality::UpTo360p => WireDownloadQuality::UpTo360p,
        DownloadQuality::UpTo720p => WireDownloadQuality::UpTo720p,
    }
}

const fn download_options(quality: WireDownloadQuality, captions: bool) -> DownloadOptions {
    let quality = match quality {
        WireDownloadQuality::Best => DownloadQuality::Best,
        WireDownloadQuality::UpTo360p => DownloadQuality::UpTo360p,
        WireDownloadQuality::UpTo720p => DownloadQuality::UpTo720p,
    };
    DownloadOptions { quality, captions }
}
