//! Shows Git's credential prompts in the UI (the app side of the askpass
//! bridge in `git::askpass`).
//!
//! A prompt goes to the frontend as a `git-prompt` event. The answer comes
//! back through the `answer_prompt` command. The answer is passed on once and
//! never logged or stored.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;

use crate::git::askpass::{Prompt, PromptFuture, Prompter};

pub const PROMPT_EVENT: &str = "git-prompt";
/// The prompt ended without an answer from the UI (cancel or timeout).
pub const PROMPT_CLOSED_EVENT: &str = "git-prompt-closed";

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct PromptEvent<'a> {
    id: u64,
    #[serde(flatten)]
    prompt: &'a Prompt,
}

pub struct UiPrompter {
    app: AppHandle,
    next_id: AtomicU64,
    pending: std::sync::Arc<Mutex<HashMap<u64, oneshot::Sender<Option<String>>>>>,
}

impl fmt::Debug for UiPrompter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UiPrompter")
    }
}

impl UiPrompter {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            next_id: AtomicU64::new(1),
            pending: Default::default(),
        }
    }

    /// Passes the user's answer (`None` for cancel) to the waiting prompt.
    pub fn answer(&self, id: u64, answer: Option<String>) {
        let sender = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        if let Some(sender) = sender {
            let _ = sender.send(answer);
        }
    }
}

/// Removes the prompt and tells the UI to close it, if the prompt ends
/// without an answer.
struct Pending {
    id: u64,
    app: AppHandle,
    pending: std::sync::Arc<Mutex<HashMap<u64, oneshot::Sender<Option<String>>>>>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        let was_open = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id)
            .is_some();
        if was_open {
            let _ = self.app.emit(PROMPT_CLOSED_EVENT, self.id);
        }
    }
}

impl Prompter for UiPrompter {
    fn ask(&self, prompt: Prompt) -> PromptFuture {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, tx);
        if let Err(err) = self.app.emit(
            PROMPT_EVENT,
            PromptEvent {
                id,
                prompt: &prompt,
            },
        ) {
            log::warn!("could not show a Git prompt: {err}");
        }
        let guard = Pending {
            id,
            app: self.app.clone(),
            pending: std::sync::Arc::clone(&self.pending),
        };
        Box::pin(async move {
            let _guard = guard;
            rx.await.ok().flatten()
        })
    }
}
