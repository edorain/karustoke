//! Host commands that act for or on another singer.

use super::{
    ClientId, Ctx, DisplayName, EntryId, Event, Rejection, Role, State, add_to_queue,
    pending_index, rename,
};
use crate::SongId;

pub(super) fn add_for(
    state: &mut State,
    song: SongId,
    singer: ClientId,
    ctx: &Ctx,
) -> Result<Vec<Event>, Rejection> {
    known_singer(state, singer)?;
    add_to_queue(state, song, singer, ctx)
}

pub(super) fn rename_singer(
    state: &mut State,
    singer: ClientId,
    name: DisplayName,
) -> Result<Vec<Event>, Rejection> {
    known_singer(state, singer)?;
    Ok(rename(state, singer, name))
}

fn known_singer(state: &State, singer: ClientId) -> Result<(), Rejection> {
    if state.names.contains_key(&singer) {
        Ok(())
    } else {
        Err(Rejection::UnknownSinger)
    }
}

pub(super) fn hand_over(
    state: &mut State,
    entry: EntryId,
    singer: ClientId,
) -> Result<Vec<Event>, Rejection> {
    known_singer(state, singer)?;
    let index = pending_index(state, entry)?;
    let pending = state
        .pending
        .get_mut(index)
        .ok_or(Rejection::EntryNotPending)?;
    if pending.singer == singer {
        return Ok(Vec::new());
    }
    pending.singer = singer;
    Ok(vec![Event::EntrySingerChanged { entry, singer }])
}

/// Removes another singer's identity and pending requests. The host cannot remove
/// themself, and a singer whose song is current stays until it ends.
pub(super) fn remove_singer(
    state: &mut State,
    singer: ClientId,
    host: ClientId,
) -> Result<Vec<Event>, Rejection> {
    if singer == host {
        return Err(Rejection::Forbidden);
    }
    known_singer(state, singer)?;
    remove(state, singer)
}

/// Takes a guest out of tonight at their own request, as the host's Remove would.
pub(super) fn leave(state: &mut State, ctx: &Ctx) -> Result<Vec<Event>, Rejection> {
    if ctx.role == Role::Host {
        return Err(Rejection::Forbidden);
    }
    remove(state, ctx.client)
}

fn remove(state: &mut State, singer: ClientId) -> Result<Vec<Event>, Rejection> {
    if state
        .current()
        .is_some_and(|current| current.entry.singer == singer)
    {
        return Err(Rejection::SingerOnMic);
    }
    let mut events: Vec<Event> = state
        .pending
        .iter()
        .filter(|entry| entry.singer == singer)
        .map(|entry| Event::EntryRemoved(entry.id))
        .collect();
    state.pending.retain(|entry| entry.singer != singer);
    if state
        .skipped
        .as_ref()
        .is_some_and(|skipped| skipped.entry.singer == singer)
    {
        state.skipped = None;
    }
    state.names.remove(&singer);
    state.pictures.remove(&singer);
    state.phoneless.remove(&singer);
    events.push(Event::SingerRemoved(singer));
    Ok(events)
}
