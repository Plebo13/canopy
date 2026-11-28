use tauri::State;

use super::CommandResult;
use crate::state::AppState;

/// Returns the installed Git version, for example `git version 2.47.0`.
#[tauri::command]
pub async fn git_version(state: State<'_, AppState>) -> CommandResult<String> {
    Ok(state.git.version().await?)
}
