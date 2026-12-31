use std::{
    fs::File,
    io::{self, Read as _, Write as _},
};

use rustix::fs::{self, AtFlags, Mode, OFlags};

use super::FileMediaStore;

const SETTINGS: &str = ".karaoke-video-timing-v1";
const STAGING: &str = ".karaoke-video-timing-v1.new";
const MAX_BYTES: u64 = 16 * 1024 * 1024;

impl FileMediaStore {
    /// Reads the private video timing file, or an empty record for a new library.
    ///
    /// # Errors
    /// Returns an error for an inaccessible, oversized or nonregular file.
    pub fn read_video_timing(&self) -> io::Result<Vec<u8>> {
        self.read_private_settings(SETTINGS)
    }

    /// Reads saved subtitle selections.
    ///
    /// # Errors
    /// Returns an error for an inaccessible, oversized or nonregular file.
    pub fn read_subtitle_settings(&self) -> io::Result<Vec<u8>> {
        self.read_private_settings(".karaoke-subtitles-v1")
    }

    /// Reads saved normalization settings.
    ///
    /// # Errors
    /// Returns an error for an inaccessible, oversized or nonregular file.
    pub fn read_normalization_settings(&self) -> io::Result<Vec<u8>> {
        self.read_private_settings(".karaoke-normalization-v1")
    }

    /// Atomically replaces saved normalization settings.
    ///
    /// # Errors
    /// Returns an error if the settings cannot be committed.
    pub fn write_normalization_settings(&self, bytes: &[u8]) -> io::Result<()> {
        self.write_private_settings(
            ".karaoke-normalization-v1",
            ".karaoke-normalization-v1.new",
            bytes,
        )
    }

    /// Reads the saved TV lyric style.
    ///
    /// # Errors
    /// Returns an error for an inaccessible, oversized or nonregular file.
    pub fn read_lyric_style(&self) -> io::Result<Vec<u8>> {
        self.read_private_settings(".karaoke-lyric-style-v1")
    }

    /// Atomically replaces the saved TV lyric style.
    ///
    /// # Errors
    /// Returns an error if the setting cannot be committed.
    pub fn write_lyric_style(&self, bytes: &[u8]) -> io::Result<()> {
        self.write_private_settings(
            ".karaoke-lyric-style-v1",
            ".karaoke-lyric-style-v1.new",
            bytes,
        )
    }

    /// Reads the names and artists a host gave songs.
    ///
    /// # Errors
    /// Returns an error for an inaccessible, oversized or nonregular file.
    pub fn read_song_names(&self) -> io::Result<Vec<u8>> {
        self.read_private_settings(".karaoke-song-names-v1")
    }

    /// Atomically replaces the names and artists a host gave songs.
    ///
    /// # Errors
    /// Returns an error if the names cannot be committed.
    pub fn write_song_names(&self, bytes: &[u8]) -> io::Result<()> {
        self.write_private_settings(
            ".karaoke-song-names-v1",
            ".karaoke-song-names-v1.new",
            bytes,
        )
    }

    /// Reads how often each song was sung.
    ///
    /// # Errors
    /// Returns an error for an inaccessible, oversized or nonregular file.
    pub fn read_play_counts(&self) -> io::Result<Vec<u8>> {
        self.read_private_settings(".karaoke-play-counts-v1")
    }

    /// Atomically replaces how often each song was sung.
    ///
    /// # Errors
    /// Returns an error if the counts cannot be committed.
    pub fn write_play_counts(&self, bytes: &[u8]) -> io::Result<()> {
        self.write_private_settings(
            ".karaoke-play-counts-v1",
            ".karaoke-play-counts-v1.new",
            bytes,
        )
    }

    /// Reads the artists and titles the local title parser found.
    ///
    /// # Errors
    /// Returns an error for an inaccessible, oversized or nonregular file.
    pub fn read_parsed_titles(&self) -> io::Result<Vec<u8>> {
        self.read_private_settings(".karaoke-parsed-titles-v1")
    }

