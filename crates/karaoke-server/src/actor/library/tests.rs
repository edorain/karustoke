use std::{collections::BTreeSet, io};

use karaoke_core::SongId;
use karaoke_library::{ScanReport, Song, YoutubeDetails};
use karaoke_protocol::{
    Intent, LibraryQuery, LibraryStatus, ServerMessage, WireRejection, WireRole, WireScript,
    WireTitleParts, WireYoutubeDetails,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::library_worker::Scanned;

use super::super::{ConnectionId, ReceiptRequest, Session};

fn room() -> (Session, mpsc::Receiver<()>) {
    let (requests, rx) = mpsc::channel(1);
    let mut session = Session::new(BTreeSet::new());
    session.library.configure(requests);
    (session, rx)
}

#[test]
fn downloaded_song_publication_uses_clean_title_for_catalog_and_playback() {
    let (mut session, _) = room();
    let (client, mut frames) = join(&mut session, WireRole::Guest);
    let id = SongId::new("Album/夜の歌 [E_ECT9D0Ydk 720p cc].mp4".into()).unwrap();
    assert!(session.publish_download_song(id.clone()));
    assert_eq!(
        session.library_page(&LibraryQuery::default()).songs[0].title,
        "夜の歌"
    );
    frames.try_recv().unwrap();
    queue_catalogued_song(&mut session, client, &id, &mut frames);
    let current = session.state.current().unwrap();
    assert_eq!(current.entry.song, id);
    assert_eq!(current.entry.title, "夜の歌");
}

#[test]
fn library_pages_carry_the_parsed_artist_and_song_title() {
    let (mut session, _) = room();
    let id = SongId::new("周杰倫 Jay Chou【晴天 Sunny Day】Official MV [E_ECT9D0Ydk].mp4".into())
        .unwrap();
    assert!(session.publish_download_song(id));
    let song = &session.library_page(&LibraryQuery::default()).songs[0];
    assert_eq!(
        song.title, "周杰倫 Jay Chou【晴天 Sunny Day】Official MV",
        "the original title stays for rename and lyrics"
    );
    assert_eq!(
        song.parsed,
        WireTitleParts {
            artist: Some("周杰倫 Jay Chou".into()),
            title: "晴天 Sunny Day".into(),
            script: WireScript::Han,
            sure: true,
        },
        "the page carries the rules' guess"
    );
}

#[test]
fn kept_youtube_details_fill_the_page_and_name_the_song() {
    let (mut session, _) = room();
    let listed = SongId::new("Adele Live [abcdefghij0 720p].mp4".into()).unwrap();
    let local = SongId::new("Local.mp4".into()).unwrap();
    let songs = [&listed, &local]
        .into_iter()
        .map(|id| Song::from_id(id.clone()).unwrap())
        .collect();
    let mut scan = Scanned::from(ScanReport {
        songs,
        warnings: Vec::new(),
    });
    scan.youtube.insert(
        "abcdefghij0".into(),
        YoutubeDetails::parse("2100000000\t20111129\tAdeleVEVO\tAdele\tSomeone Like You"),
    );
    session.library_scanned(Ok(scan));
    let page = session.library_page(&LibraryQuery::default());
    let song = |id: &SongId| {
        page.songs
            .iter()
            .find(|song| song.song_id == id.as_str())
            .unwrap()
    };
    assert_eq!(
        song(&listed).youtube,
        Some(WireYoutubeDetails {
            views: Some(2_100_000_000),
            uploaded: Some("20111129".into()),
            channel: Some("AdeleVEVO".into()),
        }),
        "the download's details by video ID"
    );
    assert_eq!(
        song(&listed).parsed.artist.as_deref(),
        Some("Adele"),
        "YouTube's artist wins"
    );
    assert_eq!(
        song(&listed).parsed.title,
        "Someone Like You",
        "YouTube's track wins"
    );
    assert!(song(&listed).parsed.sure, "YouTube's own listing is sure");
    assert_eq!(
        song(&local).youtube,
        None,
        "local files have no YouTube details"
    );
}

#[test]
fn an_idle_room_gives_each_older_download_to_the_details_worker_once() {
    let (mut session, _) = room();
    let songs = [
        "Known [abcdefghij0].mp4",
        "Older [abcdefghij1 720p].mp4",
        "Local.mp4",
    ]
    .into_iter()
    .map(|name| Song::from_id(SongId::new(name.into()).unwrap()).unwrap())
    .collect();
    let mut scan = Scanned::from(ScanReport {
        songs,
        warnings: Vec::new(),
    });
    scan.youtube
        .insert("abcdefghij0".into(), YoutubeDetails::default());
    session.library_scanned(Ok(scan));
    let ask = |session: &mut Session| {
        let (reply, mut answer) = tokio::sync::oneshot::channel();
        session.details_message(crate::actor::DetailsMessage::Next(reply));
        match answer.try_recv().unwrap() {
            crate::actor::DetailsTurn::Fetch(video) => Some(video.as_str().to_owned()),
            crate::actor::DetailsTurn::Wait
            | crate::actor::DetailsTurn::Soon
            | crate::actor::DetailsTurn::BackOff => None,
        }
    };
    assert_eq!(
        ask(&mut session).as_deref(),
        Some("abcdefghij1"),
        "the download without details"
    );
    assert_eq!(ask(&mut session), None, "each video is tried once per run");
}

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, mut rx) = mpsc::channel(64);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
        .expect("session join");
    rx.try_recv().expect("welcome");
    rx.try_recv().expect("initial snapshot");
    (id, rx)
}

