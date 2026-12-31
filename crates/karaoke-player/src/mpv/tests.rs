use std::{io, time::Duration};

use karaoke_core::PlayToken;

use crate::PlayerEvent;

use super::IpcEvents;

#[test]
fn generation_is_bound_to_the_single_playlist_entry() {
    let token = PlayToken::new(17);
    let mut events = IpcEvents::new(token);
    assert_eq!(
        events
            .decode(br#"{"event":"file-loaded"}"#)
            .expect("valid frame"),
        None,
        "an unbound load is ignored"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"start-file","playlist_entry_id":5}"#)
            .expect("start"),
        None,
        "start establishes the playlist ID"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"file-loaded"}"#)
            .expect("loaded"),
        Some(PlayerEvent::Loaded(token)),
        "the actor sees the generation ready"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"end-file","reason":"eof","playlist_entry_id":4}"#)
            .expect("old end"),
        None,
        "another playlist ID cannot finish this load"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"property-change","name":"playback-time","data":1.25}"#)
            .expect("position"),
        Some(PlayerEvent::Position {
            token,
            elapsed: Duration::from_millis(1250)
        }),
        "positions use elapsed media time"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"end-file","reason":"eof","playlist_entry_id":5}"#)
            .expect("matching end"),
        Some(PlayerEvent::Ended(token)),
        "the bound entry reports its end"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"end-file","reason":"eof","playlist_entry_id":5}"#)
            .expect("duplicate end"),
        None,
        "terminal observations are emitted once"
    );
}

