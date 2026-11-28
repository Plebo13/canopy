//! The Git layer.
//!
//! - Writes (commit, merge, rebase, push, ...) go through the system `git` CLI
//!   via [`GitCli`], so hooks, config, SSH and credential helpers work as usual.
//! - Reads (log, status, diff, graph) may later use `git2` or `gix` for speed.
//!
//! This module must stay free of UI and Tauri concerns.

mod cli;
mod error;

pub use cli::{GitCli, GitOutput};
pub use error::GitError;
