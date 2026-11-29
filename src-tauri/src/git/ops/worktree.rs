//! Changes to the index and the working tree: stage, unstage, discard,
//! and commit.

use std::ffi::OsString;
use std::path::Path;

use serde::Deserialize;

use super::Ops;
use crate::git::path::to_os_all;
use crate::git::{CancelToken, DiffSide, Direction, GitCli, GitError, HunkSelection, RepoPath};

/// What to do with the selected hunks or lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PatchAction {
    /// Add unstaged changes to the index.
    Stage,
    /// Remove staged changes from the index. The working tree is not changed.
    Unstage,
    /// Undo unstaged changes in the working tree. They are lost.
    Discard,
}

impl Ops {
    /// Stages whole files: changes, new files and deletions.
    pub async fn stage_paths(
        &self,
        repo: &Path,
        paths: &[RepoPath],
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        let paths = to_os_all(paths)?;
        self.mutate(repo, "stage", cancel, |git| async move {
            git.run(Some(repo), with_paths(["add", "--"], paths))
                .await?;
            Ok(())
        })
        .await
    }

    /// Unstages whole files. The working tree is not changed. For a staged
    /// rename, give both the new and the old path.
    pub async fn unstage_paths(
        &self,
        repo: &Path,
        paths: &[RepoPath],
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        let paths = to_os_all(paths)?;
        self.mutate(repo, "unstage", cancel, |git| async move {
            let args = if git.head_commit(repo).await?.is_some() {
                with_paths(["restore", "--staged", "--"], paths)
            } else {
                // Before the first commit there is no HEAD to restore from.
                // `-f` only skips a check; `--cached` never touches files.
                with_paths(["rm", "--cached", "-f", "--quiet", "--"], paths)
            };
            git.run(Some(repo), args).await?;
            Ok(())
        })
        .await
    }

    /// Discards unstaged changes. Tracked files get their staged content
    /// back; untracked files are deleted with `git clean`. Both cannot be
    /// undone; the UI must ask first.
    pub async fn discard_paths(
        &self,
        repo: &Path,
        tracked: &[RepoPath],
        untracked: &[RepoPath],
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        let tracked = to_os_all(tracked)?;
        let untracked = to_os_all(untracked)?;
        self.mutate(repo, "discard", cancel, |git| async move {
            if !tracked.is_empty() {
                git.run(
                    Some(repo),
                    with_paths(["restore", "--worktree", "--"], tracked),
                )
                .await?;
            }
            if !untracked.is_empty() {
                git.run(
                    Some(repo),
                    with_paths(["clean", "-f", "--quiet", "--"], untracked),
                )
                .await?;
            }
            Ok(())
        })
        .await
    }

    /// Stages, unstages or discards selected hunks or lines of one file.
    ///
    /// The diff is read again, the selection is checked against it (see
    /// [`RawPatch::select`](crate::git::RawPatch::select)), and the result is
    /// applied with `git apply`. Set `untracked` for a file Git does not
    /// track yet; it is added with `git add -N` first.
    pub async fn apply_selection(
        &self,
        repo: &Path,
        path: &RepoPath,
        untracked: bool,
        action: PatchAction,
        selections: &[HunkSelection],
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        let name = match action {
            PatchAction::Stage => "stage-lines",
            PatchAction::Unstage => "unstage-lines",
            PatchAction::Discard => "discard-lines",
        };
        if untracked && action != PatchAction::Stage {
            return Err(GitError::InvalidArgument(
                "only staging works on parts of an untracked file".into(),
            ));
        }
        let os_path = path.to_os()?;
        self.mutate(repo, name, cancel, |git| async move {
            if untracked {
                // Record an empty entry, so `git diff` shows the file.
                git.run(
                    Some(repo),
                    with_paths(["add", "--intent-to-add", "--"], [os_path.clone()]),
                )
                .await?;
            }
            let result = apply(&git, repo, path, action, selections).await;
            if result.is_err() && untracked {
                // Leave the file untracked again, as it was before.
                let undo = with_paths(["rm", "--cached", "-f", "--quiet", "--"], [os_path]);
                if let Err(err) = git.run(Some(repo), undo).await {
                    log::warn!("could not undo `git add -N`: {err}");
                }
            }
            result
        })
        .await
    }

