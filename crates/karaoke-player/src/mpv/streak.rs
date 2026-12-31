//! The singer streak counter in the window (STK08): libass events in OSD overlay 45, the flame
//! traced into a drawing among them, and the Inter fonts its words use.

use std::{io, path::PathBuf};

use serde_json::{Value, json};

/// The counter's OSD overlay slot, after the join QR (42), exit prompt (43) and notices (44).
const COUNTER: i32 = 45;

/// Inter Black, Inter Black Italic and Inter `ExtraBold` Italic (SIL Open Font License), which
/// the counter's words and number use. mpv reads them from `--osd-fonts-dir`.
const FONTS: [(&str, &[u8]); 3] = [
    (
        "Inter-Black.otf",
        include_bytes!("../../assets/streak/Inter-Black.otf"),
    ),
    (
        "Inter-BlackItalic.otf",
        include_bytes!("../../assets/streak/Inter-BlackItalic.otf"),
    ),
    (
        "Inter-ExtraBoldItalic.otf",
        include_bytes!("../../assets/streak/Inter-ExtraBoldItalic.otf"),
    ),
];

/// The command that draws or removes the counter.
pub(super) fn counter_command(drawing: Option<&str>) -> Value {
    drawing.map_or_else(
        || json!(["osd-overlay", COUNTER, "none", ""]),
        |data| {
            json!([
                "osd-overlay",
                COUNTER,
                "ass-events",
                data,
                1280_i32,
                720_i32,
                1_i32
            ])
        },
    )
}

/// Writes the counter's fonts where mpv's `--osd-fonts-dir` reads them, once per machine.
pub(super) fn fonts_dir() -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join("karustoke-osd-fonts");
    std::fs::create_dir_all(&dir)?;
    for (name, bytes) in FONTS {
        let path = dir.join(name);
        let same = std::fs::metadata(&path)
            .is_ok_and(|metadata| Some(metadata.len()) == u64::try_from(bytes.len()).ok());
        if !same {
            let staged = dir.join(format!("{name}.{}", std::process::id()));
            std::fs::write(&staged, bytes)?;
            std::fs::rename(&staged, &path)?;
        }
    }
    Ok(dir)
}
