//! Commands for fetch, pull, push, clone, init and credential prompts.
//!
//! Network operations take an `op_id`: `cancel_operation(op_id)` stops them,
//! and `git-progress` events with the same `opId` report their progress.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use super::CommandResult;
use crate::git::ops::{FetchTarget, PushMode};
use crate::prompts::UiPrompter;
use crate::repos::{RepoEntry, describe};
use crate::state::AppState;

pub const PROGRESS_EVENT: &str = "git-progress";

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ProgressEvent<'a> {
    op_id: u64,
    line: &'a str,
}

/// Sends each progress line to the UI.
fn progress(app: AppHandle, op_id: u64) -> impl Fn(&str) + Send + Sync {
    move |line| {
        let _ = app.emit(PROGRESS_EVENT, ProgressEvent { op_id, line });
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PushRequest {
    Upstream,
    SetUpstream { remote: String },
    ForceWithLease { expected: String },
}

/// Fetches from `remote`, or from all remotes if it is `null`.
#[tauri::command]
pub async fn fetch(
    app: AppHandle,
    state: State<'_, AppState>,
    repo: String,
    remote: Option<String>,
    op_id: u64,
) -> CommandResult<()> {
    let op = state.begin_operation(Some(op_id));
    let target = remote.map_or(FetchTarget::All, FetchTarget::Remote);
    let progress = progress(app, op_id);
    Ok(state
        .ops
        .fetch(Path::new(&repo), &target, &op.cancel, &progress)
        .await?)
}

#[tauri::command]
pub async fn pull(
    app: AppHandle,
    state: State<'_, AppState>,
    repo: String,
    op_id: u64,
) -> CommandResult<()> {
    let op = state.begin_operation(Some(op_id));
    let progress = progress(app, op_id);
    Ok(state
        .ops
        .pull(Path::new(&repo), &op.cancel, &progress)
        .await?)
}

/// Pushes the current branch. A force push needs a confirmation in the UI.
#[tauri::command]
pub async fn push(
    app: AppHandle,
    state: State<'_, AppState>,
    repo: String,
    mode: PushRequest,
    op_id: u64,
) -> CommandResult<()> {
    let op = state.begin_operation(Some(op_id));
    let mode = match mode {
        PushRequest::Upstream => PushMode::Upstream,
        PushRequest::SetUpstream { remote } => PushMode::SetUpstream { remote },
        PushRequest::ForceWithLease { expected } => PushMode::ForceWithLease { expected },
    };
    let progress = progress(app, op_id);
    Ok(state
        .ops
        .push(Path::new(&repo), &mode, &op.cancel, &progress)
        .await?)
}

/// Clones `url` into `target` and adds the new repository to the list.
#[tauri::command]
pub async fn clone_repository(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    target: String,
    op_id: u64,
) -> CommandResult<RepoEntry> {
    let op = state.begin_operation(Some(op_id));
    let progress = progress(app, op_id);
    let path = state
        .ops
        .clone_repo(&url, &PathBuf::from(target), &op.cancel, &progress)
        .await?;
    add_to_list(&state, &path).await
}

/// Creates a repository in `path` and adds it to the list.
#[tauri::command]
pub async fn init_repository(state: State<'_, AppState>, path: String) -> CommandResult<RepoEntry> {
    let path = state.ops.init_repo(Path::new(&path)).await?;
    add_to_list(&state, &path).await
}

async fn add_to_list(state: &AppState, path: &Path) -> CommandResult<RepoEntry> {
    let toplevel = state.git.toplevel(path).await?;
    state.repos.lock()?.add(&toplevel)?;
    Ok(describe(&state.git, &toplevel).await)
}

/// The answer to a `git-prompt` event; `null` cancels the prompt.
#[tauri::command]
pub fn answer_prompt(prompter: State<'_, Arc<UiPrompter>>, id: u64, answer: Option<String>) {
    prompter.answer(id, answer);
}
