//! Sends the record of every Git process to the frontend, for the command log.

use std::fmt;

use tauri::{AppHandle, Emitter};

use crate::git::{CommandObserver, CommandRecord};

/// Name of the Tauri event that carries one [`CommandRecord`].
pub const GIT_COMMAND_EVENT: &str = "git-command";

/// Emits each record as a [`GIT_COMMAND_EVENT`]. Nothing is written to disk.
pub struct EventObserver {
    app: AppHandle,
}

impl EventObserver {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl fmt::Debug for EventObserver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("EventObserver")
    }
}

impl CommandObserver for EventObserver {
    fn record(&self, record: CommandRecord) {
        if let Err(err) = self.app.emit(GIT_COMMAND_EVENT, &record) {
            log::warn!("could not send a command log entry: {err}");
        }
    }
}
