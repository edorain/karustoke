use std::{collections::BTreeSet, time::Duration};

use karaoke_core::{PlaybackObservation, SongId};
use karaoke_protocol::{Intent, LibraryQuery, WireRole};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{ReceiptRequest, Session};
use crate::player_worker::Desired;

#[test]
fn a_song_counts_once_when_playback_passes_its_halfway_point() {
    let song = SongId::new("Song [abcdefghij0].mp4".to_owned()).expect("valid library path");
    let mut session = Session::new(BTreeSet::from([song.clone()]));
    let (desired, updates) = watch::channel(Desired::default());
    session.player = Some(desired);
    let (seeks, _seek_requests) = mpsc::channel(1);
    session.seek.worker = Some(seeks);
    let (saved, counts) = watch::channel(crate::play_counts::Counts::new());
    session
        .plays
        .configure(crate::play_counts::Counts::new(), saved);
    let (outbound, _frames) = mpsc::channel(64);
    let guest = session
        .join(WireRole::Guest, None, outbound, CancellationToken::new())
        .expect("guest joins");
    session.command(
        guest,
        ReceiptRequest {
            command_id: 1,
            expected_revision: None,
            command: Intent::AddToQueue {
                song_id: song.as_str().to_owned(),
            },
        },
    );
    let token = updates.borrow().track.clone().expect("loaded").token;
    session.player_observed(PlaybackObservation::Loaded(token));
    let position = |seconds| PlaybackObservation::Position {
        token,
        elapsed: Duration::from_secs(seconds),
    };
    session.player_observed(position(150));
    assert_eq!(
        session.plays.count(&song),
        None,
        "no length yet, so no count"
    );
    session.media_length(token, Duration::from_secs(200));
    session.player_observed(position(99));
    assert_eq!(session.plays.count(&song), None, "before halfway");
    session.player_observed(position(100));
    session.player_observed(position(150));
    assert_eq!(
        session.plays.count(&song),
        Some(1),
        "once at halfway, not again"
    );
    assert_eq!(
        counts.borrow().get("v:abcdefghij0"),
        Some(&1),
        "saved by video ID"
    );
    let page = session.library_page(&LibraryQuery::default());
    assert_eq!(
        page.sung_tonight,
        [song.as_str()],
        "the page lists tonight's songs"
    );
}
