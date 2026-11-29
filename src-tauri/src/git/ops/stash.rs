//! Stash: push, apply, pop and drop.
//!
//! The UI passes the index it showed and the commit of the entry. Before
//! apply, pop or drop, the index is checked against the commit, so a stash
//! entry added in a terminal meanwhile cannot make Canopy drop the wrong one.

use std::path::Path;

use super::Ops;
use super::history::{ApplyOutcome, has_conflicts};
use crate::git::{CancelToken, GitCli, GitError};

impl Ops {
    /// Stashes the changes. Returns false if there was nothing to stash.
    pub async fn stash_push(
        &self,
        repo: &Path,
        message: Option<&str>,
        include_untracked: bool,
        cancel: &CancelToken,
    ) -> Result<bool, GitError> {
        let message = message.map(str::trim).filter(|m| !m.is_empty());
        self.mutate(repo, "stash-push", cancel, |git| async move {
            let before = stash_top(&git, repo).await?;
            let mut args = vec!["stash".to_owned(), "push".to_owned()];
            if include_untracked {
                args.push("--include-untracked".into());
            }
            if let Some(message) = message {
                args.push(format!("--message={message}"));
            }
            // With GIT_LITERAL_PATHSPECS=1, `stash push --include-untracked`
            // saves untracked files but does not remove them. This command
            // passes no paths, so turning it off is safe.
            git.clone()
                .without_env("GIT_LITERAL_PATHSPECS")
                .run(Some(repo), args)
                .await?;
            Ok(stash_top(&git, repo).await? != before)
        })
        .await
    }

    /// Applies a stash entry and keeps it.
    pub async fn stash_apply(
        &self,
        repo: &Path,
        index: usize,
        commit: &str,
        cancel: &CancelToken,
    ) -> Result<ApplyOutcome, GitError> {
        self.stash_change(repo, "stash-apply", "apply", index, commit, cancel)
            .await
    }

    /// Applies a stash entry and drops it. On conflicts, Git keeps it.
    pub async fn stash_pop(
        &self,
        repo: &Path,
        index: usize,
        commit: &str,
        cancel: &CancelToken,
    ) -> Result<ApplyOutcome, GitError> {
        self.stash_change(repo, "stash-pop", "pop", index, commit, cancel)
            .await
    }

    /// Drops a stash entry. Its changes are lost; the UI must confirm. The
    /// journal keeps the commit.
    pub async fn stash_drop(
        &self,
        repo: &Path,
        index: usize,
        commit: &str,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        self.mutate(repo, "stash-drop", cancel, |git| async move {
            let name = checked_entry(&git, repo, index, commit).await?;
            git.run(Some(repo), ["stash", "drop", "--quiet", &name])
                .await?;
            Ok(())
        })
        .await
    }

    async fn stash_change(
        &self,
        repo: &Path,
        operation: &str,
        command: &'static str,
        index: usize,
        commit: &str,
        cancel: &CancelToken,
    ) -> Result<ApplyOutcome, GitError> {
        self.mutate(repo, operation, cancel, |git| async move {
            let name = checked_entry(&git, repo, index, commit).await?;
            match git.run(Some(repo), ["stash", command, &name]).await {
                Ok(_) => Ok(ApplyOutcome::Done),
                Err(err @ GitError::Failed { .. }) => {
                    if has_conflicts(&git, repo).await? {
                        Ok(ApplyOutcome::Conflicts)
                    } else {
                        Err(err)
                    }
                }
                Err(err) => Err(err),
            }
        })
        .await
    }
}

/// The commit at the top of the stash, or `None` if it is empty.
async fn stash_top(git: &GitCli, repo: &Path) -> Result<Option<String>, GitError> {
    match git
        .run(
            Some(repo),
            ["rev-parse", "--quiet", "--verify", "refs/stash"],
        )
        .await
    {
        Ok(out) => Ok(Some(out.stdout_string()?.trim().to_owned())),
        Err(GitError::Failed { code: Some(1), .. }) => Ok(None),
        Err(err) => Err(err),
    }
}

