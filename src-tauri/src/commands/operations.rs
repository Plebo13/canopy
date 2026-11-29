//! Commands for merge, cherry-pick, revert, reset, stash and worktrees.

use std::path::Path;

use tauri::State;

use super::CommandResult;
use crate::git::ops::{ApplyOutcome, ResetMode, WorktreeBranch};
use crate::git::{ResetPreview, Sequence, StashEntry, Worktree};
use crate::state::AppState;

/// Merges a full ref name or a commit into the current branch.
#[tauri::command]
pub async fn merge(
    state: State<'_, AppState>,
    repo: String,
    refname: String,
    no_ff: bool,
    op_id: Option<u64>,
) -> CommandResult<ApplyOutcome> {
    let op = state.begin_operation(op_id);
    Ok(state
        .ops
        .merge(Path::new(&repo), &refname, no_ff, &op.cancel)
        .await?)
}

#[tauri::command]
pub async fn cherry_pick(
    state: State<'_, AppState>,
    repo: String,
    commit: String,
    op_id: Option<u64>,
) -> CommandResult<ApplyOutcome> {
    let op = state.begin_operation(op_id);
    Ok(state
        .ops
        .cherry_pick(Path::new(&repo), &commit, &op.cancel)
        .await?)
}

#[tauri::command]
pub async fn revert(
    state: State<'_, AppState>,
    repo: String,
    commit: String,
    op_id: Option<u64>,
) -> CommandResult<ApplyOutcome> {
    let op = state.begin_operation(op_id);
    Ok(state
        .ops
        .revert(Path::new(&repo), &commit, &op.cancel)
        .await?)
}

/// Aborts a merge, cherry-pick or revert that stopped on conflicts.
#[tauri::command]
pub async fn abort_sequence(
    state: State<'_, AppState>,
    repo: String,
    sequence: Sequence,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .abort(Path::new(&repo), sequence, &op.cancel)
        .await?)
}

#[tauri::command]
pub async fn reset_preview(
    state: State<'_, AppState>,
    repo: String,
    commit: String,
) -> CommandResult<ResetPreview> {
    Ok(state.git.reset_preview(Path::new(&repo), &commit).await?)
}

/// Resets HEAD to a commit. The UI must confirm, and list what a hard reset loses.
#[tauri::command]
pub async fn reset(
    state: State<'_, AppState>,
    repo: String,
    commit: String,
    mode: ResetMode,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .reset(Path::new(&repo), &commit, mode, &op.cancel)
        .await?)
}

#[tauri::command]
pub async fn stash_list(
    state: State<'_, AppState>,
    repo: String,
) -> CommandResult<Vec<StashEntry>> {
    Ok(state.git.stash_list(Path::new(&repo)).await?)
}

/// Returns false if there was nothing to stash.
#[tauri::command]
pub async fn stash_push(
    state: State<'_, AppState>,
    repo: String,
    message: Option<String>,
    include_untracked: bool,
) -> CommandResult<bool> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .stash_push(
            Path::new(&repo),
            message.as_deref(),
            include_untracked,
            &op.cancel,
        )
        .await?)
}

#[tauri::command]
pub async fn stash_apply(
    state: State<'_, AppState>,
    repo: String,
    index: usize,
    commit: String,
    pop: bool,
) -> CommandResult<ApplyOutcome> {
    let op = state.begin_operation(None);
    let repo = Path::new(&repo);
    Ok(if pop {
        state
            .ops
            .stash_pop(repo, index, &commit, &op.cancel)
            .await?
    } else {
        state
            .ops
            .stash_apply(repo, index, &commit, &op.cancel)
            .await?
    })
}

/// Drops a stash entry. The UI must confirm.
#[tauri::command]
pub async fn stash_drop(
    state: State<'_, AppState>,
    repo: String,
    index: usize,
    commit: String,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .stash_drop(Path::new(&repo), index, &commit, &op.cancel)
        .await?)
}

#[tauri::command]
pub async fn worktrees(state: State<'_, AppState>, repo: String) -> CommandResult<Vec<Worktree>> {
    Ok(state.git.worktrees(Path::new(&repo)).await?)
}

/// Adds a worktree. `branch` is an existing branch; or `new_branch` is
/// created at `start`.
#[tauri::command]
pub async fn add_worktree(
    state: State<'_, AppState>,
    repo: String,
    path: String,
    branch: Option<String>,
    new_branch: Option<String>,
    start: Option<String>,
) -> CommandResult<String> {
    let op = state.begin_operation(None);
    let branch = match (branch, new_branch, start) {
        (Some(name), None, _) => WorktreeBranch::Existing(name),
        (None, Some(name), Some(start)) => WorktreeBranch::New { name, start },
        _ => {
            return Err(super::CommandError::new(
                "Choose an existing branch or a new branch with a start point.",
            ));
        }
    };
    let path = state
        .ops
        .add_worktree(Path::new(&repo), Path::new(&path), &branch, &op.cancel)
        .await?;
    Ok(path.to_string_lossy().into_owned())
}

/// Removes a worktree. Without `force`, a worktree with changes fails with
/// the code `worktreeDirty`.
#[tauri::command]
pub async fn remove_worktree(
    state: State<'_, AppState>,
    repo: String,
    path: String,
    force: bool,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .remove_worktree(Path::new(&repo), Path::new(&path), force, &op.cancel)
        .await?)
}

#[tauri::command]
pub async fn prune_worktrees(state: State<'_, AppState>, repo: String) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .prune_worktrees(Path::new(&repo), &op.cancel)
        .await?)
}
