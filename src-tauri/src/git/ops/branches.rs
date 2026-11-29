//! Branch changes: check out, create, rename and delete.
//!
//! Existing refs come in as full names (`refs/heads/x`, `refs/remotes/o/x`)
//! or commit hashes, so a branch and a tag with the same name cannot be
//! mixed up. `--end-of-options` keeps a name that starts with `-` from being
//! read as an option (Git refuses to create such names, but they can exist).

use std::path::Path;

use super::Ops;
use crate::git::{CancelToken, GitCli, GitError};

impl Ops {
    /// Checks out a local branch. `name` is the short name, for example
    /// `feature/x`. Git refuses if local changes would be overwritten.
    pub async fn checkout_branch(
        &self,
        repo: &Path,
        name: &str,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        no_options(name)?;
        self.mutate(repo, "checkout", cancel, |git| async move {
            git.run(
                Some(repo),
                ["switch", "--no-guess", "--end-of-options", name],
            )
            .await?;
            Ok(())
        })
        .await
    }

    /// Creates the local branch `local` from the remote branch `remote_ref`
    /// (for example `refs/remotes/origin/feature/x`), sets it to track that
    /// branch, and checks it out.
    pub async fn checkout_remote_branch(
        &self,
        repo: &Path,
        remote_ref: &str,
        local: &str,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        if !remote_ref.starts_with("refs/remotes/") {
            return Err(GitError::InvalidArgument(format!(
                "{remote_ref} is not a remote branch"
            )));
        }
        check_new_name(&self.git, repo, local).await?;
        self.mutate(repo, "checkout-remote", cancel, |git| async move {
            // `--track` needs the short name, which a local branch with the
            // same name makes ambiguous. So: create with the full name, then
            // set the upstream with the full name.
            let create = format!("--create={local}");
            git.run(
                Some(repo),
                [
                    "switch",
                    "--no-guess",
                    "--no-track",
                    &create,
                    "--end-of-options",
                    remote_ref,
                ],
            )
            .await?;
            let upstream = format!("--set-upstream-to={remote_ref}");
            git.run(Some(repo), ["branch", &upstream, "--end-of-options", local])
                .await?;
            Ok(())
        })
        .await
    }

    /// Checks out a commit without a branch (detached `HEAD`), for example
    /// the commit of a tag.
    pub async fn checkout_detached(
        &self,
        repo: &Path,
        commit: &str,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        check_hash(commit)?;
        self.mutate(repo, "checkout-detached", cancel, |git| async move {
            git.run(
                Some(repo),
                ["switch", "--detach", "--end-of-options", commit],
            )
            .await?;
            Ok(())
        })
        .await
    }

    /// Creates the branch `name` at `start` (a commit hash or a full ref
    /// name). With `checkout`, also checks it out. Upstream tracking follows
    /// the user's `branch.autoSetupMerge` setting.
    pub async fn create_branch(
        &self,
        repo: &Path,
        name: &str,
        start: &str,
        checkout: bool,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        check_start(start)?;
        check_new_name(&self.git, repo, name).await?;
        self.mutate(repo, "create-branch", cancel, |git| async move {
            if checkout {
                let create = format!("--create={name}");
                git.run(
                    Some(repo),
                    ["switch", "--no-guess", &create, "--end-of-options", start],
                )
                .await?;
            } else {
                git.run(Some(repo), ["branch", "--end-of-options", name, start])
                    .await?;
            }
            Ok(())
        })
        .await
    }

    /// Renames the local branch `old` to `new`. Its upstream and reflog move
    /// with it.
    pub async fn rename_branch(
        &self,
        repo: &Path,
        old: &str,
        new: &str,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        no_options(old)?;
        check_new_name(&self.git, repo, new).await?;
        self.mutate(repo, "rename-branch", cancel, |git| async move {
            git.run(
                Some(repo),
                ["branch", "--move", "--end-of-options", old, new],
            )
            .await?;
            Ok(())
        })
        .await
    }

