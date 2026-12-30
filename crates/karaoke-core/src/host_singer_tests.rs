use std::collections::{BTreeMap, BTreeSet};

use crate::{
    ClientId, Command, Ctx, DisplayName, EntryId, Event, Rejection, Role, SongId, State, apply,
};

const HOST: ClientId = ClientId::new(1);
const GUEST: ClientId = ClientId::new(2);
const OTHER: ClientId = ClientId::new(3);
const MISSING: ClientId = ClientId::new(9);

fn song() -> SongId {
    SongId::new("Over You.mp4".to_owned()).expect("valid song path")
}

fn name(value: &str) -> DisplayName {
    DisplayName::new(value.to_owned())
}

fn ctx(client: ClientId, role: Role, id: u64) -> Ctx {
    Ctx {
        client,
        role,
        entry_id: Some(EntryId::new(id)),
    }
}

fn room() -> State {
    State::new(
        BTreeSet::from([song()]),
        BTreeMap::from([
            (HOST, name("Host")),
            (GUEST, name("Singer 2")),
            (OTHER, name("Singer 3")),
        ]),
    )
}

fn updated(state: &State, command: Command, context: &Ctx) -> State {
    apply(state, command, context)
        .expect("command should succeed")
        .state
}

/// The host sings now; the guest has two waiting songs and the other singer one.
fn busy_room() -> State {
    let state = room();
    let state = updated(
        &state,
        Command::AddToQueue(song()),
        &ctx(HOST, Role::Host, 1),
    );
    let state = updated(
        &state,
        Command::AddToQueue(song()),
        &ctx(GUEST, Role::Guest, 2),
    );
    let state = updated(
        &state,
        Command::AddToQueue(song()),
        &ctx(OTHER, Role::Guest, 3),
    );
    updated(
        &state,
        Command::AddToQueue(song()),
        &ctx(GUEST, Role::Guest, 4),
    )
}

fn singers(state: &State) -> Vec<ClientId> {
    state.pending().iter().map(|entry| entry.singer).collect()
}

#[test]
fn host_controls_for_other_singers_are_host_only() {
    let state = busy_room();
    let guest = ctx(GUEST, Role::Guest, 5);
    for command in [
        Command::AddToQueueFor(song(), OTHER),
        Command::SetEntrySinger {
            entry: EntryId::new(2),
            singer: OTHER,
        },
        Command::RenameSinger(OTHER, name("Mei")),
        Command::RemoveSinger(OTHER),
    ] {
        assert_eq!(
            apply(&state, command, &guest),
            Err(Rejection::Forbidden),
            "a guest cannot act for another singer"
        );
    }
}

#[test]
fn host_can_queue_a_song_for_another_singer() {
    let state = busy_room();
    let applied = apply(
        &state,
        Command::AddToQueueFor(song(), OTHER),
        &ctx(HOST, Role::Host, 5),
    )
    .expect("host adds for another singer");
    assert_eq!(singers(&applied.state), [GUEST, OTHER, GUEST, OTHER]);
    assert!(matches!(
        applied.events.as_slice(),
        [Event::EntryAdded(entry)] if entry.singer == OTHER && entry.id == EntryId::new(5)
    ));
    assert_eq!(
        apply(
            &state,
            Command::AddToQueueFor(song(), MISSING),
            &ctx(HOST, Role::Host, 5)
        ),
        Err(Rejection::UnknownSinger)
    );
}

#[test]
fn host_can_hand_a_waiting_song_to_another_singer() {
    let state = busy_room();
    let host = ctx(HOST, Role::Host, 5);
    let change = Command::SetEntrySinger {
        entry: EntryId::new(2),
        singer: OTHER,
    };
    let applied = apply(&state, change.clone(), &host).expect("host changes the singer");
    assert_eq!(singers(&applied.state), [OTHER, OTHER, GUEST]);
    assert_eq!(
        applied.events,
        [Event::EntrySingerChanged {
            entry: EntryId::new(2),
            singer: OTHER
        }]
    );
    assert_eq!(applied.state.revision().get(), state.revision().get() + 1);
    let again = apply(&applied.state, change, &host).expect("same singer is a no-op");
    assert_eq!(again.events, []);
    assert_eq!(again.state.revision(), applied.state.revision());
    for (entry, singer, rejection) in [
        (1, OTHER, Rejection::EntryNotPending),
        (2, MISSING, Rejection::UnknownSinger),
    ] {
        assert_eq!(
            apply(
                &state,
                Command::SetEntrySinger {
                    entry: EntryId::new(entry),
                    singer
                },
                &host
            ),
            Err(rejection),
            "the current song and unknown singers are rejected"
        );
    }
}

#[test]
fn host_can_rename_another_singer() {
    let state = busy_room();
    let applied = apply(
        &state,
        Command::RenameSinger(OTHER, name("Mei")),
        &ctx(HOST, Role::Host, 5),
    )
    .expect("host renames a guest");
    assert_eq!(applied.state.display_name(OTHER), Some(&name("Mei")));
    assert_eq!(applied.state.display_name(GUEST), Some(&name("Singer 2")));
    assert_eq!(
        apply(
            &state,
            Command::RenameSinger(MISSING, name("Mei")),
            &ctx(HOST, Role::Host, 5)
        ),
        Err(Rejection::UnknownSinger)
    );
}

#[test]
fn removing_a_singer_removes_their_waiting_songs_and_identity() {
    let state = busy_room();
    let applied = apply(
        &state,
        Command::RemoveSinger(GUEST),
        &ctx(HOST, Role::Host, 5),
    )
    .expect("host removes a guest");
    assert_eq!(
        applied.events,
        [
            Event::EntryRemoved(EntryId::new(2)),
            Event::EntryRemoved(EntryId::new(4)),
            Event::SingerRemoved(GUEST),
        ]
    );
    assert_eq!(singers(&applied.state), [OTHER]);
    assert_eq!(applied.state.display_name(GUEST), None);
    assert_eq!(
        applied.state.current().map(|current| current.entry.singer),
        Some(HOST),
        "the current song keeps playing"
    );
    assert_eq!(
        apply(
            &applied.state,
            Command::AddToQueue(song()),
            &ctx(GUEST, Role::Guest, 6)
        ),
        Err(Rejection::UnknownClient),
        "the removed singer can no longer act"
    );
}

#[test]
fn the_host_and_the_singer_on_the_mic_cannot_be_removed() {
    let state = busy_room();
    let host = ctx(HOST, Role::Host, 5);
    assert_eq!(
        apply(&state, Command::RemoveSinger(HOST), &host),
        Err(Rejection::Forbidden)
    );
    assert_eq!(
        apply(&state, Command::RemoveSinger(MISSING), &host),
        Err(Rejection::UnknownSinger)
    );
    let other_host = ctx(GUEST, Role::Host, 5);
    assert_eq!(
        apply(&state, Command::RemoveSinger(HOST), &other_host),
        Err(Rejection::SingerOnMic),
        "the singer whose song is current stays until it ends"
    );
}
