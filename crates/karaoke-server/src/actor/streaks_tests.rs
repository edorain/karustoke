use std::{collections::BTreeSet, time::Duration};

use karaoke_core::{ClientId, EntryId, PlaybackObservation, SongId};
use karaoke_protocol::{Intent, ServerMessage, WireRole, WireStreak, WireStreakKind};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::streaks::{Earned, Streaks, earned};
use super::{ConnectionId, ReceiptRequest, Session};
use crate::player_worker::Desired;

#[test]
fn runs_and_song_counts_earn_streaks_by_the_agreed_rules() {
    let run = |number, hot, grows_from| Earned {
        kind: WireStreakKind::Run,
        number,
        hot,
        also_run: None,
        grows_from,
    };
    let total = |number, hot, also_run| Earned {
        kind: WireStreakKind::Total,
        number,
        hot,
        also_run,
        grows_from: None,
    };
    assert_eq!(earned(1, 1), None, "a first song earns nothing");
    assert_eq!(earned(1, 4), None, "nor a fourth song tonight");
    assert_eq!(
        earned(2, 2),
        Some(run(2, false, None)),
        "2 in a row is Campfire"
    );
    assert_eq!(
        earned(3, 3),
        Some(run(3, true, Some(2))),
        "3 in a row is Wildfire and ticks up"
    );
    assert_eq!(
        earned(4, 4),
        Some(run(4, true, Some(3))),
        "longer runs stay Wildfire"
    );
    assert_eq!(
        earned(1, 5),
        Some(total(5, false, None)),
        "every 5th song is Campfire"
    );
    assert_eq!(
        earned(1, 10),
        Some(total(10, true, None)),
        "every 10th is Wildfire"
    );
    assert_eq!(
        earned(1, 15),
        Some(total(15, false, None)),
        "the 15th is Campfire again"
    );
    assert_eq!(
        earned(3, 10),
        Some(total(10, true, Some(3))),
        "the song count leads and the run rides along"
    );
    assert_eq!(
        earned(2, 5),
        Some(total(5, false, Some(2))),
        "a 5th song during a run of 2"
    );
}

#[test]
fn counting_follows_singers_and_requests() {
    let (mei, jun) = (ClientId::new(1), ClientId::new(2));
    let mut streaks = Streaks::default();
    streaks.count(EntryId::new(1), mei);
    streaks.count(EntryId::new(2), mei);
    streaks.count(EntryId::new(2), mei);
    assert_eq!(streaks.standing(mei), (2, 2), "a request counts once");
    streaks.count(EntryId::new(3), jun);
    assert_eq!(
        streaks.standing(mei),
        (0, 2),
        "another singer ends the run, not the count"
    );
    assert_eq!(streaks.standing(jun), (1, 1));
    streaks.forget(jun);
    assert_eq!(
        streaks.standing(jun),
        (0, 0),
        "a removed singer starts again"
    );
}

fn join(session: &mut Session) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(256);
    let id = session
        .join(WireRole::Guest, None, outbound, CancellationToken::new())
        .expect("guest joins");
    (id, frames)
}

fn add(session: &mut Session, connection: ConnectionId, command_id: u64, song: &SongId) {
    session.command(
        connection,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command: Intent::AddToQueue {
                song_id: song.as_str().to_owned(),
            },
        },
    );
}

fn streaks(frames: &mut mpsc::Receiver<ServerMessage>) -> Vec<Option<WireStreak>> {
    let mut seen = Vec::new();
    while let Ok(frame) = frames.try_recv() {
        if let ServerMessage::Streak { streak, .. } = frame {
            seen.push(streak);
        }
    }
    seen
}

/// Plays the current song, past halfway when `sung`, then ends it.
fn play(session: &mut Session, updates: &watch::Receiver<Desired>, sung: bool) {
    let token = updates
        .borrow()
        .track
        .clone()
        .expect("a song is loaded")
        .token;
    session.player_observed(PlaybackObservation::Loaded(token));
    session.media_length(token, Duration::from_secs(200));
    let elapsed = Duration::from_secs(if sung { 120 } else { 30 });
    session.player_observed(PlaybackObservation::Position { token, elapsed });
    session.player_observed(PlaybackObservation::Ended(token));
}

struct Room {
    session: Session,
    updates: watch::Receiver<Desired>,
    song: SongId,
    mei: ConnectionId,
    jun: ConnectionId,
    frames: mpsc::Receiver<ServerMessage>,
    _jun_frames: mpsc::Receiver<ServerMessage>,
    _seeks: mpsc::Receiver<crate::player_worker::SeekRequest>,
}

