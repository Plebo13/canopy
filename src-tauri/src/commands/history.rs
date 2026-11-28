use std::path::Path;

use tauri::State;

use super::{CommandError, CommandResult};
use crate::git::{CommitDetails, FileDiff, LogPage};
use crate::state::AppState;

/// Largest page the frontend may ask for.
const MAX_PAGE_SIZE: usize = 2000;

/// Starts reading the history of `repo`. Returns a stream ID for `log_next`.
#[tauri::command]
pub async fn log_open(state: State<'_, AppState>, repo: String) -> CommandResult<u64> {
    let log = state.git.log(Path::new(&repo)).await?;
    Ok(state.insert_log(log))
}

/// Reads the next page of a history stream. The stream closes when done.
#[tauri::command]
pub async fn log_next(state: State<'_, AppState>, id: u64, count: usize) -> CommandResult<LogPage> {
    let log = state
        .log(id)
        .ok_or_else(|| CommandError::new("The history was closed. Reload it."))?;
    let result = log
        .lock()
        .await
        .next_page(count.clamp(1, MAX_PAGE_SIZE))
        .await;
    if !matches!(result, Ok(LogPage { done: false, .. })) {
        state.remove_log(id);
    }
    Ok(result?)
}

/// Closes a history stream, for example when its tab closes.
#[tauri::command]
pub fn log_close(state: State<'_, AppState>, id: u64) {
    state.remove_log(id);
}

/// Returns the full hash of `HEAD`, or `null` for a repository without commits.
#[tauri::command]
pub async fn head_commit(
    state: State<'_, AppState>,
    repo: String,
) -> CommandResult<Option<String>> {
    Ok(state.git.head_commit(Path::new(&repo)).await?)
}

/// Returns the message and changed files of one commit.
#[tauri::command]
pub async fn commit_details(
    state: State<'_, AppState>,
    repo: String,
    hash: String,
) -> CommandResult<CommitDetails> {
    Ok(state.git.commit_details(Path::new(&repo), &hash).await?)
}

/// Returns the diff of one file in a commit, against `parent` (`null` for a
/// root commit). `old_path` is set for renames and copies.
#[tauri::command]
pub async fn commit_file_diff(
    state: State<'_, AppState>,
    repo: String,
    commit: String,
    parent: Option<String>,
    path: String,
    old_path: Option<String>,
) -> CommandResult<FileDiff> {
    Ok(state
        .git
        .commit_file_diff(
            Path::new(&repo),
            &commit,
            parent.as_deref(),
            &path,
            old_path.as_deref(),
        )
        .await?)
}