#[test]
fn mpv_reports_decode_and_command_failures_for_the_active_token() {
    let token = PlayToken::new(9);
    let mut events = IpcEvents::new(token);
    let expected = Some(PlayerEvent::Error {
        token,
        kind: io::ErrorKind::InvalidData,
    });
    assert_eq!(
        events
            .decode(br#"{"event":"start-file","playlist_entry_id":1}"#)
            .expect("start"),
        None,
        "load is still in progress"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"end-file","reason":"error","playlist_entry_id":1}"#)
            .expect("decode error"),
        expected,
        "a failing file is reported even before ready"
    );
    let mut command = IpcEvents::new(token);
    assert_eq!(
        command
            .decode(br#"{"request_id":2,"error":"invalid parameter"}"#)
            .expect("command error"),
        expected,
        "an IPC rejection is reported to the worker"
    );
    assert!(
        command.decode(b"not-json").is_err(),
        "invalid IPC framing is detectable"
    );
}

#[test]
fn a_duplicate_ready_observation_is_ignored() {
    let mut events = IpcEvents::new(PlayToken::new(3));
    let start = br#"{"event":"start-file","playlist_entry_id":5}"#;
    let loaded = br#"{"event":"file-loaded"}"#;
    assert!(
        events.decode(start).expect("valid start").is_none(),
        "start only binds a playlist ID"
    );
    assert!(
        events.decode(loaded).expect("valid filed-loaded").is_some(),
        "ready is announced"
    );
    assert!(
        events.decode(loaded).expect("valid duplicate").is_none(),
        "duplicate ready is ignored"
    );
}

#[test]
fn enter_requests_one_skip_for_the_ready_generation() {
    let token = PlayToken::new(21);
    let mut events = IpcEvents::new(token);
    let skip = br#"{"event":"client-message","args":["karaoke-skip"]}"#;
    let start = br#"{"event":"start-file","playlist_entry_id":5}"#;
    let loaded = br#"{"event":"file-loaded"}"#;
    let eof = br#"{"event":"end-file","reason":"eof","playlist_entry_id":5}"#;

    assert_eq!(events.decode(skip).expect("valid message"), None);
    assert_eq!(events.decode(start).expect("valid start"), None);
    assert_eq!(
        events.decode(loaded).expect("valid load"),
        Some(PlayerEvent::Loaded(token))
    );
    assert_eq!(
        events
            .decode(br#"{"event":"client-message","args":["another-action"]}"#)
            .expect("valid message"),
        None
    );
    assert_eq!(
        events.decode(skip).expect("valid shortcut"),
        Some(PlayerEvent::SkipRequested(token))
    );
    assert_eq!(events.decode(skip).expect("duplicate shortcut"), None);
    assert_eq!(events.decode(eof).expect("late EOF"), None);
}

#[test]
#[ignore = "requires mpv and local IPC support"]
fn idle_display_shares_the_song_window_without_a_song_generation() {
    use crate::{MpvOptions, MpvOutput, MpvPlayer, Player};
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let handle = runtime.handle().clone();
    runtime.block_on(async move {
        tokio::task::spawn_blocking(move || {
            let mut player = MpvPlayer::new(
                handle,
                MpvOptions {
                    output: MpvOutput::Headless,
                    ..MpvOptions::default()
                },
            );
            player
                .show_idle("{\\an5\\pos(640,360)}Scan to join")
                .unwrap();
            assert_eq!(player.active_token(), None);
            assert_eq!(player.poll_event(Duration::ZERO).unwrap(), None);
            assert!(player.has_idle_display());
            let window = player.window_process();
            assert!(window.is_some());
            let token = PlayToken::new(1);
            player
                .load_file(std::fs::File::open("/dev/null").unwrap(), token)
                .unwrap();
            assert_eq!(player.active_token(), Some(token));
            assert!(!player.has_idle_display());
            player
                .show_idle("{\\an5\\pos(640,360)}Scan to join")
                .unwrap();
            assert_eq!(player.active_token(), None);
            assert!(player.has_idle_display());
            assert_eq!(player.window_process(), window, "one window throughout");
            player.stop().unwrap();
            assert!(!player.has_idle_display());
            player.close().unwrap();
            assert_eq!(player.window_process(), None);
        })
        .await
        .unwrap();
    });
}

#[test]
fn exit_controls_always_confirm_and_return_to_where_they_were() {
    use super::window::{Action, Controls, Input};
    let mut idle = Controls::Idle;
    assert_eq!(idle.apply(Input::Confirm), Action::None);
    assert_eq!(idle.apply(Input::Escape), Action::ShowPrompt);
    assert_eq!(idle.apply(Input::Escape), Action::HidePrompt);
    assert!(
        matches!(idle, Controls::Idle),
        "cancel returns to the idle screen"
    );
    assert_eq!(idle.apply(Input::Escape), Action::ShowPrompt);
    assert_eq!(idle.apply(Input::Cancel), Action::HidePrompt);
    assert_eq!(idle.apply(Input::Escape), Action::ShowPrompt);
    assert_eq!(idle.apply(Input::Confirm), Action::Exit);
    let mut playing = Controls::Playing;
    assert_eq!(playing.apply(Input::Confirm), Action::None);
    assert_eq!(playing.apply(Input::Escape), Action::ShowPrompt);
    assert_eq!(playing.apply(Input::Escape), Action::HidePrompt);
    assert!(
        matches!(playing, Controls::Playing),
        "cancel returns to the song"
    );
    assert_eq!(playing.apply(Input::Confirm), Action::None);
    assert_eq!(playing.apply(Input::Escape), Action::ShowPrompt);
    assert_eq!(playing.apply(Input::Cancel), Action::HidePrompt);
    assert_eq!(playing.apply(Input::Escape), Action::ShowPrompt);
    assert_eq!(playing.apply(Input::Confirm), Action::Exit);
}

#[test]
fn clicks_open_the_prompt_from_the_idle_hint_and_press_its_keys() {
    use super::window::{Action, Controls, Input};
    let mut idle = Controls::Idle;
    assert_eq!(idle.apply(Input::Click(100.0_f64, 100.0_f64)), Action::None);
    assert_eq!(
        idle.apply(Input::Click(1150.0_f64, 110.0_f64)),
        Action::ShowPrompt
    );
    assert_eq!(idle.apply(Input::Click(100.0_f64, 100.0_f64)), Action::None);
    assert_eq!(
        idle.apply(Input::Click(775.0_f64, 440.0_f64)),
        Action::HidePrompt
    );
    assert_eq!(
        idle.apply(Input::Click(1150.0_f64, 110.0_f64)),
        Action::ShowPrompt
    );
    assert_eq!(idle.apply(Input::Click(505.0_f64, 440.0_f64)), Action::Exit);
    let mut playing = Controls::Playing;
    assert_eq!(
        playing.apply(Input::Click(1150.0_f64, 110.0_f64)),
        Action::None,
        "no hint is drawn over a song"
    );
    assert_eq!(playing.apply(Input::Escape), Action::ShowPrompt);
    assert_eq!(
        playing.apply(Input::Click(505.0_f64, 440.0_f64)),
        Action::Exit
    );
}

#[test]
fn exit_card_shows_both_keys_and_the_goodbye_thanks_the_room() {
    let card = super::window::prompt(None);
    assert!(card.contains("End tonight's session?"));
    assert!(card.contains("End session"));
    assert!(card.contains("Keep going"));
    assert!(super::window::goodbye(true).contains("Thanks for singing"));
    assert!(super::window::goodbye(false).contains("Thanks for singing"));
}

#[test]
fn idle_glow_loops_are_small_mp4_files() {
    use super::glow::GlowWidth;
    for width in [GlowWidth::Thin, GlowWidth::Medium, GlowWidth::Wide] {
        let video = width.video();
        assert_eq!(video.get(4..8), Some(&b"ftyp"[..]), "{width:?} is an MP4");
        assert!(video.len() < 640_000, "{width:?} stays small");
    }
}

#[test]
fn glow_key_cycles_thin_medium_wide_from_medium() {
    use super::glow::GlowWidth;
    assert_eq!(GlowWidth::default(), GlowWidth::Medium);
    assert_eq!(GlowWidth::Medium.next(), GlowWidth::Wide);
    assert_eq!(GlowWidth::Wide.next(), GlowWidth::Thin);
    assert_eq!(GlowWidth::Thin.next(), GlowWidth::Medium);
    assert_eq!(
        super::window::Message::decode(&serde_json::json!({"args": ["karaoke-glow"]})),
        Some(super::window::Message::Glow)
    );
}

#[test]
#[ignore = "requires FFmpeg"]
fn idle_glow_loops_are_29_second_1280x720_h264() {
    use super::glow::{self, GlowWidth};
    use std::os::fd::AsRawFd as _;
    for width in [GlowWidth::Thin, GlowWidth::Medium, GlowWidth::Wide] {
        let file = glow::open(width).unwrap();
        let path = format!("/proc/{}/fd/{}", std::process::id(), file.as_raw_fd());
        let output = std::process::Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=codec_name,width,height:format=duration",
                "-of",
                "default=noprint_wrappers=1",
                &path,
            ])
            .output()
            .unwrap();
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{report}");
        assert!(report.contains("codec_name=h264"), "{report}");
        assert!(report.contains("width=1280"), "{report}");
        assert!(report.contains("height=720"), "{report}");
        assert!(report.contains("duration=29.28"), "{report}");
    }
}