#[test]
fn successful_scan_installs_search_index_and_failed_rescan_retains_it() {
    let (mut session, _requests) = room();
    let (client, mut frames) = join(&mut session, WireRole::Guest);
    let id = SongId::new("Album/Étoile.mp4".to_owned()).expect("valid song ID");

    session.library_scanned(Ok(Scanned::from(ScanReport {
        songs: vec![Song {
            id: id.clone(),
            title: "Étoile".to_owned(),
        }],
        warnings: Vec::new(),
    })));
    assert!(
        matches!(
            frames.try_recv().expect("catalog publication"),
            ServerMessage::Event { .. }
        ),
        "a successful scan publishes a revision"
    );
    let search = LibraryQuery {
        q: Some("e\u{301}TOI".to_owned()),
        ..LibraryQuery::default()
    };
    let first = session.library_page(&search);
    assert_eq!(first.status, LibraryStatus::Ready, "the scanner is ready");
    assert_eq!(
        first.songs.first().map(|song| song.song_id.as_str()),
        Some(id.as_str()),
        "the installed catalog is searchable"
    );
    queue_catalogued_song(&mut session, client, &id, &mut frames);

    session.library_scanned(Err(io::Error::from(io::ErrorKind::NotFound)));
    let failed = session.library_page(&search);
    assert_eq!(
        failed.status,
        LibraryStatus::Failed,
        "a failed root scan is visible"
    );
    assert_eq!(
        failed.songs, first.songs,
        "a failed root scan preserves the previous catalog"
    );
    assert_eq!(
        failed.catalog_revision, first.catalog_revision,
        "a failed scan publishes no replacement"
    );
}

fn queue_catalogued_song(
    session: &mut Session,
    client: ConnectionId,
    id: &SongId,
    frames: &mut mpsc::Receiver<ServerMessage>,
) {
    session.command(
        client,
        ReceiptRequest {
            command_id: 1,
            expected_revision: None,
            command: Intent::AddToQueue {
                song_id: id.as_str().to_owned(),
            },
        },
    );
    assert!(
        matches!(
            frames.try_recv().expect("queue event"),
            ServerMessage::Event { .. }
        ),
        "the loaded catalog drives queue acceptance"
    );
    assert!(
        matches!(
            frames.try_recv().expect("queue receipt"),
            ServerMessage::Accepted { .. }
        ),
        "the catalogued song is accepted"
    );
}

