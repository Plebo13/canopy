//! Tauri command handlers.
//!
//! Keep handlers thin: parse input, call the Git layer or the repository
//! list, map the result. No Git logic belongs here.

pub mod config;
pub mod git;
pub mod history;
pub mod repos;
pub mod worktree;

use std::sync::PoisonError;

use serde::Serialize;

use crate::git::GitError;
use crate::repos::StoreError;

/// Error type returned to the frontend. Serializes to a readable message.
#[derive(Debug, Serialize)]
pub struct CommandError {
    message: String,
}

impl CommandError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl From<GitError> for CommandError {
    fn from(err: GitError) -> Self {
        log::warn!("{err}");
        Self::new(err.to_string())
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
