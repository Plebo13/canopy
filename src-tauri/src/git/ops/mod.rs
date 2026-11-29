//! The command layer: the only way to change a repository.
//!
//! Every mutation runs through [`Ops::mutate`]. It
//!
//! - runs mutations on the same repository one after the other,
//! - records `HEAD` and the refs before and after the change in a [`Journal`],
//!   so an operation-log undo can be added later,
//! - marks the Git commands as mutations in the command log,
//! - stops the operation when its [`CancelToken`] is cancelled.
//!
//! Add each new operation as a function in a file of this module, built on
//! `mutate`. Do not change a repository through [`GitCli`] anywhere else.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Debug;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::askpass::Askpass;
use super::{CancelToken, CommandObserver, CommandRecord, GitCli, GitError};

mod branches;
mod conflicts;
mod history;
mod remote;
mod stash;
mod worktree;
mod worktrees;

pub use conflicts::Side;
pub use history::{ApplyOutcome, ResetMode};
pub use remote::{FetchTarget, Progress, PushMode};
pub use worktree::PatchAction;
pub use worktrees::WorktreeBranch;

/// Stores journal entries. Implementations must not fail the operation:
/// errors are only logged, because the change already happened.
pub trait Journal: Send + Sync + Debug {
    fn append(&self, entry: &JournalEntry) -> std::io::Result<()>;
}

/// One mutation, as the journal records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    /// Milliseconds since the Unix epoch when the operation started.
    pub time_ms: u64,
    pub repo: PathBuf,
    /// Name of the operation, for example `create-branch`.
    pub operation: String,
    /// The Git commands of the operation (arguments after `git`, masked).
    pub commands: Vec<Vec<String>>,
    pub head_before: HeadState,
    pub head_after: HeadState,
    /// Refs that were created, moved or deleted.
    pub ref_changes: Vec<RefChange>,
    pub result: OpResult,
}

/// Where `HEAD` was.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadState {
    /// The branch `HEAD` points to, for example `refs/heads/main`.
    /// `None` when `HEAD` is detached.
    pub symbolic: Option<String>,
    /// The commit of `HEAD`. `None` before the first commit.
    pub oid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefChange {
    /// Full ref name, for example `refs/heads/feature`.
    pub name: String,
    /// `None` if the ref was created.
    pub before: Option<String>,
    /// `None` if the ref was deleted.
    pub after: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OpResult {
    Ok,
    Failed { message: String },
    Cancelled,
}

/// The refs that the journal tracks.
const TRACKED_REFS: [&str; 4] = ["refs/heads", "refs/remotes", "refs/tags", "refs/stash"];

/// Runs mutations. One instance is shared by the whole app.
#[derive(Debug)]
pub struct Ops {
    git: GitCli,
    journal: Arc<dyn Journal>,
    /// Lets network operations ask for credentials. `None` in most tests.
    askpass: Option<Askpass>,
    /// One lock per repository, so mutations on it run one after the other.
    locks: Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>,
}

impl Ops {
    pub fn new(git: GitCli, journal: Arc<dyn Journal>) -> Self {
        Self {
            git,
            journal,
            askpass: None,
            locks: Mutex::default(),
        }
    }

    /// Returns a copy that shows Git's credential prompts through `askpass`.
    pub fn with_askpass(mut self, askpass: Askpass) -> Self {
        self.askpass = Some(askpass);
        self
    }

    /// Runs `change` as one journaled mutation of `repo`.
    ///
    /// `change` gets a [`GitCli`] whose commands are marked as mutations.
    /// If `cancel` fires, `change` is dropped, which kills its Git process,
    /// and the result is [`GitError::Cancelled`]. The journal entry is written
    /// in every case once the "before" state was read, also on failure and
    /// cancel, because a part of the change may have happened.
    pub async fn mutate<T, F, Fut>(
        &self,
        repo: &Path,
        operation: &str,
        cancel: &CancelToken,
        change: F,
    ) -> Result<T, GitError>
    where
        F: FnOnce(GitCli) -> Fut,
        Fut: Future<Output = Result<T, GitError>>,
    {
        let lock = self.lock_for(repo);
        let _guard = tokio::select! {
            guard = lock.lock() => guard,
            () = cancel.cancelled() => return Err(GitError::Cancelled),
        };
        if cancel.is_cancelled() {
            return Err(GitError::Cancelled);
        }

        let time_ms = now_ms();
        let before = snapshot(&self.git, repo).await?;

        let collector = Arc::new(Collector::new(self.git.observer()));
        let git = self.git.for_mutation(collector.clone());
        let result = tokio::select! {
            biased;
            () = cancel.cancelled() => Err(GitError::Cancelled),
            result = change(git) => result,
        };

        // Read the "after" state even after a failure: a part may have happened.
        let after = match snapshot(&self.git, repo).await {
            Ok(after) => after,
            Err(err) => {
                log::error!("could not read refs after {operation}: {err}");
                before.clone()
            }
        };
        let entry = JournalEntry {
            time_ms,
            repo: repo.to_owned(),
            operation: operation.to_owned(),
            commands: collector.take(),
            head_before: before.head.clone(),
            head_after: after.head.clone(),
            ref_changes: diff_refs(&before.refs, &after.refs),
            result: match &result {
                Ok(_) => OpResult::Ok,
                Err(GitError::Cancelled) => OpResult::Cancelled,
                Err(err) => OpResult::Failed {
                    message: err.to_string(),
                },
            },
        };
        if let Err(err) = self.journal.append(&entry) {
            log::error!("could not write the journal for {}: {err}", repo.display());
        }
        result
    }

    fn lock_for(&self, repo: &Path) -> Arc<tokio::sync::Mutex<()>> {
        let mut locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(locks.entry(repo.to_owned()).or_default())
    }
}

/// `HEAD` and the tracked refs at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct RefSnapshot {
    pub head: HeadState,
    /// Ref name to object ID.
    pub refs: BTreeMap<String, String>,
}

