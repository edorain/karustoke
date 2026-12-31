use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use karaoke_core::{
    LyricOffset, PitchTempoChange, PlayToken, PlaybackObservation, SongId, SubtitleChoice,
    TimedLine,
};
use karaoke_protocol::{Intent, ServerMessage, WireRole, WireSubtitleTrack};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use super::{
    ConnectionId, ReceiptRequest, Session, SubtitleMessage, SubtitleRestore, SubtitleSource,
};
use crate::player_worker::{TuningRequest, remembered::SourceVersion};

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(256);
    let connection = session
        .join(role, None, outbound, CancellationToken::new())
        .unwrap();
    (connection, frames)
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

fn line(start_ms: u32, text: &str) -> TimedLine {
    TimedLine {
        start_ms,
        end_ms: None,
        text: text.to_owned(),
    }
}

struct Scenario {
    session: Session,
    requests: mpsc::Receiver<TuningRequest>,
    guest: ConnectionId,
    guest_frames: mpsc::Receiver<ServerMessage>,
    token: PlayToken,
    _root: tempfile::TempDir,
}

/// Offers an embedded track 2 and a local LRC track 3, the default.
fn source(session: &mut Session, token: PlayToken, local: SourceVersion) {
    let (reply, mut response) = oneshot::channel();
    session.subtitle_message(SubtitleMessage::Source(
        token,
        SubtitleSource {
            tracks: vec![
                WireSubtitleTrack {
                    id: 2,
                    label: "Embedded: English".into(),
                },
                WireSubtitleTrack {
                    id: 3,
                    label: "Local: song.lrc".into(),
                },
            ],
            local: BTreeMap::from([(3, local)]),
            default: SubtitleChoice::new(3),
        },
        reply,
    ));
    assert!(response.try_recv().is_ok(), "the source is answered");
}

/// A playing song with an embedded track 2 and a local LRC track 3 that is selected.
fn playing() -> Scenario {
    let mut session = Session::new(BTreeSet::from([SongId::new("song.mp4".into()).unwrap()]));
    let (sender, requests) = mpsc::channel(1);
    session.tuning.worker = Some(sender);
    let (guest, guest_frames) = join(&mut session, WireRole::Guest);
    send(
        &mut session,
        guest,
        1,
        Intent::AddToQueue {
            song_id: "song.mp4".into(),
        },
    );
    let token = session.state.current().unwrap().play_token;
    let root = tempfile::tempdir().unwrap();
    let version = |name: &str| {
        let path = root.path().join(name);
        std::fs::write(&path, name).unwrap();
        SourceVersion::from(&std::fs::metadata(path).unwrap())
    };
    session.source_tuning(token, Some(version("song.mp4")));
    session.subtitle_message(SubtitleMessage::Lines(
        token,
        3,
        vec![
            line(6_000, "First"),
            line(42_000, "Second"),
            line(60_000, "Third"),
        ],
    ));
    source(&mut session, token, version("song.lrc"));
    session.subtitle_message(SubtitleMessage::Loaded(
        token,
        SubtitleChoice::new(3),
        SubtitleRestore::Retained,
        LyricOffset::NEUTRAL,
    ));
    session.player_observed(PlaybackObservation::Loaded(token));
    Scenario {
        session,
        requests,
        guest,
        guest_frames,
        token,
        _root: root,
    }
}

impl Scenario {
    fn at(&mut self, milliseconds: u64) {
        self.session.player_observed(PlaybackObservation::Position {
            token: self.token,
            elapsed: Duration::from_millis(milliseconds),
        });
    }

    fn tap(&mut self, command_id: u64, line: u32, position_ms: u64) -> Option<PitchTempoChange> {
        send(
            &mut self.session,
            self.guest,
            command_id,
            Intent::SyncLyricLine {
                play_token: self.token.get(),
                track_id: 3,
                line,
                position_ms,
            },
        );
        let request = self.requests.try_recv().ok()?;
        self.session.tuning_finished(request, true);
        Some(request.change)
    }
}

fn timing(milliseconds: i32) -> PitchTempoChange {
    PitchTempoChange::LyricOffset(
        SubtitleChoice::new(3),
        LyricOffset::new(milliseconds).unwrap(),
    )
}

