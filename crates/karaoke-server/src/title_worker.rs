//! The optional local title parser: asks an Ollama server on the home network
//! to split video titles the rules could not, one at a time.
//!
//! It runs only when the host set `KARAOKE_OLLAMA_URL`. Each answer is checked
//! by the actor before it shows, and a server that cannot be reached pauses
//! the parser rather than retrying at once.

use std::{io, process::Stdio, sync::Arc, time::Duration};

use karaoke_library::FileMediaStore;
use karaoke_protocol::{ollama_title_answer, ollama_title_request};
use tokio::{
    io::AsyncWriteExt as _,
    process::Command,
    sync::{Notify, mpsc, oneshot, watch},
    task::JoinSet,
};
use tokio_util::sync::CancellationToken;

use crate::actor::{Message, TitleMessage};
use crate::config::OllamaConfig;

/// Time after start before the first title, so startup work goes first.
const FIRST_PAUSE: Duration = Duration::from_mins(1);
/// Time to wait when no title waits or the room is busy.
const IDLE_PAUSE: Duration = Duration::from_mins(10);
/// Time to wait after the server could not be reached or answered badly.
const FAILED_PAUSE: Duration = Duration::from_mins(15);

pub(crate) async fn run(
    ollama: OllamaConfig,
    actor: mpsc::Sender<Message>,
    shutdown: CancellationToken,
    wake: Arc<Notify>,
) {
    info_started(&ollama);
    let mut pause = FIRST_PAUSE;
    loop {
        // A host's Resume or Ask again cuts the wait short.
        tokio::select! {
            () = shutdown.cancelled() => return,
            () = tokio::time::sleep(pause) => {}
            () = wake.notified() => {}
        }
        let (reply, answer) = oneshot::channel();
        if actor
            .send(Message::Titles(TitleMessage::Next(reply)))
            .await
            .is_err()
        {
            return;
        }
        let Ok(Some(ask)) = answer.await else {
            pause = IDLE_PAUSE;
            continue;
        };
        let body = tokio::select! {
            () = shutdown.cancelled() => return,
            body = ask_ollama(&ollama, &ask.title) => body,
        };
        let Some(body) = body else {
            pause = FAILED_PAUSE;
            let retry_at = crate::play_counts::unix_now()
                .map(|now| now.saturating_add(FAILED_PAUSE.as_secs().cast_signed()));
            if actor
                .send(Message::Titles(TitleMessage::Unreachable(retry_at)))
                .await
                .is_err()
            {
                return;
            }
            continue;
        };
        // Time between titles while some wait.
        pause = crate::settings::get().ollama_pace;
        let split = ollama_title_answer(&body);
        if actor
            .send(Message::Titles(TitleMessage::Answered(ask, split)))
            .await
            .is_err()
        {
            return;
        }
    }
}

/// Loads whether the host paused the parser and saves each change.
pub(crate) async fn start_paused(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
) -> (bool, watch::Sender<bool>) {
    let source = store.clone();
    let paused = tokio::task::spawn_blocking(move || source.read_title_parser())
        .await
        .ok()
        .and_then(Result::ok)
        .is_some_and(|bytes| bytes.trim_ascii() == b"paused");
    let (sender, mut saved) = watch::channel(paused);
    let store = store.clone();
    let runtime = tokio::runtime::Handle::current();
    workers.spawn_blocking(move || {
        while runtime.block_on(saved.changed()).is_ok() {
            let state: &[u8] = if *saved.borrow_and_update() {
                b"paused\n"
            } else {
                b"running\n"
            };
            if let Err(error) = store.write_title_parser(state) {
                tracing::warn!(%error, "could not save the title parser's pause");
            }
        }
        Ok(())
    });
    (paused, sender)
}

fn info_started(ollama: &OllamaConfig) {
    tracing::info!(
        url = ollama.url.as_str(),
        model = ollama.model.as_str(),
        "local title parser on"
    );
}