/// A session with streaks on and two singers, Mei and Jun, with Mei's phone listening.
fn room() -> Room {
    let song = SongId::new("Song [abcdefghij0].mp4".to_owned()).expect("valid library path");
    let mut session = Session::new(BTreeSet::from([song.clone()]));
    session.streaks.enabled = true;
    let (desired, updates) = watch::channel(Desired::default());
    session.player = Some(desired);
    let (seeks, seek_requests) = mpsc::channel(8);
    session.seek.worker = Some(seeks);
    let (mei, frames) = join(&mut session);
    let (jun, jun_frames) = join(&mut session);
    Room {
        session,
        updates,
        song,
        mei,
        jun,
        frames,
        _jun_frames: jun_frames,
        _seeks: seek_requests,
    }
}

fn numbers(seen: &[Option<WireStreak>]) -> Vec<Option<(u32, bool)>> {
    seen.iter()
        .map(|streak| streak.map(|streak| (streak.number, streak.hot)))
        .collect()
}

#[test]
fn phones_hear_each_songs_streak_as_it_starts() {
    let Room {
        mut session,
        updates,
        song,
        mei,
        jun,
        mut frames,
        _jun_frames,
        _seeks,
    } = room();
    assert_eq!(
        streaks(&mut frames),
        [None],
        "a phone hears the streak on joining"
    );
    for command_id in 1..=3 {
        add(&mut session, mei, command_id, &song);
    }
    play(&mut session, &updates, true);
    play(&mut session, &updates, true);
    let seen = streaks(&mut frames);
    assert_eq!(
        numbers(&seen),
        [Some((2, false)), Some((3, true))],
        "2 then 3 in a row"
    );
    assert_eq!(
        seen[1].and_then(|streak| streak.grows_from),
        Some(2),
        "3 ticks up from 2"
    );

    play(&mut session, &updates, false);
    add(&mut session, jun, 1, &song);
    add(&mut session, mei, 4, &song);
    play(&mut session, &updates, false);
    assert_eq!(
        numbers(&streaks(&mut frames)),
        [None, Some((3, true))],
        "songs skipped early neither count nor break the run: Mei is still on 2"
    );
    play(&mut session, &updates, true);
    assert_eq!(streaks(&mut frames), [None], "nothing plays");
}

#[test]
fn another_singers_song_ends_a_run_and_song_counts_carry_on() {
    let Room {
        mut session,
        updates,
        song,
        mei,
        jun,
        mut frames,
        _jun_frames,
        _seeks,
    } = room();
    for command_id in 1..=3 {
        add(&mut session, mei, command_id, &song);
    }
    add(&mut session, jun, 1, &song);
    add(&mut session, mei, 4, &song);
    for _ in 0..5_u8 {
        play(&mut session, &updates, true);
    }
    streaks(&mut frames);
    add(&mut session, mei, 5, &song);
    let seen = streaks(&mut frames);
    assert_eq!(
        seen.first().copied().flatten().map(|streak| (
            streak.kind,
            streak.number,
            streak.hot,
            streak.also_run
        )),
        Some((WireStreakKind::Total, 5, false, Some(2))),
        "Jun's song ended Mei's run of 3, and this is her 5th song tonight in a new run of 2"
    );
}

#[test]
fn the_tv_hears_each_streak_with_the_singers_name() {
    use crate::tv_notices::TvMessage;

    let Room {
        mut session,
        updates,
        song,
        mei,
        jun: _,
        frames: _frames,
        _jun_frames,
        _seeks,
    } = room();
    let (sender, mut tv) = mpsc::channel(64);
    session.notices.sender = Some(sender);
    for command_id in 1..=2 {
        add(&mut session, mei, command_id, &song);
    }
    play(&mut session, &updates, true);
    let shows: Vec<_> = std::iter::from_fn(|| tv.try_recv().ok())
        .filter_map(|message| match message {
            TvMessage::Streak(show) => Some(show),
            TvMessage::Show(_) | TvMessage::Renamed(..) | TvMessage::Picture(..) => None,
        })
        .collect();
    let show = shows
        .iter()
        .flatten()
        .next()
        .expect("the second song earns a streak");
    assert_eq!(show.streak.number, 2, "2 in a row");
    assert_eq!(show.name, "Singer 1", "with the singer's name as it is now");
    assert_eq!(
        show.token.get(),
        show.streak.play_token,
        "for the song that earned it"
    );
}

