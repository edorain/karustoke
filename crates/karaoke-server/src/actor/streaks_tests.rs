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
    session.reactions.enabled = true;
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
            TvMessage::Show(_)
            | TvMessage::Renamed(..)
            | TvMessage::Picture(..)
            | TvMessage::Cheer(_) => None,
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

fn cheer(
    session: &mut Session,
    connection: ConnectionId,
    command_id: u64,
    play_token: u64,
    taps: u8,
) {
    session.command(
        connection,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command: Intent::Cheer { play_token, taps },
        },
    );
}

fn cheers(tv: &mut mpsc::Receiver<crate::tv_notices::TvMessage>) -> Vec<u8> {
    std::iter::from_fn(|| tv.try_recv().ok())
        .filter_map(|message| match message {
            crate::tv_notices::TvMessage::Cheer(taps) => Some(taps),
            crate::tv_notices::TvMessage::Show(_)
            | crate::tv_notices::TvMessage::Renamed(..)
            | crate::tv_notices::TvMessage::Picture(..)
            | crate::tv_notices::TvMessage::Streak(_) => None,
        })
        .collect()
}

#[test]
fn cheers_reach_the_tv_only_for_the_playing_song() {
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
    let (sender, mut tv) = mpsc::channel(64);
    session.notices.sender = Some(sender);
    assert!(
        std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| frame
            == ServerMessage::Reactions {
                protocol_version: karaoke_protocol::VERSION,
                enabled: true
            }),
        "a phone hears that it can cheer on joining"
    );
    add(&mut session, mei, 1, &song);
    let token = updates.borrow().track.clone().expect("loading").token;
    cheer(&mut session, jun, 1, token.get(), 1);
    assert_eq!(
        cheers(&mut tv),
        Vec::<u8>::new(),
        "nothing while the song loads"
    );
    session.player_observed(PlaybackObservation::Loaded(token));
    cheer(&mut session, jun, 2, token.get(), 2);
    cheer(&mut session, mei, 2, token.get(), 1);
    cheer(&mut session, jun, 3, token.get() + 1, 1);
    assert_eq!(
        cheers(&mut tv),
        [2, 1],
        "both phones count; another song's cheer does not"
    );
}

#[test]
fn each_phone_counts_six_taps_a_second() {
    let mut reactions = super::reactions::Reactions::default();
    let (phone, other) = (ConnectionId(1), ConnectionId(2));
    let start = tokio::time::Instant::now();
    let later = |millis| start.checked_add(Duration::from_millis(millis)).unwrap();
    assert_eq!(reactions.admit(phone, 4, start), 4, "four taps count");
    assert_eq!(
        reactions.admit(phone, 4, later(300)),
        2,
        "up to six in the second"
    );
    assert_eq!(reactions.admit(phone, 1, later(900)), 0, "then none");
    assert_eq!(
        reactions.admit(other, 6, later(900)),
        6,
        "another phone has its own six"
    );
    assert_eq!(
        reactions.admit(phone, 6, later(1_000)),
        4,
        "the first four age out"
    );
    reactions.forget(phone);
    assert_eq!(
        reactions.admit(phone, 6, later(1_100)),
        6,
        "a phone that left starts afresh"
    );
}

#[test]
fn cheers_are_refused_when_switched_off_or_malformed() {
    let Room {
        mut session,
        mei,
        mut frames,
        ..
    } = room();
    session.reactions.enabled = false;
    let rejected = |frames: &mut mpsc::Receiver<ServerMessage>| {
        std::iter::from_fn(|| frames.try_recv().ok())
            .any(|frame| matches!(frame, ServerMessage::Rejected { .. }))
    };
    while frames.try_recv().is_ok() {}
    cheer(&mut session, mei, 1, 1, 1);
    assert!(rejected(&mut frames), "refused when reactions are off");
    session.reactions.enabled = true;
    cheer(&mut session, mei, 2, 1, 0);
    assert!(rejected(&mut frames), "refused without a tap");
    cheer(&mut session, mei, 3, 1, 11);
    assert!(rejected(&mut frames), "refused with too many taps at once");
}