    /// Atomically replaces the artists and titles the local title parser found.
    ///
    /// # Errors
    /// Returns an error if they cannot be committed.
    pub fn write_parsed_titles(&self, bytes: &[u8]) -> io::Result<()> {
        self.write_private_settings(
            ".karaoke-parsed-titles-v1",
            ".karaoke-parsed-titles-v1.new",
            bytes,
        )
    }

    /// Reads whether the host paused the local title parser.
    ///
    /// # Errors
    /// Returns an error for an inaccessible, oversized or nonregular file.
    pub fn read_title_parser(&self) -> io::Result<Vec<u8>> {
        self.read_private_settings(".karaoke-title-parser-v1")
    }

    /// Atomically records whether the host paused the local title parser.
    ///
    /// # Errors
    /// Returns an error if the setting cannot be committed.
    pub fn write_title_parser(&self, bytes: &[u8]) -> io::Result<()> {
        self.write_private_settings(
            ".karaoke-title-parser-v1",
            ".karaoke-title-parser-v1.new",
            bytes,
        )
    }

    /// Reads when each song was last sung.
    ///
    /// # Errors
    /// Returns an error for an inaccessible, oversized or nonregular file.
    pub fn read_last_sung(&self) -> io::Result<Vec<u8>> {
        self.read_private_settings(".karaoke-last-sung-v1")
    }

    /// Atomically replaces when each song was last sung.
    ///
    /// # Errors
    /// Returns an error if the times cannot be committed.
    pub fn write_last_sung(&self, bytes: &[u8]) -> io::Result<()> {
        self.write_private_settings(".karaoke-last-sung-v1", ".karaoke-last-sung-v1.new", bytes)
    }

    fn read_private_settings(&self, name: &str) -> io::Result<Vec<u8>> {
        let root = self.open_root()?;
        let fd = match fs::openat(
            &root,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let file = File::from(fd);
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.len() > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES.saturating_add(1))
            .read_to_end(&mut bytes)?;
        if u64::try_from(bytes.len()).map_err(io::Error::other)? > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(bytes)
    }

    /// Atomically replaces the private video timing file and synchronizes it to disk.
    ///
    /// # Errors
    /// Returns an error if the new file cannot be written or committed.
    pub fn write_video_timing(&self, bytes: &[u8]) -> io::Result<()> {
        self.write_private_settings(SETTINGS, STAGING, bytes)
    }

    /// Atomically replaces saved subtitle selections.
    ///
    /// # Errors
    /// Returns an error if the file cannot be written or committed.
    pub fn write_subtitle_settings(&self, bytes: &[u8]) -> io::Result<()> {
        self.write_private_settings(".karaoke-subtitles-v1", ".karaoke-subtitles-v1.new", bytes)
    }

    fn write_private_settings(&self, name: &str, staging: &str, bytes: &[u8]) -> io::Result<()> {
        if u64::try_from(bytes.len()).map_err(io::Error::other)? > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let root = self.open_root()?;
        match fs::unlinkat(&root, staging, AtFlags::empty()) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => {}
            Err(error) => return Err(error.into()),
        }
        let fd = fs::openat(
            &root,
            staging,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )?;
        let mut file = File::from(fd);
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::renameat(&root, staging, &root, name)?;
        fs::fsync(&root)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::symlink};

    use super::{FileMediaStore, SETTINGS, STAGING};

    #[test]
    fn settings_replace_staging_without_following_symlinks() {
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let outside = other.path().join("outside");
        fs::write(&outside, b"outside").unwrap();
        symlink(&outside, root.path().join(SETTINGS)).unwrap();
        symlink(&outside, root.path().join(STAGING)).unwrap();
        let store = FileMediaStore::new(root.path().to_str().unwrap().into());
        assert!(store.read_video_timing().is_err());
        store.write_video_timing(b"saved").unwrap();
        assert_eq!(store.read_video_timing().unwrap(), b"saved");
        assert_eq!(fs::read(&outside).unwrap(), b"outside");
        assert!(!root.path().join(STAGING).exists());
    }
}