    /// Deletes the local branch `name`. Without `force`, a branch with
    /// commits that are not merged into its upstream (or into `HEAD`) is kept
    /// and [`GitError::NotMerged`] says how many commits would be lost.
    pub async fn delete_branch(
        &self,
        repo: &Path,
        name: &str,
        force: bool,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        no_options(name)?;
        if !force {
            let commits = unmerged_commits(&self.git, repo, name).await?;
            if commits > 0 {
                return Err(GitError::NotMerged {
                    branch: name.to_owned(),
                    commits,
                });
            }
        }
        let flag = if force { "-D" } else { "-d" };
        self.mutate(repo, "delete-branch", cancel, |git| async move {
            git.run(Some(repo), ["branch", flag, "--end-of-options", name])
                .await?;
            Ok(())
        })
        .await
    }
}

/// Counts the commits of branch `name` that are not in its upstream, or in
/// `HEAD` if it has none. This is the check that `git branch -d` makes; doing
/// it here gives a count and does not depend on the language of Git's
/// messages. Returns 0 if Git cannot tell (for example without commits).
async fn unmerged_commits(git: &GitCli, repo: &Path, name: &str) -> Result<u64, GitError> {
    let refname = format!("refs/heads/{name}");
    let out = git
        .run(
            Some(repo),
            ["for-each-ref", "--format=%(upstream)", &refname],
        )
        .await?;
    let upstream = out.stdout_string()?.trim().to_owned();
    let base = if upstream.is_empty() {
        "HEAD".to_owned()
    } else {
        upstream
    };
    let range = format!("{base}..{refname}");
    match git
        .run(Some(repo), ["rev-list", "--count", &range, "--"])
        .await
    {
        Ok(out) => Ok(out.stdout_string()?.trim().parse().unwrap_or(0)),
        // A gone upstream or an unborn HEAD: let `git branch -d` decide.
        Err(GitError::Failed { .. }) => Ok(0),
        Err(err) => Err(err),
    }
}

/// Checks a name for a new branch. Git refuses names that start with `-`
/// too, but its message would be about an unknown option.
async fn check_new_name(git: &GitCli, repo: &Path, name: &str) -> Result<(), GitError> {
    if name.trim().is_empty() {
        return Err(GitError::InvalidArgument(
            "Enter a name for the branch.".into(),
        ));
    }
    if name.starts_with('-') {
        return Err(GitError::InvalidArgument(
            "A branch name cannot start with \"-\".".into(),
        ));
    }
    // A full ref name, so `@{-1}` is not expanded and the name is never an option.
    let refname = format!("refs/heads/{name}");
    match git
        .run(Some(repo), ["check-ref-format", refname.as_str()])
        .await
    {
        Ok(_) => Ok(()),
        Err(GitError::Failed { .. }) => Err(GitError::InvalidArgument(format!(
            "\"{name}\" is not a valid branch name. Names cannot contain spaces, \
             \"..\", \"~\", \"^\", \":\", \"?\", \"*\", \"[\" or \"\\\", and cannot end with \".lock\"."
        ))),
        Err(err) => Err(err),
    }
}

/// An existing name may start with `-`, but must not be empty.
fn no_options(name: &str) -> Result<(), GitError> {
    if name.is_empty() {
        return Err(GitError::InvalidArgument("the branch name is empty".into()));
    }
    Ok(())
}

fn check_hash(commit: &str) -> Result<(), GitError> {
    if commit.len() >= 4 && commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(GitError::InvalidArgument(format!(
            "{commit} is not a commit hash"
        )))
    }
}