fn send(session: &mut Session, connection: ConnectionId, command_id: u64, command: Intent) {
    session.command(
        connection,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command,
        },
    );
}

fn tv_shows(tv: &mut mpsc::Receiver<crate::tv_notices::TvMessage>) -> Vec<Option<(u32, String)>> {
    use crate::tv_notices::TvMessage;
    std::iter::from_fn(|| tv.try_recv().ok())
        .filter_map(|message| match message {
            TvMessage::Streak(show) => Some(show.map(|show| (show.streak.number, show.name))),
            TvMessage::Show(_) | TvMessage::Renamed(..) | TvMessage::Picture(..) => None,
        })
        .collect()
}

fn switches(frames: &mut mpsc::Receiver<ServerMessage>) -> Vec<bool> {
    std::iter::from_fn(|| frames.try_recv().ok())
        .filter_map(|frame| {
            if let ServerMessage::StreakCounter { shown, .. } = frame {
                Some(shown)
            } else {
                None
            }
        })
        .collect()
}

/// A host joins a room whose TV listens, and sees the counter switch on.
fn hosted_room() -> (
    Room,
    ConnectionId,
    mpsc::Receiver<ServerMessage>,
    mpsc::Receiver<crate::tv_notices::TvMessage>,
) {
    let mut room = room();
    let (outbound, mut host_frames) = mpsc::channel(256);
    let host = room
        .session
        .join(WireRole::Host, None, outbound, CancellationToken::new())
        .expect("host joins");
    assert_eq!(
        switches(&mut host_frames),
        [true],
        "the host sees the switch on"
    );
    assert!(
        switches(&mut room.frames).is_empty(),
        "guests get no switch"
    );
    let (sender, tv) = mpsc::channel(64);
    room.session.notices.sender = Some(sender);
    (room, host, host_frames, tv)
}

#[test]
fn the_host_hides_the_tv_counter_for_tonight_and_counting_goes_on() {
    let (mut r, host, mut host_frames, mut tv) = hosted_room();
    for command_id in 1..=3 {
        add(&mut r.session, r.mei, command_id, &r.song);
    }
    play(&mut r.session, &r.updates, true);
    assert_eq!(
        tv_shows(&mut tv),
        [Some((2, "Singer 1".to_owned()))],
        "the TV shows 2 in a row"
    );

    send(
        &mut r.session,
        r.jun,
        1,
        Intent::ShowStreakCounter { shown: false },
    );
    assert!(tv_shows(&mut tv).is_empty(), "a guest cannot hide it");
    send(
        &mut r.session,
        host,
        1,
        Intent::ShowStreakCounter { shown: false },
    );
    assert_eq!(
        tv_shows(&mut tv),
        [None],
        "the counter leaves the TV at once"
    );
    assert_eq!(
        switches(&mut host_frames),
        [false],
        "every host tab hears it"
    );
    streaks(&mut r.frames);
    play(&mut r.session, &r.updates, true);
    assert_eq!(tv_shows(&mut tv), [None], "the next song shows no counter");
    assert_eq!(
        numbers(&streaks(&mut r.frames)),
        [Some((3, true))],
        "the counting goes on and phones still hear the streak"
    );

    send(
        &mut r.session,
        host,
        2,
        Intent::ShowStreakCounter { shown: true },
    );
    assert_eq!(
        tv_shows(&mut tv),
        [Some((3, "Singer 1".to_owned()))],
        "turning it back on shows the right number"
    );
}

#[test]
fn the_switch_is_refused_when_streaks_are_off() {
    let mut session = Session::new(BTreeSet::new());
    let (outbound, mut host_frames) = mpsc::channel(256);
    let host = session
        .join(WireRole::Host, None, outbound, CancellationToken::new())
        .expect("host joins");
    assert!(
        switches(&mut host_frames).is_empty(),
        "no switch without streaks"
    );
    send(
        &mut session,
        host,
        1,
        Intent::ShowStreakCounter { shown: false },
    );
    assert!(
        std::iter::from_fn(|| host_frames.try_recv().ok()).any(|frame| matches!(
            frame,
            ServerMessage::Rejected {
                reason: karaoke_protocol::WireRejection::InvalidCommand,
                ..
            }
        )),
        "the switch is refused"
    );
}
