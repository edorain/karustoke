use std::collections::BTreeSet;

use karaoke_core::SongId;
use karaoke_jobs::JobStatus;
use karaoke_protocol::{
    ClientMessage, Intent, PublicState, ServerMessage, WireDownloadStatus, WireRole, decode_client,
};
use tokio::sync::mpsc;

use super::{Session, command, connect, has_status, reconnect, start_playback};

fn queue_intent() -> Intent {
    let json = r#"{"type":"command","protocol_version":1,"command_id":2,"command":{"type":"request_download_and_queue","url":"https://youtu.be/abcdefghij0","quality":"best","captions":false}}"#;
    let ClientMessage::Command { command, .. } = decode_client(json).expect("decode queue intent")
    else {
        panic!("expected a command");
    };
    command
}

fn song(path: &str) -> SongId {
    SongId::new(path.to_owned()).expect("fixture song")
}

#[test]
fn download_and_queue_replaces_video_label_with_clean_title() {
    let mut session = Session::new(BTreeSet::new());
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, _frames) = connect(&mut session, WireRole::Guest);
    command(&mut session, guest, 1, queue_intent());
    let job = worker.try_recv().unwrap();
    let entry = session.state.pending().first().unwrap().id;
    let installed = song("Chanson [Live] [abcdefghij0].mp4");
    session.download_installed(job.id, installed.clone());
    let current = session.state.current().unwrap();
    assert_eq!(current.entry.id, entry);
    assert_eq!(current.entry.song, installed);
    assert_eq!(current.entry.title, "Chanson [Live]");
}

#[test]
fn shared_download_entries_keep_order_and_identity_through_installation() {
    let mut session = Session::new(BTreeSet::from([song("song.mp4"), song("later.mp4")]));
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, mut guest_frames) = connect(&mut session, WireRole::Guest);
    let (host, _host_frames) = connect(&mut session, WireRole::Host);
    start_playback(&mut session, guest);
    for client in [guest, host, guest] {
        command(&mut session, client, 2, queue_intent());
    }
    let job = worker.try_recv().expect("job dispatched");
    assert!(worker.try_recv().is_err(), "one shared job");
    let state = PublicState::from(&session.state);
    let [first, second] = state.pending.as_slice() else {
        panic!("one queue entry per requester");
    };
    assert_ne!(first.singer_id, second.singer_id);
    assert!(first.downloading && second.downloading);
    assert!(saw_entry(&mut guest_frames, first));
    command(
        &mut session,
        guest,
        3,
        Intent::AddToQueue {
            song_id: "later.mp4".to_owned(),
        },
    );
    command(&mut session, guest, 4, Intent::Skip);
    assert_eq!(
        session.state.current().unwrap().entry.song,
        song("later.mp4")
    );
    command(
        &mut session,
        guest,
        5,
        Intent::RemoveOwnEntry {
            entry: first.entry_id,
        },
    );
    session.download_installed(job.id, song("installed.mp4"));
    assert_eq!(
        session.state.current().unwrap().entry.song,
        song("later.mp4")
    );
    let state = PublicState::from(&session.state);
    let [ready] = state.pending.as_slice() else {
        panic!("removed request must stay removed");
    };
    assert_eq!(ready.entry_id, second.entry_id);
    assert_eq!(ready.song_id, "installed.mp4");
    assert!(!ready.downloading);
    command(&mut session, guest, 6, Intent::Skip);
    assert_eq!(
        session.state.current().unwrap().entry.id.get(),
        second.entry_id
    );
}

fn saw_entry(
    frames: &mut mpsc::Receiver<ServerMessage>,
    expected: &karaoke_protocol::EntryView,
) -> bool {
    std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| {
        matches!(frame, ServerMessage::Event { events, .. }
            if events.iter().any(|event| matches!(event,
                karaoke_protocol::WireEvent::EntryAdded { entry } if entry == expected)))
    })
}

