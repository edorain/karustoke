use super::{Script, TitleParts, title_parts};

fn parts(artist: Option<&str>, title: &str, script: Script, sure: bool) -> TitleParts {
    TitleParts {
        artist: artist.map(str::to_owned),
        title: title.to_owned(),
        script,
        sure,
    }
}

#[test]
fn dash_titles_split_into_artist_and_title() {
    assert_eq!(
        title_parts("Adele - Someone Like You (Official Music Video)"),
        parts(Some("Adele"), "Someone Like You", Script::Latin, true),
        "noise in brackets is dropped",
    );
    assert_eq!(
        title_parts("Ed Sheeran – Perfect [Official Video]"),
        parts(Some("Ed Sheeran"), "Perfect", Script::Latin, true),
        "an en dash separates too",
    );
}

#[test]
fn chinese_title_brackets_hold_the_song() {
    assert_eq!(
        title_parts("周杰倫 Jay Chou【晴天 Sunny Day】Official MV"),
        parts(Some("周杰倫 Jay Chou"), "晴天 Sunny Day", Script::Han, true),
        "lenticular brackets hold the song when text sits outside",
    );
    assert_eq!(
        title_parts("田馥甄 Hebe《小幸運》MV (電影我的少女時代主題曲)"),
        parts(Some("田馥甄 Hebe"), "小幸運", Script::Han, true),
        "title marks win and theme-song notes are noise",
    );
    assert_eq!(
        title_parts("【純享】周深《大魚》live 我們的歌"),
        parts(Some("周深"), "大魚", Script::Han, true),
        "the text before the title is the artist",
    );
}

#[test]
fn noise_only_parts_are_dropped() {
    assert_eq!(
        title_parts("KTV Version - 林俊傑 JJ Lin 江南 (伴奏)"),
        parts(None, "林俊傑 JJ Lin 江南", Script::Han, false),
        "a KTV label is not an artist, and the rest stays unsure",
    );
}

#[test]
fn featuring_moves_to_the_artist() {
    assert_eq!(
        title_parts("Mark Ronson - Uptown Funk (Official Video) ft. Bruno Mars"),
        parts(
            Some("Mark Ronson feat. Bruno Mars"),
            "Uptown Funk",
            Script::Latin,
            true
        ),
        "an inline featuring credit",
    );
    assert_eq!(
        title_parts("Calvin Harris - This Is What You Came For (feat. Rihanna)"),
        parts(
            Some("Calvin Harris feat. Rihanna"),
            "This Is What You Came For",
            Script::Latin,
            true
        ),
        "a bracketed featuring credit",
    );
}

#[test]
fn plain_titles_stay_whole_and_unsure() {
    assert_eq!(
        title_parts("First"),
        parts(None, "First", Script::Latin, false),
        "no artist to find"
    );
    assert_eq!(
        title_parts("晴天"),
        parts(None, "晴天", Script::Han, false),
        "a bare Chinese title"
    );
    assert_eq!(
        title_parts("Love Story (Taylor's Version)"),
        parts(None, "Love Story (Taylor's Version)", Script::Latin, false),
        "a bracket that is part of the song stays",
    );
}

#[test]
fn ambiguous_separators_are_unsure() {
    let guess = title_parts("Someone Like You cover by Mia | Adele");
    assert!(!guess.sure, "a bar does not say which side is the artist");
    let three = title_parts("Coldplay - Yellow - Live at Glastonbury");
    assert_eq!(
        three.artist.as_deref(),
        Some("Coldplay"),
        "the first part is still the best guess"
    );
    assert!(!three.sure, "three parts are unsure");
}

#[test]
fn scripts_follow_the_song_title() {
    assert_eq!(
        title_parts("新しい歌").script,
        Script::Other,
        "kana mark Japanese"
    );
    assert_eq!(
        title_parts("사랑").script,
        Script::Other,
        "hangul is another script"
    );
    assert_eq!(
        title_parts("Cinta Terlarang").script,
        Script::Latin,
        "Malay reads as Latin"
    );
    assert_eq!(
        title_parts("1999").script,
        Script::Other,
        "digits alone have no script"
    );
}

#[test]
fn unclosed_brackets_and_empty_results_keep_the_title() {
    assert_eq!(
        title_parts("Hello (world").title,
        "Hello (world",
        "an unclosed bracket is text"
    );
    assert_eq!(
        title_parts("(Official Video)").title,
        "(Official Video)",
        "all-noise titles stay whole"
    );
    assert_eq!(
        title_parts(&"長い曲名".repeat(4)).title,
        "長い曲名".repeat(4),
        "long titles are untouched"
    );
}
