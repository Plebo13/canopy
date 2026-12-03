//! Resolving conflicts: save an edited file, take one side, open the user's
//! merge tool, and continue a merge, cherry-pick or revert. Nothing here
//! depends on the operation, so a rebase can use it later.

use std::ffi::OsString;
use std::path::Path;

use serde::Deserialize;

use super::{ApplyOutcome, Ops};
use crate::git::{CancelToken, GitCli, GitError, RepoPath, Sequence};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    /// The current branch (`HEAD`, stage 2).
    Ours,
    /// The incoming side (stage 3).
    Theirs,
}

impl Ops {
    /// Writes the resolved text of a conflicted file. `text` uses LF line
    /// ends; with `crlf` they become CRLF again. With `mark_resolved` the file
    /// is also staged (`git add`).
    pub async fn save_resolution(
        &self,
        repo: &Path,
        path: &RepoPath,
        text: &str,
        crlf: bool,
        mark_resolved: bool,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        let os_path = path.to_os()?;
        let file = repo.join(&os_path);
        let bytes = if crlf {
            text.replace("\r\n", "\n")
                .replace('\n', "\r\n")
                .into_bytes()
        } else {
            text.as_bytes().to_vec()
        };
        self.mutate(repo, "resolve", cancel, |git| async move {
            tokio::fs::write(&file, bytes).await?;
            if mark_resolved {
                git.run(Some(repo), add(os_path)).await?;
            }
            Ok(())
        })
        .await
    }

    /// Resolves a file by taking one side completely. If that side deleted
    /// the file, the file is deleted (`git rm`).
    pub async fn resolve_side(
        &self,
        repo: &Path,
        path: &RepoPath,
        side: Side,
        cancel: &CancelToken,
    ) -> Result<(), GitError> {
        let os_path = path.to_os()?;
        self.mutate(repo, "resolve-side", cancel, |git| async move {
            let stages = stages(&git, repo, &os_path).await?;
            let (stage, flag) = match side {
                Side::Ours => (2, "--ours"),
                Side::Theirs => (3, "--theirs"),
            };
            if stages.is_empty() {
                return Err(GitError::Stale(
                    "The file has no conflict any more. Look at the changes again.".into(),
                ));
            }
            if stages.contains(&stage) {
                let mut args: Vec<OsString> = vec!["checkout".into(), flag.into(), "--".into()];
                args.push(os_path.clone());
                git.run(Some(repo), args).await?;
                git.run(Some(repo), add(os_path)).await?;
            } else {
                let mut args: Vec<OsString> =
                    vec!["rm".into(), "--quiet".into(), "--force".into(), "--".into()];
                args.push(os_path);
                git.run(Some(repo), args).await?;
            }
            Ok(())
        })
        .await
    }

    /// Opens the user's merge tool on one conflicted file
    /// (`git mergetool --no-prompt`) and waits until it closes. Git runs the
    /// tool from `merge.tool` and `mergetool.<tool>.*` as it is set up;
    /// Canopy changes none of it. If the tool reports success, Git stages
    /// the file. If the file still has a conflict after that, the result is
    /// [`ApplyOutcome::Conflicts`].
    ///
    /// Without `merge.tool`, Git would guess a tool, so this returns
    /// [`GitError::MergeToolNotConfigured`] instead.
    pub async fn mergetool(
        &self,
        repo: &Path,
        path: &RepoPath,
        cancel: &CancelToken,
    ) -> Result<ApplyOutcome, GitError> {
        let os_path = path.to_os()?;
        let tool = self.git.config_value(repo, "merge.tool").await?;
        if tool.is_none_or(|tool| tool.is_empty()) {
            return Err(GitError::MergeToolNotConfigured);
        }
        self.mutate(repo, "mergetool", cancel, |git| async move {
            let mut args: Vec<OsString> =
                vec!["mergetool".into(), "--no-prompt".into(), "--".into()];
            args.push(os_path.clone());
            git.run(Some(repo), args).await?;
            if stages(&git, repo, &os_path).await?.is_empty() {
                Ok(ApplyOutcome::Done)
            } else {
                Ok(ApplyOutcome::Conflicts)
            }
        })
        .await
    }

    /// Ends a merge, cherry-pick or revert after all conflicts are resolved.
    /// Git commits with the message it prepared (`MERGE_MSG`); hooks run.
    /// Canopy has no terminal for an editor, so `GIT_EDITOR` is `true` for
    /// this command: the prepared message is used as it is. To change the
    /// message, commit from the commit editor instead.
    pub async fn continue_sequence(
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
        self.mutate(repo, "continue", cancel, |git| async move {
            git.with_env("GIT_EDITOR", "true")
                .run(Some(repo), [command, "--continue"])
                .await?;
            Ok(())
        })
        .await
    }
}

fn add(path: OsString) -> Vec<OsString> {
    vec!["add".into(), "--".into(), path]
}

