//! The Git layer.
//!
//! - Writes (commit, merge, rebase, push, ...) go through the system `git` CLI
//!   via [`GitCli`], so hooks, config, SSH and credential helpers work as usual.
//! - Reads (log, status, diff, graph) may later use `git2` or `gix` for speed.
//!
//! This module must stay free of UI and Tauri concerns.

mod cli;
mod diff;
mod error;
mod log;
mod repo;
mod scan;

pub use cli::{GitCli, GitOutput, GitProcess};
pub use diff::{DiffLine, FileDiff, Hunk, LineKind, MAX_DIFF_LINES, PatchParser};
pub use error::GitError;
pub use log::{
    ChangeKind, Commit, CommitDetails, FileChange, LogPage, LogStream, RefKind, RefLabel,
};
pub use repo::Head;
pub use scan::find_repositories;

#[cfg(test)]
pub(crate) mod test_support;
