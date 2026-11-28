//! State shared by all Tauri commands.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::git::GitCli;
use crate::repos::RepoList;

pub struct AppState {
    pub git: GitCli,
    pub repos: Mutex<RepoList>,
    /// Cancel flag of the folder scan that is running, if any.
    pub scan: Mutex<Option<Arc<AtomicBool>>>,
}

impl AppState {
    pub fn new(git: GitCli, repos: RepoList) -> Self {
        Self {
            git,
            repos: Mutex::new(repos),
            scan: Mutex::new(None),
        }
    }
}