#[test]
fn idle_download_entries_start_on_success_and_disappear_on_failure() {
    for status in [
        JobStatus::Failed,
        JobStatus::TimedOut,
        JobStatus::Cancelled,
        JobStatus::Succeeded,
    ] {
        let mut session = Session::new(BTreeSet::new());
        let (work, mut worker) = mpsc::channel(1);
        session.downloads.configure(work);
        let (guest, _frames) = connect(&mut session, WireRole::Guest);
        command(&mut session, guest, 1, queue_intent());
        let job = worker.try_recv().unwrap();
        assert!(session.state.current().is_none());
        let entry = session.state.pending().first().unwrap().id;
        if status == JobStatus::Succeeded {
            let mut rejoined = reconnect(&mut session, guest);
            assert!(
                std::iter::from_fn(|| rejoined.try_recv().ok()).any(|frame| {
                    matches!(frame, ServerMessage::Snapshot { state, .. } if state.pending.iter()
                    .any(|pending| pending.entry_id == entry.get() && pending.downloading))
                })
            );
            session.download_installed(job.id, song("installed.mp4"));
            assert_eq!(session.state.current().unwrap().entry.id, entry);
        } else {
            session.download_finished(job.id, status);
            assert!(session.state.current().is_none());
            command(&mut session, guest, 2, queue_intent());
            let retry = worker.try_recv().expect("retry dispatched");
            assert_ne!(retry.id, job.id);
            assert_ne!(session.state.pending().first().unwrap().id, entry);
            session.download_finished(retry.id, JobStatus::Failed);
        }
        assert_eq!(session.state.pending(), []);
    }
}

#[test]
fn cancelling_a_waiting_job_and_clearing_the_queue_do_not_restore_removed_entries() {
    let mut session = Session::new(BTreeSet::new());
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, mut guest_frames) = connect(&mut session, WireRole::Guest);
    let (host, mut host_frames) = connect(&mut session, WireRole::Host);
    command(&mut session, host, 1, queue_intent());
    let running = worker.try_recv().expect("host job");
    let Intent::RequestDownloadAndQueue {
        quality, captions, ..
    } = queue_intent()
    else {
        panic!("expected download and queue");
    };
    command(
        &mut session,
        guest,
        1,
        Intent::RequestDownloadAndQueue {
            url: "https://youtu.be/abcdefghij1".to_owned(),
            quality,
            captions,
        },
    );
    let waiting = std::iter::from_fn(|| host_frames.try_recv().ok())
        .find_map(|frame| {
            let ServerMessage::DownloadQueue { jobs, .. } = frame else {
                return None;
            };
            jobs.into_iter()
                .find(|job| job.video_id == "abcdefghij1")
                .map(|job| job.job_id)
        })
        .expect("pending job on host listener");
    assert_eq!(session.state.pending().len(), 2);
    command(
        &mut session,
        host,
        2,
        Intent::CancelDownload { job_id: waiting },
    );
    assert!(has_status(&mut guest_frames, WireDownloadStatus::Cancelled));
    assert_eq!(session.state.pending().len(), 1);
    assert!(!running.cancel.is_cancelled());
    command(&mut session, host, 3, Intent::ClearQueue);
    assert_eq!(session.state.pending(), []);
    let installed = song("installed.mp4");
    session.download_installed(running.id, installed.clone());
    assert!(session.state.has_song(&installed));
    assert_eq!(session.state.pending(), []);
    assert!(session.state.current().is_none());
}

fn video(id: &str) -> karaoke_jobs::VideoId {
    karaoke_jobs::VideoId::from_url(&format!("https://youtu.be/{id}")).expect("fixture video")
}

fn queued_title(session: &mut Session) -> String {
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, _frames) = connect(session, WireRole::Guest);
    command(session, guest, 1, queue_intent());
    assert!(worker.try_recv().is_ok(), "job dispatched");
    session.state.pending().first().unwrap().title.clone()
}

#[test]
fn a_download_from_search_results_waits_under_the_found_title() {
    let mut session = Session::new(BTreeSet::new());
    session.search_titles(vec![
        (video("zzzzzzzzzz0"), "Another song".to_owned()),
        (video("abcdefghij0"), "Chanson [Live]".to_owned()),
    ]);
    assert_eq!(queued_title(&mut session), "Chanson [Live]");
}

#[test]
fn a_pasted_link_without_a_search_result_keeps_the_video_label() {
    let mut session = Session::new(BTreeSet::new());
    session.search_titles(vec![(video("zzzzzzzzzz0"), "Another song".to_owned())]);
    assert_eq!(queued_title(&mut session), "YouTube video abcdefghij0");
}

#[test]
fn remembered_search_titles_are_bounded_and_the_newest_title_wins() {
    let mut session = Session::new(BTreeSet::new());
    session.search_titles(vec![(video("abcdefghij0"), "Old title".to_owned())]);
    session.search_titles(vec![(video("abcdefghij0"), "New title".to_owned())]);
    assert_eq!(queued_title(&mut session), "New title");

    let mut session = Session::new(BTreeSet::new());
    session.search_titles(vec![(video("abcdefghij0"), "Evicted".to_owned())]);
    for round in 0..super::super::SEARCH_TITLE_LIMIT {
        let id = format!("{round:0>11}");
        session.search_titles(vec![(video(&id), format!("Filler {round}"))]);
    }
    assert_eq!(queued_title(&mut session), "YouTube video abcdefghij0");
}