/// Returns `stash@{index}` if it still is `commit`.
async fn checked_entry(
    git: &GitCli,
    repo: &Path,
    index: usize,
    commit: &str,
) -> Result<String, GitError> {
    let name = format!("stash@{{{index}}}");
    let actual = match git
        .run(Some(repo), ["rev-parse", "--quiet", "--verify", &name])
        .await
    {
        Ok(out) => out.stdout_string()?.trim().to_owned(),
        Err(GitError::Failed { .. }) => String::new(),
        Err(err) => return Err(err),
    };
    if actual.is_empty() || actual != commit {
        return Err(GitError::Stale(
            "The stash changed since it was shown. Look at the list again.".into(),
        ));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::git::ops::tests::MemoryJournal;
    use crate::git::test_support::Fixture;

    fn ops(f: &Fixture) -> Ops {
        Ops::new(f.cli(), Arc::new(MemoryJournal::default()))
    }

    #[tokio::test]
    async fn stash_with_untracked_files_and_pop_them_back() {
        let f = Fixture::with_commit().await;
        f.write("README.md", "changed\n");
        f.write("new ü.txt", "new\n");
        let ops = ops(&f);
        let cancel = CancelToken::new();

        let created = ops
            .stash_push(&f.repo, Some("work in progress"), true, &cancel)
            .await
            .unwrap();
        assert!(created);
        assert!(!f.repo.join("new ü.txt").exists());
        let list = f.cli().stash_list(&f.repo).await.unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].message.ends_with("work in progress"));

        let result = ops
            .stash_pop(&f.repo, 0, &list[0].commit, &cancel)
            .await
            .unwrap();
        assert_eq!(result, ApplyOutcome::Done);
        assert!(f.repo.join("new ü.txt").exists());
        assert!(f.cli().stash_list(&f.repo).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn without_untracked_the_new_file_stays() {
        let f = Fixture::with_commit().await;
        f.write("README.md", "changed\n");
        f.write("new.txt", "new\n");
        ops(&f)
            .stash_push(&f.repo, None, false, &CancelToken::new())
            .await
            .unwrap();
        assert!(f.repo.join("new.txt").exists());
    }

    #[tokio::test]
    async fn nothing_to_stash_is_not_an_error() {
        let f = Fixture::with_commit().await;
        let created = ops(&f)
            .stash_push(&f.repo, None, false, &CancelToken::new())
            .await
            .unwrap();
        assert!(!created);
    }

    #[tokio::test]
    async fn apply_keeps_and_drop_removes_the_entry() {
        let f = Fixture::with_commit().await;
        f.write("README.md", "one\n");
        let ops = ops(&f);
        let cancel = CancelToken::new();
        ops.stash_push(&f.repo, None, false, &cancel).await.unwrap();
        let entry = f.cli().stash_list(&f.repo).await.unwrap().remove(0);

        ops.stash_apply(&f.repo, 0, &entry.commit, &cancel)
            .await
            .unwrap();
        assert_eq!(f.cli().stash_list(&f.repo).await.unwrap().len(), 1);

        ops.stash_drop(&f.repo, 0, &entry.commit, &cancel)
            .await
            .unwrap();
        assert!(f.cli().stash_list(&f.repo).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn refuses_a_stale_index() {
        let f = Fixture::with_commit().await;
        let ops = ops(&f);
        let cancel = CancelToken::new();
        f.write("README.md", "one\n");
        ops.stash_push(&f.repo, None, false, &cancel).await.unwrap();
        let old = f.cli().stash_list(&f.repo).await.unwrap().remove(0);
        // A new entry moves the old one to index 1.
        f.write("README.md", "two\n");
        ops.stash_push(&f.repo, None, false, &cancel).await.unwrap();

        let err = ops
            .stash_drop(&f.repo, 0, &old.commit, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::Stale(_)), "{err:?}");
        assert_eq!(f.cli().stash_list(&f.repo).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_pop_with_conflicts_keeps_the_entry() {
        let f = Fixture::with_commit().await;
        let ops = ops(&f);
        let cancel = CancelToken::new();
        f.write("README.md", "stashed\n");
        ops.stash_push(&f.repo, None, false, &cancel).await.unwrap();
        f.commit(&[("README.md", "committed\n")], "Other").await;
        let entry = f.cli().stash_list(&f.repo).await.unwrap().remove(0);

        let result = ops
            .stash_pop(&f.repo, 0, &entry.commit, &cancel)
            .await
            .unwrap();
        assert_eq!(result, ApplyOutcome::Conflicts);
        assert_eq!(f.cli().stash_list(&f.repo).await.unwrap().len(), 1);
    }
}
