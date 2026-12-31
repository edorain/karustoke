use karaoke_core::{ClientId, PlayToken};
use karaoke_player::FlameClip;
use karaoke_protocol::{WireStreak, WireStreakKind};

use super::{Plan, Singer, StreakShow, scene};

/// The human's `tools/reference.py` drawn for six counters at seven moments each, by
/// `docs/streak-counter/make-scenes.py`.
const REFERENCE: &str = include_str!("tv_streak_scenes.txt");

fn streak(kind: WireStreakKind, number: u32, also: u32, grows: u32, hot: bool) -> WireStreak {
    WireStreak {
        play_token: 1,
        singer_id: 1,
        kind,
        number,
        hot,
        also_run: (also > 0).then_some(also),
        grows_from: (grows > 0).then_some(grows),
    }
}

/// Splits an event into its numbers and the text between them.
fn pieces(event: &str) -> (Vec<String>, Vec<f64>) {
    let (mut text, mut numbers, mut word, mut number) =
        (Vec::new(), Vec::new(), String::new(), String::new());
    for character in event.chars() {
        let continues = character.is_ascii_digit() || (character == '.' && !number.is_empty());
        let starts = character.is_ascii_digit() || (character == '-' && number.is_empty());
        if continues || (starts && number.is_empty()) {
            number.push(character);
            continue;
        }
        if !number.is_empty() {
            if number == "-" {
                word.push('-');
            } else {
                text.push(std::mem::take(&mut word));
                numbers.push(number.parse().unwrap());
            }
            number.clear();
        }
        word.push(character);
    }
    if !number.is_empty() {
        text.push(std::mem::take(&mut word));
        numbers.push(number.parse().unwrap());
    }
    text.push(word);
    (text, numbers)
}

fn clip_name(clip: FlameClip) -> &'static str {
    match clip {
        FlameClip::EnterCampfire => "enter-campfire",
        FlameClip::EnterThird => "enter-third",
        FlameClip::EnterWildfireTick => "enter-wildfire-tick",
        FlameClip::EnterWildfire => "enter-wildfire",
        FlameClip::Campfire => "campfire",
        FlameClip::Wildfire => "wildfire",
    }
}

#[test]
fn the_counter_matches_the_humans_reference_drawing() {
    let blocks: Vec<&str> = REFERENCE
        .split("\n\n")
        .filter(|block| !block.trim().is_empty())
        .collect();
    assert_eq!(blocks.len(), 42, "six counters at seven moments");
    for block in blocks {
        check_case(block);
    }
}

/// Draws one reference case and compares every event, within the reference's rounding.
fn check_case(block: &str) {
    let mut lines = block.lines();
    let header: Vec<&str> = lines.next().unwrap().splitn(9, ' ').collect();
    let [_, kind, number, also, grows, hot, picture, t, name] = header[..] else {
        panic!("bad case line {header:?}");
    };
    let kind = if kind == "run" {
        WireStreakKind::Run
    } else {
        WireStreakKind::Total
    };
    let plan = Plan::new(&streak(
        kind,
        number.parse().unwrap(),
        also.parse().unwrap(),
        grows.parse().unwrap(),
        hot == "1",
    ));
    let singer = Singer {
        name: name.to_owned(),
        picture: Some(picture.parse().unwrap()),
    };
    let (events, flame) = scene(&plan, &singer, t.parse().unwrap());
    let events = events.join("\n");
    let mut expected: Vec<&str> = lines.collect();
    let expected_flame = expected.pop().unwrap();
    let events: Vec<&str> = if events.is_empty() {
        Vec::new()
    } else {
        events.lines().collect()
    };
    assert_eq!(
        events.len(),
        expected.len(),
        "{block}\nevent count, got:\n{}",
        events.join("\n")
    );
    for (got, want) in events.iter().zip(&expected) {
        let (got_text, got_numbers) = pieces(got);
        let (want_text, want_numbers) = pieces(want);
        assert_eq!(got_text, want_text, "{}\n{got}\n{want}", header.join(" "));
        for (a, b) in got_numbers.iter().zip(&want_numbers) {
            assert!(
                (a - b).abs() <= 0.011_f64,
                "{}\n{got}\n{want}",
                header.join(" ")
            );
        }
    }
    assert_eq!(
        flame_line(flame.as_ref()),
        reference_flame(expected_flame),
        "{}",
        header.join(" ")
    );
}

