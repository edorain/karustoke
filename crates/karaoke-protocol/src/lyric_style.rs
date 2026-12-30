use karaoke_core::{LyricPosition, LyricSize};
use serde::{Deserialize, Serialize};

/// Wire representation of the TV lyric size.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(remote = "LyricSize", rename_all = "snake_case")]
pub enum WireLyricSize {
    /// The original size.
    Small,
    /// Medium size.
    Medium,
    /// The default size.
    Large,
    /// The largest size.
    ExtraLarge,
}

/// Wire representation of the TV lyric position.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(remote = "LyricPosition", rename_all = "snake_case")]
pub enum WireLyricPosition {
    /// Bottom edge.
    Bottom,
    /// Top edge.
    Top,
}

#[cfg(test)]
mod tests {
    use crate::{
        ClientMessage, Intent, ServerMessage, VERSION, decode_client, decode_server, encode_client,
        encode_server,
    };
    use karaoke_core::{Command, LyricPosition, LyricSize};

    #[test]
    fn lyric_style_intent_is_strict_and_host_only() {
        let frame = ClientMessage::Command {
            protocol_version: VERSION,
            command_id: 4,
            expected_revision: None,
            command: Intent::SetLyricStyle {
                size: LyricSize::ExtraLarge,
                position: LyricPosition::Top,
            },
        };
        let json = encode_client(&frame).unwrap();
        insta::assert_snapshot!(json, @r#"{"type":"command","protocol_version":1,"command_id":4,"expected_revision":null,"command":{"type":"set_lyric_style","size":"extra_large","position":"top"}}"#);
        assert_eq!(decode_client(&json).unwrap(), frame);
        assert!(decode_client(&json.replace("extra_large", "huge")).is_err());
        assert!(decode_client(&json.replace(r#","position":"top""#, "")).is_err());
        assert!(decode_client(&json.replace(r#""top""#, r#""top","color":"red""#)).is_err());
        let ClientMessage::Command { command, .. } = frame else {
            panic!("command frame");
        };
        assert!(command.requires_host());
        assert_eq!(Command::try_from(command), Ok(Command::SetLyricStyle));
    }

    #[test]
    fn lyric_style_frame_names_size_and_position() {
        let frame = ServerMessage::LyricStyle {
            protocol_version: VERSION,
            size: LyricSize::Large,
            position: LyricPosition::Bottom,
        };
        let json = encode_server(&frame).unwrap();
        insta::assert_snapshot!(json, @r#"{"type":"lyric_style","protocol_version":1,"size":"large","position":"bottom"}"#);
        assert_eq!(decode_server(&json).unwrap(), frame);
    }
}
