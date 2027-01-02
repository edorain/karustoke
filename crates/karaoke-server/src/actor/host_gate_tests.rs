use std::{collections::BTreeSet, time::Duration};

use karaoke_protocol::{ServerMessage, SessionToken, WireRole};
use tokio::{sync::mpsc, time::Instant};
use tokio_util::sync::CancellationToken;

use super::{
    OUTBOUND_CAPACITY, Session,
    host_gate::{HostAccess, PAUSE, PinAttempt, WRONG_TRIES},
};

/// Admits a new participant and returns the token the session issued to it.
fn participant(session: &mut Session) -> SessionToken {
    let (sender, mut frames) = mpsc::channel(OUTBOUND_CAPACITY);
    session
        .join(WireRole::Guest, None, sender, CancellationToken::new())
        .expect("a guest joins");
    let Ok(ServerMessage::Welcome {
        token: Some(token), ..
    }) = frames.try_recv()
    else {
        panic!("a new participant is welcomed with a token");
    };
    token
}

#[test]
fn a_lan_host_connection_is_a_guest_until_its_participant_enters_the_pin() {
    let mut session = Session::new(BTreeSet::new());
    let token = participant(&mut session);
    let now = Instant::now();
    assert_eq!(
        session.gated_role(WireRole::Host, Some(token), true),
        WireRole::Guest,
        "no PIN entered yet"
    );
    assert_eq!(
        session.host_access(token, PinAttempt::Ask, now),
        HostAccess::PinNeeded,
        "the phone is asked for the PIN"
    );
    assert_eq!(
        session.host_access(token, PinAttempt::Right, now),
        HostAccess::Open,
        "the right PIN opens Host controls"
    );
    assert_eq!(
        session.gated_role(WireRole::Host, Some(token), true),
        WireRole::Host,
        "the participant keeps host access for the session"
    );
    assert_eq!(
        session.host_access(token, PinAttempt::Ask, now),
        HostAccess::Open,
        "the phone is not asked again"
    );
    let other = participant(&mut session);
    assert_eq!(
        session.gated_role(WireRole::Host, Some(other), true),
        WireRole::Guest,
        "another participant still needs the PIN"
    );
}

#[test]
fn roles_without_a_pin_gate_pass_through() {
    let mut session = Session::new(BTreeSet::new());
    let token = participant(&mut session);
    assert_eq!(
        session.gated_role(WireRole::Host, Some(token), false),
        WireRole::Host,
        "no PIN set, or the loopback Host controls"
    );
    assert_eq!(
        session.gated_role(WireRole::Guest, Some(token), true),
        WireRole::Guest,
        "a guest connection stays a guest"
    );
    assert_eq!(
        session.gated_role(WireRole::Host, None, true),
        WireRole::Guest,
        "a connection with no participant token is never a host"
    );
}

#[test]
fn an_unknown_token_gets_no_answer_about_the_pin() {
    let mut session = Session::new(BTreeSet::new());
    let stranger = SessionToken::new([9; 16]);
    assert_eq!(
        session.host_access(stranger, PinAttempt::Right, Instant::now()),
        HostAccess::Unknown,
        "only admitted participants may try the PIN"
    );
    assert_eq!(
        session.gated_role(WireRole::Host, Some(stranger), true),
        WireRole::Guest,
        "an unknown token is not unlocked"
    );
}

#[test]
fn too_many_wrong_pins_in_a_row_pause_entry_for_every_phone() {
    let mut session = Session::new(BTreeSet::new());
    let guesser = participant(&mut session);
    let host = participant(&mut session);
    let start = Instant::now();
    for _ in 1..WRONG_TRIES {
        assert_eq!(
            session.host_access(guesser, PinAttempt::Wrong, start),
            HostAccess::WrongPin,
            "a wrong PIN is refused"
        );
    }
    assert_eq!(
        session.host_access(guesser, PinAttempt::Wrong, start),
        HostAccess::Paused(PAUSE),
        "the fifth wrong PIN in a row pauses entry"
    );
    let later = start.checked_add(Duration::from_secs(20)).expect("a time");
    assert_eq!(
        session.host_access(host, PinAttempt::Right, later),
        HostAccess::Paused(Duration::from_secs(40)),
        "even the right PIN waits, so new identities cannot keep guessing"
    );
    assert_eq!(
        session.gated_role(WireRole::Host, Some(host), true),
        WireRole::Guest,
        "nothing was unlocked while paused"
    );
    assert_eq!(
        session.host_access(host, PinAttempt::Ask, later),
        HostAccess::PinNeeded,
        "asking is not a try"
    );
    let after = start.checked_add(PAUSE).expect("a time");
    assert_eq!(
        session.host_access(guesser, PinAttempt::Wrong, after),
        HostAccess::WrongPin,
        "after the pause the count starts again"
    );
    assert_eq!(
        session.host_access(host, PinAttempt::Right, after),
        HostAccess::Open,
        "the right PIN works once the pause ends"
    );
}

#[test]
fn the_right_pin_resets_the_run_of_wrong_tries() {
    let mut session = Session::new(BTreeSet::new());
    let token = participant(&mut session);
    let now = Instant::now();
    for _ in 1..WRONG_TRIES {
        session.host_access(token, PinAttempt::Wrong, now);
    }
    assert_eq!(
        session.host_access(token, PinAttempt::Right, now),
        HostAccess::Open,
        "the last free try"
    );
    let other = participant(&mut session);
    assert_eq!(
        session.host_access(other, PinAttempt::Wrong, now),
        HostAccess::WrongPin,
        "a new run starts from one"
    );
}
