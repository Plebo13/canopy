use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::State;

use super::{CommandError, CommandResult};
use crate::git::find_repositories;
use crate::repos::{RepoEntry, Session, describe, describe_all};
use crate::state::AppState;

/// How many folder levels below the chosen folder a scan looks at.
const SCAN_MAX_DEPTH: usize = 4;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub found: usize,
    pub added: usize,
}

/// Returns all saved repositories with their current branch.
#[tauri::command]
pub async fn list_repositories(state: State<'_, AppState>) -> CommandResult<Vec<RepoEntry>> {
    let paths = state.repos.lock()?.repositories().to_vec();
    Ok(describe_all(&state.git, paths).await)
}

/// Adds the repository that contains `path` and returns its entry.
#[tauri::command]
pub async fn add_repository(state: State<'_, AppState>, path: String) -> CommandResult<RepoEntry> {
    let toplevel = state.git.toplevel(Path::new(&path)).await?;
    // A new entry for the path: read the hash algorithm again.
    state.git.forget_object_format(&toplevel);
    state.repos.lock()?.add(&toplevel)?;
    Ok(describe(&state.git, &toplevel).await)
}

/// Removes a repository from the list. Never touches the folder on disk.
#[tauri::command]
pub fn remove_repository(state: State<'_, AppState>, path: String) -> CommandResult<()> {
    state.repos.lock()?.remove(Path::new(&path))?;
    state.git.forget_object_format(Path::new(&path));
    Ok(())
}

/// Adds every repository found below `root`. Only one scan runs at a time.
#[tauri::command]
pub async fn scan_for_repositories(
    state: State<'_, AppState>,
    root: String,
) -> CommandResult<ScanSummary> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut running = state.scan.lock()?;
        if running.is_some() {
            return Err(CommandError::new("A folder scan is already running."));
        }
        *running = Some(Arc::clone(&cancel));
    }

    let root = PathBuf::from(root);
    let result = tauri::async_runtime::spawn_blocking(move || {
        find_repositories(&root, SCAN_MAX_DEPTH, &cancel)
    })
    .await;
    *state.scan.lock()? = None;

    let found = result.map_err(|err| CommandError::new(format!("folder scan failed: {err}")))??;
    let added = state.repos.lock()?.add_many(&found)?;
    Ok(ScanSummary {
        found: found.len(),
        added,
    })
}

/// Asks the running folder scan, if any, to stop.
#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>) -> CommandResult<()> {
    if let Some(cancel) = state.scan.lock()?.as_ref() {
        cancel.store(true, Ordering::Relaxed);
    }
    Ok(())
}

/// Returns the open tabs from the last run.
#[tauri::command]
pub fn get_session(state: State<'_, AppState>) -> CommandResult<Session> {
    Ok(state.repos.lock()?.session().clone())
}

/// Saves the open tabs and the active tab.
#[tauri::command]
pub fn set_session(state: State<'_, AppState>, session: Session) -> CommandResult<()> {
    state.repos.lock()?.set_session(session)?;
    Ok(())
}
