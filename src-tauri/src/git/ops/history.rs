//! Changes to the history: merge, cherry-pick, revert and reset, and abort
//! of a merge, cherry-pick or revert that stopped on conflicts.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::Ops;
use crate::git::{CancelToken, GitCli, GitError, Sequence};

/// The result of a change that can stop on conflicts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ApplyOutcome {
    Done,
    /// Git stopped with conflicts. The user resolves them and commits, or
    /// aborts.
    Conflicts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResetMode {
    /// Moves the branch. The index and the files stay.
    Soft,
    /// Moves the branch and resets the index. The files stay.
    Mixed,
    /// Moves the branch and resets the index and the files. Changes are lost.
    Hard,
}

impl Ops {
    /// Merges `refname` (a full ref name or a commit) into the current
    /// branch. Fast-forward follows `merge.ff`, unless `no_ff` asks for a
    /// merge commit.
    pub async fn merge(
        &self,
        repo: &Path,
        refname: &str,
        no_ff: bool,
        cancel: &CancelToken,
    ) -> Result<ApplyOutcome, GitError> {
        check_rev(refname)?;
        self.mutate(repo, "merge", cancel, |git| async move {
            let mut args = vec!["merge", "--no-edit"];
            if no_ff {
                args.push("--no-ff");
            }
            args.extend(["--end-of-options", refname]);
            outcome(&git, repo, git.run(Some(repo), args).await).await
        })
        .await
    }

    /// Applies the changes of one commit on top of `HEAD`.
    pub async fn cherry_pick(
        &self,
        repo: &Path,
        commit: &str,
        cancel: &CancelToken,
    ) -> Result<ApplyOutcome, GitError> {
        check_oid(commit)?;
        let mainline = self.mainline(repo, commit).await?;
        self.mutate(repo, "cherry-pick", cancel, |git| async move {
            let mut args = vec!["cherry-pick"];
            args.extend(mainline);
            args.extend(["--end-of-options", commit]);
            outcome(&git, repo, git.run(Some(repo), args).await).await
        })
        .await
    }

    /// Makes a new commit that undoes one commit.
    pub async fn revert(
        &self,
        repo: &Path,
        commit: &str,
        cancel: &CancelToken,
    ) -> Result<ApplyOutcome, GitError> {
        check_oid(commit)?;
        let mainline = self.mainline(repo, commit).await?;
        self.mutate(repo, "revert", cancel, |git| async move {
            let mut args = vec!["revert", "--no-edit"];
            args.extend(mainline);
            args.extend(["--end-of-options", commit]);
            outcome(&git, repo, git.run(Some(repo), args).await).await
        })
        .await
    }

    /// Stops a merge, cherry-pick or revert and goes back to the state
    /// before it.
    pub async fn abort(
        &self,
        repo: &Path,
        sequence: Sequence,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        let command = match sequence {
            Sequence::Merge => "merge",
            Sequence::CherryPick => "cherry-pick",
            Sequence::Revert => "revert",
        };
        self.mutate(repo, "abort", cancel, |git| async move {
            git.run(Some(repo), [command, "--abort"]).await?;
            Ok(())
        })
        .await
    }

    /// Moves the current branch (or a detached `HEAD`) to `commit`. Hard
    /// loses uncommitted changes in tracked files; the UI must confirm.
    pub async fn reset(
        &self,
        repo: &Path,
        commit: &str,
        mode: ResetMode,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        check_oid(commit)?;
        let flag = match mode {
            ResetMode::Soft => "--soft",
            ResetMode::Mixed => "--mixed",
            ResetMode::Hard => "--hard",
        };
        let name = match mode {
            ResetMode::Hard => "reset-hard",
            _ => "reset",
        };
        self.mutate(repo, name, cancel, |git| async move {
            // `--` ends the revision; without it a file named like the hash
            // would be ambiguous.
            git.run(Some(repo), ["reset", "--quiet", flag, commit, "--"])
                .await?;
            Ok(())
        })
        .await
    }

