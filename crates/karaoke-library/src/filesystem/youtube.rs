use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read as _},
};

use rustix::fs::{self, Dir, Mode, OFlags};

use super::{DIRECTORY_FLAGS, FileMediaStore};
use crate::{DETAILS_FOLDER, YoutubeDetails};

/// Details by `YouTube` video ID.
pub type YoutubeRecord = BTreeMap<String, YoutubeDetails>;

const FILE_LIMIT: u64 = 4096;
const ENTRY_LIMIT: usize = 20_000;
const COVER_LIMIT: u64 = 2 << 20_u32;

impl FileMediaStore {
    /// Reads the details that downloads kept for each video, by video ID,
    /// with the number of entries that could not be read. A missing folder is
    /// an empty record.
    ///
    /// # Errors
    /// Returns an error if the folder exists but cannot be opened or listed.
    pub fn read_youtube_details(&self) -> io::Result<(YoutubeRecord, usize)> {
        let root = self.open_root()?;
        let folder = match fs::openat(
            &root,
            DETAILS_FOLDER,
            DIRECTORY_FLAGS | OFlags::NOFOLLOW,
            Mode::empty(),
        ) {
            Ok(folder) => folder,
            Err(rustix::io::Errno::NOENT) => return Ok((BTreeMap::new(), 0)),
            Err(error) => return Err(error.into()),
        };
        let mut details = BTreeMap::new();
        let entries = Dir::read_from(&folder)?;
        let mut seen = 0_usize;
        let mut skipped = 0_usize;
        for entry in entries {
            seen = seen.saturating_add(1);
            if seen > ENTRY_LIMIT {
                break;
            }
            let entry = entry?;
            let Some(video) = std::str::from_utf8(entry.file_name().to_bytes())
                .ok()
                .and_then(|name| name.strip_suffix(".tsv"))
                .filter(|video| is_video_id(video))
            else {
                continue;
            };
            match read_line(&folder, entry.file_name()) {
                Ok(line) => {
                    details.insert(video.to_owned(), YoutubeDetails::parse(&line));
                }
                Err(_) => skipped = skipped.saturating_add(1),
            }
        }
        Ok((details, skipped))
    }
}

impl FileMediaStore {
    /// Opens the cover picture a download kept for a video.
    ///
    /// # Errors
    /// Returns `NotFound` for an unknown video and an error for an invalid
    /// ID, a link, an oversized picture or anything but a regular file.
    pub fn open_youtube_cover(&self, video: &str) -> io::Result<File> {
        if !is_video_id(video) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let root = self.open_root()?;
        let folder = fs::openat(
            &root,
            DETAILS_FOLDER,
            DIRECTORY_FLAGS | OFlags::NOFOLLOW,
            Mode::empty(),
        )?;
        let fd = fs::openat(
            &folder,
            format!("{video}.jpg"),
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let file = File::from(fd);
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.len() > COVER_LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(file)
    }
}

fn is_video_id(video: &str) -> bool {
    video.len() == 11
        && video
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn read_line(folder: &impl rustix::fd::AsFd, name: &std::ffi::CStr) -> io::Result<String> {
    let fd = fs::openat(
        folder,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let file = File::from(fd);
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > FILE_LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut text = String::new();
    file.take(FILE_LIMIT).read_to_string(&mut text)?;
    Ok(text)
}