    /// Creates a commit with `message`, or replaces `HEAD` with `amend`.
    /// Hooks and signing run as configured. Returns the new commit hash.
    pub async fn commit(
        &self,
        repo: &Path,
        message: &str,
        amend: bool,
        cancel: &CancelToken,
    ) -> Result<String, GitError> {
        if message.trim().is_empty() {
            return Err(GitError::InvalidArgument(
                "the commit message is empty".into(),
            ));
        }
        let input = message.as_bytes().to_vec();
        let name = if amend { "amend" } else { "commit" };
        self.mutate(repo, name, cancel, |git| async move {
            let mut args = vec!["commit", "--file=-"];
            if amend {
                args.push("--amend");
            }
            git.run_with_input(Some(repo), args, input).await?;
            git.head_commit(repo)
                .await?
                .ok_or_else(|| GitError::UnexpectedOutput("no HEAD after commit".into()))
        })
        .await
    }
}

async fn apply(
    git: &GitCli,
    repo: &Path,
    path: &RepoPath,
    action: PatchAction,
    selections: &[HunkSelection],
) -> Result<(), GitError> {
    let side = match action {
        PatchAction::Stage | PatchAction::Discard => DiffSide::Unstaged,
        PatchAction::Unstage => DiffSide::Staged,
    };
    let raw = git.raw_patch(repo, side, path).await?;
    if raw.hunks.is_empty() && !raw.binary {
        return Err(crate::git::patch::changed());
    }
    let direction = match action {
        PatchAction::Stage => Direction::Forward,
        PatchAction::Unstage | PatchAction::Discard => Direction::Reverse,
    };
    let patch = raw.select(selections, direction)?;

    // `--whitespace=nowarn`: `apply.whitespace` is meant for patches from
    // mail. A staged part must keep its exact content.
    let mut args = vec!["apply", "--whitespace=nowarn"];
    match action {
        PatchAction::Stage => args.push("--cached"),
        PatchAction::Unstage => args.extend(["--cached", "--reverse"]),
        PatchAction::Discard => args.push("--reverse"),
    }
    args.push("-");
    git.run_with_input(Some(repo), args, patch).await?;
    Ok(())
}