fn lines_of(frames: &mut mpsc::Receiver<ServerMessage>) -> Vec<(u32, usize)> {
    std::iter::from_fn(|| frames.try_recv().ok())
        .filter_map(|frame| {
            if let ServerMessage::LyricLines {
                track_id, lines, ..
            } = frame
            {
                Some((track_id, lines.len()))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn phones_get_the_selected_tracks_lines_once_and_on_reconnect() {
    let mut scenario = playing();
    assert_eq!(
        lines_of(&mut scenario.guest_frames),
        [(3, 3)],
        "the selected local track's lines are broadcast once (LYR-TAP01)"
    );
    scenario.at(1_000);
    assert!(
        lines_of(&mut scenario.guest_frames).is_empty(),
        "unchanged lines are not sent again"
    );
    let (_, mut reconnect) = join(&mut scenario.session, WireRole::Host);
    assert_eq!(
        lines_of(&mut reconnect),
        [(3, 3)],
        "a joining phone gets the lines in its snapshot"
    );
    send(
        &mut scenario.session,
        scenario.guest,
        2,
        Intent::SelectSubtitle {
            play_token: scenario.token.get(),
            track_id: 2,
        },
    );
    let request = scenario.requests.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    assert_eq!(
        lines_of(&mut scenario.guest_frames),
        [(2, 0)],
        "a track inside the video has no lines to show (LYR-TAP02)"
    );
}

#[test]
fn a_tap_sets_the_timing_and_a_second_agreeing_tap_refines_it() {
    let mut scenario = playing();
    scenario.at(44_450);
    assert_eq!(
        scenario.tap(2, 1, 44_450),
        Some(timing(2300)),
        "a playing tap allows for reaction time (LYR-TAP03)"
    );
    scenario.at(62_600);
    assert_eq!(
        scenario.tap(3, 2, 62_600),
        Some(timing(2400)),
        "an agreeing tap averages with the first (LYR-TAP05)"
    );
    assert!(
        matches!(
            scenario.session.lyric_snapshot(),
            Some(ServerMessage::LyricTiming {
                track_id: 3,
                offset_ms: 2_400_i32,
                ..
            })
        ),
        "the tapped timing is confirmed like any lyric timing"
    );
    send(&mut scenario.session, scenario.guest, 4, Intent::Pause);
    scenario.at(65_000);
    assert_eq!(
        scenario.tap(5, 2, 65_000),
        Some(timing(5000)),
        "a paused tap far from the timing replaces it exactly (LYR-TAP04)"
    );
}

#[test]
fn taps_on_other_tracks_bad_lines_stale_positions_or_far_timings_change_nothing() {
    let mut scenario = playing();
    scenario.at(44_450);
    send(
        &mut scenario.session,
        scenario.guest,
        2,
        Intent::SyncLyricLine {
            play_token: scenario.token.get(),
            track_id: 2,
            line: 0,
            position_ms: 44_450,
        },
    );
    assert!(
        scenario.requests.try_recv().is_err(),
        "a track that is not selected is refused"
    );
    assert_eq!(
        scenario.tap(3, 9, 44_450),
        None,
        "a missing line is refused"
    );
    assert_eq!(
        scenario.tap(4, 1, 47_000),
        None,
        "a position more than 2 s from the server's is refused"
    );
    scenario.at(1_000);
    assert_eq!(
        scenario.tap(5, 2, 1_000),
        None,
        "a timing beyond ±15 s is refused (LYR-TAP06)"
    );
}

#[test]
fn lines_for_an_older_load_are_ignored() {
    let mut scenario = playing();
    lines_of(&mut scenario.guest_frames);
    scenario.session.subtitle_message(SubtitleMessage::Lines(
        PlayToken::new(scenario.token.get().saturating_add(9)),
        3,
        vec![line(1_000, "Stale")],
    ));
    assert!(
        lines_of(&mut scenario.guest_frames).is_empty(),
        "stale lines are not broadcast"
    );
    assert!(
        matches!(
            scenario.session.lyric_lines_snapshot(),
            Some(ServerMessage::LyricLines { lines, .. }) if lines.len() == 3
        ),
        "the current lines stay"
    );
}
