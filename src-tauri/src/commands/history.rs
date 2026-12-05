use std::path::Path;

use tauri::State;

use super::{CommandError, CommandResult};
use crate::git::{CommitDetails, FileBlob, FileDiff, LogPage, LogScope, RepoPath, TreeListing};
use crate::state::AppState;

/// Largest page the frontend may ask for.
const MAX_PAGE_SIZE: usize = 2000;

/// Starts reading the history of `repo`. Returns a stream ID for `log_next`.
/// Without `scope`, only the history of `HEAD` is read.
#[tauri::command]
pub async fn log_open(
    state: State<'_, AppState>,
    repo: String,
    scope: Option<LogScope>,
) -> CommandResult<u64> {
    let log = state
        .git
        .log(Path::new(&repo), scope.unwrap_or_default())
        .await?;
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

/// Lists one folder level of `commit`. An empty `dir` is the top folder.
/// `dir_bytes` holds the exact bytes of a path that is not valid UTF-8
/// (`TreeEntry::path_bytes`). A folder with more than 50,000 entries gives
/// the first 50,000 and `truncated: true`.
#[tauri::command]
pub async fn tree_list(
    state: State<'_, AppState>,
    repo: String,
    commit: String,
    dir: String,
    dir_bytes: Option<Vec<u8>>,
) -> CommandResult<TreeListing> {
    let dir = RepoPath {
        path: dir,
        path_bytes: dir_bytes,
    };
    Ok(state.git.tree_list(Path::new(&repo), &commit, &dir).await?)
}

/// Reads one file of `commit`. Files over 5 MiB are not loaded.
/// `path_bytes` is as `dir_bytes` in [`tree_list`].
#[tauri::command]
pub async fn file_at(
    state: State<'_, AppState>,
    repo: String,
    commit: String,
    path: String,
    path_bytes: Option<Vec<u8>>,
) -> CommandResult<FileBlob> {
    let path = RepoPath { path, path_bytes };
    Ok(state.git.file_at(Path::new(&repo), &commit, &path).await?)
}
