//! Network operations (fetch, pull, push, clone) and init.
//!
//! Network operations run with `--progress`, report each progress line, and
//! get an askpass session (see [`crate::git::askpass`]) so Git and `ssh` can
//! ask for a password or a host-key confirmation in the UI.
//!
//! Canopy adds no options that change what Git does: `fetch.prune`,
//! `pull.rebase`, `pull.ff`, `push.default` and `remote.*` settings work as
//! in the terminal.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::Ops;
use crate::git::askpass::{AskpassSession, UserAskpass};
use crate::git::{CancelToken, GitCli, GitError};

/// Receives progress lines, for example `Receiving objects:  45% (45/100)`.
pub type Progress<'a> = &'a (dyn Fn(&str) + Send + Sync);

/// Which remotes a fetch reads from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchTarget {
    /// `git fetch --all`.
    All,
    /// One remote by name.
    Remote(String),
}

/// How a push updates the remote branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushMode {
    /// `git push`: uses the upstream and `push.default`.
    Upstream,
    /// The branch has no upstream: push it to `remote` under the same name
    /// and set the upstream.
    SetUpstream { remote: String },
    /// Overwrite the upstream branch, but only if it is still at `expected`
    /// (`--force-with-lease`), and only if the local branch has seen that
    /// commit (`--force-if-includes`).
    ForceWithLease { expected: String },
}

impl Ops {
    /// Fetches from one remote or all. Pruning follows `fetch.prune`.
    pub async fn fetch(
        &self,
        repo: &Path,
        target: &FetchTarget,
        cancel: &CancelToken,
        progress: Progress<'_>,
    ) -> Result<(), GitError> {
        let label = match target {
            FetchTarget::All => "Fetch from all remotes".to_owned(),
            FetchTarget::Remote(name) => format!("Fetch from {name}"),
        };
        let mut args: Vec<OsString> = vec!["fetch".into(), "--progress".into()];
        match target {
            FetchTarget::All => args.push("--all".into()),
            FetchTarget::Remote(name) => {
                no_empty(name, "remote")?;
                args.extend(["--end-of-options".into(), name.into()]);
            }
        }
        self.network(repo, "fetch", &label, cancel, |git| async move {
            git.run_with_progress(Some(repo), args, progress).await?;
            Ok(())
        })
        .await
    }

    /// Pulls into the current branch. Merge or rebase follows `pull.rebase`
    /// and `pull.ff`; Canopy passes neither.
    pub async fn pull(
        &self,
        repo: &Path,
        cancel: &CancelToken,
        progress: Progress<'_>,
    ) -> Result<(), GitError> {
        self.network(repo, "pull", "Pull", cancel, |git| async move {
            git.run_with_progress(Some(repo), ["pull", "--progress"], progress)
                .await?;
            Ok(())
        })
        .await
    }

    /// Pushes the current branch.
    pub async fn push(
        &self,
        repo: &Path,
        mode: &PushMode,
        cancel: &CancelToken,
        progress: Progress<'_>,
    ) -> Result<(), GitError> {
        let mut args: Vec<OsString> = vec!["push".into(), "--progress".into()];
        let (name, label) = match mode {
            PushMode::Upstream => ("push", "Push".to_owned()),
            PushMode::SetUpstream { remote } => {
                no_empty(remote, "remote")?;
                args.extend([
                    "--set-upstream".into(),
                    "--end-of-options".into(),
                    remote.into(),
                    "HEAD".into(),
                ]);
                ("push", format!("Push to {remote}"))
            }
            PushMode::ForceWithLease { expected } => {
                check_oid(expected)?;
                let (remote, remote_ref) = self.push_target(repo).await?;
                args.extend([
                    format!("--force-with-lease={remote_ref}:{expected}").into(),
                    "--force-if-includes".into(),
                    "--end-of-options".into(),
                    remote.clone().into(),
                    format!("HEAD:{remote_ref}").into(),
                ]);
                ("force-push", format!("Force push to {remote}"))
            }
        };
        self.network(repo, name, &label, cancel, |git| async move {
            git.run_with_progress(Some(repo), args, progress).await?;
            Ok(())
        })
        .await
    }