#[test]
#[ignore = "requires mpv and local IPC support"]
fn actual_mpv_exit_bindings_confirm_or_cancel_and_exit_from_idle() {
    use super::{Engine, MpvOptions, MpvOutput, window::Controls};
    use serde_json::json;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let options = MpvOptions {
            output: MpvOutput::Headless,
            ..MpvOptions::default()
        };
        let mut engine = Engine::start(
            &options,
            None,
            PlayToken::new(0),
            (None, karaoke_core::LyricStyle::DEFAULT),
        )
        .await
        .unwrap();
        engine.present_idle("Scan to join").await.unwrap();
        engine.window = Controls::Playing;
        engine.bind_exit().await.unwrap();
        for (key, exit) in [
            ("y", false),
            ("ESC", false),
            ("n", false),
            ("ESC", false),
            ("y", true),
        ] {
            engine.exchange(json!(["keypress", key])).await.unwrap();
            tokio::time::timeout(Duration::from_secs(2), async {
                while engine.events.window_input.is_empty() {
                    engine.poll_event(Duration::from_millis(40)).await.unwrap();
                }
            })
            .await
            .unwrap();
            assert_eq!(engine.service_exit().await.unwrap(), exit);
        }
        engine.window = Controls::Idle;
        engine.bind_exit().await.unwrap();
        for (key, exit) in [("ESC", false), ("y", true)] {
            engine.exchange(json!(["keypress", key])).await.unwrap();
            tokio::time::timeout(Duration::from_secs(2), async {
                while engine.events.window_input.is_empty() {
                    engine.poll_event(Duration::from_millis(40)).await.unwrap();
                }
            })
            .await
            .unwrap();
            assert_eq!(engine.service_exit().await.unwrap(), exit);
        }
        engine.stop().await.unwrap();
    });
}

