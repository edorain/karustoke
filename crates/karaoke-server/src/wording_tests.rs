use std::{collections::BTreeSet, fs};

use super::{FILE_NAME, TV_LINES, Wording};

const SAMPLE: &str = r#"
# The host's own words.
[en]
"Welcome to karaoke night" = "Welcome to the living room stage"
"Up next: {name}" = "{name}, you're up next"
"{name} joined" = "{nmae} is here"
"Keep going" = ""
"See you next time" = """
See you next time.
Drive safe!"""

[zh-CN]
"Thanks for singing" = "今晚辛苦啦"

[fr]
"Thanks for singing" = "Merci"
"#;

#[test]
fn the_hosts_line_replaces_the_built_in_one_with_its_slots_filled() {
    let wording = Wording::parse(SAMPLE);
    assert_eq!(
        wording.fill("Welcome to karaoke night", &[]),
        "Welcome to the living room stage",
        "a line with no slots"
    );
    assert_eq!(
        wording.fill("Up next: {name}", &[("name", "Renée")]),
        "Renée, you're up next",
        "a slot moved"
    );
    assert_eq!(
        wording.fill("See you next time", &[]),
        "See you next time.\nDrive safe!",
        "a TOML multi-line string"
    );
    assert_eq!(
        wording.fill("Ready to sing", &[]),
        "Ready to sing",
        "a line the file leaves alone"
    );
}

#[test]
fn a_bad_line_keeps_the_built_in_text_and_says_why() {
    let wording = Wording::parse(SAMPLE);
    assert_eq!(
        wording.fill("{name} joined", &[("name", "Bo")]),
        "Bo joined",
        "a slot the TV does not fill"
    );
    assert_eq!(
        wording.fill("Keep going", &[]),
        "Keep going",
        "an empty line"
    );
    assert_eq!(
        wording.fill("Thanks for singing", &[]),
        "Thanks for singing",
        "the TV reads English only"
    );
    assert_eq!(
        wording.changed(),
        5,
        "four English lines and one Chinese one"
    );
    let problems = wording.problems().join("\n");
    assert!(problems.contains("[fr] was skipped"), "{problems}");
    assert!(
        problems.contains("\"Keep going\" under [en] is empty"),
        "{problems}"
    );
}

#[test]
fn a_file_that_is_not_toml_changes_nothing_and_names_the_line() {
    let wording = Wording::parse("[en]\n\"Ready to sing\" = Let's go\n");
    assert_eq!(wording.changed(), 0, "nothing is read from a broken file");
    assert_eq!(
        wording.fill("Ready to sing", &[]),
        "Ready to sing",
        "the built-in line"
    );
    let [problem] = wording.problems() else {
        panic!("one problem: {:?}", wording.problems());
    };
    assert!(
        problem.starts_with("The file isn't valid TOML"),
        "{problem}"
    );
    assert!(problem.contains("line 2"), "{problem}");
    assert!(!problem.contains('\n'), "one line for the Setup screen");
}

#[test]
fn values_that_are_not_text_are_skipped() {
    let wording = Wording::parse("[en]\n\"Ready to sing\" = 3\nlanguage = \"en\"\n");
    assert_eq!(wording.changed(), 1, "a bare key that is text still counts");
    assert!(
        wording.problems()[0].contains("\"Ready to sing\" under [en] was skipped"),
        "{:?}",
        wording.problems()
    );
    let top = Wording::parse("title = \"mine\"\n");
    assert!(
        top.problems()[0].contains("\"title\" was skipped"),
        "{:?}",
        top.problems()
    );
}

#[test]
fn filling_leaves_unknown_slots_and_stray_braces_as_they_are() {
    let wording = Wording::default();
    assert_eq!(
        wording.fill("{a} and {b} {c", &[("a", "{b}"), ("b", "2")]),
        "{b} and 2 {c",
        "a value is not filled again"
    );
    assert_eq!(wording.fill("{}{x}", &[]), "{}{x}", "nothing to fill");
}

#[test]
fn the_file_lives_in_the_song_library_unless_the_host_names_another() {
    assert_eq!(
        Wording::path(None, Some("/songs")),
        Some(std::path::Path::new("/songs").join(FILE_NAME)),
        "the library's file"
    );
    assert_eq!(
        Wording::path(Some("/config/words.toml"), Some("/songs")),
        Some("/config/words.toml".into()),
        "the host's path"
    );
    assert_eq!(
        Wording::path(Some(" "), Some("/songs")),
        Some(std::path::Path::new("/songs").join(FILE_NAME)),
        "a blank setting is no setting"
    );
    assert_eq!(Wording::path(None, None), None, "no library, no file");
}

#[test]
fn a_missing_file_is_the_normal_case_and_a_present_one_is_read() {
    let folder = tempfile::tempdir().expect("temporary folder");
    let path = folder.path().join(FILE_NAME);
    let missing = Wording::load(Some(path.clone()));
    assert_eq!(missing.changed(), 0, "no lines");
    assert!(missing.problems().is_empty(), "no problems");
    fs::write(&path, SAMPLE).expect("write the sample");
    let read = Wording::load(Some(path.clone()));
    assert_eq!(read.changed(), 5, "the sample's lines");
    assert!(
        read.phone_module().contains(&format!(
            "\"file\":{}",
            serde_json::to_string(&path.display().to_string()).expect("a path as JSON")
        )),
        "the module names the file"
    );
}

#[test]
fn the_phone_module_on_disk_holds_no_lines() {
    assert_eq!(
        Wording::default().phone_module(),
        include_str!("../assets/wording.mjs"),
        "regenerate assets/wording.mjs from Wording::phone_module"
    );
}

#[test]
fn the_tv_words_come_from_the_hosts_english_lines() {
    let words = Wording::parse(SAMPLE).tv_words();
    assert_eq!(
        words.see_you, "See you next time.\nDrive safe!",
        "the host's goodbye"
    );
    assert_eq!(
        words.keep_going, "Keep going",
        "an empty line stays built in"
    );
    assert_eq!(
        Wording::default().tv_words(),
        karaoke_player::TvWords::default(),
        "the server's built-in lines match the player's"
    );
}

#[test]
fn the_tv_lines_are_listed_once() {
    let listed: BTreeSet<&str> = TV_LINES.into_iter().collect();
    assert_eq!(listed.len(), TV_LINES.len(), "no line twice");
}