/// Reads `HEAD` and all refs under [`TRACKED_REFS`].
pub async fn snapshot(git: &GitCli, repo: &Path) -> Result<RefSnapshot, GitError> {
    let symbolic = match git
        .run(Some(repo), ["symbolic-ref", "--quiet", "HEAD"])
        .await
    {
        Ok(out) => Some(out.stdout_string()?.trim().to_owned()),
        // Exit code 1: HEAD is detached.
        Err(GitError::Failed { code: Some(1), .. }) => None,
        Err(err) => return Err(err),
    };
    let oid = git.head_commit(repo).await?;

    let mut args = vec!["for-each-ref", "--format=%(objectname) %(refname)"];
    args.extend(TRACKED_REFS);
    let out = git.run(Some(repo), args).await?;
    // Ref names cannot contain spaces, so the first space separates the fields.
    let refs = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(oid, name)| (name.to_owned(), oid.to_owned()))
        .collect();

    Ok(RefSnapshot {
        head: HeadState { symbolic, oid },
        refs,
    })
}

/// The refs that differ between two snapshots, sorted by name.
fn diff_refs(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> Vec<RefChange> {
    let mut names: Vec<&String> = before.keys().chain(after.keys()).collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .filter(|name| before.get(*name) != after.get(*name))
        .map(|name| RefChange {
            name: name.clone(),
            before: before.get(name).cloned(),
            after: after.get(name).cloned(),
        })
        .collect()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Collects the arguments of each command and passes the record on.
#[derive(Debug)]
struct Collector {
    inner: Option<Arc<dyn CommandObserver>>,
    commands: Mutex<Vec<Vec<String>>>,
}

impl Collector {
    fn new(inner: Option<Arc<dyn CommandObserver>>) -> Self {
        Self {
            inner,
            commands: Mutex::default(),
        }
    }

    fn take(&self) -> Vec<Vec<String>> {
        std::mem::take(&mut self.commands.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl CommandObserver for Collector {
    fn record(&self, record: CommandRecord) {
        self.commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(record.args.clone());
        if let Some(inner) = &self.inner {
            inner.record(record);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::git::test_support::Fixture;

    /// Keeps entries in memory.
    #[derive(Debug, Default)]
    pub struct MemoryJournal(pub Mutex<Vec<JournalEntry>>);

    impl Journal for MemoryJournal {
        fn append(&self, entry: &JournalEntry) -> std::io::Result<()> {
            self.0.lock().unwrap().push(entry.clone());
            Ok(())
        }
    }

    fn ops(f: &Fixture) -> (Ops, Arc<MemoryJournal>) {
        let journal = Arc::new(MemoryJournal::default());
        (Ops::new(f.cli(), journal.clone()), journal)
    }

    #[tokio::test]
    async fn records_refs_before_and_after() {
        let f = Fixture::with_commit().await;
        let head = f.head().await;
        let (ops, journal) = ops(&f);

        ops.mutate(&f.repo, "create-branch", &CancelToken::new(), |git| {
            let repo = f.repo.clone();
            async move {
                git.run(Some(&repo), ["branch", "--", "feature"]).await?;
                Ok(())
            }
        })
        .await
        .unwrap();

        let entries = journal.0.lock().unwrap();
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.operation, "create-branch");
        assert_eq!(e.result, OpResult::Ok);
        assert_eq!(e.commands, [["branch", "--", "feature"]]);
        assert_eq!(e.head_before.symbolic.as_deref(), Some("refs/heads/main"));
        assert_eq!(e.head_before.oid.as_deref(), Some(head.as_str()));
        assert_eq!(e.head_before, e.head_after);
        assert_eq!(
            e.ref_changes,
            [RefChange {
                name: "refs/heads/feature".into(),
                before: None,
                after: Some(head.clone()),
            }]
        );
    }

    #[tokio::test]
    async fn records_a_moved_head() {
        let f = Fixture::with_commit().await;
        let old = f.head().await;
        let (ops, journal) = ops(&f);

        ops.mutate(&f.repo, "commit", &CancelToken::new(), |git| {
            let repo = f.repo.clone();
            async move {
                git.run(Some(&repo), ["commit", "--allow-empty", "-m", "x"])
                    .await
                    .map(|_| ())
            }
        })
        .await
        .unwrap();

        let new = f.head().await;
        let e = &journal.0.lock().unwrap()[0];
        assert_eq!(e.head_before.oid.as_deref(), Some(old.as_str()));
        assert_eq!(e.head_after.oid.as_deref(), Some(new.as_str()));
        assert_eq!(e.ref_changes[0].name, "refs/heads/main");
    }

    #[tokio::test]
    async fn records_a_failed_mutation() {
        let f = Fixture::with_commit().await;
        let (ops, journal) = ops(&f);

        let result = ops
            .mutate(&f.repo, "create-branch", &CancelToken::new(), |git| {
                let repo = f.repo.clone();
                async move {
                    git.run(Some(&repo), ["branch", "--", "bad..name"]).await?;
                    Ok(())
                }
            })
            .await;

        assert!(matches!(result, Err(GitError::Failed { .. })));
        let e = &journal.0.lock().unwrap()[0];
        assert!(matches!(&e.result, OpResult::Failed { message } if message.contains("bad..name")));
        assert!(e.ref_changes.is_empty());
    }

    #[tokio::test]
    async fn records_a_cancelled_mutation_with_its_partial_changes() {
        let f = Fixture::with_commit().await;
        let (ops, journal) = ops(&f);
        let cancel = CancelToken::new();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();

        let canceller = {
            let cancel = cancel.clone();
            async move {
                started_rx.await.unwrap();
                cancel.cancel();
            }
        };
        let mutation = ops.mutate(&f.repo, "two-steps", &cancel, |git| {
            let repo = f.repo.clone();
            async move {
                git.run(Some(&repo), ["branch", "--", "first"]).await?;
                started_tx.send(()).unwrap();
                // The second step never ends; only the cancel stops it.
                std::future::pending::<()>().await;
                Ok(())
            }
        });
        let (result, ()) = tokio::join!(mutation, canceller);

        assert!(matches!(result, Err(GitError::Cancelled)));
        let e = &journal.0.lock().unwrap()[0];
        assert_eq!(e.result, OpResult::Cancelled);
        assert_eq!(e.ref_changes[0].name, "refs/heads/first");
    }

    #[tokio::test]
    async fn does_not_start_when_already_cancelled() {
        let f = Fixture::with_commit().await;
        let (ops, journal) = ops(&f);
        let cancel = CancelToken::new();
        cancel.cancel();

        let result = ops
            .mutate(&f.repo, "never", &cancel, |_git| async { Ok(()) })
            .await;

        assert!(matches!(result, Err(GitError::Cancelled)));
        assert!(journal.0.lock().unwrap().is_empty());
    }

    /// Tauri commands need `Send` futures; this fails to compile otherwise.
    #[test]
    fn mutate_future_is_send() {
        fn assert_send<T: Send>(_: T) {}
        let journal = Arc::new(MemoryJournal::default());
        let ops = Ops::new(GitCli::default(), journal);
        let repo = PathBuf::from("unused");
        let cancel = CancelToken::new();
        assert_send(ops.mutate(&repo, "x", &cancel, |git| {
            let repo = repo.clone();
            async move { git.run(Some(&repo), ["status"]).await.map(|_| ()) }
        }));
    }

    #[tokio::test]
    async fn marks_commands_as_mutations() {
        #[derive(Debug, Default)]
        struct Flags(Mutex<Vec<(String, bool)>>);
        impl CommandObserver for Flags {
            fn record(&self, r: CommandRecord) {
                self.0.lock().unwrap().push((r.args[0].clone(), r.mutation));
            }
        }

        let f = Fixture::with_commit().await;
        let flags = Arc::new(Flags::default());
        let ops = Ops::new(
            f.cli().with_observer(flags.clone()),
            Arc::new(MemoryJournal::default()),
        );
        ops.mutate(&f.repo, "tag", &CancelToken::new(), |git| {
            let repo = f.repo.clone();
            async move { git.run(Some(&repo), ["tag", "v1"]).await.map(|_| ()) }
        })
        .await
        .unwrap();

        let flags = flags.0.lock().unwrap();
        assert!(flags.contains(&("tag".into(), true)));
        assert!(flags.contains(&("for-each-ref".into(), false)));
    }
}