#[test]
fn room_notices_use_their_own_overlay_slot() {
    use serde_json::json;
    assert_eq!(
        super::notice_command(Some("hello")),
        json!([
            "osd-overlay",
            44_i32,
            "ass-events",
            "hello",
            1280_i32,
            720_i32,
            1_i32
        ]),
        "notice drawn in slot 44 at the shared 1280x720 scale"
    );
    assert_eq!(
        super::notice_command(None),
        json!(["osd-overlay", 44_i32, "none", ""]),
        "removing a notice leaves the QR and exit prompt alone"
    );
}

#[test]
fn lyric_styles_map_to_text_subtitle_scale_and_edge() {
    use super::lyric_style_values;
    use karaoke_core::{LyricPosition, LyricSize, LyricStyle};
    let value = |size, position| lyric_style_values(LyricStyle { size, position });
    assert_eq!(
        value(LyricSize::Small, LyricPosition::Bottom),
        (1.0_f64, "bottom")
    );
    assert_eq!(
        value(LyricSize::Medium, LyricPosition::Top),
        (1.4_f64, "top")
    );
    assert_eq!(
        value(LyricSize::Large, LyricPosition::Bottom),
        (1.75_f64, "bottom")
    );
    assert_eq!(
        value(LyricSize::ExtraLarge, LyricPosition::Top),
        (2.2_f64, "top")
    );
}

#[test]
#[ignore = "requires mpv and local IPC support"]
fn actual_mpv_starts_with_and_changes_the_lyric_style() {
    use super::{MpvOptions, MpvOutput, MpvPlayer};
    use karaoke_core::{LyricPosition, LyricSize, LyricStyle};
    use serde_json::json;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let handle = runtime.handle().clone();
    runtime.block_on(async move {
        tokio::task::spawn_blocking(move || {
            let mut player = MpvPlayer::new(
                handle.clone(),
                MpvOptions {
                    output: MpvOutput::Headless,
                    ..MpvOptions::default()
                },
            );
            player
                .set_lyric_style(LyricStyle {
                    size: LyricSize::ExtraLarge,
                    position: LyricPosition::Top,
                })
                .unwrap();
            player.show_idle("Scan to join").unwrap();
            let read = |player: &mut MpvPlayer, name: &str| {
                let engine = player.engine.as_mut().unwrap();
                handle
                    .block_on(engine.exchange(json!(["get_property", name])))
                    .unwrap()
            };
            assert_eq!(read(&mut player, "sub-scale"), json!(2.2_f64));
            assert_eq!(read(&mut player, "sub-align-y"), json!("top"));
            player.set_lyric_style(LyricStyle::DEFAULT).unwrap();
            assert_eq!(read(&mut player, "sub-scale"), json!(1.4_f64));
            assert_eq!(read(&mut player, "sub-align-y"), json!("bottom"));
            player.close().unwrap();
        })
        .await
        .unwrap();
    });
}