    /// Clones `url` into `target`, which must not exist or be an empty
    /// folder. On failure or cancel, what the clone wrote is removed.
    /// Returns the folder of the new repository.
    pub async fn clone_repo(
        &self,
        url: &str,
        target: &Path,
        cancel: &CancelToken,
        progress: Progress<'_>,
    ) -> Result<PathBuf, GitError> {
        no_empty(url, "URL")?;
        let existed = match std::fs::read_dir(target) {
            Ok(mut entries) => {
                if entries.next().is_some() {
                    return Err(GitError::InvalidArgument(format!(
                        "{} is not empty. Choose an empty or a new folder.",
                        target.display()
                    )));
                }
                true
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
            Err(err) => return Err(err.into()),
        };
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;

        let git = self.git.as_mutation();
        let session = self
            .askpass_session(&git, parent, &format!("Clone {url}"))
            .await?;
        let git = with_session(git, session.as_ref());
        let args: Vec<OsString> = vec![
            "clone".into(),
            "--progress".into(),
            "--end-of-options".into(),
            url.into(),
            target.into(),
        ];
        let result = tokio::select! {
            biased;
            () = cancel.cancelled() => Err(GitError::Cancelled),
            result = git.run_with_progress(Some(parent), args, progress) => result.map(|_| ()),
        };
        drop(session);
        if let Err(err) = result {
            // A killed `git clone` cannot clean up after itself.
            remove_clone(target, existed);
            return Err(err);
        }
        let repo = crate::paths::normalize_path(target);
        self.git.forget_object_format(&repo);
        Ok(repo)
    }

    /// Creates a repository in `dir` (made if missing). The first branch
    /// name follows `init.defaultBranch`.
    pub async fn init_repo(&self, dir: &Path) -> Result<PathBuf, GitError> {
        std::fs::create_dir_all(dir)?;
        self.git.as_mutation().run(Some(dir), ["init"]).await?;
        let repo = crate::paths::normalize_path(dir);
        self.git.forget_object_format(&repo);
        Ok(repo)
    }

    /// The remote and the branch on it that the current branch tracks.
    async fn push_target(&self, repo: &Path) -> Result<(String, String), GitError> {
        let out = self
            .git
            .run(Some(repo), ["symbolic-ref", "--quiet", "HEAD"])
            .await
            .map_err(|_| {
                GitError::InvalidArgument("HEAD is detached. Check out a branch to push.".into())
            })?;
        let branch = out.stdout_string()?.trim().to_owned();
        let out = self
            .git
            .run(
                Some(repo),
                [
                    "for-each-ref",
                    "--format=%(upstream:remotename)%00%(upstream:remoteref)",
                    &branch,
                ],
            )
            .await?;
        let text = out.stdout_string()?;
        match text.trim_end().split_once('\0') {
            Some((remote, remote_ref)) if !remote.is_empty() && !remote_ref.is_empty() => {
                Ok((remote.to_owned(), remote_ref.to_owned()))
            }
            _ => Err(GitError::InvalidArgument(
                "The branch has no upstream. Push it once without force.".into(),
            )),
        }
    }

    /// Runs a network operation as a journaled mutation with askpass.
    async fn network<T, F, Fut>(
        &self,
        repo: &Path,
        operation: &str,
        label: &str,
        cancel: &CancelToken,
        change: F,
    ) -> Result<T, GitError>
    where
        F: FnOnce(GitCli) -> Fut,
        Fut: std::future::Future<Output = Result<T, GitError>>,
    {
        self.mutate(repo, operation, cancel, |git| async move {
            let session = self.askpass_session(&git, repo, label).await?;
            let git = with_session(git, session.as_ref());
            // `session` lives until the change is done.
            let result = change(git).await;
            drop(session);
            result
        })
        .await
    }

    async fn askpass_session(
        &self,
        git: &GitCli,
        cwd: &Path,
        label: &str,
    ) -> Result<Option<AskpassSession>, GitError> {
        let Some(askpass) = &self.askpass else {
            return Ok(None);
        };
        let user = UserAskpass {
            git_askpass_env: git.env_var("GIT_ASKPASS").is_some(),
            core_askpass: self.git.config_value(cwd, "core.askpass").await?.is_some(),
            ssh_askpass_env: git.env_var("SSH_ASKPASS").is_some(),
        };
        Ok(Some(askpass.start(cwd, label, &user)?))
    }
}

fn with_session(git: GitCli, session: Option<&AskpassSession>) -> GitCli {
    match session {
        Some(session) => session
            .env()
            .iter()
            .fold(git, |git, (key, value)| git.with_env(key, value)),
        None => git,
    }
}

/// Removes a failed clone: the folder, or only its content if the folder
/// was there before.
fn remove_clone(target: &Path, existed: bool) {
    let result = if existed {
        std::fs::read_dir(target).and_then(|entries| {
            for entry in entries {
                let path = entry?.path();
                if path.is_dir() {
                    std::fs::remove_dir_all(&path)?;
                } else {
                    std::fs::remove_file(&path)?;
                }
            }
            Ok(())
        })
    } else {
        std::fs::remove_dir_all(target)
    };
    if let Err(err) = result
        && err.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!(
            "could not remove the failed clone {}: {err}",
            target.display()
        );
    }
}

