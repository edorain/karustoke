use karaoke_core::{Command, PlayToken, TimedLine};

use crate::{
    ClientMessage, Intent, ServerMessage, VERSION, WireLyricLine, decode_client, decode_server,
    encode_client, encode_server,
};

#[test]
fn a_lyric_tap_is_shared_and_generation_bound() {
    let command = Intent::SyncLyricLine {
        play_token: 7,
        track_id: 2,
        line: 4,
        position_ms: 44_450,
    };
    assert!(!command.requires_host(), "guests may tap to sync (D22)");
    assert_eq!(
        Command::try_from(command.clone()),
        Ok(Command::SyncLyrics(PlayToken::new(7))),
        "a tap is checked against the current load"
    );
    let frame = ClientMessage::Command {
        protocol_version: VERSION,
        command_id: 10,
        expected_revision: None,
        command,
    };
    let json = encode_client(&frame).expect("encode tap");
    insta::assert_snapshot!(json, @r#"{"type":"command","protocol_version":1,"command_id":10,"expected_revision":null,"command":{"type":"sync_lyric_line","play_token":7,"track_id":2,"line":4,"position_ms":44450}}"#);
    assert_eq!(decode_client(&json), Ok(frame), "the tap round-trips");
    assert!(
        decode_client(&json.replace("\"line\":4", "\"line\":-4")).is_err(),
        "a negative line is refused"
    );
    assert!(
        decode_client(&json.replace("\"line\":4", "\"line\":4,\"offset_ms\":100")).is_err(),
        "a tap cannot carry its own timing"
    );
}

#[test]
fn lyric_lines_carry_file_times_and_optional_ends() {
    let lines = [
        TimedLine {
            start_ms: 5200,
            end_ms: None,
            text: "歌詞".to_owned(),
        },
        TimedLine {
            start_ms: 9000,
            end_ms: Some(11_000),
            text: String::new(),
        },
    ];
    let frame = ServerMessage::LyricLines {
        protocol_version: VERSION,
        play_token: 7,
        track_id: 2,
        lines: lines.iter().map(WireLyricLine::from).collect(),
    };
    let json = encode_server(&frame).expect("encode lines");
    insta::assert_snapshot!(json, @r#"{"type":"lyric_lines","protocol_version":1,"play_token":7,"track_id":2,"lines":[{"start_ms":5200,"end_ms":null,"text":"歌詞"},{"start_ms":9000,"end_ms":11000,"text":""}]}"#);
    assert_eq!(
        decode_server(&json).ok(),
        Some(frame),
        "the lines round-trip"
    );
}
