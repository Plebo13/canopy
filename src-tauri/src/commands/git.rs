use tauri::State;

use super::CommandResult;
use crate::git::GitInfo;
use crate::state::AppState;

/// Returns the installed Git version, its path and whether it is supported.
#[tauri::command]
pub async fn git_info(state: State<'_, AppState>) -> CommandResult<GitInfo> {
    Ok(state.git.info().await?)
}