/// The body of a successful `/api/generate` answer, or none after any failure.
pub(crate) async fn ask_ollama(ollama: &OllamaConfig, title: &str) -> Option<Vec<u8>> {
    let output = match send(ollama, title).await {
        Ok(output) => output,
        Err(error) => {
            tracing::warn!(%error, "the local title parser's request failed");
            return None;
        }
    };
    if !output.status.success() {
        tracing::warn!(
            exit_code = ?output.status.code(),
            error = %String::from_utf8_lossy(&output.stderr).trim(),
            "Ollama could not be reached; pausing the local title parser"
        );
        return None;
    }
    let body = output.stdout;
    let split = body.iter().rposition(|byte| *byte == b'\n')?;
    let (body, status) = body.split_at(split);
    if status.get(1..) != Some(b"200".as_slice()) {
        tracing::warn!(
            status = %String::from_utf8_lossy(status).trim(),
            "Ollama refused a title; pausing the local title parser"
        );
        return None;
    }
    Some(body.to_vec())
}

/// Posts one title to Ollama through curl, the body on standard input.
async fn send(ollama: &OllamaConfig, title: &str) -> io::Result<std::process::Output> {
    let url = format!("{}/api/generate", ollama.url);
    let mut child = Command::new("curl")
        .args([
            "--disable",
            "--silent",
            "--show-error",
            "--proto",
            "=http,https",
            "--max-time",
        ])
        // The longest one answer may take, loading the model included.
        .arg(crate::settings::get().ollama_timeout_secs.to_string())
        .args([
            "--max-filesize",
            "1048576",
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "--write-out",
            "\n%{http_code}",
            &url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(ollama_title_request(&ollama.model, title).as_bytes())
            .await?;
    }
    child.wait_with_output().await
}

#[cfg(test)]
mod tests {
    use tokio::{
        io::{AsyncReadExt as _, AsyncWriteExt as _},
        net::TcpListener,
    };

    use super::ask_ollama;
    use crate::config::OllamaConfig;

    /// Answers one request with `status` and `body`, and returns what it was sent.
    async fn serve_once(
        status: &'static str,
        body: &'static str,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let url = format!("http://{}", listener.local_addr().expect("bound"));
        let server = tokio::spawn(async move {
            let (mut stream, _peer) = listener.accept().await.expect("curl connects");
            let mut request = Vec::new();
            let mut buffer = [0_u8; 4096];
            while !String::from_utf8_lossy(&request).contains("\"keep_alive\"") {
                let read = stream.read(&mut buffer).await.expect("reads");
                if read == 0 {
                    break;
                }
                request.extend_from_slice(buffer.get(..read).unwrap_or_default());
            }
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).await.expect("writes");
            String::from_utf8_lossy(&request).into_owned()
        });
        (url, server)
    }

    #[tokio::test]
    async fn a_title_goes_to_ollama_and_its_answer_comes_back() {
        let (url, server) = serve_once("200 OK", r#"{"response":"{}"}"#).await;
        let ollama = OllamaConfig {
            url,
            model: "qwen3:8b".to_owned(),
        };
        let body = ask_ollama(&ollama, "Song").await;
        assert_eq!(body.as_deref(), Some(br#"{"response":"{}"}"#.as_slice()));
        let request = server.await.expect("served");
        assert!(request.starts_with("POST /api/generate "), "{request}");
        assert!(request.contains("\"model\":\"qwen3:8b\""), "{request}");
    }

    #[tokio::test]
    async fn a_refusal_or_no_server_gives_nothing() {
        let (url, server) = serve_once("404 Not Found", "{}").await;
        let ollama = OllamaConfig {
            url,
            model: "missing".to_owned(),
        };
        assert_eq!(ask_ollama(&ollama, "Song").await, None, "a refusal");
        server.await.expect("served");
        let gone = OllamaConfig {
            url: "http://127.0.0.1:9".to_owned(),
            model: "qwen3:8b".to_owned(),
        };
        assert_eq!(ask_ollama(&gone, "Song").await, None, "nothing listening");
    }
}
