use std::collections::BTreeSet;

use karaoke_core::SongId;
use karaoke_library::{ScanReport, Song, title_parts};
use karaoke_protocol::LibraryQuery;
use tokio::sync::{mpsc, oneshot, watch};

use super::{Session, TitleAsk, TitleMessage};
use crate::library_worker::Scanned;

const UNSPLIT: &str = "周杰伦 晴天 KTV伴奏.mp4";
const SPLIT: &str = "Adele - Hello.mp4";

fn room(parser: bool) -> (Session, watch::Receiver<crate::song_names::Names>) {
    let (requests, _rx) = mpsc::channel(1);
    let mut session = Session::new(BTreeSet::new());
    session.library.configure(requests);
    let (saved, parsed) = watch::channel(crate::song_names::Names::new());
    session
        .names
        .configure_parsed(parser.then(|| (crate::song_names::Names::new(), saved)));
    let songs = [UNSPLIT, SPLIT]
        .into_iter()
        .map(|name| Song::from_id(SongId::new(name.into()).unwrap()).unwrap())
        .collect();
    session.library_scanned(Ok(Scanned::from(ScanReport {
        songs,
        warnings: Vec::new(),
    })));
    (session, parsed)
}

fn next(session: &mut Session) -> Option<TitleAsk> {
    let (reply, mut answer) = oneshot::channel();
    session.title_message(TitleMessage::Next(reply));
    answer.try_recv().expect("answered at once")
}

fn shown(session: &Session, title: &str) -> (Option<String>, String) {
    let page = session.library_page(&LibraryQuery::default());
    let song = page
        .songs
        .iter()
        .find(|song| song.title == title)
        .expect("listed");
    (song.parsed.artist.clone(), song.parsed.title.clone())
}

#[test]
fn the_parser_is_asked_only_about_titles_the_rules_left_unsure() {
    assert!(
        !title_parts("周杰伦 晴天 KTV伴奏").sure,
        "the rules cannot split it"
    );
    assert!(
        title_parts("Adele - Hello").sure,
        "the rules split this one"
    );
    let (mut session, saved) = room(true);
    let ask = next(&mut session).expect("one title waits");
    assert_eq!(ask.title, "周杰伦 晴天 KTV伴奏");
    session.title_message(TitleMessage::Answered(
        ask,
        Some((Some("周杰伦".to_owned()), "晴天".to_owned())),
    ));
    assert_eq!(
        shown(&session, "周杰伦 晴天 KTV伴奏"),
        (Some("周杰伦".to_owned()), "晴天".to_owned()),
        "the split shows"
    );
    assert_eq!(saved.borrow().len(), 1, "and is kept");
    assert_eq!(next(&mut session), None, "nothing left to ask");
}

#[test]
fn an_invented_answer_is_dropped_and_not_asked_again() {
    let (mut session, saved) = room(true);
    let ask = next(&mut session).expect("one title waits");
    let before = shown(&session, "周杰伦 晴天 KTV伴奏");
    session.title_message(TitleMessage::Answered(
        ask,
        Some((Some("Jay Chou".to_owned()), "Sunny Day".to_owned())),
    ));
    assert_eq!(
        shown(&session, "周杰伦 晴天 KTV伴奏"),
        before,
        "the rules' guess stays"
    );
    assert_eq!(saved.borrow().len(), 1, "remembered as tried");
    assert_eq!(next(&mut session), None);
}

#[test]
fn the_parser_is_off_until_the_host_names_a_server() {
    let (mut session, _saved) = room(false);
    assert_eq!(next(&mut session), None);
}
