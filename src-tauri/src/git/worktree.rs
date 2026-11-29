//! Reads of the working tree and the index: file diffs and commit info.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{
    DiffLine, FileDiff, GitCli, GitError, Hunk, LineKind, MAX_DIFF_LINES, PatchParser, RawPatch,
    RepoPath,
};

/// Which change of a file to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiffSide {
    /// Index to working tree (`git diff`).
    Unstaged,
    /// `HEAD` to index (`git diff --cached`).
    Staged,
}

/// Git reads at most this many bytes of a file to find out if it is binary.
const BINARY_CHECK_BYTES: usize = 8000;

/// What the commit editor needs to know about `HEAD`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadInfo {
    /// The full message of `HEAD`. `None` before the first commit.
    pub message: Option<String>,
    /// Remote branches that contain `HEAD`, for example `origin/main`.
    /// Amending such a commit rewrites history that others may have.
    pub pushed_to: Vec<String>,
    /// A merge is in progress (`MERGE_HEAD` exists).
    pub merging: bool,
    /// A merge, cherry-pick or revert stopped on conflicts and can be
    /// aborted. A rebase in progress is not shown (Canopy does not rebase).
    pub sequence: Option<Sequence>,
    /// The message Git prepared for the commit that ends the sequence
    /// (`.git/MERGE_MSG`), without comment lines.
    pub sequence_message: Option<String>,
}

/// What stopped with conflicts and can be aborted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sequence {
    Merge,
    CherryPick,
    Revert,
}

/// What a reset to a commit changes, for the confirmation dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetPreview {
    /// Commits that are on `HEAD` but not on the target. After the reset,
    /// no branch may contain them (the reflog and the journal still do).
    pub commits_left: u64,
    /// Tracked files with uncommitted changes, staged or not. A hard reset
    /// loses these changes.
    pub changed_files: Vec<String>,
    pub files_truncated: bool,
}

/// At most this many changed files are listed in a reset preview.
const MAX_PREVIEW_FILES: usize = 500;

impl GitCli {
    /// The diff of one file in the working tree or the index, for display.
    ///
    /// Give `old_path` for a staged rename, so Git pairs the two paths.
    pub async fn worktree_diff(
        &self,
        repo: &Path,
        side: DiffSide,
        path: &RepoPath,
        old_path: Option<&RepoPath>,
    ) -> Result<FileDiff, GitError> {
        let (bytes, truncated) = self.diff_bytes(repo, side, path, old_path).await?;
        let mut parser = PatchParser::new(MAX_DIFF_LINES);
        for line in bytes.split_inclusive(|&b| b == b'\n') {
            if !parser.push_line(&String::from_utf8_lossy(line)) {
                break;
            }
        }
        let mut diff = parser.finish();
        diff.truncated |= truncated;
        Ok(diff)
    }

    /// The diff of one file with its exact bytes, for hunk and line staging.
    pub async fn raw_patch(
        &self,
        repo: &Path,
        side: DiffSide,
        path: &RepoPath,
    ) -> Result<RawPatch, GitError> {
        let (bytes, truncated) = self.diff_bytes(repo, side, path, None).await?;
        if truncated {
            return Err(GitError::InvalidArgument(format!(
                "the diff has more than {MAX_DIFF_LINES} lines; stage the whole file instead"
            )));
        }
        RawPatch::parse(&bytes)
    }

