use insta::assert_snapshot;

use crate::{
    ClientMessage, ErrorCode, Intent, PlaybackView, PublicState, ServerMessage, SessionToken,
    VERSION, WireEvent, WireRejection, WireRole, decode_client, decode_server, encode_client,
    encode_server,
};

#[test]
fn join_qr_frames_are_strict_and_shared() {
    let command = r#"{"type":"command","protocol_version":1,"command_id":6,"expected_revision":null,"command":{"type":"set_join_qr","visible":true}}"#;
    let frame = decode_client(command).unwrap();
    assert!(
        matches!(&frame, ClientMessage::Command { command: intent @ Intent::SetJoinQr { visible: true }, .. } if !intent.requires_host())
    );
    assert_eq!(encode_client(&frame).unwrap(), command);
    assert!(decode_client(&command.replace("true", "1")).is_err());
    assert!(decode_client(&command.replace("true", "true,\"role\":\"host\"")).is_err());
    let state = ServerMessage::JoinQr {
        protocol_version: VERSION,
        visible: true,
    };
    assert_snapshot!(encode_server(&state).unwrap(), @r#"{"type":"join_qr","protocol_version":1,"visible":true}"#);
    let events = ServerMessage::Event {
        protocol_version: VERSION,
        revision: 7,
        events: vec![WireEvent::JoinQrChanged { visible: true }],
    };
    assert_snapshot!(encode_server(&events).unwrap(), @r#"{"type":"event","protocol_version":1,"revision":7,"events":[{"type":"join_qr_changed","visible":true}]}"#);
    assert_eq!(
        decode_server(&encode_server(&state).unwrap()).unwrap(),
        state
    );
}

#[test]
fn client_message_snapshots() {
    let hello = ClientMessage::Hello {
        protocol_version: VERSION,
        token: None,
        invitation: Some(SessionToken::new([0xAB; 16])),
        last_revision: Some(4),
    };
    assert!(!format!("{hello:?}").contains("abababababababababababababababab"));
    let command = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 2,
        expected_revision: Some(4),
        command: Intent::Reorder {
            entry: 7,
            after: None,
        },
    };
    let ping = ClientMessage::Ping {
        protocol_version: VERSION,
    };
    let encode = |frame: &ClientMessage| encode_client(frame).expect("serialize client message");
    assert_snapshot!(encode(&hello), @r#"{"type":"hello","protocol_version":1,"token":null,"invitation":"abababababababababababababababab","last_revision":4}"#);
    assert_snapshot!(encode(&command), @r#"{"type":"command","protocol_version":1,"command_id":2,"expected_revision":4,"command":{"type":"reorder","entry":7,"after":null}}"#);
    assert_snapshot!(encode(&ping), @r#"{"type":"ping","protocol_version":1}"#);
    for frame in [hello, command, ping] {
        assert_eq!(
            decode_client(&encode(&frame)).expect("round-trip client message"),
            frame,
            "wire message round-trips"
        );
    }
}

#[test]
fn server_message_snapshots() {
    let welcome = ServerMessage::Welcome {
        protocol_version: VERSION,
        client_id: 3,
        role: WireRole::Guest,
        token: Some(SessionToken::new([0xAB; 16])),
        build: "0.1.0+87 · 15f4519".to_owned(),
    };
    let snapshot = ServerMessage::Snapshot {
        protocol_version: VERSION,
        revision: 4,
        state: PublicState {
            playback: PlaybackView::Idle,
            volume: None,
            pending: Vec::new(),
            singers: Vec::new(),
        },
    };
    let event = ServerMessage::Event {
        protocol_version: VERSION,
        revision: 5,
        events: vec![WireEvent::PendingCleared],
    };
    let accepted = ServerMessage::Accepted {
        protocol_version: VERSION,
        command_id: 2,
        revision: 4,
    };
    let rejected = ServerMessage::Rejected {
        protocol_version: VERSION,
        command_id: 2,
        reason: WireRejection::Stale,
    };
    let pong = ServerMessage::Pong {
        protocol_version: VERSION,
    };
    let error = ServerMessage::Error {
        protocol_version: VERSION,
        code: ErrorCode::InvalidSession,
    };
    let encode = |frame: &ServerMessage| encode_server(frame).expect("serialize server message");
    assert_snapshot!(encode(&welcome), @r#"{"type":"welcome","protocol_version":1,"client_id":3,"role":"guest","token":"abababababababababababababababab","build":"0.1.0+87 · 15f4519"}"#);
    assert_snapshot!(encode(&snapshot), @r#"{"type":"snapshot","protocol_version":1,"revision":4,"state":{"playback":{"type":"idle"},"volume":null,"pending":[],"singers":[]}}"#);
    assert_snapshot!(encode(&event), @r#"{"type":"event","protocol_version":1,"revision":5,"events":[{"type":"pending_cleared"}]}"#);
    assert_snapshot!(encode(&accepted), @r#"{"type":"accepted","protocol_version":1,"command_id":2,"revision":4}"#);
    assert_snapshot!(encode(&rejected), @r#"{"type":"rejected","protocol_version":1,"command_id":2,"reason":"stale"}"#);
    assert_snapshot!(encode(&pong), @r#"{"type":"pong","protocol_version":1}"#);
    assert_snapshot!(encode(&error), @r#"{"type":"error","protocol_version":1,"code":"invalid_session"}"#);
    for frame in [welcome, snapshot, event, accepted, rejected, pong, error] {
        assert_eq!(
            decode_server(&encode(&frame)).expect("round-trip server message"),
            frame,
            "wire message round-trips"
        );
    }
}

#[test]
fn strict_decoder_rejects_wrong_version_and_unknown_fields_at_any_level() {
    for bad in [
        r#"{"type":"hello","protocol_version":2}"#,
        r#"{"type":"hello"}"#,
        r#"{"type":"hello","protocol_version":1,"role":"host"}"#,
        r#"{"type":"hello","protocol_version":1,"token":"not-a-128-bit-token"}"#,
        r#"{"type":"hello","protocol_version":1,"invitation":"not-a-128-bit-token"}"#,
        r#"{"type":"command","protocol_version":1,"command_id":2,"command":{"type":"skip","role":"host"}}"#,
        r#"{"type":"command","protocol_version":1,"command_id":2,"command":{"type":"reorder","entry":2,"index":1}}"#,
        r#"{"type":"command","protocol_version":1,"command_id":2,"command":{"type":"player_event"}}"#,
    ] {
        assert!(
            decode_client(bad).is_err(),
            "invalid message was accepted: {bad}"
        );
    }
    assert_eq!(
        format!("{:?}", SessionToken::new([0xAB; 16])),
        "SessionToken([redacted])",
        "debug output redacts tokens"
    );
}

#[test]
fn oversized_frames_are_rejected_and_invalid_commands_keep_their_id() {
    use crate::{DecodeError, MAX_INBOUND_BYTES};

    let oversized = " ".repeat(MAX_INBOUND_BYTES.saturating_add(1));
    assert_eq!(
        decode_client(&oversized),
        Err(DecodeError::Oversized),
        "an oversized frame is rejected before decoding"
    );
    assert_eq!(
        decode_client(
            r#"{"type":"command","protocol_version":1,"command_id":18,"command":{"type":"skip","role":"host"}}"#
        ),
        Err(DecodeError::Invalid {
            command_id: Some(18)
        }),
        "an invalid command with an identifiable ID can receive a private rejection"
    );
}

#[test]
fn library_rescan_is_a_host_intent_and_worker_result_cannot_be_forged() {
    let raw = r#"{"type":"command","protocol_version":1,"command_id":6,"command":{"type":"rescan_library"}}"#;
    let decoded = decode_client(raw).expect("host rescan is a recognized intent");
    let ClientMessage::Command { command, .. } = decoded else {
        panic!("expected command");
    };
    assert!(
        command.requires_host(),
        "rescan is classified as privileged"
    );
    assert!(
        decode_client(r#"{"type":"command","protocol_version":1,"command_id":7,"command":{"type":"catalog_replaced"}}"#).is_err(),
        "a client cannot submit a report from the library worker"
    );
}

#[test]
fn profile_picture_wire_contract() {
    let frame = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 1,
        expected_revision: None,
        command: Intent::SelectPicture { picture: 2 },
    };
    let encoded = encode_client(&frame).unwrap();
    assert_snapshot!(encoded, @r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"select_picture","picture":2}}"#);
    assert_eq!(decode_client(&encoded).unwrap(), frame);
    assert_eq!(
        karaoke_core::Command::try_from(Intent::SelectPicture { picture: 5 }),
        Err(WireRejection::InvalidCommand)
    );
    assert!(karaoke_core::Command::try_from(Intent::SelectPicture { picture: 0 }).is_ok());
    let event = WireEvent::SingerChanged {
        singer: crate::SingerView {
            client_id: 1,
            name: "Otter".to_owned(),
            picture: Some(2),
            no_phone: false,
        },
    };
    assert_snapshot!(serde_json::to_string(&event).unwrap(), @r#"{"type":"singer_changed","singer":{"client_id":1,"name":"Otter","picture":2}}"#);
}

#[test]
fn streak_frames_are_strict() {
    use crate::{WireStreak, WireStreakKind};
    let frame = ServerMessage::Streak {
        protocol_version: VERSION,
        streak: Some(WireStreak {
            play_token: 9,
            singer_id: 3,
            kind: WireStreakKind::Run,
            number: 3,
            hot: true,
            also_run: None,
            grows_from: Some(2),
        }),
    };
    let text = encode_server(&frame).unwrap();
    assert_snapshot!(text, @r#"{"type":"streak","protocol_version":1,"streak":{"play_token":9,"singer_id":3,"kind":"run","number":3,"hot":true,"grows_from":2}}"#);
    assert_eq!(decode_server(&text).unwrap(), frame);
    assert!(decode_server(&text.replace("\"run\"", "\"combo\"")).is_err());
    assert!(decode_server(&text.replace("\"hot\":true", "\"hot\":true,\"flame\":1")).is_err());
    let none = ServerMessage::Streak {
        protocol_version: VERSION,
        streak: None,
    };
    assert_snapshot!(encode_server(&none).unwrap(), @r#"{"type":"streak","protocol_version":1,"streak":null}"#);
}

#[test]
fn the_streak_counter_switch_is_host_only_and_strict() {
    let command = r#"{"type":"command","protocol_version":1,"command_id":4,"expected_revision":null,"command":{"type":"show_streak_counter","shown":false}}"#;
    let frame = decode_client(command).unwrap();
    assert!(
        matches!(&frame, ClientMessage::Command { command: intent @ Intent::ShowStreakCounter { shown: false }, .. } if intent.requires_host())
    );
    assert!(decode_client(&command.replace("false", "0")).is_err());
    let state = ServerMessage::StreakCounter {
        protocol_version: VERSION,
        shown: true,
    };
    let text = encode_server(&state).unwrap();
    assert_snapshot!(text, @r#"{"type":"streak_counter","protocol_version":1,"shown":true}"#);
    assert_eq!(decode_server(&text).unwrap(), state);
    assert!(decode_server(&text.replace("true", "true,\"flame\":1")).is_err());
}

#[test]
fn hosts_add_singers_without_a_phone_with_checked_names_and_pictures() {
    let intent = Intent::AddSinger {
        name: "Grandma".to_owned(),
        picture: 4,
    };
    assert!(intent.requires_host());
    let frame = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 3,
        expected_revision: None,
        command: intent.clone(),
    };
    let encoded = encode_client(&frame).unwrap();
    assert_snapshot!(encoded, @r#"{"type":"command","protocol_version":1,"command_id":3,"expected_revision":null,"command":{"type":"add_singer","name":"Grandma","picture":4}}"#);
    assert_eq!(decode_client(&encoded).unwrap(), frame);
    assert_eq!(
        karaoke_core::Command::try_from(intent.clone()),
        Err(WireRejection::InvalidCommand),
        "the server allocates the identity, so it is not a core command"
    );
    let (name, picture) = intent.new_singer().unwrap().unwrap();
    assert_eq!(name.as_str(), "Grandma");
    assert_eq!(picture.map(karaoke_core::Picture::get), Some(4));
    for bad in [
        Intent::AddSinger {
            name: " ".to_owned(),
            picture: 0,
        },
        Intent::AddSinger {
            name: "a".repeat(81),
            picture: 0,
        },
        Intent::AddSinger {
            name: "Nai".to_owned(),
            picture: 5,
        },
    ] {
        assert_eq!(bad.new_singer(), Some(Err(WireRejection::InvalidCommand)));
    }
    assert_eq!(Intent::Skip.new_singer(), None);

    let state = karaoke_core::register_phoneless_singer(
        &karaoke_core::State::new(
            std::collections::BTreeSet::new(),
            std::collections::BTreeMap::new(),
        ),
        karaoke_core::ClientId::new(7),
        karaoke_core::DisplayName::new("Grandma".to_owned()),
        None,
    )
    .unwrap();
    let event = WireEvent::from(&state.events[0]);
    assert_snapshot!(serde_json::to_string(&event).unwrap(), @r#"{"type":"singer_changed","singer":{"client_id":7,"name":"Grandma","no_phone":true}}"#);
    let public = PublicState::from(&state.state);
    assert!(public.singers[0].no_phone);
}

#[test]
fn guests_leave_with_a_unit_command() {
    let frame = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 4,
        expected_revision: None,
        command: Intent::LeaveSession,
    };
    let encoded = encode_client(&frame).unwrap();
    assert_snapshot!(encoded, @r#"{"type":"command","protocol_version":1,"command_id":4,"expected_revision":null,"command":{"type":"leave_session"}}"#);
    assert_eq!(decode_client(&encoded).unwrap(), frame);
    assert!(!Intent::LeaveSession.requires_host());
    assert_eq!(
        karaoke_core::Command::try_from(Intent::LeaveSession),
        Ok(karaoke_core::Command::LeaveSession)
    );
    assert!(
        decode_client(r#"{"type":"command","protocol_version":1,"command_id":4,"expected_revision":null,"command":{"type":"leave_session","singer":2}}"#).is_err(),
        "a leave names nobody else"
    );
}
