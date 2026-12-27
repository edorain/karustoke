use super::{Role, State, command, enqueue, idle, loaded, observe, token};
use crate::{Command, Event, PlaybackFailure, PlaybackObservation, apply, apply_player_event};

fn qr_events(events: &[Event]) -> Vec<bool> {
    events
        .iter()
        .filter_map(|event| {
            if let Event::JoinQrChanged(visible) = event {
                Some(*visible)
            } else {
                None
            }
        })
        .collect()
}

fn two_queued() -> State {
    loaded(&enqueue(&enqueue(&idle(), 1), 2))
}

#[test]
fn join_qr_is_shown_from_session_start_through_the_first_song() {
    assert!(idle().join_qr(), "a new session starts with the QR on");
    let playing = two_queued();
    assert!(playing.join_qr(), "the first song shows the QR");
    let restarted = loaded(&command(&playing, Command::Restart, Role::Guest));
    assert!(restarted.join_qr(), "restarting the first song keeps it");

    let ended = apply_player_event(&restarted, PlaybackObservation::Ended(token(&restarted)))
        .expect("the end is evaluated");
    assert!(
        !ended.state.join_qr(),
        "the QR goes off after the first song"
    );
    assert_eq!(qr_events(&ended.events), [false], "phones hear about it");
    assert!(ended.state.current().is_some(), "the second song loads");

    let second = loaded(&ended.state);
    let finished = apply_player_event(&second, PlaybackObservation::Ended(token(&second)))
        .expect("the end is evaluated");
    assert!(!finished.state.join_qr(), "later songs leave it off");
    assert_eq!(qr_events(&finished.events), [], "nothing changed");
}

#[test]
fn skipping_or_failing_the_first_song_also_ends_the_default() {
    let skipped = apply(
        &two_queued(),
        Command::Skip,
        &super::context(Role::Guest, 99),
    )
    .expect("skip is accepted");
    assert!(!skipped.state.join_qr(), "a skip ends the first song");
    assert_eq!(qr_events(&skipped.events), [false]);

    let playing = two_queued();
    let failed = apply_player_event(
        &playing,
        PlaybackObservation::Error {
            token: token(&playing),
            reason: PlaybackFailure::EngineExited,
        },
    )
    .expect("the failure is evaluated");
    assert!(!failed.state.join_qr(), "a failed first song ends it too");
    assert_eq!(qr_events(&failed.events), [false]);
}

#[test]
fn the_default_ends_quietly_when_the_queue_empties() {
    let playing = loaded(&enqueue(&idle(), 1));
    let ended = apply_player_event(&playing, PlaybackObservation::Ended(token(&playing)))
        .expect("the end is evaluated");
    assert!(ended.state.current().is_none(), "the queue is empty");
    assert!(!ended.state.join_qr(), "idle resets the QR as before");
    assert_eq!(qr_events(&ended.events), [], "idle already implies it");

    let next = loaded(&enqueue(&ended.state, 2));
    assert!(!next.join_qr(), "a song after the first stays without QR");
}

#[test]
fn a_choice_made_during_the_first_song_outlasts_it() {
    let hidden = command(&two_queued(), Command::SetJoinQr(false), Role::Guest);
    assert!(
        !hidden.join_qr(),
        "a guest can hide it during the first song"
    );
    let shown = command(&hidden, Command::SetJoinQr(true), Role::Host);
    let ended = apply_player_event(&shown, PlaybackObservation::Ended(token(&shown)))
        .expect("the end is evaluated");
    assert!(
        ended.state.join_qr(),
        "someone chose to show it, so it stays"
    );
    assert_eq!(qr_events(&ended.events), [], "nothing changed");
    let second = observe(
        &ended.state,
        PlaybackObservation::Loaded(token(&ended.state)),
    );
    assert!(second.join_qr(), "the choice carries into the next song");
}

#[test]
fn a_session_without_a_tv_overlay_has_no_qr_default() {
    let state = enqueue(&enqueue(&idle().without_join_qr(), 1), 2);
    let playing = loaded(&state);
    assert!(!playing.join_qr(), "there is no QR to show");
    let ended = apply_player_event(&playing, PlaybackObservation::Ended(token(&playing)))
        .expect("the end is evaluated");
    assert_eq!(qr_events(&ended.events), [], "phones hear nothing about it");
}
