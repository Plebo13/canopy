use std::path::Path;

use tauri::State;

use super::CommandResult;
use crate::git::EffectiveConfig;
use crate::state::AppState;

/// Returns the effective Git setup of `repo`: allowed config values with
/// their source files, environment overrides and hooks.
#[tauri::command]
pub async fn effective_config(
    state: State<'_, AppState>,
    repo: String,
) -> CommandResult<EffectiveConfig> {
    Ok(state.git.effective_config(Path::new(&repo)).await?)
}
