use tauri::State;

use super::CommandResult;
use crate::git::GitCli;

/// Returns the installed Git version, for example `git version 2.47.0`.
#[tauri::command]
pub async fn git_version(git: State<'_, GitCli>) -> CommandResult<String> {
    Ok(git.version().await?)
}