/// The index stages (1, 2, 3) that a conflicted path has.
async fn stages(git: &GitCli, repo: &Path, path: &OsString) -> Result<Vec<u8>, GitError> {
    let args: Vec<OsString> = vec![
        "ls-files".into(),
        "--unmerged".into(),
        "-z".into(),
        "--".into(),
        path.clone(),
    ];
    let out = git.run(Some(repo), args).await?;
    Ok(out
        .stdout
        .split(|&b| b == 0)
        .filter_map(|entry| {
            let text = String::from_utf8_lossy(entry);
            let meta = text.split_once('\t')?.0.to_owned();
            meta.rsplit(' ').next()?.parse().ok()
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::git::ops::OpResult;
    use crate::git::ops::tests::MemoryJournal;
    use crate::git::test_support::{Fixture, git_config_path};

    fn ops(f: &Fixture) -> Ops {
        Ops::new(f.cli(), Arc::new(MemoryJournal::default()))
    }

    fn path(p: &str) -> RepoPath {
        RepoPath {
            path: p.into(),
            path_bytes: None,
        }
    }

    async fn unmerged(f: &Fixture) -> String {
        f.git(&["diff", "--name-only", "--diff-filter=U"]).await
    }

    #[tokio::test]
    async fn merge_conflict_saved_resolved_and_continued() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;
        let ops = ops(&f);
        let cancel = CancelToken::new();

        ops.save_resolution(
            &f.repo,
            &path("c.txt"),
            "ours\ntheirs\n",
            false,
            true,
            &cancel,
        )
        .await
        .unwrap();
        assert!(unmerged(&f).await.is_empty());
        ops.continue_sequence(&f.repo, Sequence::Merge, &cancel)
            .await
            .unwrap();

        let parents = f.git(&["rev-list", "--parents", "-n1", "HEAD"]).await;
        assert_eq!(parents.split_whitespace().count(), 3);
        let text = std::fs::read_to_string(f.repo.join("c.txt")).unwrap();
        assert_eq!(text, "ours\ntheirs\n");
    }

    #[tokio::test]
    async fn cherry_pick_conflict_resolved_with_theirs_and_continued() {
        let f = Fixture::with_commit().await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        let pick = f.commit(&[("README.md", "theirs\n")], "Theirs").await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.commit(&[("README.md", "ours\n")], "Ours").await;
        let ops = ops(&f);
        let cancel = CancelToken::new();
        assert_eq!(
            ops.cherry_pick(&f.repo, &pick, &cancel).await.unwrap(),
            ApplyOutcome::Conflicts
        );

        let file = f
            .cli()
            .conflict_file(&f.repo, &path("README.md"))
            .await
            .unwrap();
        assert_eq!(file.theirs.as_deref(), Some("theirs\n"));
        ops.resolve_side(&f.repo, &path("README.md"), Side::Theirs, &cancel)
            .await
            .unwrap();
        ops.continue_sequence(&f.repo, Sequence::CherryPick, &cancel)
            .await
            .unwrap();

        let subject = f.git(&["log", "-1", "--format=%s"]).await;
        assert_eq!(subject.trim(), "Theirs");
        let info = f.cli().head_info(&f.repo).await.unwrap();
        assert_eq!(info.sequence, None);
    }

    #[tokio::test]
    async fn revert_conflict_resolved_with_ours() {
        let f = Fixture::with_commit().await;
        let target = f.commit(&[("README.md", "two\n")], "Two").await;
        f.commit(&[("README.md", "three\n")], "Three").await;
        let ops = ops(&f);
        let cancel = CancelToken::new();
        assert_eq!(
            ops.revert(&f.repo, &target, &cancel).await.unwrap(),
            ApplyOutcome::Conflicts
        );

        ops.save_resolution(
            &f.repo,
            &path("README.md"),
            "hello\nthree\n",
            false,
            true,
            &cancel,
        )
        .await
        .unwrap();
        ops.continue_sequence(&f.repo, Sequence::Revert, &cancel)
            .await
            .unwrap();
        let subject = f.git(&["log", "-1", "--format=%s"]).await;
        assert!(subject.starts_with("Revert"), "{subject}");

        // Taking "ours" leaves nothing to commit; Git says so on stdout.
        let g = Fixture::with_commit().await;
        let target = g.commit(&[("README.md", "two\n")], "Two").await;
        g.commit(&[("README.md", "three\n")], "Three").await;
        let ops = super::tests::ops(&g);
        ops.revert(&g.repo, &target, &cancel).await.unwrap();
        ops.resolve_side(&g.repo, &path("README.md"), Side::Ours, &cancel)
            .await
            .unwrap();
        let err = ops
            .continue_sequence(&g.repo, Sequence::Revert, &cancel)
            .await
            .unwrap_err();
        let GitError::Failed { stderr, .. } = err else {
            panic!("{err:?}")
        };
        assert!(!stderr.is_empty());
    }

    #[tokio::test]
    async fn delete_modify_conflict_takes_either_side() {
        for (side, exists) in [(Side::Ours, false), (Side::Theirs, true)] {
            let f = Fixture::with_commit().await;
            f.commit(&[("d.txt", "base\n")], "Add d").await;
            f.git(&["switch", "--quiet", "-c", "other"]).await;
            f.commit(&[("d.txt", "changed\n")], "Change d").await;
            f.git(&["switch", "--quiet", "main"]).await;
            f.git(&["rm", "--quiet", "d.txt"]).await;
            f.commit(&[], "Delete d").await;
            let ops = ops(&f);
            let cancel = CancelToken::new();
            assert_eq!(
                ops.merge(&f.repo, "refs/heads/other", false, &cancel)
                    .await
                    .unwrap(),
                ApplyOutcome::Conflicts
            );

            let file = f
                .cli()
                .conflict_file(&f.repo, &path("d.txt"))
                .await
                .unwrap();
            assert!(!file.has_ours && file.has_theirs);

            ops.resolve_side(&f.repo, &path("d.txt"), side, &cancel)
                .await
                .unwrap();
            assert!(unmerged(&f).await.is_empty(), "{side:?}");
            assert_eq!(f.repo.join("d.txt").exists(), exists, "{side:?}");
        }
    }

    #[tokio::test]
    async fn a_crlf_file_keeps_its_line_endings() {
        let f = Fixture::with_commit().await;
        f.git(&["config", "core.autocrlf", "false"]).await;
        f.commit(&[("w.txt", "a\r\nbase\r\nz\r\n")], "base").await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        f.commit(&[("w.txt", "a\r\ntheirs\r\nz\r\n")], "theirs")
            .await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.commit(&[("w.txt", "a\r\nours\r\nz\r\n")], "ours").await;
        f.git_fails(&["merge", "--no-edit", "other"]).await;

        let file = f
            .cli()
            .conflict_file(&f.repo, &path("w.txt"))
            .await
            .unwrap();
        assert!(file.crlf);
        assert!(!file.working.as_ref().unwrap().contains('\r'));

        ops(&f)
            .save_resolution(
                &f.repo,
                &path("w.txt"),
                "a\nours\ntheirs\nz\n",
                true,
                true,
                &CancelToken::new(),
            )
            .await
            .unwrap();
        let bytes = std::fs::read(f.repo.join("w.txt")).unwrap();
        assert_eq!(bytes, b"a\r\nours\r\ntheirs\r\nz\r\n");
    }

    /// Sets up the merge tool `fake`: a script that gets `$MERGED` and runs
    /// `body`. Git trusts its exit code.
    async fn fake_merge_tool(f: &Fixture, body: &str) {
        let script = f.home.join("fake-tool.sh");
        f.write_script(&script, body);
        let cmd = format!("sh '{}' \"$MERGED\"", git_config_path(&script));
        f.git(&["config", "merge.tool", "fake"]).await;
        f.git(&["config", "mergetool.fake.cmd", &cmd]).await;
        f.git(&["config", "mergetool.fake.trustExitCode", "true"])
            .await;
    }

    #[tokio::test]
    async fn merge_tool_resolves_and_stages_the_file() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;
        fake_merge_tool(&f, r#"printf 'ours\ntheirs\n' > "$1""#).await;
        let journal = Arc::new(MemoryJournal::default());
        let ops = Ops::new(f.cli(), journal.clone());

        let outcome = ops
            .mergetool(&f.repo, &path("c.txt"), &CancelToken::new())
            .await
            .unwrap();

        assert_eq!(outcome, ApplyOutcome::Done);
        let text = std::fs::read_to_string(f.repo.join("c.txt")).unwrap();
        assert_eq!(text, "ours\ntheirs\n");
        assert!(unmerged(&f).await.is_empty());
        let staged = f.git(&["diff", "--cached", "--name-only"]).await;
        assert_eq!(staged.trim(), "c.txt");
        let staged_text = f.git(&["show", ":c.txt"]).await;
        assert_eq!(staged_text, "ours\ntheirs\n");

        let entries = journal.0.lock().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].operation, "mergetool");
        assert_eq!(entries[0].result, OpResult::Ok);
        assert_eq!(
            entries[0].commands[0],
            ["mergetool", "--no-prompt", "--", "c.txt"]
        );
    }

    #[tokio::test]
    async fn merge_tool_failure_keeps_the_conflict_and_git_stderr() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;
        fake_merge_tool(&f, "exit 1").await;

        let err = ops(&f)
            .mergetool(&f.repo, &path("c.txt"), &CancelToken::new())
            .await
            .unwrap_err();

        let GitError::Failed { stderr, .. } = err else {
            panic!("{err:?}")
        };
        assert!(stderr.contains("c.txt"), "{stderr}");
        assert_eq!(unmerged(&f).await.trim(), "c.txt");
    }

    #[tokio::test]
    async fn merge_tool_not_configured_is_a_typed_error() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;
        let journal = Arc::new(MemoryJournal::default());
        let ops = Ops::new(f.cli(), journal.clone());

        let err = ops
            .mergetool(&f.repo, &path("c.txt"), &CancelToken::new())
            .await
            .unwrap_err();

        assert!(matches!(err, GitError::MergeToolNotConfigured), "{err:?}");
        assert_eq!(unmerged(&f).await.trim(), "c.txt");
        assert!(journal.0.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn continue_fails_while_conflicts_remain() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;
        let err = ops(&f)
            .continue_sequence(&f.repo, Sequence::Merge, &CancelToken::new())
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::Failed { .. }), "{err:?}");
    }
}
