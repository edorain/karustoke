use std::{io, time::Duration};

use serde_json::{Value, json};

use super::Engine;

/// How long the goodbye stays on the TV before the window closes.
const GOODBYE_FOR: Duration = Duration::from_secs(2);

/// The words the TV draws on its own screens. The server fills them from the host's wording;
/// the defaults are Karustoke's built-in lines.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TvWords {
    /// The idle hint beside the Esc key, and the label of the key that ends the night.
    pub end_session: String,
    /// The exit card's question.
    pub end_question: String,
    /// The line under it. A line break in it starts a second line.
    pub end_note: String,
    /// The key that keeps the night going.
    pub keep_going: String,
    /// The goodbye's headline.
    pub thanks: String,
    /// The line under it.
    pub see_you: String,
}

impl Default for TvWords {
    fn default() -> Self {
        Self {
            end_session: "End session".to_owned(),
            end_question: "End tonight's session?".to_owned(),
            end_note: "Phones show a goodbye and the TV goes\nback to the desktop.".to_owned(),
            keep_going: "Keep going".to_owned(),
            thanks: "Thanks for singing".to_owned(),
            see_you: "See you next time".to_owned(),
        }
    }
}

/// Text from the host, made safe to put between libass tags: braces and backslashes cannot
/// start a tag, and a line break becomes libass's own.
fn ass(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            line.chars()
                .map(|character| match character {
                    '{' => '｛',
                    '}' => '｝',
                    '\\' => '＼',
                    other if other.is_control() => ' ',
                    other => other,
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\\N")
}

/// The idle hint in the top-right corner: the words, then the key, as on a keyboard.
pub(super) fn hint(words: &TvWords) -> String {
    format!(
        "{{\\an6\\pos(1133,110)\\fs22\\bord0\\shad0\\1c&HEED0D9&}}{}\n\
         {{\\an7\\pos(1147,93)\\p1\\bord0\\shad0\\1c&HFFFFFF&\\1a&HDF&}}m 8 0 l 48 0 b 52 0 56 4 56 8 l 56 26 b 56 30 52 34 48 34 l 8 34 b 4 34 0 30 0 26 l 0 8 b 0 4 4 0 8 0\n\
         {{\\an5\\pos(1175,110)\\b1\\fs19\\bord0\\shad0\\1c&HFFFFFF&}}Esc",
        ass(&words.end_session)
    )
}

/// Where a click opens the prompt from the idle hint.
const HINT_AREA: Area = Area::new(990.0, 1215.0, 80.0, 140.0);
/// The two keys on the exit card.
const END_KEY: Area = Area::new(385.0, 625.0, 410.0, 470.0);
const KEEP_KEY: Area = Area::new(655.0, 895.0, 410.0, 470.0);

/// A rectangle in the 1280x720 overlay space.
#[derive(Clone, Copy, Debug)]
struct Area {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

impl Area {
    const fn new(left: f64, right: f64, top: f64, bottom: f64) -> Self {
        Self {
            left,
            right,
            top,
            bottom,
        }
    }

    fn contains(self, x: f64, y: f64) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }
}

/// The exit card: a shade over the screen, a dark panel like the room notices, and one key
/// to end the night (coral) beside one to keep it going. The server's build, when given, sits
/// faintly in the bottom-right corner.
pub(super) fn prompt(stamp: Option<&str>, words: &TvWords) -> String {
    let key = |area: Area, fill: &str, ink: &str, letter: &str, label: &str| {
        let (left, top) = (area.left, area.top);
        let middle = top + 30.0_f64;
        format!(
            "{{\\an7\\pos({left},{top})\\p1\\bord0\\shad0\\1c&H{fill}&}}{}\n\
             {{\\an7\\pos({},{})\\p1\\bord0\\shad0\\1c&H000000&\\1a&HC8&}}{}\n\
             {{\\an5\\pos({},{middle})\\b1\\fs22\\bord0\\shad0\\1c&H{ink}&}}{letter}\n\
             {{\\an4\\pos({},{middle})\\b1\\fs25\\bord0\\shad0\\1c&H{ink}&}}{label}",
            rounded(240, 60, 30),
            left + 20.0_f64,
            middle - 17.0_f64,
            rounded(34, 34, 8),
            left + 37.0_f64,
            left + 66.0_f64,
        )
    };
    format!(
        "{{\\an7\\pos(0,0)\\p1\\bord0\\shad0\\1c&H100A0B&\\1a&H3C&}}m 0 0 l 1280 0 1280 720 0 720\n\
         {{\\an7\\pos(345,230)\\p1\\bord0\\shad0\\1c&H291A1E&}}{}\n\
         {{\\an7\\pos(385,262)\\b1\\fs44\\bord0\\shad0\\1c&HFFFFFF&}}{}\n\
         {{\\an7\\pos(385,322)\\fs24\\bord0\\shad0\\1c&HEED0D9&}}{}\n\
         {}\n{}",
        rounded(590, 270, 28),
        ass(&words.end_question),
        ass(&words.end_note),
        key(END_KEY, "6880FF", "14142A", "Y", &ass(&words.end_session)),
        key(KEEP_KEY, "443138", "FFFFFF", "N", &ass(&words.keep_going)),
    ) + &stamp.map_or_else(String::new, build_stamp)
}

/// A faint line with the server's build, in the bottom-right corner of the 1280x720 overlay.
pub(super) fn build_stamp(stamp: &str) -> String {
    format!("\n{{\\an3\\pos(1250,700)\\fs17\\bord0\\shad0\\1c&HFFFFFF&\\1a&HA0&}}{stamp}")
}

/// The last thing the room sees. Over a song it covers the paused video; over the idle screen
/// the edge glow stays and only the words change.
pub(super) fn goodbye(cover: bool, words: &TvWords) -> String {
    let lines = format!(
        "{{\\an5\\pos(640,335)\\b1\\fs72\\bord0\\shad0\\1c&HFFFFFF&}}{}\n\
         {{\\an5\\pos(640,410)\\fs30\\bord0\\shad0\\1c&HEED0D9&}}{}",
        ass(&words.thanks),
        ass(&words.see_you)
    );
    if cover {
        format!(
            "{{\\an7\\pos(0,0)\\p1\\bord0\\shad0\\1c&H160E10&}}m 0 0 l 1280 0 1280 720 0 720\n{lines}"
        )
    } else {
        lines
    }
}

/// A rounded rectangle drawing with its top-left corner at the origin.
fn rounded(width: u32, height: u32, radius: u32) -> String {
    let (w, h, r) = (width, height, radius.min(width / 2).min(height / 2));
    let (wr, hr) = (w.saturating_sub(r), h.saturating_sub(r));
    // Bezier handles 0.552 of the radius long draw quarter circles.
    let k = r.saturating_mul(552) / 1000;
    let (rk, wrk, hrk) = (
        r.saturating_sub(k),
        wr.saturating_add(k),
        hr.saturating_add(k),
    );
    format!(
        "m {r} 0 l {wr} 0 b {wrk} 0 {w} {rk} {w} {r} l {w} {hr} b {w} {hrk} {wrk} {h} {wr} {h} \
         l {r} {h} b {rk} {h} 0 {hrk} 0 {hr} l 0 {r} b 0 {rk} {rk} 0 {r} 0"
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Input {
    Escape,
    Confirm,
    Cancel,
    Click(f64, f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Message {
    Key(Input),
    Mouse,
    /// The G key: switch the idle glow's width.
    Glow,
}

impl Message {
    pub(super) fn decode(value: &Value) -> Option<Self> {
        let args = value.get("args")?.as_array()?;
        let [message] = args.as_slice() else {
            return None;
        };
        match message.as_str()? {
            "karaoke-exit" => Some(Self::Key(Input::Escape)),
            "karaoke-exit-yes" => Some(Self::Key(Input::Confirm)),
            "karaoke-exit-no" => Some(Self::Key(Input::Cancel)),
            "karaoke-exit-click" => Some(Self::Mouse),
            "karaoke-glow" => Some(Self::Glow),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    None,
    ShowPrompt,
    HidePrompt,
    Exit,
}

/// What the window returns to when the exit card is cancelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Behind {
    Idle,
    Playing,
}

#[derive(Debug)]
pub(super) enum Controls {
    Idle,
    Playing,
    Confirming(Behind),
}

impl Controls {
    pub(super) fn apply(&mut self, input: Input) -> Action {
        match (&*self, input) {
            (Self::Confirming(_), Input::Confirm) => Action::Exit,
            (Self::Confirming(_), Input::Click(x, y)) if END_KEY.contains(x, y) => Action::Exit,
            (Self::Idle, Input::Escape) => {
                *self = Self::Confirming(Behind::Idle);
                Action::ShowPrompt
            }
            (Self::Idle, Input::Click(x, y)) if HINT_AREA.contains(x, y) => {
                *self = Self::Confirming(Behind::Idle);
                Action::ShowPrompt
            }
            (Self::Playing, Input::Escape) => {
                *self = Self::Confirming(Behind::Playing);
                Action::ShowPrompt
            }
            (Self::Confirming(behind), Input::Escape | Input::Cancel) => {
                *self = Self::back(*behind);
                Action::HidePrompt
            }
            (Self::Confirming(behind), Input::Click(x, y)) if KEEP_KEY.contains(x, y) => {
                *self = Self::back(*behind);
                Action::HidePrompt
            }
            (Self::Idle | Self::Playing, Input::Confirm | Input::Cancel | Input::Click(..))
            | (Self::Confirming(_), Input::Click(..)) => Action::None,
        }
    }

    const fn back(behind: Behind) -> Self {
        match behind {
            Behind::Idle => Self::Idle,
            Behind::Playing => Self::Playing,
        }
    }
}

impl Engine {
    pub(super) async fn bind_exit(&mut self) -> io::Result<()> {
        self.bind("ESC", "karaoke-exit").await?;
        match self.window {
            Controls::Idle => {
                self.bind("g", "karaoke-glow").await?;
                self.bind("G", "karaoke-glow").await?;
                self.bind("MBTN_LEFT", "karaoke-exit-click").await
            }
            Controls::Playing | Controls::Confirming(_) => {
                self.bind("y", "karaoke-exit-yes").await?;
                self.bind("Y", "karaoke-exit-yes").await?;
                self.bind("n", "karaoke-exit-no").await?;
                self.bind("N", "karaoke-exit-no").await
            }
        }
    }

    async fn bind(&mut self, key: &str, message: &str) -> io::Result<()> {
        self.exchange(json!([
            "keybind",
            key,
            format!("nonrepeatable script-message {message}")
        ]))
        .await?;
        Ok(())
    }

    pub(super) async fn service_exit(&mut self) -> io::Result<bool> {
        while let Some(message) = self.events.window_input.pop_front() {
            let input = match message {
                Message::Glow => {
                    self.switch_glow().await?;
                    continue;
                }
                Message::Key(input) => input,
                Message::Mouse => {
                    let Some(input) = self.click().await? else {
                        continue;
                    };
                    input
                }
            };
            match self.window.apply(input) {
                Action::None => {}
                Action::Exit => {
                    self.say_goodbye().await?;
                    return Ok(true);
                }
                Action::ShowPrompt => {
                    self.exchange(json!(["keybind", "ENTER", "ignore"])).await?;
                    self.exchange(overlay(&prompt(self.stamp.as_deref(), &self.words)))
                        .await?;
                }
                Action::HidePrompt => match self.window {
                    Controls::Idle => self.draw_exit_hint().await?,
                    Controls::Playing | Controls::Confirming(_) => {
                        self.bind("ENTER", super::SKIP_MESSAGE).await?;
                        self.exchange(json!(["osd-overlay", 43_i32, "none", ""]))
                            .await?;
                    }
                },
            }
        }
        Ok(false)
    }

    async fn click(&mut self) -> io::Result<Option<Input>> {
        let mouse = self.exchange(json!(["get_property", "mouse-pos"])).await?;
        let osd = self
            .exchange(json!(["get_property", "osd-dimensions"]))
            .await?;
        Ok(click_position(&mouse, &osd))
    }

    pub(super) async fn draw_exit_hint(&mut self) -> io::Result<()> {
        self.exchange(overlay(&hint(&self.words))).await?;
        Ok(())
    }

    /// Shows the next glow width on the idle screen. Ignored over a song or the exit card.
    async fn switch_glow(&mut self) -> io::Result<()> {
        if self.showing != super::Showing::Idle || !matches!(self.window, Controls::Idle) {
            return Ok(());
        }
        let Some(drawing) = self.idle_drawing.clone() else {
            return Ok(());
        };
        self.glow = self.glow.next();
        self.present_idle(&drawing).await
    }

    /// Thanks the room for a moment before the window closes.
    async fn say_goodbye(&mut self) -> io::Result<()> {
        let cover = self.showing == super::Showing::Song;
        if cover {
            self.exchange(json!(["set_property", "pause", true]))
                .await?;
        }
        self.exchange(super::qr_command(None)).await?;
        self.exchange(super::notice_command(None)).await?;
        self.exchange(overlay(&goodbye(cover, &self.words))).await?;
        tokio::time::sleep(GOODBYE_FOR).await;
        Ok(())
    }
}

fn click_position(mouse: &Value, osd: &Value) -> Option<Input> {
    let x = mouse.get("x")?.as_f64()?;
    let y = mouse.get("y")?.as_f64()?;
    let width = osd.get("w")?.as_f64()?;
    let height = osd.get("h")?.as_f64()?;
    if width <= 0.0_f64 || height <= 0.0_f64 {
        return None;
    }
    Some(Input::Click(x * 1280.0 / width, y * 720.0 / height))
}

fn overlay(drawing: &str) -> Value {
    json!(["osd-overlay", 43, "ass-events", drawing, 1280, 720, 2])
}

#[cfg(test)]
mod tests {
    use super::{Input, click_position};
    use serde_json::json;

    #[test]
    fn mouse_click_is_scaled_to_the_overlay_resolution() {
        assert_eq!(
            click_position(
                &json!({"x":960_i32,"y":990_i32}),
                &json!({"w":1920_i32,"h":1080_i32})
            ),
            Some(Input::Click(640.0, 660.0))
        );
        assert_eq!(
            click_position(&json!({"x":0_i32,"y":0_i32}), &json!({"w":0_i32,"h":0_i32})),
            None
        );
    }
}
