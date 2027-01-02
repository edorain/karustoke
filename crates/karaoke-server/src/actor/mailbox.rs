use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::debug;

use super::{JoinRequest, Message, Session};

pub(super) async fn drive(
    receiver: &mut mpsc::Receiver<Message>,
    shutdown: &CancellationToken,
    mut session: Session,
) {
    let started = tokio::time::Instant::now();
    // mpsc::Receiver::recv and cancellation are both cancel safe.
    while let Some(message) = tokio::select! {
        biased;
        () = shutdown.cancelled() => None,
        message = receiver.recv() => message,
    } {
        dispatch(&mut session, message);
    }
    session.say_goodbye(started.elapsed());
    for (_, connection) in session.connections {
        connection.cancelled.cancel();
    }
}

fn inspect(session: &Session, reply: tokio::sync::oneshot::Sender<karaoke_protocol::Diagnostics>) {
    if reply.send(session.diagnostics()).is_err() {
        debug!("diagnostic requester disconnected");
    }
}

fn join(session: &mut Session, request: JoinRequest) {
    let role = session.gated_role(request.role, request.token, request.pin_gated);
    let joined = session.join(role, request.token, request.outbound, request.cancelled);
    if request.response.send(joined).is_err()
        && let Some(connection) = joined
    {
        session.disconnect(connection);
    }
}

pub(super) fn dispatch(session: &mut Session, message: Message) {
    match message {
        Message::Join(request) => join(session, request),
        Message::Command {
            connection,
            request,
        } => session.command(connection, request),
        Message::Disconnect(connection) => session.disconnect(connection),
        Message::Authenticate(token, reply) => session.authenticate(token, reply),
        Message::HostAccess {
            token,
            attempt,
            now,
            reply,
        } => session.answer_host_access(token, attempt, now, reply),
        Message::Inspect(reply) => inspect(session, reply),
        #[cfg(test)]
        Message::LibraryScanned(scan) => session.library_scanned(scan),
        Message::LibraryScannedAt(generation, scan) => {
            if session.accepts_scan(generation) {
                session.library_scanned(scan);
            }
        }
        Message::RenameFinished(result) => session.rename_finished(result),
        Message::DeleteFinished(result) => session.delete_finished(result),
        Message::DownloadFinished(id, result) => match result {
            Ok(song) => session.download_installed(id, song),
            Err(status) => session.download_finished(id, status),
        },
        Message::SearchTitles(titles) => session.search_titles(titles),
        Message::InstrumentalFinished(song, ready) => {
            session.instrumental_finished(song, ready);
        }
        Message::InstrumentalsReconciled(result) => session.instrumentals_reconciled(result),
        Message::InstrumentalsRemoved(songs) => session.instrumentals_removed(&songs),
        Message::LibrarySizes(sizes) => session.library_sizes(sizes),
        Message::PlayerObserved(observation) => session.player_observed(observation),
        Message::StartupAudioLoaded(token, mode) => session.startup_audio_loaded(token, mode),
        Message::AudioFinished(token, mode, success) => {
            session.audio_finished(token, mode, success);
        }
        Message::SeekDuration(token, duration) => session.media_length(token, duration),
        Message::SeekFailed(request) => session.seek_failed(request),
        Message::Loudness(message) => session.loudness_message(message),
        Message::TuningFinished(request, success) => session.tuning_finished(request, success),
        Message::TuningSource(token, source, reply) => session.source_reply(token, source, reply),
        Message::StartupTuningFinished(token, settings) => session.started_tuning(token, settings),
        Message::Subtitles(message) => session.subtitle_message(message),
        Message::LyricsFound(request, result) => session.lyrics_found(&request, result),
        Message::LyricsInstalled(result) => session.lyrics_installed(result),
        Message::BrowseLibrary { query, reply } => session.browse_reply(&query, reply),
        Message::Details(message) => session.details_message(message),
        Message::Titles(message) => session.title_message(message),
    }
}