/// A flame frame as the reference prints it, to four places.
fn flame_line(flame: Option<&super::Flame>) -> String {
    flame.map_or_else(
        || "none".to_owned(),
        |flame| {
            format!(
                "{} {} {:.4} {:.4} {:.4} {:.4}",
                clip_name(flame.clip),
                flame.frame,
                flame.x,
                flame.y,
                flame.scale,
                flame.opacity
            )
        },
    )
}

fn reference_flame(line: &str) -> String {
    let flame = line.strip_prefix("flame ").unwrap();
    if flame == "none" {
        return flame.to_owned();
    }
    let parts: Vec<&str> = flame.split(' ').collect();
    let float = |index: usize| parts[index].parse::<f64>().unwrap();
    format!(
        "{} {} {:.4} {:.4} {:.4} {:.4}",
        parts[0],
        parts[1],
        float(2),
        float(3),
        float(4),
        float(5)
    )
}

#[test]
fn each_streak_starts_with_the_flame_the_human_chose() {
    let entry =
        |kind, number, also, grows, hot| Plan::new(&streak(kind, number, also, grows, hot)).entry();
    assert_eq!(
        entry(WireStreakKind::Run, 2, 0, 0, false),
        FlameClip::EnterCampfire,
        "2 in a row"
    );
    assert_eq!(
        entry(WireStreakKind::Run, 3, 0, 2, true),
        FlameClip::EnterThird,
        "3 in a row"
    );
    assert_eq!(
        entry(WireStreakKind::Run, 5, 0, 4, true),
        FlameClip::EnterWildfireTick,
        "5 in a row"
    );
    assert_eq!(
        entry(WireStreakKind::Total, 5, 0, 0, false),
        FlameClip::EnterCampfire,
        "5th song"
    );
    assert_eq!(
        entry(WireStreakKind::Total, 10, 0, 0, true),
        FlameClip::EnterWildfire,
        "10th song"
    );
    assert_eq!(
        entry(WireStreakKind::Total, 15, 3, 0, true),
        FlameClip::EnterWildfire,
        "15th song, 3 in a row"
    );
}

#[test]
fn the_flame_hands_over_to_its_loop_and_the_counter_settles_as_a_badge() {
    let plan = Plan::new(&streak(WireStreakKind::Run, 2, 0, 0, false));
    let singer = Singer {
        name: "Mei".to_owned(),
        picture: None,
    };
    let at = |t: f64| scene(&plan, &singer, t).1.unwrap();
    assert_eq!(
        (at(2.5_f64).clip, at(2.5_f64).frame),
        (FlameClip::EnterCampfire, 62),
        "entry clip"
    );
    assert_eq!(
        (at(2.6_f64).clip, at(2.6_f64).frame),
        (FlameClip::Campfire, 0),
        "loop starts at frame 0"
    );
    let looped = 2.6_f64 + 183.0_f64 / 25.0_f64;
    assert_eq!(at(looped + 0.04_f64).frame, 1, "the loop wraps");
    assert!(
        (at(9.0_f64).scale - 0.5_f64).abs() < 1e-9_f64,
        "a badge once it has shrunk"
    );
    assert_eq!(
        scene(&plan, &singer, 20.0_f64).0,
        scene(&plan, &singer, 200.0_f64).0,
        "the badge's text stays still"
    );
    assert!(
        scene(&plan, &singer, 0.0_f64).0.is_empty(),
        "nothing before it slides in"
    );
}

#[test]
fn a_names_markup_cannot_change_the_counter() {
    let plan = Plan::new(&streak(WireStreakKind::Run, 2, 0, 0, false));
    let singer = Singer {
        name: "{\\fs200}Mei".to_owned(),
        picture: None,
    };
    let events = scene(&plan, &singer, 1.0_f64).0.join("\n");
    assert!(!events.contains("{\\fs200}"), "{events}");
}

#[test]
fn a_show_carries_the_song_it_belongs_to() {
    let show = StreakShow {
        token: PlayToken::new(4),
        singer: ClientId::new(2),
        streak: streak(WireStreakKind::Run, 2, 0, 0, false),
        name: "Mei".to_owned(),
        picture: None,
    };
    assert_eq!(show.clone(), show, "shows compare by value");
}
