//! The reaction glow over a song (REA04): a video filter that adds the baked glow loop's light
//! onto the song at a strength the player worker sets, added on the first cheer and removed
//! when the room has been quiet for a while.

use std::{fs::File, os::fd::AsRawFd as _, time::Duration};

use serde_json::{Value, json};

/// The filter's label in mpv's video filter chain.
const LABEL: &str = "reaction";
/// The filter inside the graph that sets the glow's strength.
const LEVEL: &str = "lutyuv@level";

/// The glow loop kept open while the filter reads it, and the strength last set.
#[derive(Debug)]
pub(super) struct ReactionGlow {
    /// Kept open for as long as mpv reads it through this process's descriptor table.
    pub(super) _file: File,
    pub(super) strength: f64,
}

/// The lutyuv expressions for one strength: the glow's light scaled, on a black of zero and a
/// neutral chroma, so the blend adds it to the song's brightness and shifts its colour.
fn levels(strength: f64) -> [(&'static str, String); 3] {
    [
        ("y", format!("clip((val-16)*{strength:.2},0,255)")),
        ("u", format!("128+(val-128)*{strength:.2}")),
        ("v", format!("128+(val-128)*{strength:.2}")),
    ]
}

/// The command that adds the filter for a song of `size` playing at `position`. The glow's
/// timestamps start at the song's position, so the blend does not race through the loop to
/// catch up with a song that is minutes in.
pub(super) fn add_command(
    file: &File,
    strength: f64,
    (width, height): (u64, u64),
    position: Duration,
) -> Value {
    let path = format!("/proc/{}/fd/{}", std::process::id(), file.as_raw_fd());
    let [(_, y), (_, u), (_, v)] = levels(strength);
    let graph = format!(
        "movie={path}:loop=0,setpts=N/FRAME_RATE/TB+{:.3}/TB,{LEVEL}=y='{y}':u='{u}':v='{v}',\
         scale={width}:{height},format=yuv420p[glow];[in]format=yuv420p[song];\
         [song][glow]blend=c0_mode=addition:c1_mode=grainmerge:c2_mode=grainmerge",
        position.as_secs_f64()
    );
    json!(["vf", "add", format!("@{LABEL}:lavfi=[{graph}]")])
}

/// The commands that change the strength of the filter in place.
pub(super) fn level_commands(strength: f64) -> Vec<Value> {
    levels(strength)
        .into_iter()
        .map(|(plane, expression)| json!(["vf-command", LABEL, plane, expression, LEVEL]))
        .collect()
}

/// The command that removes the filter.
pub(super) fn remove_command() -> Value {
    json!(["vf", "remove", format!("@{LABEL}")])
}