#[test]
#[ignore = "requires mpv and local IPC support"]
fn actual_mpv_loops_the_idle_glow_and_switches_its_width() {
    use super::{Engine, MpvOptions, MpvOutput, Showing, glow::GlowWidth, window::Controls};
    use serde_json::json;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let options = MpvOptions {
            output: MpvOutput::Headless,
            ..MpvOptions::default()
        };
        let mut engine = Engine::start(
            &options,
            None,
            PlayToken::new(0),
            (None, karaoke_core::LyricStyle::DEFAULT),
        )
        .await
        .unwrap();
        engine.present_idle("Scan to join").await.unwrap();
        let looping = engine
            .exchange(json!(["get_property", "loop-file"]))
            .await
            .unwrap();
        assert_eq!(looping, json!("inf"));
        assert!(matches!(engine.window, Controls::Idle));
        engine
            .exchange(json!(["script-message", "karaoke-glow"]))
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while engine.events.window_input.is_empty() {
                engine.poll_event(Duration::from_millis(40)).await.unwrap();
            }
        })
        .await
        .unwrap();
        assert!(!engine.service_exit().await.unwrap());
        assert_eq!(engine.glow, GlowWidth::Wide);
        assert_eq!(engine.showing, Showing::Idle);
        engine.stop().await.unwrap();
    });
}

#[test]
fn the_streak_counter_uses_its_own_overlay_slot() {
    use super::streak::counter_command;
    use serde_json::json;

    assert_eq!(
        counter_command(Some("x")),
        json!([
            "osd-overlay",
            45_i32,
            "ass-events",
            "x",
            1280_i32,
            720_i32,
            1_i32
        ]),
        "the counter sits in slot 45 at the shared 1280x720 scale"
    );
    assert_eq!(
        counter_command(None),
        json!(["osd-overlay", 45_i32, "none", ""]),
        "removed"
    );
}

#[test]
#[ignore = "requires mpv, ffmpeg and local IPC support"]
fn actual_mpv_draws_the_streak_counter_over_a_song() {
    use super::{MpvOptions, MpvOutput, MpvPlayer};
    use crate::{FlameClip, FlameSheet, FlameSize};

    let media = test_clip();
    let mut sheet = FlameSheet::decode(FlameClip::Campfire, FlameSize::Badge).unwrap();
    let flame = sheet.drawing(5).unwrap().to_owned();
    let file = std::fs::File::open(&media).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let handle = runtime.handle().clone();
    runtime.block_on(async move {
        tokio::task::spawn_blocking(move || {
            let mut player = MpvPlayer::new(
                handle,
                MpvOptions {
                    output: MpvOutput::Headless,
                    ..MpvOptions::default()
                },
            );
            player.load_file(file, PlayToken::new(3)).unwrap();
            loop {
                match player.poll_event(Duration::from_millis(100)).unwrap() {
                    Some(PlayerEvent::Loaded(_)) => break,
                    Some(PlayerEvent::Error { kind, .. }) => panic!("{kind:?}"),
                    _ => {}
                }
            }
            let events = format!(
                "{{\\an7\\pos(100,100)\\p1\\1c&H6B7AFF&}}{flame}\n{{\\an7\\pos(10,10)\\fnInter Black}}2"
            );
            player.set_streak(Some(&events)).unwrap();
            player.set_streak(None).unwrap();
            player.close().unwrap();
        })
        .await
        .unwrap();
    });
    std::fs::remove_file(media).unwrap();
}

