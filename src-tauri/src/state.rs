//! State shared by all Tauri commands.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::git::ops::Ops;
use crate::git::{CancelToken, FileLogStream, GitCli, LogStream};
use crate::repos::RepoList;

/// At most this many history streams stay open. Opening one more closes the
/// oldest, so a frontend that forgets to close cannot leak Git processes.
const MAX_LOG_STREAMS: usize = 32;

pub type SharedLog = Arc<tokio::sync::Mutex<LogStream>>;
pub type SharedFileLog = Arc<tokio::sync::Mutex<FileLogStream>>;

/// Open streams of one kind by ID. IDs only grow, so the first is the oldest.
pub struct Streams<T> {
    items: Mutex<BTreeMap<u64, Arc<tokio::sync::Mutex<T>>>>,
    next_id: AtomicU64,
}

impl<T> Default for Streams<T> {
    fn default() -> Self {
        Self {
            items: Mutex::new(BTreeMap::new()),
            next_id: AtomicU64::new(1),
        }
    }
}

impl<T> Streams<T> {
    /// Stores a stream and returns its ID. Closes the oldest one when
    /// [`MAX_LOG_STREAMS`] are open.
    pub fn insert(&self, stream: T) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        while items.len() >= MAX_LOG_STREAMS {
            items.pop_first();
        }
        items.insert(id, Arc::new(tokio::sync::Mutex::new(stream)));
        id
    }

    pub fn get(&self, id: u64) -> Option<Arc<tokio::sync::Mutex<T>>> {
        let items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        items.get(&id).cloned()
    }

    /// Closes a stream. Its Git process stops.
    pub fn remove(&self, id: u64) {
        let mut items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        items.remove(&id);
    }
}

pub struct AppState {
    /// For reads. Changes to a repository go through `ops`.
    pub git: GitCli,
    /// The command layer: every mutation goes through it.
    pub ops: Ops,
    pub repos: Mutex<RepoList>,
    /// Cancel flag of the folder scan that is running, if any.
    pub scan: Mutex<Option<Arc<AtomicBool>>>,
    /// Open history streams.
    logs: Streams<LogStream>,
    /// Open file history streams.
    pub file_logs: Streams<FileLogStream>,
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
            logs: Streams::default(),
            file_logs: Streams::default(),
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
        self.logs.insert(log)
    }

    pub fn log(&self, id: u64) -> Option<SharedLog> {
        self.logs.get(id)
    }

    /// Closes a history stream. Its Git process stops.
    pub fn remove_log(&self, id: u64) {
        self.logs.remove(id);
    }
}
