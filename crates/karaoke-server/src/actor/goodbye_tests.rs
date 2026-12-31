use std::{collections::BTreeSet, time::Duration};

use karaoke_core::{PlaybackObservation, SongId};
use karaoke_protocol::{Intent, ServerMessage, WireRole};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{ReceiptRequest, Session};
use crate::player_worker::Desired;

fn goodbye(frames: &mut mpsc::Receiver<ServerMessage>) -> (u32, u32, u32, u32) {
    while let Ok(frame) = frames.try_recv() {
        if let ServerMessage::SessionEnded {
            songs,
            singers,
            minutes,
            your_songs,
            ..
        } = frame
        {
            return (songs, singers, minutes, your_songs);
        }
    }
    panic!("no goodbye");
}

#[test]
fn every_phone_gets_the_nights_numbers_and_its_own_songs() {
    let song = SongId::new("Song [abcdefghij0].mp4".to_owned()).expect("valid library path");
    let mut session = Session::new(BTreeSet::from([song.clone()]));
    let (desired, updates) = watch::channel(Desired::default());
    session.player = Some(desired);
    let (seeks, _seek_requests) = mpsc::channel(1);
    session.seek.worker = Some(seeks);
    let (outbound, mut singer_frames) = mpsc::channel(64);
    let singer = session
        .join(WireRole::Guest, None, outbound, CancellationToken::new())
        .expect("singer joins");
    let (outbound, mut listener_frames) = mpsc::channel(64);
    session
        .join(WireRole::Guest, None, outbound, CancellationToken::new())
        .expect("listener joins");
    session.command(
        singer,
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
    session.media_length(token, Duration::from_secs(200));
    session.player_observed(PlaybackObservation::Position {
        token,
        elapsed: Duration::from_secs(120),
    });
    session.say_goodbye(Duration::from_secs(2 * 3600 + 41 * 60 + 30));
    assert_eq!(
        goodbye(&mut singer_frames),
        (1, 2, 161, 1),
        "one song, two singers, 161 minutes, and the singer's own song"
    );
    assert_eq!(
        goodbye(&mut listener_frames),
        (1, 2, 161, 0),
        "the room's numbers, and nothing sung by this phone"
    );
}