/// A three-second test pattern with a tone, as an MP4 file in the temporary folder.
fn test_clip() -> std::path::PathBuf {
    let media =
        std::env::temp_dir().join(format!("karustoke-streak-test-{}.mp4", std::process::id()));
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x180:rate=25:duration=3",
        ])
        .args(["-f", "lavfi", "-i", "sine=duration=3", "-shortest"])
        .arg(&media)
        .status()
        .unwrap();
    assert!(made.success(), "test clip");
    media
}

#[test]
fn exit_card_names_the_build_faintly_in_a_corner() {
    let card = super::window::prompt(Some("0.1.0+87 · 15f4519"));
    let stamp = card.lines().last().expect("the stamp is the last line");
    assert!(stamp.contains("\\an3\\pos(1250,700)"), "bottom right");
    assert!(stamp.contains("\\1a&HA0&"), "faint");
    assert!(stamp.ends_with("}0.1.0+87 · 15f4519"));
    assert!(
        !super::window::prompt(None).contains("\\pos(1250,700)"),
        "no build, no stamp"
    );
}

#[test]
fn the_reaction_glow_adds_its_light_at_the_songs_position() {
    use super::reaction::{add_command, level_commands, remove_command};
    use serde_json::json;

    let file = std::fs::File::open("/dev/null").unwrap();
    let add = add_command(&file, 0.4_f64, (1920, 1080), Duration::from_millis(61_500));
    let filter = add[2].as_str().unwrap();
    assert!(
        filter.starts_with("@reaction:lavfi=[movie=/proc/"),
        "{filter}"
    );
    assert!(filter.contains("loop=0"), "the glow loops: {filter}");
    assert!(
        filter.contains("+61.500/TB"),
        "from the song's position: {filter}"
    );
    assert!(
        filter.contains("y='clip((val-16)*0.40,0,255)'"),
        "at strength 0.4: {filter}"
    );
    assert!(
        filter.contains("scale=1920:1080"),
        "at the song's size: {filter}"
    );
    assert!(
        filter.contains("c0_mode=addition:c1_mode=grainmerge:c2_mode=grainmerge"),
        "added in the song's own colours: {filter}"
    );
    assert_eq!(
        level_commands(1.0_f64)[0],
        json!([
            "vf-command",
            "reaction",
            "y",
            "clip((val-16)*1.00,0,255)",
            "lutyuv@level"
        ]),
        "a new strength changes the filter in place"
    );
    assert_eq!(
        remove_command(),
        json!(["vf", "remove", "@reaction"]),
        "removed by label"
    );
}

#[test]
#[ignore = "requires mpv, ffmpeg and local IPC support"]
fn actual_mpv_adds_changes_and_removes_the_reaction_glow() {
    use super::{MpvOptions, MpvOutput, MpvPlayer};
    use crate::Player as _;

    let media = test_clip();
    let file = std::fs::File::open(&media).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let handle = runtime.handle().clone();
    runtime.block_on(async move {
        tokio::task::spawn_blocking(move || {
            let mut player = MpvPlayer::new(
                handle,
                MpvOptions {
                    output: MpvOutput::Headless,
                    ..MpvOptions::default()
                },
            );
            player.load_file(file, PlayToken::new(4)).unwrap();
            loop {
                match player.poll_event(Duration::from_millis(100)).unwrap() {
                    Some(PlayerEvent::Loaded(_)) => break,
                    Some(PlayerEvent::Error { kind, .. }) => panic!("{kind:?}"),
                    _ => {}
                }
            }
            player.play().unwrap();
            for strength in [0.4_f64, 0.7_f64, 1.0_f64, 0.0_f64] {
                player.set_reaction_glow(Some(strength)).unwrap();
                player.poll_event(Duration::from_millis(100)).unwrap();
            }
            player.seek(Duration::from_secs(1)).unwrap();
            player.set_reaction_glow(Some(0.4_f64)).unwrap();
            player.set_reaction_glow(None).unwrap();
            player.set_reaction_glow(None).unwrap();
            player.close().unwrap();
        })
        .await
        .unwrap();
    });
    std::fs::remove_file(media).unwrap();
}
