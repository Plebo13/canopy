//! Worktrees: add, remove and prune.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::Ops;
use crate::git::{CancelToken, GitError};

/// The branch of a new worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorktreeBranch {
    /// Check out an existing local branch (short name). Git refuses if it
    /// is checked out in another worktree.
    Existing(String),
    /// Create branch `name` at `start` (a commit hash or a full ref name).
    New { name: String, start: String },
}

impl Ops {
    /// Adds a worktree at `path`. Returns its normalized path.
    pub async fn add_worktree(
        &self,
        repo: &Path,
        path: &Path,
        branch: &WorktreeBranch,
        cancel: &CancelToken,
    ) -> Result<PathBuf, GitError> {
        let mut args: Vec<OsString> = vec!["worktree".into(), "add".into()];
        match branch {
            WorktreeBranch::Existing(name) => {
                if name.is_empty() {
                    return Err(GitError::InvalidArgument("the branch name is empty".into()));
                }
                args.extend(["--end-of-options".into(), path.into(), name.into()]);
            }
            WorktreeBranch::New { name, start } => {
                if name.trim().is_empty() || name.starts_with('-') {
                    return Err(GitError::InvalidArgument(format!(
                        "\"{name}\" is not a valid branch name"
                    )));
                }
                if !(start.starts_with("refs/") || start.bytes().all(|b| b.is_ascii_hexdigit())) {
                    return Err(GitError::InvalidArgument(format!(
                        "{start} is not a commit"
                    )));
                }
                args.extend([
                    format!("-b{name}").into(),
                    "--end-of-options".into(),
                    path.into(),
                    start.into(),
                ]);
            }
        }
        self.mutate(repo, "add-worktree", cancel, |git| async move {
            git.run(Some(repo), args).await?;
            Ok(())
        })
        .await?;
        Ok(crate::paths::normalize_path(path))
    }

    /// Removes the worktree at `path`. Without `force`, a worktree with
    /// changes or untracked files is kept, and [`GitError::WorktreeDirty`]
    /// says how many files would be lost.
    pub async fn remove_worktree(
        &self,
        repo: &Path,
        path: &Path,
        force: bool,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        if !force && path.is_dir() {
            let out = self
                .git
                .run(Some(path), ["status", "--porcelain", "-z"])
                .await?;
            let files = out
                .stdout
                .split(|&b| b == 0)
                .filter(|p| !p.is_empty())
                .count() as u64;
            if files > 0 {
                return Err(GitError::WorktreeDirty {
                    path: path.to_owned(),
                    files,
                });
            }
        }
        let mut args: Vec<OsString> = vec!["worktree".into(), "remove".into()];
        if force {
            args.push("--force".into());
        }
        args.extend(["--end-of-options".into(), path.into()]);
        self.mutate(repo, "remove-worktree", cancel, |git| async move {
            git.run(Some(repo), args).await?;
            Ok(())
        })
        .await
    }

    /// Removes the records of worktrees whose folders are gone.
    pub async fn prune_worktrees(&self, repo: &Path, cancel: &CancelToken) -> Result<(), GitError> {
        self.mutate(repo, "prune-worktrees", cancel, |git| async move {
            git.run(Some(repo), ["worktree", "prune"]).await?;
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::git::ops::tests::MemoryJournal;
    use crate::git::test_support::Fixture;
    use crate::paths::normalize_path;

    fn ops(f: &Fixture) -> Ops {
        Ops::new(f.cli(), Arc::new(MemoryJournal::default()))
    }

    #[tokio::test]
    async fn create_list_and_remove_worktrees() {
        let f = Fixture::with_commit().await;
        f.branch("existing").await;
        let ops = ops(&f);
        let cancel = CancelToken::new();
        let new_path = f.home.join("wt new");
        let old_path = f.home.join("wt-existing");

        ops.add_worktree(
            &f.repo,
            &new_path,
            &WorktreeBranch::New {
                name: "feature/ü#1".into(),
                start: "refs/heads/main".into(),
            },
            &cancel,
        )
        .await
        .unwrap();
        ops.add_worktree(
            &f.repo,
            &old_path,
            &WorktreeBranch::Existing("existing".into()),
            &cancel,
        )
        .await
        .unwrap();

        let list = f.cli().worktrees(&f.repo).await.unwrap();
        assert_eq!(list.len(), 3);
        assert!(list[0].main);
        let new = list
            .iter()
            .find(|w| normalize_path(&w.path) == normalize_path(&new_path))
            .unwrap();
        assert_eq!(new.branch.as_deref(), Some("feature/ü#1"));

        ops.remove_worktree(&f.repo, &new_path, false, &cancel)
            .await
            .unwrap();
        assert!(!new_path.exists());
        assert_eq!(f.cli().worktrees(&f.repo).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_worktree_with_changes_needs_force() {
        let f = Fixture::with_commit().await;
        let ops = ops(&f);
        let cancel = CancelToken::new();
        let path = f.home.join("wt");
        ops.add_worktree(
            &f.repo,
            &path,
            &WorktreeBranch::New {
                name: "x".into(),
                start: f.head().await,
            },
            &cancel,
        )
        .await
        .unwrap();
        std::fs::write(path.join("untracked.txt"), "work\n").unwrap();

        let err = ops
            .remove_worktree(&f.repo, &path, false, &cancel)
            .await
            .unwrap_err();
        assert!(
            matches!(err, GitError::WorktreeDirty { files: 1, .. }),
            "{err:?}"
        );
        assert!(path.exists());

        ops.remove_worktree(&f.repo, &path, true, &cancel)
            .await
            .unwrap();
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn prune_forgets_a_deleted_worktree() {
        let f = Fixture::with_commit().await;
        let ops = ops(&f);
        let cancel = CancelToken::new();
        let path = f.home.join("gone");
        ops.add_worktree(
            &f.repo,
            &path,
            &WorktreeBranch::New {
                name: "gone".into(),
                start: f.head().await,
            },
            &cancel,
        )
        .await
        .unwrap();
        std::fs::remove_dir_all(&path).unwrap();
        assert!(
            f.cli().worktrees(&f.repo).await.unwrap()[1]
                .prunable
                .is_some()
        );

        ops.prune_worktrees(&f.repo, &cancel).await.unwrap();
        assert_eq!(f.cli().worktrees(&f.repo).await.unwrap().len(), 1);
    }
}