    /// `--mainline=1` for a merge commit, which needs a parent to compare to.
    async fn mainline(&self, repo: &Path, commit: &str) -> Result<Option<&'static str>, GitError> {
        let out = self
            .git
            .run(
                Some(repo),
                ["rev-list", "--parents", "-n", "1", commit, "--"],
            )
            .await?;
        let parents = out
            .stdout_string()?
            .split_whitespace()
            .count()
            .saturating_sub(1);
        Ok((parents > 1).then_some("--mainline=1"))
    }
}

/// Turns a failure with conflicts into [`ApplyOutcome::Conflicts`].
async fn outcome<T>(
    git: &GitCli,
    repo: &Path,
    result: Result<T, GitError>,
) -> Result<ApplyOutcome, GitError> {
    match result {
        Ok(_) => Ok(ApplyOutcome::Done),
        Err(err @ GitError::Failed { .. }) => {
            if has_conflicts(git, repo).await? {
                Ok(ApplyOutcome::Conflicts)
            } else {
                Err(err)
            }
        }
        Err(err) => Err(err),
    }
}

/// True if the index has unmerged entries.
pub(crate) async fn has_conflicts(git: &GitCli, repo: &Path) -> Result<bool, GitError> {
    let out = git
        .run(Some(repo), ["ls-files", "--unmerged", "-z"])
        .await?;
    Ok(!out.stdout.is_empty())
}

fn check_oid(commit: &str) -> Result<(), GitError> {
    if commit.len() >= 4 && commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(GitError::InvalidArgument(format!(
            "{commit} is not a commit hash"
        )))
    }
}

