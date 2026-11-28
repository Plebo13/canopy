//! Tauri command handlers.
//!
//! Keep handlers thin: parse input, call the Git layer, map the result.
//! No Git logic belongs here.

pub mod git;

use serde::Serialize;

use crate::git::GitError;

/// Error type returned to the frontend. Serializes to a readable message.
#[derive(Debug, Serialize)]
pub struct CommandError {
    message: String,
}

impl From<GitError> for CommandError {
    fn from(err: GitError) -> Self {
        log::warn!("{err}");
        Self {
            message: err.to_string(),
        }
    }
}

pub type CommandResult<T> = Result<T, CommandError>;