#[test]
fn a_blocked_download_tells_its_requester_with_the_found_title_and_leaves_the_queue() {
    let mut session = Session::new(BTreeSet::new());
    session.search_titles(vec![(video("abcdefghij0"), "Chanson [Live]".to_owned())]);
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, mut frames) = connect(&mut session, WireRole::Guest);
    command(&mut session, guest, 1, queue_intent());
    let job = worker.try_recv().expect("job dispatched");
    session.download_finished(job.id, JobStatus::Blocked);
    let received: Vec<_> = std::iter::from_fn(|| frames.try_recv().ok()).collect();
    assert!(received.iter().any(|frame| matches!(
        frame,
        ServerMessage::DownloadStatus {
            status: WireDownloadStatus::Blocked,
            ..
        }
    )));
    assert!(received.iter().any(|frame| matches!(frame,
        ServerMessage::DownloadDetails { copy, .. }
            if copy.title.as_deref() == Some("Chanson [Live]") && copy.video_id == "abcdefghij0")));
    assert!(
        session.state.pending().is_empty(),
        "the waiting entry is removed"
    );
    assert!(
        worker.try_recv().is_err(),
        "a block is never retried by itself"
    );
}

#[test]
fn failure_details_for_a_pasted_link_carry_no_title() {
    let mut session = Session::new(BTreeSet::new());
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, mut frames) = connect(&mut session, WireRole::Guest);
    command(&mut session, guest, 1, queue_intent());
    let job = worker.try_recv().expect("job dispatched");
    session.download_finished(job.id, JobStatus::Failed);
    assert!(
        std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| matches!(frame,
        ServerMessage::DownloadDetails { copy, .. } if copy.title.is_none()))
    );
}

fn host_jobs(frames: &mut mpsc::Receiver<ServerMessage>) -> Vec<karaoke_protocol::WireDownloadJob> {
    std::iter::from_fn(|| frames.try_recv().ok())
        .filter_map(|frame| {
            let ServerMessage::DownloadQueue { jobs, .. } = frame else {
                return None;
            };
            Some(jobs)
        })
        .last()
        .expect("host download list")
}

#[test]
fn the_host_download_list_names_the_queue_entries_waiting_for_each_job() {
    let mut session = Session::new(BTreeSet::new());
    session.search_titles(vec![(video("abcdefghij0"), "Chanson [Live]".to_owned())]);
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, _guest_frames) = connect(&mut session, WireRole::Guest);
    let (host, mut host_frames) = connect(&mut session, WireRole::Host);
    command(&mut session, guest, 1, queue_intent());
    command(&mut session, host, 1, queue_intent());
    assert!(worker.try_recv().is_ok(), "one shared job");
    let (other, _other_frames) = connect(&mut session, WireRole::Guest);
    command(
        &mut session,
        other,
        1,
        Intent::RequestDownload {
            url: "https://youtu.be/abcdefghij1".to_owned(),
        },
    );
    let entries: Vec<u64> = session
        .state
        .pending()
        .iter()
        .map(|entry| entry.id.get())
        .collect();
    assert_eq!(entries.len(), 2);
    let jobs = host_jobs(&mut host_frames);
    let [queued, plain] = jobs.as_slice() else {
        panic!("two active jobs");
    };
    assert_eq!(queued.video_id, "abcdefghij0");
    assert_eq!(queued.title.as_deref(), Some("Chanson [Live]"));
    assert_eq!(
        queued.entries, entries,
        "both queue rows wait for the shared job"
    );
    assert_eq!(plain.video_id, "abcdefghij1");
    assert_eq!(plain.title, None, "a pasted link has no found title");
    assert!(
        plain.entries.is_empty(),
        "a library-only download has no queue row"
    );
}

#[test]
fn a_blocked_download_makes_the_details_worker_back_off_once() {
    let mut session = Session::new(BTreeSet::new());
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, _frames) = connect(&mut session, WireRole::Guest);
    command(&mut session, guest, 1, queue_intent());
    let job = worker.try_recv().expect("job dispatched");
    session.download_finished(job.id, JobStatus::Blocked);
    let mut ask = || {
        let (reply, mut answer) = tokio::sync::oneshot::channel();
        session.details_message(crate::actor::DetailsMessage::Next(reply));
        answer.try_recv().expect("an answer")
    };
    assert_eq!(
        ask(),
        crate::actor::DetailsTurn::BackOff,
        "the block pauses fetches"
    );
    assert_eq!(
        ask(),
        crate::actor::DetailsTurn::Wait,
        "only once per block"
    );
}
