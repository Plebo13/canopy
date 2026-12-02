//! Commands for file history, blame and the conflict editor.

use std::path::Path;

use tauri::State;

use super::{CommandError, CommandResult};
use crate::git::ops::{ApplyOutcome, Side};
use crate::git::{Blame, ConflictFile, ConflictSides, FileLogPage, RepoPath, Sequence};
use crate::state::AppState;

/// Largest page the frontend may ask for.
const MAX_PAGE_SIZE: usize = 2000;

/// Starts reading the history of one file. Returns a stream ID.
#[tauri::command]
pub async fn file_log_open(
    state: State<'_, AppState>,
    repo: String,
    path: String,
) -> CommandResult<u64> {
    let log = state.git.file_log(Path::new(&repo), &path).await?;
    Ok(state.file_logs.insert(log))
}

/// Reads the next page of a file history. The stream closes when done.
#[tauri::command]
pub async fn file_log_next(
    state: State<'_, AppState>,
    id: u64,
    count: usize,
) -> CommandResult<FileLogPage> {
    let log = state
        .file_logs
        .get(id)
        .ok_or_else(|| CommandError::new("The file history was closed. Open it again."))?;
    let result = log
        .lock()
        .await
        .next_page(count.clamp(1, MAX_PAGE_SIZE))
        .await;
    if !matches!(result, Ok(FileLogPage { done: false, .. })) {
        state.file_logs.remove(id);
    }
    Ok(result?)
}

#[tauri::command]
pub fn file_log_close(state: State<'_, AppState>, id: u64) {
    state.file_logs.remove(id);
}

/// Blames a file in the working tree, or at `commit`.
#[tauri::command]
pub async fn blame(
    state: State<'_, AppState>,
    repo: String,
    path: String,
    commit: Option<String>,
) -> CommandResult<Blame> {
    Ok(state
        .git
        .blame(Path::new(&repo), &path, commit.as_deref())
        .await?)
}

#[tauri::command]
pub async fn conflict_file(
    state: State<'_, AppState>,
    repo: String,
    path: RepoPath,
) -> CommandResult<ConflictFile> {
    Ok(state.git.conflict_file(Path::new(&repo), &path).await?)
}

/// The branch, change and last commit of each side of a conflicted file.
#[tauri::command]
pub async fn conflict_sides(
    state: State<'_, AppState>,
    repo: String,
    path: RepoPath,
) -> CommandResult<ConflictSides> {
    Ok(state.git.conflict_sides(Path::new(&repo), &path).await?)
}

/// Writes the resolved text; with `mark_resolved` also stages the file.
#[tauri::command]
pub async fn save_resolution(
    state: State<'_, AppState>,
    repo: String,
    path: RepoPath,
    text: String,
    crlf: bool,
    mark_resolved: bool,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .save_resolution(
            Path::new(&repo),
            &path,
            &text,
            crlf,
            mark_resolved,
            &op.cancel,
        )
        .await?)
}

/// Resolves a conflicted file by taking one side completely.
#[tauri::command]
pub async fn resolve_side(
    state: State<'_, AppState>,
    repo: String,
    path: RepoPath,
    side: Side,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .resolve_side(Path::new(&repo), &path, side, &op.cancel)
        .await?)
}

/// Ends a merge, cherry-pick or revert with Git's prepared message.
#[tauri::command]
pub async fn continue_sequence(
    state: State<'_, AppState>,
    repo: String,
    sequence: Sequence,
    op_id: Option<u64>,
) -> CommandResult<()> {
    let op = state.begin_operation(op_id);
    Ok(state
        .ops
        .continue_sequence(Path::new(&repo), sequence, &op.cancel)
        .await?)
}

/// Opens the user's merge tool on one conflicted file and waits until it
/// closes. Fails with code `mergeToolNotConfigured` without `merge.tool`.
#[tauri::command]
pub async fn open_merge_tool(
    state: State<'_, AppState>,
    repo: String,
    path: RepoPath,
    op_id: Option<u64>,
) -> CommandResult<ApplyOutcome> {
    let op = state.begin_operation(op_id);
    Ok(state
        .ops
        .mergetool(Path::new(&repo), &path, &op.cancel)
        .await?)
}
