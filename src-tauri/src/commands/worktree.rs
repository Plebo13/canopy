//! Commands for the working tree, the index and commits.

use std::path::Path;

use tauri::State;

use super::CommandResult;
use crate::git::ops::PatchAction;
use crate::git::{
    DiffSide, FileDiff, HeadInfo, HunkSelection, RepoPath, Status, untracked_file_diff,
};
use crate::state::AppState;

/// Returns the status of the working tree.
#[tauri::command]
pub async fn status(state: State<'_, AppState>, repo: String) -> CommandResult<Status> {
    Ok(state.git.status(Path::new(&repo)).await?)
}

/// Returns the unstaged or staged diff of one file. `untracked` reads the
/// file itself, because Git has no diff for it.
#[tauri::command]
pub async fn worktree_diff(
    state: State<'_, AppState>,
    repo: String,
    side: DiffSide,
    path: RepoPath,
    old_path: Option<RepoPath>,
    untracked: bool,
) -> CommandResult<FileDiff> {
    let repo = Path::new(&repo);
    if untracked {
        return Ok(untracked_file_diff(repo, &path).await?);
    }
    Ok(state
        .git
        .worktree_diff(repo, side, &path, old_path.as_ref())
        .await?)
}

#[tauri::command]
pub async fn stage_paths(
    state: State<'_, AppState>,
    repo: String,
    paths: Vec<RepoPath>,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .stage_paths(Path::new(&repo), &paths, &op.cancel)
        .await?)
}

#[tauri::command]
pub async fn unstage_paths(
    state: State<'_, AppState>,
    repo: String,
    paths: Vec<RepoPath>,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .unstage_paths(Path::new(&repo), &paths, &op.cancel)
        .await?)
}

/// Discards unstaged changes. The UI must confirm first.
#[tauri::command]
pub async fn discard_paths(
    state: State<'_, AppState>,
    repo: String,
    tracked: Vec<RepoPath>,
    untracked: Vec<RepoPath>,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .discard_paths(Path::new(&repo), &tracked, &untracked, &op.cancel)
        .await?)
}

/// Stages, unstages or discards selected hunks or lines of one file.
#[tauri::command]
pub async fn apply_selection(
    state: State<'_, AppState>,
    repo: String,
    path: RepoPath,
    untracked: bool,
    action: PatchAction,
    selections: Vec<HunkSelection>,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .apply_selection(
            Path::new(&repo),
            &path,
            untracked,
            action,
            &selections,
            &op.cancel,
        )
        .await?)
}

#[tauri::command]
pub async fn head_info(state: State<'_, AppState>, repo: String) -> CommandResult<HeadInfo> {
    Ok(state.git.head_info(Path::new(&repo)).await?)
}

/// Commits the staged changes, or amends `HEAD`. Returns the new hash.
/// Hooks can run long; `cancel_operation(op_id)` stops the commit.
#[tauri::command]
pub async fn commit(
    state: State<'_, AppState>,
    repo: String,
    message: String,
    amend: bool,
    op_id: Option<u64>,
) -> CommandResult<String> {
    let op = state.begin_operation(op_id);
    Ok(state
        .ops
        .commit(Path::new(&repo), &message, amend, &op.cancel)
        .await?)
}

/// Cancels a running operation that was started with an `op_id`.
#[tauri::command]
pub fn cancel_operation(state: State<'_, AppState>, op_id: u64) {
    state.cancel_operation(op_id);
}
