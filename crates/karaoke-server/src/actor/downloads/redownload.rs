//! A host's download again of an older song in better quality, one song at a time.

use karaoke_core::{ClientId, Role, SongId};
use karaoke_jobs::{DownloadOptions, DownloadQuality, DownloadRequest, JobId, VideoId};
use karaoke_protocol::WireRejection;

use super::{Session, rejection};

impl Session {
    /// Starts a best-quality download of a library song's video that will replace
    /// the song's file, keeping its name. It goes through the same paced queue as
    /// every download, waits while `YouTube` is blocking this server, and allows
    /// one such download at a time.
    pub(super) fn redownload_song(
        &mut self,
        singer: ClientId,
        song_id: &str,
    ) -> Result<JobId, WireRejection> {
        if !self.downloads.enabled() {
            return Err(WireRejection::DownloadUnavailable);
        }
        let song = SongId::new(song_id.to_owned()).ok_or(WireRejection::InvalidCommand)?;
        self.state.check_song_delete(Role::Host, &song)?;
        if self.edits.reserves(&song) {
            return Err(WireRejection::Busy);
        }
        let entry = self
            .library
            .song(&song)
            .cloned()
            .ok_or(WireRejection::UnknownSong)?;
        let video = entry
            .video_id()
            .and_then(|video| {
                VideoId::from_url(&format!("https://www.youtube.com/watch?v={video}"))
            })
            .ok_or(WireRejection::InvalidCommand)?;
        if self.downloads.youtube_blocking {
            return Err(WireRejection::DownloadsBlocked);
        }
        if !self.downloads.replacing.is_empty() {
            return Err(WireRejection::DownloadClientBusy);
        }
        let options = DownloadOptions {
            quality: DownloadQuality::Best,
            captions: song.as_str().ends_with(" cc].mp4"),
        };
        let id = self
            .downloads
            .jobs
            .request_with_options(
                singer,
                DownloadRequest {
                    video: video.clone(),
                    options,
                },
            )
            .map_err(rejection)?;
        self.downloads.remember_titles(vec![(video, entry.title)]);
        self.downloads.replacing.insert(id, song);
        Ok(id)
    }
}