#[test]
fn only_a_host_can_enqueue_a_rescan_and_receipt_retries_do_not_repeat_it() {
    let (mut session, mut requests) = room();
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    host_frames.try_recv().expect("guest joined");
    let request = ReceiptRequest {
        command_id: 1,
        expected_revision: None,
        command: Intent::RescanLibrary,
    };
    session.command(guest, request.clone());
    assert!(
        matches!(
            guest_frames.try_recv().expect("rejection"),
            ServerMessage::Rejected {
                reason: WireRejection::Forbidden,
                ..
            }
        ),
        "guest cannot rescan"
    );
    assert!(requests.try_recv().is_err(), "no worker message went out");
    session.command(host, request.clone());
    let accepted = host_frames.try_recv().expect("accepted receipt");
    assert!(
        matches!(accepted, ServerMessage::Accepted { .. }),
        "host may schedule a scan"
    );
    requests.try_recv().expect("one worker request");
    session.command(host, request);
    assert_eq!(
        host_frames.try_recv().expect("cached receipt"),
        accepted,
        "retry returns the same outcome"
    );
    assert!(requests.try_recv().is_err(), "the command is not repeated");
}

fn browse_fixture() -> ScanReport {
    let mut songs: Vec<_> = (0_u16..105)
        .map(|number| {
            let title = format!("Karaoke {number:03}");
            Song {
                id: SongId::new(format!("Étage/{title}.mp4")).expect("valid album path"),
                title,
            }
        })
        .collect();
    for (id, title) in [
        ("Karaoke Root.mp4", "Karaoke Root"),
        ("Étage live/Karaoke Live.mp4", "Karaoke Live"),
        ("Étage/Encore/Karaoke Encore.mp4", "Karaoke Encore"),
        ("Étage/01.MP4", "Café"),
        ("Étage/02.mp4", "CAFE\u{301}"),
    ] {
        songs.push(Song {
            id: SongId::new(id.to_owned()).expect("valid album path"),
            title: title.to_owned(),
        });
    }
    ScanReport {
        songs,
        warnings: Vec::new(),
    }
}

#[test]
fn folder_filter_and_title_order_apply_before_pagination() {
    use axum::{extract::Query, http::Uri};

    let (mut session, _requests) = room();
    session.library_scanned(Ok(Scanned::from(browse_fixture())));

    let browse = |query: &str| {
        let uri = query.parse::<Uri>().expect("valid browse URI");
        let Query(query) = Query::<LibraryQuery>::try_from_uri(&uri).expect("browse query");
        session.library_page(&query)
    };
    let first = browse("/library?q=karaoke&folder=%C3%89tage&sort=title_desc");
    let second = browse("/library?q=karaoke&folder=%C3%89tage&sort=title_desc&offset=100");
    assert_eq!(first.next_offset, Some(100));
    assert_eq!(second.next_offset, None);
    let names: Vec<_> = first
        .songs
        .iter()
        .chain(&second.songs)
        .map(|song| song.title.clone())
        .collect();
    let expected: Vec<_> = (0_u16..105)
        .rev()
        .map(|number| format!("Karaoke {number:03}"))
        .collect();
    assert_eq!(names, expected, "each matching song appears once, in order");

    let ascending = browse("/library?q=karaoke&folder=%C3%89tage&sort=title_asc");
    assert_eq!(
        ascending.songs.first().expect("first song").title,
        "Karaoke 000"
    );
    let default = browse("/library?q=karaoke&folder=%C3%89tage");
    assert_eq!(default.songs, ascending.songs, "the default stays A–Z");
    let ties = browse("/library?q=cafe%CC%81&folder=%C3%89tage&sort=title_desc");
    let ids: Vec<_> = ties
        .songs
        .iter()
        .map(|song| song.song_id.as_str())
        .collect();
    assert_eq!(
        ids,
        ["Étage/01.MP4", "Étage/02.mp4"],
        "title ties keep exact path order"
    );

    let root = browse("/library?folder=");
    assert_eq!(root.songs.len(), 1);
    assert_eq!(root.songs.first().expect("root song").title, "Karaoke Root");
    assert_eq!(root.folders, ["", "Étage", "Étage live", "Étage/Encore"]);
    assert_eq!(root.folders, first.folders, "folders are catalog-wide");
    assert_eq!(browse("/library?folder=missing").songs.len(), 0);
}

