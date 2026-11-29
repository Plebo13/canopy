//! State shared by all Tauri commands.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::git::ops::Ops;
use crate::git::{CancelToken, GitCli, LogStream};
use crate::repos::RepoList;

/// At most this many history streams stay open. Opening one more closes the
/// oldest, so a frontend that forgets to close cannot leak Git processes.
const MAX_LOG_STREAMS: usize = 32;

pub type SharedLog = Arc<tokio::sync::Mutex<LogStream>>;

pub struct AppState {
    /// For reads. Changes to a repository go through `ops`.
    pub git: GitCli,
    /// The command layer: every mutation goes through it.
    pub ops: Ops,
    pub repos: Mutex<RepoList>,
    /// Cancel flag of the folder scan that is running, if any.
    pub scan: Mutex<Option<Arc<AtomicBool>>>,
    /// Open history streams by ID. IDs only grow, so the first is the oldest.
    logs: Mutex<BTreeMap<u64, SharedLog>>,
    next_log_id: AtomicU64,
    /// Cancel tokens of running operations, by an ID that the frontend chose.
    operations: Arc<Mutex<HashMap<u64, CancelToken>>>,
}

/// Removes a running operation from [`AppState`] when it ends.
pub struct OperationGuard {
    id: Option<u64>,
    operations: Arc<Mutex<HashMap<u64, CancelToken>>>,
    pub cancel: CancelToken,
}

impl Drop for OperationGuard {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            let mut ops = self.operations.lock().unwrap_or_else(|e| e.into_inner());
            ops.remove(&id);
        }
    }
}

impl AppState {
    pub fn new(git: GitCli, ops: Ops, repos: RepoList) -> Self {
        Self {
            git,
            ops,
            repos: Mutex::new(repos),
            scan: Mutex::new(None),
            logs: Mutex::new(BTreeMap::new()),
            next_log_id: AtomicU64::new(1),
            operations: Arc::default(),
        }
    }

    /// Registers an operation, so `cancel_operation(id)` can stop it. Without
    /// an ID the operation cannot be cancelled from the UI.
    pub fn begin_operation(&self, id: Option<u64>) -> OperationGuard {
        let cancel = CancelToken::new();
        if let Some(id) = id {
            let mut ops = self.operations.lock().unwrap_or_else(|e| e.into_inner());
            ops.insert(id, cancel.clone());
        }
        OperationGuard {
            id,
            operations: Arc::clone(&self.operations),
            cancel,
        }
    }

    /// Cancels a running operation. Does nothing if it already ended.
    pub fn cancel_operation(&self, id: u64) {
        let ops = self.operations.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cancel) = ops.get(&id) {
            cancel.cancel();
        }
    }

    /// Stores a history stream and returns its ID.
    pub fn insert_log(&self, log: LogStream) -> u64 {
        let id = self.next_log_id.fetch_add(1, Ordering::Relaxed);
        let mut logs = self.logs.lock().unwrap_or_else(|e| e.into_inner());
        while logs.len() >= MAX_LOG_STREAMS {
            logs.pop_first();
        }
        logs.insert(id, Arc::new(tokio::sync::Mutex::new(log)));
        id
    }

    pub fn log(&self, id: u64) -> Option<SharedLog> {
        let logs = self.logs.lock().unwrap_or_else(|e| e.into_inner());
        logs.get(&id).cloned()
    }

    /// Closes a history stream. Its Git process stops.
    pub fn remove_log(&self, id: u64) {
        let mut logs = self.logs.lock().unwrap_or_else(|e| e.into_inner());
        logs.remove(&id);
    }
}