/// A full ref name or a commit hash.
fn check_rev(rev: &str) -> Result<(), GitError> {
    if rev.starts_with("refs/") {
        Ok(())
    } else {
        check_oid(rev)
    }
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

    async fn subject(f: &Fixture) -> String {
        f.git(&["log", "-1", "--format=%s"]).await.trim().to_owned()
    }

    #[tokio::test]
    async fn merge_fast_forwards_or_makes_a_merge_commit() {
        let f = Fixture::with_commit().await;
        f.git(&["switch", "--quiet", "-c", "feature/ü"]).await;
        let tip = f.commit(&[("f.txt", "f\n")], "Feature").await;
        f.git(&["switch", "--quiet", "main"]).await;
        let cancel = CancelToken::new();

        let result = ops(&f)
            .merge(&f.repo, "refs/heads/feature/ü", false, &cancel)
            .await
            .unwrap();
        assert_eq!(result, ApplyOutcome::Done);
        assert_eq!(f.head().await, tip);

        let g = Fixture::with_commit().await;
        g.git(&["switch", "--quiet", "-c", "x"]).await;
        g.commit(&[("x.txt", "x\n")], "X").await;
        g.git(&["switch", "--quiet", "main"]).await;
        ops(&g)
            .merge(&g.repo, "refs/heads/x", true, &cancel)
            .await
            .unwrap();
        let parents = g.git(&["rev-list", "--parents", "-n1", "HEAD"]).await;
        assert_eq!(parents.split_whitespace().count(), 3);
    }

    #[tokio::test]
    async fn a_merge_conflict_is_an_outcome_and_can_be_aborted() {
        let f = Fixture::with_commit().await;
        let before = f.head().await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        f.commit(&[("README.md", "theirs\n")], "Theirs").await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.commit(&[("README.md", "ours\n")], "Ours").await;
        let ours = f.head().await;
        let ops = ops(&f);
        let cancel = CancelToken::new();

        let result = ops
            .merge(&f.repo, "refs/heads/other", false, &cancel)
            .await
            .unwrap();
        assert_eq!(result, ApplyOutcome::Conflicts);

        ops.abort(&f.repo, Sequence::Merge, &cancel).await.unwrap();
        assert_eq!(f.head().await, ours);
        assert_ne!(ours, before);
        assert!(!has_conflicts(&f.cli(), &f.repo).await.unwrap());
    }

    #[tokio::test]
    async fn cherry_pick_and_revert_one_commit() {
        let f = Fixture::with_commit().await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        let pick = f.commit(&[("p.txt", "p\n")], "Pick me").await;
        f.git(&["switch", "--quiet", "main"]).await;
        let ops = ops(&f);
        let cancel = CancelToken::new();

        ops.cherry_pick(&f.repo, &pick, &cancel).await.unwrap();
        assert_eq!(subject(&f).await, "Pick me");
        assert!(f.repo.join("p.txt").exists());

        let head = f.head().await;
        ops.revert(&f.repo, &head, &cancel).await.unwrap();
        assert!(subject(&f).await.starts_with("Revert"));
        assert!(!f.repo.join("p.txt").exists());
    }

    #[tokio::test]
    async fn a_cherry_pick_conflict_is_an_outcome_and_can_be_aborted() {
        let f = Fixture::with_commit().await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        let pick = f.commit(&[("README.md", "theirs\n")], "Theirs").await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.commit(&[("README.md", "ours\n")], "Ours").await;
        let ours = f.head().await;
        let ops = ops(&f);
        let cancel = CancelToken::new();

        let result = ops.cherry_pick(&f.repo, &pick, &cancel).await.unwrap();
        assert_eq!(result, ApplyOutcome::Conflicts);
        ops.abort(&f.repo, Sequence::CherryPick, &cancel)
            .await
            .unwrap();
        assert_eq!(f.head().await, ours);
    }

    #[tokio::test]
    async fn reverts_a_merge_commit_against_its_first_parent() {
        let f = Fixture::with_commit().await;
        f.git(&["switch", "--quiet", "-c", "x"]).await;
        f.commit(&[("x.txt", "x\n")], "X").await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.git(&["merge", "--quiet", "--no-ff", "--no-edit", "x"])
            .await;
        let merge = f.head().await;

        ops(&f)
            .revert(&f.repo, &merge, &CancelToken::new())
            .await
            .unwrap();
        assert!(!f.repo.join("x.txt").exists());
    }

    #[tokio::test]
    async fn reset_modes_keep_or_drop_changes() {
        let f = Fixture::with_commit().await;
        let first = f.head().await;
        f.commit(&[("README.md", "two\n")], "Two").await;
        let ops = ops(&f);
        let cancel = CancelToken::new();

        ops.reset(&f.repo, &first, ResetMode::Soft, &cancel)
            .await
            .unwrap();
        assert_eq!(f.head().await, first);
        // Soft: the change of "Two" is staged.
        let staged = f.git(&["diff", "--cached", "--name-only"]).await;
        assert_eq!(staged.trim(), "README.md");

        ops.reset(&f.repo, &first, ResetMode::Mixed, &cancel)
            .await
            .unwrap();
        assert!(f.git(&["diff", "--cached", "--name-only"]).await.is_empty());
        assert_eq!(f.git(&["diff", "--name-only"]).await.trim(), "README.md");

        ops.reset(&f.repo, &first, ResetMode::Hard, &cancel)
            .await
            .unwrap();
        assert!(f.git(&["status", "--porcelain"]).await.is_empty());
    }

    #[tokio::test]
    async fn head_info_names_the_stopped_sequence_and_reset_preview_counts() {
        let f = Fixture::with_commit().await;
        let first = f.head().await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        let pick = f.commit(&[("README.md", "theirs\n")], "Theirs").await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.commit(&[("README.md", "ours\n")], "Ours").await;
        ops(&f)
            .cherry_pick(&f.repo, &pick, &CancelToken::new())
            .await
            .unwrap();

        let info = f.cli().head_info(&f.repo).await.unwrap();
        assert_eq!(info.sequence, Some(Sequence::CherryPick));
        assert!(!info.merging);
        assert!(info.sequence_message.unwrap().starts_with("Theirs"));

        let preview = f.cli().reset_preview(&f.repo, &first).await.unwrap();
        assert_eq!(preview.commits_left, 1);
        assert_eq!(preview.changed_files, ["README.md"]);
    }

    #[tokio::test]
    async fn rejects_revisions_that_could_be_options() {
        let f = Fixture::with_commit().await;
        let ops = ops(&f);
        let cancel = CancelToken::new();
        assert!(ops.merge(&f.repo, "--abort", false, &cancel).await.is_err());
        assert!(ops.cherry_pick(&f.repo, "-e", &cancel).await.is_err());
        assert!(
            ops.reset(&f.repo, "--hard", ResetMode::Soft, &cancel)
                .await
                .is_err()
        );
    }
}
