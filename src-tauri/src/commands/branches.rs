//! Commands for branches, tags and remotes.
//!
//! Checkout runs the `post-checkout` hook, which can be slow, so each
//! mutation takes an optional `op_id` for `cancel_operation`.

use std::path::Path;

use tauri::State;

use super::CommandResult;
use crate::git::Refs;
use crate::state::AppState;

/// Returns all branches, remote branches, tags and remotes.
#[tauri::command]
pub async fn refs(state: State<'_, AppState>, repo: String) -> CommandResult<Refs> {
    Ok(state.git.refs(Path::new(&repo)).await?)
}

/// Returns a value that changes when `HEAD` or any ref moves.
#[tauri::command]
pub async fn ref_fingerprint(state: State<'_, AppState>, repo: String) -> CommandResult<String> {
    Ok(state.git.ref_fingerprint(Path::new(&repo)).await?)
}

/// Checks out a local branch by its short name.
#[tauri::command]
pub async fn checkout_branch(
    state: State<'_, AppState>,
    repo: String,
    name: String,
    op_id: Option<u64>,
) -> CommandResult<()> {
    let op = state.begin_operation(op_id);
    Ok(state
        .ops
        .checkout_branch(Path::new(&repo), &name, &op.cancel)
        .await?)
}

/// Creates a local branch that tracks `remote_ref` and checks it out.
#[tauri::command]
pub async fn checkout_remote_branch(
    state: State<'_, AppState>,
    repo: String,
    remote_ref: String,
    local: String,
    op_id: Option<u64>,
) -> CommandResult<()> {
    let op = state.begin_operation(op_id);
    Ok(state
        .ops
        .checkout_remote_branch(Path::new(&repo), &remote_ref, &local, &op.cancel)
        .await?)
}

/// Checks out a commit with a detached `HEAD`.
#[tauri::command]
pub async fn checkout_detached(
    state: State<'_, AppState>,
    repo: String,
    commit: String,
    op_id: Option<u64>,
) -> CommandResult<()> {
    let op = state.begin_operation(op_id);
    Ok(state
        .ops
        .checkout_detached(Path::new(&repo), &commit, &op.cancel)
        .await?)
}

/// Creates a branch at `start` (a commit hash or a full ref name).
#[tauri::command]
pub async fn create_branch(
    state: State<'_, AppState>,
    repo: String,
    name: String,
    start: String,
    checkout: bool,
    op_id: Option<u64>,
) -> CommandResult<()> {
    let op = state.begin_operation(op_id);
    Ok(state
        .ops
        .create_branch(Path::new(&repo), &name, &start, checkout, &op.cancel)
        .await?)
}

#[tauri::command]
pub async fn rename_branch(
    state: State<'_, AppState>,
    repo: String,
    old: String,
    new: String,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .rename_branch(Path::new(&repo), &old, &new, &op.cancel)
        .await?)
}

/// Deletes a branch. Without `force`, an unmerged branch fails with the
/// error code `notMerged`; the UI must confirm again and pass `force`.
#[tauri::command]
pub async fn delete_branch(
    state: State<'_, AppState>,
    repo: String,
    name: String,
    force: bool,
) -> CommandResult<()> {
    let op = state.begin_operation(None);
    Ok(state
        .ops
        .delete_branch(Path::new(&repo), &name, force, &op.cancel)
        .await?)
}
