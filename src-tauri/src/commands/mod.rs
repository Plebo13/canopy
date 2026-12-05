//! Tauri command handlers.
//!
//! Keep handlers thin: parse input, call the Git layer or the repository
//! list, map the result. No Git logic belongs here.

pub mod branches;
pub mod config;
pub mod files;
pub mod git;
pub mod history;
pub mod open;
pub mod operations;
pub mod remote;
pub mod repos;
pub mod worktree;

use std::sync::PoisonError;

use serde::Serialize;

use crate::git::GitError;
use crate::repos::StoreError;

/// Error type returned to the frontend. Serializes to a readable message.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    message: String,
    /// Set for errors the UI handles in a special way, for example
    /// `notMerged`. The UI must not parse `message`.
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<&'static str>,
    /// Number of commits for `notMerged`.
    #[serde(skip_serializing_if = "Option::is_none")]
    commits: Option<u64>,
    /// Number of files for `worktreeDirty`.
    #[serde(skip_serializing_if = "Option::is_none")]
    files: Option<u64>,
}

impl CommandError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: None,
            commits: None,
            files: None,
        }
    }
}

impl From<GitError> for CommandError {
    fn from(err: GitError) -> Self {
        log::warn!("{err}");
        let mut out = Self::new(err.to_string());
        match err {
            GitError::NotMerged { commits, .. } => {
                out.code = Some("notMerged");
                out.commits = Some(commits);
            }
            GitError::WorktreeDirty { files, .. } => {
                out.code = Some("worktreeDirty");
                out.files = Some(files);
            }
            GitError::MergeToolNotConfigured => out.code = Some("mergeToolNotConfigured"),
            GitError::Cancelled => out.code = Some("cancelled"),
            _ => {}
        }
        out
    }
}

impl From<StoreError> for CommandError {
    fn from(err: StoreError) -> Self {
        log::error!("{err}");
        Self::new(err.to_string())
    }
}

impl<T> From<PoisonError<T>> for CommandError {
    fn from(_: PoisonError<T>) -> Self {
        log::error!("application state lock is poisoned");
        Self::new("internal error: application state is unavailable")
    }
}

pub type CommandResult<T> = Result<T, CommandError>;
