use std::collections::BTreeSet;

use karaoke_core::{LyricPosition, LyricSize, LyricStyle, SongId};
use karaoke_protocol::{Intent, ServerMessage, WireRejection, WireRole};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, ReceiptRequest, Session};

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(64);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
        .unwrap();
    (id, frames)
}

fn send(session: &mut Session, connection: ConnectionId, command_id: u64, command: Intent) {
    session.command(
        connection,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command,
        },
    );
}

fn styles(frames: &mut mpsc::Receiver<ServerMessage>) -> Vec<(LyricSize, LyricPosition)> {
    std::iter::from_fn(|| frames.try_recv().ok())
        .filter_map(|frame| {
            if let ServerMessage::LyricStyle { size, position, .. } = frame {
                Some((size, position))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn only_hosts_see_and_change_the_lyric_style_even_when_idle() {
    let mut session = Session::new(BTreeSet::from([SongId::new("song.mp4".into()).unwrap()]));
    let (sender, tv) = watch::channel(LyricStyle::default());
    session.lyric_style = Some(sender);
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    let (_other, mut other_frames) = join(&mut session, WireRole::Host);
    assert_eq!(
        styles(&mut host_frames),
        [(LyricSize::Medium, LyricPosition::Bottom)],
        "a host tab starts with the saved style"
    );
    assert_eq!(styles(&mut guest_frames), Vec::new());
    styles(&mut other_frames);

    let chosen = Intent::SetLyricStyle {
        size: LyricSize::ExtraLarge,
        position: LyricPosition::Top,
    };
    send(&mut session, guest, 1, chosen.clone());
    assert!(
        std::iter::from_fn(|| guest_frames.try_recv().ok()).any(|frame| matches!(
            frame,
            ServerMessage::Rejected {
                command_id: 1,
                reason: WireRejection::Forbidden,
                ..
            }
        ))
    );
    assert_eq!(*tv.borrow(), LyricStyle::default());

    let revision = session.state.revision();
    send(&mut session, host, 2, chosen);
    assert_eq!(
        *tv.borrow(),
        LyricStyle {
            size: LyricSize::ExtraLarge,
            position: LyricPosition::Top,
        }
    );
    assert_eq!(session.state.revision(), revision);
    for frames in [&mut host_frames, &mut other_frames] {
        assert_eq!(
            styles(frames),
            [(LyricSize::ExtraLarge, LyricPosition::Top)]
        );
    }
    assert_eq!(styles(&mut guest_frames), Vec::new());
}

#[test]
fn without_a_tv_the_lyric_style_is_refused() {
    let mut session = Session::new(BTreeSet::new());
    let (host, mut frames) = join(&mut session, WireRole::Host);
    send(
        &mut session,
        host,
        1,
        Intent::SetLyricStyle {
            size: LyricSize::Small,
            position: LyricPosition::Bottom,
        },
    );
    assert!(
        std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| matches!(
            frame,
            ServerMessage::Rejected {
                command_id: 1,
                reason: WireRejection::InvalidPlaybackState,
                ..
            }
        ))
    );
}
