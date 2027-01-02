use std::collections::{BTreeMap, BTreeSet};

use crate::{
    ClientId, Command, Ctx, DisplayName, EntryId, Event, Picture, Rejection, Role, SongId, State,
    apply, register_phoneless_singer,
};

const HOST: ClientId = ClientId::new(1);
const GRANDMA: ClientId = ClientId::new(2);

fn song() -> SongId {
    SongId::new("Over You.mp4".to_owned()).expect("valid song path")
}

fn name(value: &str) -> DisplayName {
    DisplayName::new(value.to_owned())
}

fn room() -> State {
    State::new(
        BTreeSet::from([song()]),
        BTreeMap::from([(HOST, name("Host"))]),
    )
}

fn host(id: u64) -> Ctx {
    Ctx {
        client: HOST,
        role: Role::Host,
        entry_id: Some(EntryId::new(id)),
    }
}

#[test]
fn the_host_adds_a_singer_without_a_phone_with_a_name_and_picture() {
    let picture = Picture::new(4);
    let applied = register_phoneless_singer(&room(), GRANDMA, name("Grandma"), picture)
        .expect("a new identity is accepted");
    assert_eq!(
        applied.events,
        [Event::PhonelessSingerJoined {
            singer: GRANDMA,
            name: name("Grandma"),
            picture,
        }]
    );
    assert_eq!(applied.state.revision().get(), 1, "one revision");
    assert_eq!(applied.state.display_name(GRANDMA), Some(&name("Grandma")));
    assert_eq!(applied.state.picture(GRANDMA), picture);
    assert!(applied.state.is_phoneless(GRANDMA));
    assert!(!applied.state.is_phoneless(HOST), "phones are not marked");
}

#[test]
fn an_existing_identity_cannot_be_registered_again_without_a_phone() {
    assert_eq!(
        register_phoneless_singer(&room(), HOST, name("Grandma"), None),
        Err(Rejection::ClientAlreadyRegistered)
    );
}

#[test]
fn the_host_queues_renames_and_removes_a_singer_without_a_phone() {
    let state = register_phoneless_singer(&room(), GRANDMA, name("Grandma"), None)
        .expect("registered")
        .state;
    let state = apply(&state, Command::AddToQueue(song()), &host(1))
        .expect("the host sings first")
        .state;
    let state = apply(&state, Command::AddToQueueFor(song(), GRANDMA), &host(2))
        .expect("the host queues for her")
        .state;
    let state = apply(
        &state,
        Command::RenameSinger(GRANDMA, name("Nai Nai")),
        &host(3),
    )
    .expect("the host renames her")
    .state;
    assert_eq!(state.display_name(GRANDMA), Some(&name("Nai Nai")));
    assert!(state.is_phoneless(GRANDMA), "a rename keeps the mark");
    let removed = apply(&state, Command::RemoveSinger(GRANDMA), &host(4))
        .expect("she can be removed while her song waits")
        .state;
    assert_eq!(removed.display_name(GRANDMA), None);
    assert!(removed.pending().is_empty(), "her waiting song goes too");
    assert!(!removed.is_phoneless(GRANDMA), "the mark goes with her");
}

const GUEST: ClientId = ClientId::new(3);

fn guest(id: u64) -> Ctx {
    Ctx {
        client: GUEST,
        role: Role::Guest,
        entry_id: Some(EntryId::new(id)),
    }
}

#[test]
fn a_guest_leaves_with_their_waiting_songs_but_not_while_on_the_mic() {
    let state = crate::register_singer(&room(), GUEST, name("Robin"))
        .expect("registered")
        .state;
    let on_mic = apply(&state, Command::AddToQueue(song()), &guest(1))
        .expect("the guest sings first")
        .state;
    assert_eq!(
        apply(&on_mic, Command::LeaveSession, &guest(2)),
        Err(Rejection::SingerOnMic),
        "a singer on the mic stays until the song ends"
    );
    let waiting = apply(&state, Command::AddToQueue(song()), &host(1))
        .and_then(|applied| apply(&applied.state, Command::AddToQueue(song()), &guest(2)))
        .expect("the host sings first, the guest waits")
        .state;
    let left = apply(&waiting, Command::LeaveSession, &guest(3)).expect("the guest leaves");
    assert!(left.events.contains(&Event::SingerRemoved(GUEST)));
    assert_eq!(left.state.display_name(GUEST), None);
    assert!(
        left.state.pending().is_empty(),
        "their waiting song goes too"
    );
    assert_eq!(
        apply(&left.state, Command::LeaveSession, &host(4)),
        Err(Rejection::Forbidden),
        "the host runs the night and cannot leave it"
    );
}