/// A start point is a commit hash or a full ref name.
fn check_start(start: &str) -> Result<(), GitError> {
    if start.starts_with("refs/") {
        Ok(())
    } else {
        check_hash(start)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::git::Head;
    use crate::git::ops::tests::MemoryJournal;
    use crate::git::test_support::Fixture;

    /// Names with a slash, `#`, non-ASCII characters and a leading `-`.
    const NAMES: [&str; 3] = ["feature/login", "issue#12", "ünï-ブランチ"];

    fn ops(f: &Fixture) -> (Ops, Arc<MemoryJournal>) {
        let journal = Arc::new(MemoryJournal::default());
        (Ops::new(f.cli(), journal.clone()), journal)
    }

    async fn current(f: &Fixture) -> Head {
        f.cli().head(&f.repo).await.unwrap()
    }

    fn on(name: &str) -> Head {
        Head::Branch { name: name.into() }
    }

    #[tokio::test]
    async fn creates_and_checks_out_branches_with_unusual_names() {
        let f = Fixture::with_commit().await;
        let (ops, journal) = ops(&f);
        let head = f.head().await;
        let cancel = CancelToken::new();

        for name in NAMES {
            ops.create_branch(&f.repo, name, &head, false, &cancel)
                .await
                .unwrap();
            ops.checkout_branch(&f.repo, name, &cancel).await.unwrap();
            assert_eq!(current(&f).await, on(name));
        }
        let journal = journal.0.lock().unwrap();
        assert_eq!(journal[0].operation, "create-branch");
        assert_eq!(journal[0].ref_changes[0].name, "refs/heads/feature/login");
        assert_eq!(
            journal[1].head_after.symbolic.as_deref(),
            Some("refs/heads/feature/login")
        );
    }

    #[tokio::test]
    async fn create_with_checkout_switches_to_the_new_branch() {
        let f = Fixture::with_commit().await;
        let (ops, _) = ops(&f);
        ops.create_branch(&f.repo, "new", "refs/heads/main", true, &CancelToken::new())
            .await
            .unwrap();
        assert_eq!(current(&f).await, on("new"));
    }

    #[tokio::test]
    async fn refuses_invalid_names_with_a_readable_message() {
        let f = Fixture::with_commit().await;
        let (ops, journal) = ops(&f);
        let head = f.head().await;
        for name in ["", "-new", "a..b", "with space", "x.lock", "@{-1}"] {
            let err = ops
                .create_branch(&f.repo, name, &head, false, &CancelToken::new())
                .await
                .unwrap_err();
            assert!(
                matches!(err, GitError::InvalidArgument(_)),
                "{name}: {err:?}"
            );
        }
        // Nothing ran through the command layer.
        assert!(journal.0.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn acts_on_an_existing_branch_whose_name_starts_with_a_dash() {
        let f = Fixture::with_commit().await;
        let (ops, _) = ops(&f);
        let head = f.head().await;
        let cancel = CancelToken::new();
        // Git refuses to create this name, but plumbing can.
        f.git(&["update-ref", "refs/heads/-dash", &head]).await;

        ops.checkout_branch(&f.repo, "-dash", &cancel)
            .await
            .unwrap();
        assert_eq!(current(&f).await, on("-dash"));
        ops.checkout_branch(&f.repo, "main", &cancel).await.unwrap();

        ops.rename_branch(&f.repo, "-dash", "renamed", &cancel)
            .await
            .unwrap();
        f.git(&["update-ref", "refs/heads/-gone", &head]).await;
        ops.delete_branch(&f.repo, "-gone", false, &cancel)
            .await
            .unwrap();
        let branches = f.git(&["branch", "--format=%(refname:short)"]).await;
        assert_eq!(branches.lines().collect::<Vec<_>>(), ["main", "renamed"]);
    }

    #[tokio::test]
    async fn renames_a_branch_and_keeps_its_upstream() {
        let f = Fixture::with_commit().await;
        f.add_remote("origin").await;
        let (ops, _) = ops(&f);

        ops.rename_branch(&f.repo, "main", "issue#12/ü", &CancelToken::new())
            .await
            .unwrap();

        assert_eq!(current(&f).await, on("issue#12/ü"));
        let upstream = f
            .git(&["rev-parse", "--abbrev-ref", "issue#12/ü@{upstream}"])
            .await;
        assert_eq!(upstream.trim(), "origin/main");
    }

    #[tokio::test]
    async fn rename_to_an_existing_name_fails_with_git_stderr() {
        let f = Fixture::with_commit().await;
        f.branch("taken").await;
        let (ops, _) = ops(&f);
        let err = ops
            .rename_branch(&f.repo, "main", "taken", &CancelToken::new())
            .await
            .unwrap_err();
        let GitError::Failed { stderr, .. } = err else {
            panic!("{err:?}")
        };
        assert!(stderr.contains("taken"), "{stderr}");
    }

    #[tokio::test]
    async fn delete_of_an_unmerged_branch_needs_force() {
        let f = Fixture::with_commit().await;
        let (ops, journal) = ops(&f);
        let cancel = CancelToken::new();
        f.git(&["switch", "--quiet", "-c", "work/ü"]).await;
        f.commit(&[("a.txt", "1\n")], "One").await;
        f.commit(&[("a.txt", "2\n")], "Two").await;
        f.git(&["switch", "--quiet", "main"]).await;

        let err = ops
            .delete_branch(&f.repo, "work/ü", false, &cancel)
            .await
            .unwrap_err();
        assert!(
            matches!(&err, GitError::NotMerged { commits: 2, branch } if branch == "work/ü"),
            "{err:?}"
        );
        assert!(journal.0.lock().unwrap().is_empty());

        ops.delete_branch(&f.repo, "work/ü", true, &cancel)
            .await
            .unwrap();
        let entry = &journal.0.lock().unwrap()[0];
        assert_eq!(entry.ref_changes[0].name, "refs/heads/work/ü");
        assert_eq!(entry.ref_changes[0].after, None);
        // The journal keeps the commit, so the branch can be restored later.
        assert!(entry.ref_changes[0].before.is_some());
    }

    #[tokio::test]
    async fn delete_of_a_merged_branch_needs_no_force() {
        let f = Fixture::with_commit().await;
        f.branch("done").await;
        let (ops, _) = ops(&f);
        ops.delete_branch(&f.repo, "done", false, &CancelToken::new())
            .await
            .unwrap();
        assert!(f.git(&["branch", "--list", "done"]).await.is_empty());
    }

    #[tokio::test]
    async fn the_current_branch_cannot_be_deleted() {
        let f = Fixture::with_commit().await;
        let (ops, _) = ops(&f);
        let err = ops
            .delete_branch(&f.repo, "main", true, &CancelToken::new())
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::Failed { .. }), "{err:?}");
    }

    #[tokio::test]
    async fn checks_out_a_remote_branch_as_a_tracking_branch() {
        let f = Fixture::with_commit().await;
        f.add_remote("origin").await;
        let head = f.head().await;
        f.git(&["update-ref", "refs/remotes/origin/feature/ü#1", &head])
            .await;
        // A local branch named like the short remote name must not confuse it.
        f.branch("origin/feature/ü#1").await;
        let (ops, _) = ops(&f);

        ops.checkout_remote_branch(
            &f.repo,
            "refs/remotes/origin/feature/ü#1",
            "feature/ü#1",
            &CancelToken::new(),
        )
        .await
        .unwrap();

        assert_eq!(current(&f).await, on("feature/ü#1"));
        let merge = f.git(&["config", "branch.feature/ü#1.merge"]).await;
        assert_eq!(merge.trim(), "refs/heads/feature/ü#1");
        let remote = f.git(&["config", "branch.feature/ü#1.remote"]).await;
        assert_eq!(remote.trim(), "origin");
    }

    #[tokio::test]
    async fn checks_out_a_tag_detached() {
        let f = Fixture::with_commit().await;
        let first = f.head().await;
        f.git(&["tag", "-a", "v1", "-m", "One"]).await;
        f.commit(&[("a.txt", "2\n")], "Two").await;
        let (ops, journal) = ops(&f);

        ops.checkout_detached(&f.repo, &first, &CancelToken::new())
            .await
            .unwrap();

        assert!(matches!(current(&f).await, Head::Detached { .. }));
        assert_eq!(f.head().await, first);
        let entry = &journal.0.lock().unwrap()[0];
        assert_eq!(
            entry.head_before.symbolic.as_deref(),
            Some("refs/heads/main")
        );
        assert_eq!(entry.head_after.symbolic, None);
    }

    #[tokio::test]
    async fn checkout_that_would_overwrite_local_changes_fails_and_keeps_them() {
        let f = Fixture::with_commit().await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        f.commit(&[("README.md", "other\n")], "Other").await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.write("README.md", "local edit\n");
        let (ops, _) = ops(&f);

        let err = ops
            .checkout_branch(&f.repo, "other", &CancelToken::new())
            .await
            .unwrap_err();

        assert!(matches!(err, GitError::Failed { .. }), "{err:?}");
        assert_eq!(current(&f).await, on("main"));
        let text = std::fs::read_to_string(f.repo.join("README.md")).unwrap();
        assert_eq!(text.replace("\r\n", "\n"), "local edit\n");
    }

    #[tokio::test]
    async fn rejects_start_points_that_could_be_options() {
        let f = Fixture::with_commit().await;
        let (ops, _) = ops(&f);
        for start in ["--orphan", "main", ""] {
            let err = ops
                .create_branch(&f.repo, "x", start, false, &CancelToken::new())
                .await
                .unwrap_err();
            assert!(matches!(err, GitError::InvalidArgument(_)), "{start}");
        }
        let err = ops
            .checkout_detached(&f.repo, "--orphan", &CancelToken::new())
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::InvalidArgument(_)));
    }
}