#[test]
fn rename_reserves_the_song_until_it_publishes_the_new_id_and_receipt() {
    let (mut session, _scans) = room();
    let (worker, mut jobs) = mpsc::channel(1);
    session.renames.configure(worker);
    session.library_scanned(Ok(Scanned::from(browse_fixture())));
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    host_frames.try_recv().expect("guest joined");
    let source = "Karaoke Root.mp4";
    let rename = rename_request(1, source);
    session.command(guest, rename.clone());
    assert_rejected(&mut guest_frames, WireRejection::Forbidden);
    assert!(jobs.try_recv().is_err());

    session.command(host, rename.clone());
    let work = jobs.try_recv().expect("one work item");
    session.command(host, rename.clone());
    assert!(jobs.try_recv().is_err());
    assert!(
        host_frames.try_recv().is_err(),
        "no receipt before the rename completes"
    );
    let add = ReceiptRequest {
        command_id: 2,
        expected_revision: None,
        command: Intent::AddToQueue {
            song_id: source.to_owned(),
        },
    };
    session.command(guest, add.clone());
    assert_rejected(&mut guest_frames, WireRejection::Busy);
    session.rename_finished(Ok(()));
    assert_eq!(work.destination().as_str(), "Encore.mp4");
    assert!(matches!(
        host_frames.try_recv(),
        Ok(ServerMessage::Event { .. })
    ));
    let accepted = host_frames.try_recv().expect("receipt after publication");
    assert!(matches!(accepted, ServerMessage::Accepted { .. }));
    session.command(host, rename);
    assert_eq!(host_frames.try_recv().expect("cached receipt"), accepted);
    let page = session.library_page(&LibraryQuery::default());
    assert!(page.songs.iter().any(|song| song.song_id == "Encore.mp4"));
    guest_frames.try_recv().expect("guest sees catalog change");
    session.command(guest, add);
    assert_rejected(&mut guest_frames, WireRejection::UnknownSong);
}

fn rename_request(command_id: u64, source: &str) -> ReceiptRequest {
    ReceiptRequest {
        command_id,
        expected_revision: None,
        command: Intent::RenameSong {
            song_id: source.to_owned(),
            title: "Encore".to_owned(),
        },
    }
}

fn assert_rejected(frames: &mut mpsc::Receiver<ServerMessage>, expected: WireRejection) {
    assert!(matches!(
        frames.try_recv(),
        Ok(ServerMessage::Rejected { reason, .. }) if reason == expected
    ));
}

#[test]
fn rename_rejects_the_current_load_and_a_pending_song() {
    let (mut session, _scans) = room();
    let (worker, mut jobs) = mpsc::channel(1);
    session.renames.configure(worker);
    session.library_scanned(Ok(Scanned::from(browse_fixture())));
    let (host, mut frames) = join(&mut session, WireRole::Host);
    for (command_id, song_id) in [(1_u64, "Karaoke Root.mp4"), (2, "Étage/01.MP4")] {
        session.command(
            host,
            ReceiptRequest {
                command_id,
                expected_revision: None,
                command: Intent::AddToQueue {
                    song_id: song_id.to_owned(),
                },
            },
        );
        frames.try_recv().expect("queue event");
        frames.try_recv().expect("queue accepted");
        session.command(host, rename_request(command_id + 2, song_id));
        assert_rejected(&mut frames, WireRejection::SongInUse);
        assert!(jobs.try_recv().is_err());
    }
}

mod delete;