    /// Runs `git diff` for one file and reads at most [`MAX_DIFF_LINES`]
    /// lines (plus the file header). Returns the bytes and whether Git was
    /// stopped at the limit.
    async fn diff_bytes(
        &self,
        repo: &Path,
        side: DiffSide,
        path: &RepoPath,
        old_path: Option<&RepoPath>,
    ) -> Result<(Vec<u8>, bool), GitError> {
        let mut args: Vec<OsString> = [
            "diff",
            "-p",
            "--no-color",
            "--no-ext-diff",
            // The patch must show the real content, not a converted view.
            "--no-textconv",
            // `git apply` expects these prefixes; user settings like
            // `diff.noprefix` would change them.
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ]
        .map(OsString::from)
        .into();
        match (side, old_path) {
            (DiffSide::Unstaged, _) => args.push("--no-renames".into()),
            (DiffSide::Staged, Some(_)) => args.extend(["--cached".into(), "-M".into()]),
            (DiffSide::Staged, None) => {
                args.extend(["--cached".into(), "--no-renames".into()]);
            }
        }
        args.push("--".into());
        args.push(path.to_os()?);
        if let Some(old) = old_path {
            args.push(old.to_os()?);
        }

        let mut process = self.spawn(Some(repo), args)?;
        let mut bytes = Vec::new();
        // The file header has a few lines; allow some on top of the limit.
        let max_lines = MAX_DIFF_LINES + 16;
        let mut lines = 0;
        loop {
            let read = process.read_until(b'\n', &mut bytes).await?;
            if read == 0 {
                break;
            }
            lines += 1;
            if lines > max_lines {
                // Dropping the process stops Git.
                return Ok((bytes, true));
            }
        }
        process.finish().await?;
        Ok((bytes, false))
    }

    /// Information about `HEAD` for the commit editor.
    pub async fn head_info(&self, repo: &Path) -> Result<HeadInfo, GitError> {
        let merging = self.has_ref(repo, "MERGE_HEAD").await?;
        let sequence = if merging {
            Some(Sequence::Merge)
        } else if self.has_ref(repo, "CHERRY_PICK_HEAD").await? {
            Some(Sequence::CherryPick)
        } else if self.has_ref(repo, "REVERT_HEAD").await? {
            Some(Sequence::Revert)
        } else {
            None
        };
        let sequence_message = match sequence {
            Some(_) => self.prepared_message(repo).await?,
            None => None,
        };
        if self.head_commit(repo).await?.is_none() {
            return Ok(HeadInfo {
                message: None,
                pushed_to: Vec::new(),
                merging,
                sequence,
                sequence_message,
            });
        }
        let message = self
            .run(
                Some(repo),
                [
                    "log",
                    "-1",
                    "--no-show-signature",
                    "--encoding=UTF-8",
                    "--format=%B",
                    "HEAD",
                    "--",
                ],
            )
            .await?;
        let message = String::from_utf8_lossy(&message.stdout)
            .trim_end()
            .to_owned();
        let pushed = self
            .run(
                Some(repo),
                [
                    "branch",
                    "--remotes",
                    "--contains",
                    "HEAD",
                    "--format=%(refname:short)",
                ],
            )
            .await?;
        let pushed_to = String::from_utf8_lossy(&pushed.stdout)
            .lines()
            .map(str::trim)
            // `origin/HEAD` is a pointer, not a branch.
            .filter(|name| !name.is_empty() && !name.ends_with("/HEAD"))
            .map(str::to_owned)
            .collect();
        Ok(HeadInfo {
            message: Some(message),
            pushed_to,
            merging,
            sequence,
            sequence_message,
        })
    }

    /// Reads `MERGE_MSG` and drops the `#` lines that Git adds as help.
    async fn prepared_message(&self, repo: &Path) -> Result<Option<String>, GitError> {
        let out = self
            .run(Some(repo), ["rev-parse", "--git-path", "MERGE_MSG"])
            .await?;
        let path = repo.join(out.stdout_string()?.trim_end_matches(['\r', '\n']));
        let Ok(text) = std::fs::read_to_string(path) else {
            return Ok(None);
        };
        let text: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
        let text = text.join("\n").trim().to_owned();
        Ok((!text.is_empty()).then_some(text))
    }

    /// True if a pseudo ref such as `MERGE_HEAD` exists.
    async fn has_ref(&self, repo: &Path, name: &str) -> Result<bool, GitError> {
        match self
            .run(Some(repo), ["rev-parse", "--quiet", "--verify", name])
            .await
        {
            Ok(_) => Ok(true),
            Err(GitError::Failed { code: Some(1), .. }) => Ok(false),
            Err(err) => Err(err),
        }
    }

