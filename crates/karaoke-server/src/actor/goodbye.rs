//! The goodbye every phone sees when the night ends: how many songs and singers the room had,
//! how long it ran, and what the recipient sang.

use std::time::Duration;

use karaoke_protocol::{ServerMessage, VERSION};

use super::Session;

impl Session {
    /// Sends each connection the night's numbers. Called once, as the server shuts down.
    pub(super) fn say_goodbye(&self, elapsed: Duration) {
        let singers = u32::try_from(self.state.singers().count()).unwrap_or(u32::MAX);
        let minutes = u32::try_from(elapsed.as_secs() / 60).unwrap_or(u32::MAX);
        for connection in self.connections.values() {
            let (songs, your_songs) = self.plays.sung(connection.singer);
            let goodbye = ServerMessage::SessionEnded {
                protocol_version: VERSION,
                songs,
                singers,
                minutes,
                your_songs,
            };
            if connection.outbound.try_send(goodbye).is_err() {
                tracing::debug!("goodbye could not be queued");
            }
        }
    }
}