/// `args` followed by `paths`.
fn with_paths<const N: usize>(
    args: [&str; N],
    paths: impl IntoIterator<Item = OsString>,
) -> Vec<OsString> {
    args.iter().map(OsString::from).chain(paths).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::git::ops::tests::MemoryJournal;
    use crate::git::test_support::Fixture;
    use crate::git::{EntryState, HunkRange, RawPatch, Status, StatusEntry};

    fn ops(f: &Fixture) -> Ops {
        Ops::new(f.cli(), Arc::new(MemoryJournal::default()))
    }

    fn token() -> CancelToken {
        CancelToken::new()
    }

    async fn status(f: &Fixture) -> Status {
        f.cli().status(&f.repo).await.unwrap()
    }

    fn entry<'a>(status: &'a Status, path: &str) -> Option<&'a StatusEntry> {
        status.entries.iter().find(|e| e.path == path)
    }

    async fn staged_content(f: &Fixture, path: &str) -> String {
        f.git(&["show", &format!(":{path}")]).await
    }

    /// The hunks of the current unstaged (or staged) diff.
    async fn hunks(f: &Fixture, side: DiffSide, path: &str) -> RawPatch {
        f.cli()
            .raw_patch(&f.repo, side, &RepoPath::new(path))
            .await
            .unwrap()
    }

    fn select(patch: &RawPatch, hunk: usize, lines: Option<Vec<usize>>) -> HunkSelection {
        HunkSelection {
            hunk,
            range: patch.hunks[hunk].range,
            lines,
        }
    }

    #[tokio::test]
    async fn stages_and_unstages_files() {
        let f = Fixture::with_commit().await;
        f.commit(&[("gone.txt", "x\n")], "add").await;
        f.write("README.md", "changed\n");
        f.write("new.txt", "new\n");
        std::fs::remove_file(f.repo.join("gone.txt")).unwrap();
        let ops = ops(&f);
        let paths = [
            RepoPath::new("README.md"),
            RepoPath::new("new.txt"),
            RepoPath::new("gone.txt"),
        ];

        ops.stage_paths(&f.repo, &paths, &token()).await.unwrap();
        let s = status(&f).await;
        assert_eq!(entry(&s, "README.md").unwrap().staged, EntryState::Modified);
        assert_eq!(entry(&s, "new.txt").unwrap().staged, EntryState::Added);
        assert_eq!(entry(&s, "gone.txt").unwrap().staged, EntryState::Deleted);

        ops.unstage_paths(&f.repo, &paths, &token()).await.unwrap();
        let s = status(&f).await;
        assert!(s.entries.iter().all(|e| e.staged == EntryState::Unmodified));
    }

    #[tokio::test]
    async fn unstages_before_the_first_commit() {
        let f = Fixture::new().await;
        f.write("a.txt", "a\n");
        let ops = ops(&f);
        let paths = [RepoPath::new("a.txt")];
        ops.stage_paths(&f.repo, &paths, &token()).await.unwrap();
        ops.unstage_paths(&f.repo, &paths, &token()).await.unwrap();
        let s = status(&f).await;
        assert_eq!(entry(&s, "a.txt").unwrap().unstaged, EntryState::Untracked);
    }

    #[tokio::test]
    async fn discards_tracked_changes_and_deletes_untracked_files() {
        let f = Fixture::with_commit().await;
        f.write("README.md", "changed\n");
        f.write("junk.txt", "junk\n");
        ops(&f)
            .discard_paths(
                &f.repo,
                &[RepoPath::new("README.md")],
                &[RepoPath::new("junk.txt")],
                &token(),
            )
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(f.repo.join("README.md")).unwrap(),
            "hello\n"
        );
        assert!(!f.repo.join("junk.txt").exists());
    }

    #[tokio::test]
    async fn file_names_are_never_patterns() {
        // `[ab].txt` is a glob that matches `a.txt`. Windows does not allow
        // `*` or `?` in file names, but it allows brackets.
        let f = Fixture::with_commit().await;
        f.write("a.txt", "a\n");
        f.write("[ab].txt", "pattern\n");
        ops(&f)
            .discard_paths(&f.repo, &[], &[RepoPath::new("[ab].txt")], &token())
            .await
            .unwrap();
        assert!(
            f.repo.join("a.txt").exists(),
            "a pattern would delete a.txt"
        );
        assert!(!f.repo.join("[ab].txt").exists());
    }

    #[tokio::test]
    async fn stages_a_single_hunk() {
        let f = Fixture::with_commit().await;
        let lines: String = (1..=20).map(|i| format!("line {i}\n")).collect();
        f.commit(&[("f.txt", &lines)], "add").await;
        let changed = lines
            .replace("line 2\n", "LINE 2\n")
            .replace("line 19\n", "LINE 19\n");
        f.write("f.txt", &changed);

        let patch = hunks(&f, DiffSide::Unstaged, "f.txt").await;
        assert_eq!(patch.hunks.len(), 2);
        ops(&f)
            .apply_selection(
                &f.repo,
                &RepoPath::new("f.txt"),
                false,
                PatchAction::Stage,
                &[select(&patch, 1, None)],
                &token(),
            )
            .await
            .unwrap();

        let staged = staged_content(&f, "f.txt").await;
        assert!(staged.contains("line 2\n") && staged.contains("LINE 19\n"));
    }

    #[tokio::test]
    async fn stages_selected_lines_of_a_mixed_hunk() {
        let f = Fixture::with_commit().await;
        f.commit(&[("f.txt", "a\nb\nc\nd\n")], "add").await;
        f.write("f.txt", "a\nB\nc\nnew\nd\n");
        let patch = hunks(&f, DiffSide::Unstaged, "f.txt").await;
        // One hunk: a, -b, +B, c, +new, d. Stage only `+new` (index 4).
        let kinds: Vec<_> = patch.hunks[0].lines.iter().map(|l| l.kind).collect();
        assert_eq!(kinds.len(), 6, "{kinds:?}");

        ops(&f)
            .apply_selection(
                &f.repo,
                &RepoPath::new("f.txt"),
                false,
                PatchAction::Stage,
                &[select(&patch, 0, Some(vec![4]))],
                &token(),
            )
            .await
            .unwrap();

        assert_eq!(staged_content(&f, "f.txt").await, "a\nb\nc\nnew\nd\n");
        // The working tree keeps all changes.
        assert_eq!(
            std::fs::read_to_string(f.repo.join("f.txt")).unwrap(),
            "a\nB\nc\nnew\nd\n"
        );
    }

    #[tokio::test]
    async fn stages_a_removed_line_only() {
        let f = Fixture::with_commit().await;
        f.commit(&[("f.txt", "a\nb\nc\n")], "add").await;
        f.write("f.txt", "a\nc\nadded\n");
        let patch = hunks(&f, DiffSide::Unstaged, "f.txt").await;
        // a, -b, c, +added: stage `-b` (index 1).
        ops(&f)
            .apply_selection(
                &f.repo,
                &RepoPath::new("f.txt"),
                false,
                PatchAction::Stage,
                &[select(&patch, 0, Some(vec![1]))],
                &token(),
            )
            .await
            .unwrap();
        assert_eq!(staged_content(&f, "f.txt").await, "a\nc\n");
    }

    #[tokio::test]
    async fn unstages_selected_lines() {
        let f = Fixture::with_commit().await;
        f.commit(&[("f.txt", "a\nb\n")], "add").await;
        f.write("f.txt", "a\nb\nc\nd\n");
        f.git(&["add", "f.txt"]).await;
        let patch = hunks(&f, DiffSide::Staged, "f.txt").await;
        // a, b, +c, +d: unstage `+d` (index 3).
        ops(&f)
            .apply_selection(
                &f.repo,
                &RepoPath::new("f.txt"),
                false,
                PatchAction::Unstage,
                &[select(&patch, 0, Some(vec![3]))],
                &token(),
            )
            .await
            .unwrap();
        assert_eq!(staged_content(&f, "f.txt").await, "a\nb\nc\n");
    }

    #[tokio::test]
    async fn discards_selected_lines() {
        let f = Fixture::with_commit().await;
        f.commit(&[("f.txt", "a\nb\n")], "add").await;
        f.write("f.txt", "a\nkeep\nb\ndrop\n");
        let patch = hunks(&f, DiffSide::Unstaged, "f.txt").await;
        // a, +keep, b, +drop: discard `+drop` (index 3).
        ops(&f)
            .apply_selection(
                &f.repo,
                &RepoPath::new("f.txt"),
                false,
                PatchAction::Discard,
                &[select(&patch, 0, Some(vec![3]))],
                &token(),
            )
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(f.repo.join("f.txt")).unwrap(),
            "a\nkeep\nb\n"
        );
    }

    #[tokio::test]
    async fn stages_lines_of_a_file_without_newline_at_the_end() {
        let f = Fixture::with_commit().await;
        f.commit(&[("f.txt", "a\nb")], "add").await;
        f.write("f.txt", "a\nb\nc");
        let patch = hunks(&f, DiffSide::Unstaged, "f.txt").await;
        ops(&f)
            .apply_selection(
                &f.repo,
                &RepoPath::new("f.txt"),
                false,
                PatchAction::Stage,
                &[select(&patch, 0, None)],
                &token(),
            )
            .await
            .unwrap();
        assert_eq!(staged_content(&f, "f.txt").await, "a\nb\nc");
    }

    #[tokio::test]
    async fn stages_lines_of_a_crlf_file() {
        let f = Fixture::with_commit().await;
        f.commit(&[("f.txt", "a\r\nb\r\nc\r\n")], "add").await;
        f.write("f.txt", "a\r\nB\r\nc\r\nnew\r\n");
        let patch = hunks(&f, DiffSide::Unstaged, "f.txt").await;
        // a, -b, +B, c, +new: stage `+new` (index 4) only.
        ops(&f)
            .apply_selection(
                &f.repo,
                &RepoPath::new("f.txt"),
                false,
                PatchAction::Stage,
                &[select(&patch, 0, Some(vec![4]))],
                &token(),
            )
            .await
            .unwrap();
        assert_eq!(staged_content(&f, "f.txt").await, "a\r\nb\r\nc\r\nnew\r\n");
    }

    #[tokio::test]
    async fn stages_lines_of_an_untracked_file() {
        let f = Fixture::with_commit().await;
        f.write("new.txt", "one\ntwo\nthree\n");
        let range = HunkRange {
            old_start: 0,
            old_lines: 0,
            new_start: 1,
            new_lines: 3,
        };
        ops(&f)
            .apply_selection(
                &f.repo,
                &RepoPath::new("new.txt"),
                true,
                PatchAction::Stage,
                &[HunkSelection {
                    hunk: 0,
                    range,
                    lines: Some(vec![0, 2]),
                }],
                &token(),
            )
            .await
            .unwrap();
        assert_eq!(staged_content(&f, "new.txt").await, "one\nthree\n");
    }

    #[tokio::test]
    async fn rejects_a_selection_for_a_changed_file_and_leaves_untracked_files_alone() {
        let f = Fixture::with_commit().await;
        f.write("new.txt", "one\n");
        let stale = HunkRange {
            old_start: 0,
            old_lines: 0,
            new_start: 1,
            new_lines: 5,
        };
        let err = ops(&f)
            .apply_selection(
                &f.repo,
                &RepoPath::new("new.txt"),
                true,
                PatchAction::Stage,
                &[HunkSelection {
                    hunk: 0,
                    range: stale,
                    lines: None,
                }],
                &token(),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::Stale(_)), "{err:?}");
        let s = status(&f).await;
        assert_eq!(
            entry(&s, "new.txt").unwrap().unstaged,
            EntryState::Untracked
        );
    }

    #[tokio::test]
    async fn commits_with_subject_and_body() {
        let f = Fixture::with_commit().await;
        f.write("a.txt", "a\n");
        f.git(&["add", "a.txt"]).await;
        let message = "Add a\n\nThe body.\n#123 stays.";
        let hash = ops(&f)
            .commit(&f.repo, message, false, &token())
            .await
            .unwrap();
        assert_eq!(hash, f.head().await);
        let stored = f.git(&["log", "-1", "--format=%B"]).await;
        assert_eq!(stored.trim_end(), message);
    }

    #[tokio::test]
    async fn amends_the_last_commit() {
        let f = Fixture::with_commit().await;
        let before = f.head().await;
        f.write("a.txt", "a\n");
        f.git(&["add", "a.txt"]).await;
        ops(&f)
            .commit(&f.repo, "init, amended", true, &token())
            .await
            .unwrap();
        let count = f.git(&["rev-list", "--count", "HEAD"]).await;
        assert_eq!(count.trim(), "1");
        assert_ne!(f.head().await, before);
        assert_eq!(
            f.git(&["log", "-1", "--format=%s"]).await.trim(),
            "init, amended"
        );
    }

    #[tokio::test]
    async fn a_failing_hook_in_a_custom_hooks_path_keeps_its_output() {
        let f = Fixture::with_commit().await;
        f.hooks_path(&[("pre-commit", "echo 'lint: 2 problems' \nexit 1")])
            .await;
        f.write("a.txt", "a\n");
        f.git(&["add", "a.txt"]).await;
        let before = f.head().await;

        let err = ops(&f)
            .commit(&f.repo, "Add a", false, &token())
            .await
            .unwrap_err();

        match err {
            // Git sends hook stdout to stderr.
            GitError::Failed { stderr, .. } => {
                assert!(stderr.contains("lint: 2 problems"), "{stderr}")
            }
            other => panic!("unexpected error: {other:?}"),
        }
        assert_eq!(f.head().await, before);
    }

    #[tokio::test]
    async fn a_commit_msg_hook_can_change_the_message() {
        let f = Fixture::with_commit().await;
        f.hooks_path(&[("commit-msg", "printf '\\nSigned-off-by: Hook\\n' >> \"$1\"")])
            .await;
        ops(&f)
            .commit(&f.repo, "Empty change", true, &token())
            .await
            .unwrap();
        let message = f.git(&["log", "-1", "--format=%B"]).await;
        assert!(message.contains("Signed-off-by: Hook"), "{message}");
    }

    /// On Windows the hook's shell outlives the killed Git process and keeps
    /// the temp folder busy. Stopping the whole process tree comes with the
    /// network operations (see the roadmap).
    #[cfg(unix)]
    #[tokio::test]
    async fn cancels_a_commit_while_a_hook_runs() {
        let f = Fixture::with_commit().await;
        let marker = f.home.join("hook-started");
        let marker_arg = marker.to_string_lossy().replace('\\', "/");
        f.hooks_path(&[("pre-commit", &format!("touch '{marker_arg}'\nsleep 30"))])
            .await;
        let before = f.head().await;
        let cancel = token();

        let canceller = {
            let cancel = cancel.clone();
            tokio::task::spawn_blocking(move || {
                while !marker.exists() {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                cancel.cancel();
            })
        };
        let started = std::time::Instant::now();
        let result = ops(&f).commit(&f.repo, "slow", true, &cancel).await;
        canceller.await.unwrap();

        assert!(matches!(result, Err(GitError::Cancelled)), "{result:?}");
        assert!(
            started.elapsed().as_secs() < 20,
            "the cancel did not stop Git"
        );
        assert_eq!(f.head().await, before);
        assert!(
            !f.repo.join(".git/index.lock").exists(),
            "a killed commit must not leave the index locked"
        );
    }

    #[tokio::test]
    async fn refuses_an_empty_message() {
        let f = Fixture::with_commit().await;
        let err = ops(&f)
            .commit(&f.repo, "  \n ", true, &token())
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::InvalidArgument(_)));
    }
}