    /// What a reset of `HEAD` to `commit` would change.
    pub async fn reset_preview(&self, repo: &Path, commit: &str) -> Result<ResetPreview, GitError> {
        if !(commit.len() >= 4 && commit.bytes().all(|b| b.is_ascii_hexdigit())) {
            return Err(GitError::InvalidArgument(format!(
                "{commit} is not a commit hash"
            )));
        }
        let range = format!("{commit}..HEAD");
        let out = self
            .run(Some(repo), ["rev-list", "--count", &range, "--"])
            .await?;
        let commits_left = out.stdout_string()?.trim().parse().unwrap_or(0);
        let out = self
            .run(
                Some(repo),
                ["diff", "--name-only", "-z", "--no-renames", "HEAD", "--"],
            )
            .await?;
        let mut changed_files: Vec<String> = out
            .stdout
            .split(|&b| b == 0)
            .filter(|p| !p.is_empty())
            .map(|p| String::from_utf8_lossy(p).into_owned())
            .collect();
        let files_truncated = changed_files.len() > MAX_PREVIEW_FILES;
        changed_files.truncate(MAX_PREVIEW_FILES);
        Ok(ResetPreview {
            commits_left,
            changed_files,
            files_truncated,
        })
    }
}

/// Shows an untracked file as a diff in which every line is added.
///
/// Git has no diff for a file it does not track, so Canopy reads the file.
/// The hunk range is the one `git diff` shows after `git add -N`
/// (`@@ -0,0 +1,n @@`), so line staging can check it.
pub async fn untracked_file_diff(repo: &Path, path: &RepoPath) -> Result<FileDiff, GitError> {
    let file: PathBuf = repo.join(path.to_os()?);
    tokio::task::spawn_blocking(move || read_untracked(&file))
        .await
        .map_err(|err| GitError::Io(std::io::Error::other(err)))?
}

