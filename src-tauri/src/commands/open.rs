//! "Open in": opens the repository or a file in another program.

use std::path::Path;

use tauri::State;

use super::{CommandError, CommandResult};
use crate::open::{self, OpenError, Request, SystemLauncher, Target};
use crate::state::AppState;

/// Opens `repo`, or `path` in it, in the file manager, a terminal, the
/// user's editor or the default program.
///
/// `path` is relative to `repo` (or absolute) and must be inside it.
/// `command` is the user's setting: the editor command for `editor`
/// (required), the terminal command for `terminal` (optional; without it
/// the OS default is used). It is ignored for the other targets.
#[tauri::command]
pub async fn open_in(
    state: State<'_, AppState>,
    repo: String,
    target: Target,
    path: Option<String>,
    command: Option<String>,
) -> CommandResult<()> {
    let observer = state.git.observer();
    let launcher = SystemLauncher::new(state.git.on_host(), observer.clone());
    // Finding a program on the Flatpak host and the OS calls block.
    tokio::task::spawn_blocking(move || {
        let request = Request {
            repo: Path::new(&repo),
            target,
            path: path.as_deref(),
            command: command.as_deref(),
        };
        open::open_in(&launcher, observer.as_ref(), &request)
    })
    .await
    .map_err(|err| CommandError::new(format!("internal error: {err}")))??;
    Ok(())
}

impl From<OpenError> for CommandError {
    fn from(err: OpenError) -> Self {
        log::warn!("open in: {err}");
        Self::new(err.to_string())
    }
}
