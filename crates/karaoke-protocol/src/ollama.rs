//! The two JSON bodies the optional local title parser exchanges with an
//! Ollama server: a request to split one video title, and the model's answer.

use serde::Deserialize;
use serde_json::json;

const INSTRUCTIONS: &str = "Split a karaoke or music video title into the song's \
artist and the song's own title. Copy both exactly as they are written in the video \
title: do not translate, romanize or correct them. Leave out words about the video, \
such as Karaoke, Lyrics, Official MV, KTV, 伴奏 or 歌词. If the title names no artist, \
answer null for the artist.";

/// The body of one `/api/generate` request that asks `model` to split `title`.
///
/// The answer is held to a JSON schema, the model is asked not to think out
/// loud, and it is unloaded right after so it gives the GPU back.
#[must_use]
pub fn ollama_title_request(model: &str, title: &str) -> String {
    json!({
        "model": model,
        "system": INSTRUCTIONS,
        "prompt": format!("Video title: {title}"),
        "stream": false,
        "think": false,
        "keep_alive": 0_i32,
        "options": { "temperature": 0_i32 },
        "format": {
            "type": "object",
            "properties": {
                "artist": { "type": ["string", "null"] },
                "title": { "type": "string" },
            },
            "required": ["artist", "title"],
        },
    })
    .to_string()
}

#[derive(Deserialize)]
struct Generated {
    response: String,
}

#[derive(Deserialize)]
struct Split {
    artist: Option<String>,
    title: String,
}

/// The artist and title in an `/api/generate` answer, unchecked. None when
/// the body is not the answer the request asked for.
#[must_use]
pub fn ollama_title_answer(body: &[u8]) -> Option<(Option<String>, String)> {
    let generated: Generated = serde_json::from_slice(body).ok()?;
    let split: Split = serde_json::from_str(&generated.response).ok()?;
    Some((split.artist, split.title))
}

#[cfg(test)]
mod tests {
    use super::{ollama_title_answer, ollama_title_request};

    #[test]
    fn a_request_names_the_model_and_the_title_and_frees_the_gpu() {
        let body: serde_json::Value =
            serde_json::from_str(&ollama_title_request("qwen3:8b", "周杰伦 晴天 \"KTV\"")).unwrap();
        assert_eq!(body["model"], "qwen3:8b");
        assert_eq!(
            body["prompt"], "Video title: 周杰伦 晴天 \"KTV\"",
            "quotes survive"
        );
        assert_eq!(body["keep_alive"], 0_i32, "the model is unloaded at once");
        assert_eq!(body["stream"], false);
        assert_eq!(body["format"]["required"][1], "title");
    }

    #[test]
    fn an_answer_gives_the_artist_and_title_or_nothing() {
        let answer = r#"{"model":"qwen3:8b","response":"{\"artist\":\"周杰伦\",\"title\":\"晴天\"}","done":true}"#;
        assert_eq!(
            ollama_title_answer(answer.as_bytes()),
            Some((Some("周杰伦".to_owned()), "晴天".to_owned()))
        );
        let no_artist = br#"{"response":"{\"artist\":null,\"title\":\"Song\"}"}"#;
        assert_eq!(
            ollama_title_answer(no_artist),
            Some((None, "Song".to_owned()))
        );
        assert_eq!(ollama_title_answer(br#"{"response":"not json"}"#), None);
        assert_eq!(ollama_title_answer(b"<html>"), None, "not Ollama");
    }
}