fn read_untracked(file: &Path) -> Result<FileDiff, GitError> {
    let meta = std::fs::symlink_metadata(file)?;
    let bytes = if meta.file_type().is_symlink() {
        // Git stores the target of a link as its content, without a newline.
        let target = std::fs::read_link(file)?;
        target.to_string_lossy().into_owned().into_bytes()
    } else if meta.is_dir() {
        // A nested repository or an empty folder: no content to show.
        return Ok(FileDiff::default());
    } else {
        std::fs::read(file)?
    };
    if bytes[..bytes.len().min(BINARY_CHECK_BYTES)].contains(&0) {
        return Ok(FileDiff {
            binary: true,
            ..FileDiff::default()
        });
    }
    if bytes.is_empty() {
        return Ok(FileDiff::default());
    }

    let mut lines = Vec::new();
    let mut truncated = false;
    for (i, raw) in bytes.split_inclusive(|&b| b == b'\n').enumerate() {
        if i == MAX_DIFF_LINES {
            truncated = true;
            break;
        }
        let no_newline = !raw.ends_with(b"\n");
        let text = raw.strip_suffix(b"\n").unwrap_or(raw);
        let text = text.strip_suffix(b"\r").unwrap_or(text);
        lines.push(DiffLine {
            kind: LineKind::Added,
            old_line: None,
            new_line: Some(i as u32 + 1),
            text: String::from_utf8_lossy(text).into_owned(),
            no_newline,
        });
    }
    let total = if truncated {
        bytes.split_inclusive(|&b| b == b'\n').count() as u32
    } else {
        lines.len() as u32
    };
    Ok(FileDiff {
        binary: false,
        hunks: vec![Hunk {
            old_start: 0,
            old_lines: 0,
            new_start: 1,
            new_lines: total,
            section: String::new(),
            lines,
        }],
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::Fixture;

    fn changed(diff: &FileDiff) -> Vec<(LineKind, &str)> {
        diff.hunks
            .iter()
            .flat_map(|h| &h.lines)
            .filter(|l| l.kind != LineKind::Context)
            .map(|l| (l.kind, l.text.as_str()))
            .collect()
    }

    #[tokio::test]
    async fn shows_unstaged_and_staged_changes_separately() {
        let f = Fixture::with_commit().await;
        f.commit(&[("f.txt", "one\n")], "add").await;
        f.write("f.txt", "two\n");
        f.git(&["add", "f.txt"]).await;
        f.write("f.txt", "three\n");
        let git = f.cli();
        let path = RepoPath::new("f.txt");

        let staged = git
            .worktree_diff(&f.repo, DiffSide::Staged, &path, None)
            .await
            .unwrap();
        let unstaged = git
            .worktree_diff(&f.repo, DiffSide::Unstaged, &path, None)
            .await
            .unwrap();

        assert_eq!(
            changed(&staged),
            [(LineKind::Removed, "one"), (LineKind::Added, "two")]
        );
        assert_eq!(
            changed(&unstaged),
            [(LineKind::Removed, "two"), (LineKind::Added, "three")]
        );
    }

    #[tokio::test]
    async fn ignores_the_users_diff_prefix_settings() {
        let f = Fixture::with_commit().await;
        f.git(&["config", "diff.noprefix", "true"]).await;
        f.write("README.md", "changed\n");
        let patch = f
            .cli()
            .raw_patch(&f.repo, DiffSide::Unstaged, &RepoPath::new("README.md"))
            .await
            .unwrap();
        let header = String::from_utf8_lossy(&patch.header);
        assert!(header.contains("--- a/README.md"), "{header}");
    }

    #[tokio::test]
    async fn shows_a_staged_rename() {
        let f = Fixture::with_commit().await;
        f.commit(&[("old.txt", "same\n")], "add").await;
        f.git(&["mv", "old.txt", "new.txt"]).await;
        let diff = f
            .cli()
            .worktree_diff(
                &f.repo,
                DiffSide::Staged,
                &RepoPath::new("new.txt"),
                Some(&RepoPath::new("old.txt")),
            )
            .await
            .unwrap();
        assert!(diff.hunks.is_empty(), "a pure rename has no content change");
    }

    #[tokio::test]
    async fn shows_an_untracked_file_as_added_lines() {
        let f = Fixture::with_commit().await;
        f.write("new.txt", "a\r\nb");
        let diff = untracked_file_diff(&f.repo, &RepoPath::new("new.txt"))
            .await
            .unwrap();
        let hunk = &diff.hunks[0];
        assert_eq!(
            (
                hunk.old_start,
                hunk.old_lines,
                hunk.new_start,
                hunk.new_lines
            ),
            (0, 0, 1, 2)
        );
        assert_eq!(
            changed(&diff),
            [(LineKind::Added, "a"), (LineKind::Added, "b")]
        );
        assert!(hunk.lines[1].no_newline);
    }

    #[tokio::test]
    async fn detects_untracked_binary_files() {
        let f = Fixture::with_commit().await;
        std::fs::write(f.repo.join("bin.dat"), [0u8, 1, 2]).unwrap();
        let diff = untracked_file_diff(&f.repo, &RepoPath::new("bin.dat"))
            .await
            .unwrap();
        assert!(diff.binary);
    }

    #[tokio::test]
    async fn head_info_reports_message_and_pushed_branches() {
        let f = Fixture::with_commit().await;
        f.add_remote("origin").await;
        let info = f.cli().head_info(&f.repo).await.unwrap();
        assert_eq!(info.message.as_deref(), Some("init"));
        assert_eq!(info.pushed_to, ["origin/main"]);
        assert!(!info.merging);

        f.commit(&[("a.txt", "a\n")], "local only").await;
        let info = f.cli().head_info(&f.repo).await.unwrap();
        assert!(info.pushed_to.is_empty());
    }

    #[tokio::test]
    async fn head_info_works_before_the_first_commit() {
        let f = Fixture::new().await;
        let info = f.cli().head_info(&f.repo).await.unwrap();
        assert_eq!(info.message, None);
    }

    #[tokio::test]
    async fn head_info_reports_a_merge_in_progress() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;
        assert!(f.cli().head_info(&f.repo).await.unwrap().merging);
    }
}
