//! The separator worker against a real `FFmpeg` "helper" that copies a song's audio to FLAC.

use std::{fs, os::unix::fs::PermissionsExt as _, path::Path, sync::Arc, time::Duration};

use karaoke_core::{Revision, SongId};
use karaoke_jobs::Separator;
use karaoke_library::FileMediaStore;
use tokio::{sync::mpsc, task::JoinSet, time::timeout};
use tokio_util::sync::CancellationToken;

use crate::{
    actor::Message,
    separator_worker::{CatalogUpdate, Preparation, start},
};

fn make_song(path: &Path, seconds: &str) {
    let output = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "color=s=64x36:r=5"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "anoisesrc=amplitude=0.5",
            "-t",
            seconds,
        ])
        .args(["-c:v", "mpeg4", "-c:a", "aac"])
        .arg(path)
        .output()
        .expect("FFmpeg starts");
    assert!(output.status.success(), "{output:?}");
}

fn flac_size(song: &Path, scratch: &Path) -> u64 {
    let flac = scratch.join("measure.flac");
    let output = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(song)
        .args(["-map", "0:a:0", "-f", "flac"])
        .arg(&flac)
        .output()
        .expect("FFmpeg starts");
    assert!(output.status.success(), "{output:?}");
    fs::metadata(&flac).expect("measured FLAC").len()
}

async fn next(mailbox: &mut mpsc::Receiver<Message>) -> Message {
    timeout(Duration::from_secs(30), mailbox.recv())
        .await
        .expect("worker answers in time")
        .expect("worker is running")
}

#[tokio::test]
#[ignore = "requires FFmpeg"]
async fn a_queued_song_takes_the_place_of_the_instrumental_sung_longest_ago() {
    let library = tempfile::tempdir().expect("library");
    let tools = tempfile::tempdir().expect("helper directory");
    make_song(&library.path().join("A.mp4"), "3");
    make_song(&library.path().join("B.mp4"), "3");
    let one = flac_size(&library.path().join("A.mp4"), tools.path());
    let helper = tools.path().join("helper");
    fs::write(
        &helper,
        "#!/bin/sh\n[ \"$1\" = --check ] && exit 0\nexec ffmpeg -v error -i pipe:0 -map 0:a:0 -f flac pipe:1\n",
    )
    .expect("helper written");
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).expect("helper runs");
    // Room for one instrumental and a half.
    let separator = Separator::check(helper, library.path(), None, one * 3 / 2)
        .await
        .expect("separator ready");
    let store = FileMediaStore::new(library.path().to_str().expect("UTF-8").into());
    let (actor, mut mailbox) = mpsc::channel(16);
    let shutdown = CancellationToken::new();
    let mut workers = JoinSet::new();
    let (channels, _audio) = start(&mut workers, separator, store, actor, shutdown.clone());
    let (a, b) = (
        SongId::new("A.mp4".into()).expect("song"),
        SongId::new("B.mp4".into()).expect("song"),
    );
    channels.catalog.send_replace(Some(CatalogUpdate {
        revision: Revision::default(),
        songs: Arc::from([a.clone(), b.clone()]),
        retry: 0,
    }));
    let Message::InstrumentalsReconciled(checked) = next(&mut mailbox).await else {
        panic!("expected the cache check");
    };
    assert!(checked.available && !checked.full);

    channels.prepare.send(a.clone()).await.expect("job sent");
    let Message::InstrumentalFinished(song, Preparation::Ready) = next(&mut mailbox).await else {
        panic!("A is prepared in free space");
    };
    assert_eq!(song, a);

    channels.room.send_replace(Arc::from([a.clone()]));
    channels.prepare.send(b.clone()).await.expect("job sent");
    let Message::InstrumentalsRemoved(removed) = next(&mut mailbox).await else {
        panic!("A makes room for B");
    };
    assert_eq!(removed, std::slice::from_ref(&a));
    let Message::InstrumentalFinished(song, Preparation::Ready) = next(&mut mailbox).await else {
        panic!("B is prepared in A's place");
    };
    assert_eq!(song, b);

    // With nothing left to remove, a song that does not fit waits for space.
    channels.room.send_replace(Arc::from([]));
    channels.prepare.send(a.clone()).await.expect("job sent");
    let Message::InstrumentalFinished(song, Preparation::WaitingForSpace) =
        next(&mut mailbox).await
    else {
        panic!("A no longer fits");
    };
    assert_eq!(song, a);
    shutdown.cancel();
    while workers.join_next().await.is_some() {}
}