fn no_empty(value: &str, what: &str) -> Result<(), GitError> {
    if value.trim().is_empty() {
        return Err(GitError::InvalidArgument(format!("the {what} is empty")));
    }
    Ok(())
}

fn check_oid(oid: &str) -> Result<(), GitError> {
    if oid.len() >= 40 && oid.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(GitError::InvalidArgument(format!(
            "{oid} is not a full commit hash"
        )))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;
    use crate::git::ops::tests::MemoryJournal;
    use crate::git::test_support::Fixture;

    fn ops(f: &Fixture) -> (Ops, Arc<MemoryJournal>) {
        let journal = Arc::new(MemoryJournal::default());
        (Ops::new(f.cli(), journal.clone()), journal)
    }

    fn quiet(_: &str) {}

    /// A second clone of the remote that pushes a commit, as another person would.
    async fn push_from_elsewhere(f: &Fixture, bare: &Path, file: &str) {
        let other = f.home.join(format!("other-{file}"));
        let git = f.cli();
        git.run(
            None,
            [
                OsString::from("clone"),
                "--quiet".into(),
                bare.into(),
                other.clone().into(),
            ],
        )
        .await
        .unwrap();
        std::fs::write(other.join(file), "theirs\n").unwrap();
        git.run(Some(&other), ["add", "--", file]).await.unwrap();
        git.run(Some(&other), ["commit", "--quiet", "-m", "Theirs"])
            .await
            .unwrap();
        git.run(Some(&other), ["push", "--quiet"]).await.unwrap();
    }

    #[tokio::test]
    async fn fetch_reports_progress_and_updates_the_remote_branch() {
        let f = Fixture::with_commit().await;
        let bare = f.add_remote("origin").await;
        push_from_elsewhere(&f, &bare, "x.txt").await;
        let (ops, journal) = ops(&f);
        let lines = Mutex::new(Vec::new());

        ops.fetch(
            &f.repo,
            &FetchTarget::Remote("origin".into()),
            &CancelToken::new(),
            &|l| lines.lock().unwrap().push(l.to_owned()),
        )
        .await
        .unwrap();

        let entry = &journal.0.lock().unwrap()[0];
        assert_eq!(entry.operation, "fetch");
        assert!(
            entry
                .ref_changes
                .iter()
                .any(|c| c.name == "refs/remotes/origin/main"),
            "{:?}",
            entry.ref_changes
        );
        assert!(!lines.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn pull_brings_in_the_remote_commit() {
        let f = Fixture::with_commit().await;
        let bare = f.add_remote("origin").await;
        push_from_elsewhere(&f, &bare, "x.txt").await;
        let (ops, _) = ops(&f);

        ops.pull(&f.repo, &CancelToken::new(), &quiet)
            .await
            .unwrap();

        assert!(f.repo.join("x.txt").exists());
    }

    #[tokio::test]
    async fn a_rejected_push_fails_with_git_stderr() {
        let f = Fixture::with_commit().await;
        let bare = f.add_remote("origin").await;
        push_from_elsewhere(&f, &bare, "x.txt").await;
        f.commit(&[("mine.txt", "mine\n")], "Mine").await;
        let (ops, _) = ops(&f);

        let err = ops
            .push(&f.repo, &PushMode::Upstream, &CancelToken::new(), &quiet)
            .await
            .unwrap_err();

        let GitError::Failed { stderr, .. } = err else {
            panic!("{err:?}")
        };
        assert!(stderr.contains("rejected"), "{stderr}");
    }

    #[tokio::test]
    async fn push_sets_the_upstream_of_a_new_branch() {
        let f = Fixture::with_commit().await;
        f.add_remote("origin").await;
        f.git(&["switch", "--quiet", "-c", "feature/ü#1"]).await;
        f.commit(&[("f.txt", "f\n")], "Feature").await;
        let (ops, _) = ops(&f);

        ops.push(
            &f.repo,
            &PushMode::SetUpstream {
                remote: "origin".into(),
            },
            &CancelToken::new(),
            &quiet,
        )
        .await
        .unwrap();

        let upstream = f.git(&["rev-parse", "--abbrev-ref", "@{upstream}"]).await;
        assert_eq!(upstream.trim(), "origin/feature/ü#1");
    }

    #[tokio::test]
    async fn force_with_lease_fails_after_someone_else_pushed() {
        let f = Fixture::with_commit().await;
        let bare = f.add_remote("origin").await;
        let seen = f.git(&["rev-parse", "origin/main"]).await.trim().to_owned();
        f.git(&["commit", "--quiet", "--amend", "-m", "Rewritten"])
            .await;
        // Someone pushes after we last fetched; we do not fetch again.
        push_from_elsewhere(&f, &bare, "x.txt").await;
        let (ops, _) = ops(&f);

        let err = ops
            .push(
                &f.repo,
                &PushMode::ForceWithLease {
                    expected: seen.clone(),
                },
                &CancelToken::new(),
                &quiet,
            )
            .await
            .unwrap_err();
        let GitError::Failed { stderr, .. } = err else {
            panic!("{err:?}")
        };
        assert!(
            stderr.contains("stale info") || stderr.contains("rejected"),
            "{stderr}"
        );

        // Without the other push, the same force push works.
        let g = Fixture::with_commit().await;
        g.add_remote("origin").await;
        let seen = g.git(&["rev-parse", "origin/main"]).await.trim().to_owned();
        g.git(&["commit", "--quiet", "--amend", "-m", "Rewritten"])
            .await;
        let (ops, journal) = super::tests::ops(&g);
        ops.push(
            &g.repo,
            &PushMode::ForceWithLease { expected: seen },
            &CancelToken::new(),
            &quiet,
        )
        .await
        .unwrap();
        assert_eq!(journal.0.lock().unwrap()[0].operation, "force-push");
        let local = g.head().await;
        let remote = g.git(&["rev-parse", "origin/main"]).await;
        assert_eq!(remote.trim(), local);
    }

    #[tokio::test]
    async fn clone_and_init_make_repositories() {
        let f = Fixture::with_commit().await;
        let (ops, _) = ops(&f);
        let target = f.home.join("clones").join("copy ü");

        let path = ops
            .clone_repo(
                &f.repo.to_string_lossy(),
                &target,
                &CancelToken::new(),
                &quiet,
            )
            .await
            .unwrap();
        assert!(path.join("README.md").exists());

        let new = f.home.join("fresh");
        ops.init_repo(&new).await.unwrap();
        assert!(new.join(".git").exists());
    }

    #[tokio::test]
    async fn clone_refuses_a_folder_that_is_not_empty() {
        let f = Fixture::with_commit().await;
        let (ops, _) = ops(&f);
        let err = ops
            .clone_repo(
                &f.repo.to_string_lossy(),
                &f.repo,
                &CancelToken::new(),
                &quiet,
            )
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::InvalidArgument(_)), "{err:?}");
    }

    #[tokio::test]
    async fn cancel_during_clone_stops_git_and_removes_the_folder() {
        let f = Fixture::with_commit().await;
        // Git runs `git-remote-slow` for a `slow::` URL. It never answers,
        // so the clone waits until it is cancelled.
        let bin = f.home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        f.write_script(&bin.join("git-remote-slow"), "sleep 30");
        let mut path = std::ffi::OsString::from(&bin);
        path.push(if cfg!(windows) { ";" } else { ":" });
        path.push(std::env::var_os("PATH").unwrap_or_default());
        let slow = f.cli().with_env("PATH", path);
        let ops = Ops::new(slow, Arc::new(MemoryJournal::default()));
        let target = f.home.join("cancelled");
        let url = format!("slow::{}", f.repo.display());
        let cancel = CancelToken::new();

        let started = std::time::Instant::now();
        let (result, ()) = tokio::join!(ops.clone_repo(&url, &target, &cancel, &quiet), async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            cancel.cancel();
        });

        assert!(matches!(result, Err(GitError::Cancelled)), "{result:?}");
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(!target.exists());
    }
}
