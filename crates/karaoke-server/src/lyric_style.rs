//! Keeps the host's TV lyric style in the private library settings.
//!
//! One watch channel carries the style: the actor sends changes, the player
//! worker applies them to the TV and a blocking task saves them.

use std::io;

use karaoke_core::{LyricPosition, LyricSize, LyricStyle};
use karaoke_library::FileMediaStore;
use tokio::{sync::watch, task::JoinSet};

/// The actor's sender and the player worker's receiver, which starts out
/// marked as changed so the worker applies the saved style.
pub(crate) type Channels = (watch::Sender<LyricStyle>, watch::Receiver<LyricStyle>);

fn encode(style: LyricStyle) -> String {
    let size = match style.size {
        LyricSize::Small => "small",
        LyricSize::Medium => "medium",
        LyricSize::Large => "large",
        LyricSize::ExtraLarge => "extra_large",
    };
    let position = match style.position {
        LyricPosition::Bottom => "bottom",
        LyricPosition::Top => "top",
    };
    format!("{size} {position}\n")
}

fn decode(bytes: &[u8]) -> io::Result<LyricStyle> {
    if bytes.is_empty() {
        return Ok(LyricStyle::default());
    }
    let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    let mut words = text.split_ascii_whitespace();
    let size = match words.next() {
        Some("small") => LyricSize::Small,
        Some("medium") => LyricSize::Medium,
        Some("large") => LyricSize::Large,
        Some("extra_large") => LyricSize::ExtraLarge,
        _ => return Err(io::ErrorKind::InvalidData.into()),
    };
    let position = match words.next() {
        Some("bottom") => LyricPosition::Bottom,
        Some("top") => LyricPosition::Top,
        _ => return Err(io::ErrorKind::InvalidData.into()),
    };
    if words.next().is_some() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(LyricStyle { size, position })
}

fn load(store: &FileMediaStore) -> LyricStyle {
    match store.read_lyric_style().and_then(|bytes| decode(&bytes)) {
        Ok(style) => style,
        Err(error) => {
            tracing::warn!(%error, "could not read lyric style");
            LyricStyle::default()
        }
    }
}

pub(crate) async fn start(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
) -> Option<Channels> {
    let source = store.clone();
    let style = match tokio::task::spawn_blocking(move || load(&source)).await {
        Ok(style) => style,
        Err(error) => {
            tracing::warn!(%error, "could not load lyric style");
            return None;
        }
    };
    let (sender, mut player) = watch::channel(style);
    player.mark_changed();
    let mut saved = sender.subscribe();
    let store = store.clone();
    let runtime = tokio::runtime::Handle::current();
    workers.spawn_blocking(move || {
        while runtime.block_on(saved.changed()).is_ok() {
            let style = *saved.borrow_and_update();
            if let Err(error) = store.write_lyric_style(encode(style).as_bytes()) {
                tracing::warn!(%error, "could not save lyric style");
            }
        }
        Ok(())
    });
    Some((sender, player))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_restores_from_private_file_and_invalid_values_fall_back() {
        let root = tempfile::tempdir().unwrap();
        let store = FileMediaStore::new(root.path().to_str().unwrap().into());
        assert_eq!(load(&store), LyricStyle::default());
        for size in [
            LyricSize::Small,
            LyricSize::Medium,
            LyricSize::Large,
            LyricSize::ExtraLarge,
        ] {
            for position in [LyricPosition::Bottom, LyricPosition::Top] {
                let style = LyricStyle { size, position };
                store.write_lyric_style(encode(style).as_bytes()).unwrap();
                assert_eq!(load(&store), style);
            }
        }
        for broken in [&b"huge top"[..], b"large", b"large top left", b"\xff"] {
            store.write_lyric_style(broken).unwrap();
            assert_eq!(load(&store), LyricStyle::default());
        }
    }

    #[tokio::test]
    async fn a_changed_style_is_saved_for_the_next_start() {
        let root = tempfile::tempdir().unwrap();
        let store = FileMediaStore::new(root.path().to_str().unwrap().into());
        let mut workers = JoinSet::new();
        let (sender, player) = start(&mut workers, &store).await.unwrap();
        assert!(
            player.has_changed().unwrap(),
            "the TV applies the saved style"
        );
        assert_eq!(*sender.borrow(), LyricStyle::default());
        let chosen = LyricStyle {
            size: LyricSize::ExtraLarge,
            position: LyricPosition::Top,
        };
        sender.send_replace(chosen);
        drop((sender, player));
        while let Some(result) = workers.join_next().await {
            result.unwrap().unwrap();
        }
        assert_eq!(load(&store), chosen);
    }
}
