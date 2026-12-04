//! File diffs: runs `git diff-tree -p` and parses the unified diff.
//!
//! The parser is independent of where the patch comes from, so working-tree
//! and index diffs can use it later.

use std::path::Path;

use serde::Serialize;

use super::log::validate_full_object_id;
use super::{GitCli, GitError};

/// At most this many diff lines are returned for one file. Git is stopped
/// when the limit is reached, so huge files never load completely.
pub const MAX_DIFF_LINES: usize = 20_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    /// Git reports the file as binary; there are no hunks.
    pub binary: bool,
    pub hunks: Vec<Hunk>,
    /// The diff has more than [`MAX_DIFF_LINES`] lines; the rest is left out.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    /// Text after the second `@@`, often the enclosing function.
    pub section: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: LineKind,
    /// Line number in the old file (not set for added lines).
    pub old_line: Option<u32>,
    /// Line number in the new file (not set for removed lines).
    pub new_line: Option<u32>,
    /// The line without its `+`/`-`/` ` prefix and line ending.
    pub text: String,
    /// The line has no newline at the end of the file.
    pub no_newline: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineKind {
    Context,
    Added,
    Removed,
}

impl GitCli {
    /// Returns the diff of one file in a commit, against `parent` (or
    /// against nothing for a root commit). Give `old_path` for a rename or
    /// copy, so Git pairs the two paths.
    pub async fn commit_file_diff(
        &self,
        repo: &Path,
        commit: &str,
        parent: Option<&str>,
        path: &str,
        old_path: Option<&str>,
    ) -> Result<FileDiff, GitError> {
        validate_full_object_id(commit)?;
        if let Some(parent) = parent {
            validate_full_object_id(parent)?;
        }

        let mut args = vec!["diff-tree", "-p", "-M", "--no-color", "--no-ext-diff"];
        match parent {
            Some(parent) => args.extend([parent, commit]),
            None => args.extend(["--root", "--no-commit-id", commit]),
        }
        args.push("--");
        args.push(path);
        args.extend(old_path);

        let mut process = self.spawn(Some(repo), args)?;
        let mut parser = PatchParser::new(MAX_DIFF_LINES);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if process.read_until(b'\n', &mut buf).await? == 0 {
                break;
            }
            if !parser.push_line(&String::from_utf8_lossy(&buf)) {
                // Limit reached: dropping the process stops Git.
                return Ok(parser.finish());
            }
        }
        process.finish().await?;
        Ok(parser.finish())
    }
}

/// Parses a unified diff line by line.
pub struct PatchParser {
    diff: FileDiff,
    max_lines: usize,
    line_count: usize,
    old_line: u32,
    new_line: u32,
    /// Lines still expected in the current hunk, from its header.
    old_left: u32,
    new_left: u32,
}

impl PatchParser {
    pub fn new(max_lines: usize) -> Self {
        Self {
            diff: FileDiff::default(),
            max_lines,
            line_count: 0,
            old_line: 0,
            new_line: 0,
            old_left: 0,
            new_left: 0,
        }
    }

    /// Adds one line of the patch. Returns `false` when the line limit is
    /// reached and no more lines are wanted.
    pub fn push_line(&mut self, raw: &str) -> bool {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let line = line.strip_suffix('\r').unwrap_or(line);

        let in_hunk = self.old_left > 0 || self.new_left > 0;
        if !in_hunk {
            if let Some(hunk) = parse_hunk_header(line) {
                self.old_line = hunk.old_start;
                self.new_line = hunk.new_start;
                self.old_left = hunk.old_lines;
                self.new_left = hunk.new_lines;
                self.diff.hunks.push(hunk);
            } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
                self.diff.binary = true;
            } else if line.starts_with('\\') {
                self.mark_no_newline();
            }
            // Other lines are file headers (`diff --git`, `index`, `---`, ...).
            return true;
        }

        let (kind, old_line, new_line) = match line.as_bytes().first() {
            Some(b'+') => {
                self.new_left = self.new_left.saturating_sub(1);
                self.new_line += 1;
                (LineKind::Added, None, Some(self.new_line - 1))
            }
            Some(b'-') => {
                self.old_left = self.old_left.saturating_sub(1);
                self.old_line += 1;
                (LineKind::Removed, Some(self.old_line - 1), None)
            }
            Some(b'\\') => {
                self.mark_no_newline();
                return true;
            }
            // A context line. Some tools strip the space of empty lines.
            _ => {
                self.old_left = self.old_left.saturating_sub(1);
                self.new_left = self.new_left.saturating_sub(1);
                self.old_line += 1;
                self.new_line += 1;
                (
                    LineKind::Context,
                    Some(self.old_line - 1),
                    Some(self.new_line - 1),
                )
            }
        };

        if self.line_count == self.max_lines {
            self.diff.truncated = true;
            return false;
        }
        self.line_count += 1;
        let hunk = self.diff.hunks.last_mut().expect("inside a hunk");
        hunk.lines.push(DiffLine {
            kind,
            old_line,
            new_line,
            text: line.get(1..).unwrap_or("").to_owned(),
            no_newline: false,
        });
        true
    }

    pub fn finish(self) -> FileDiff {
        self.diff
    }

    /// Handles `\ No newline at end of file`, which refers to the line before.
    fn mark_no_newline(&mut self) {
        if let Some(line) = self.diff.hunks.last_mut().and_then(|h| h.lines.last_mut()) {
            line.no_newline = true;
        }
    }
}

/// Parses `@@ -12,3 +12,4 @@ fn main() {`. A missing count means 1.
fn parse_hunk_header(line: &str) -> Option<Hunk> {
    let rest = line.strip_prefix("@@ -")?;
    let (ranges, section) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |r: &str| -> Option<(u32, u32)> {
        match r.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((r.parse().ok()?, 1)),
        }
    };
    let (old_start, old_lines) = range(old)?;
    let (new_start, new_lines) = range(new)?;
    Some(Hunk {
        old_start,
        old_lines,
        new_start,
        new_lines,
        section: section.trim().to_owned(),
        lines: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::{git, init_with_commit};

    fn parse(patch: &str, max: usize) -> FileDiff {
        let mut parser = PatchParser::new(max);
        for line in patch.split_inclusive('\n') {
            if !parser.push_line(line) {
                break;
            }
        }
        parser.finish()
    }

    fn texts(diff: &FileDiff) -> Vec<(LineKind, Option<u32>, Option<u32>, &str)> {
        diff.hunks
            .iter()
            .flat_map(|h| &h.lines)
            .map(|l| (l.kind, l.old_line, l.new_line, l.text.as_str()))
            .collect()
    }

    async fn commit(dir: &Path, message: &str) -> (String, String) {
        git(dir, &["add", "--all"]).await;
        git(dir, &["commit", "--quiet", "-m", message]).await;
        let hash = git(dir, &["rev-parse", "HEAD"]).await.trim().to_owned();
        let parent = git(dir, &["rev-parse", "HEAD^"]).await.trim().to_owned();
        (hash, parent)
    }

    #[test]
    fn parses_hunks_with_line_numbers() {
        let patch = "diff --git a/f b/f\n\
                     index 1..2 100644\n\
                     --- a/f\n\
                     +++ b/f\n\
                     @@ -1,3 +1,3 @@ fn main()\n \
                     one\n\
                     -two\n\
                     +TWO\n \
                     three\n";

        let diff = parse(patch, 100);

        assert_eq!(diff.hunks.len(), 1);
        assert_eq!(diff.hunks[0].section, "fn main()");
        assert_eq!(
            texts(&diff),
            [
                (LineKind::Context, Some(1), Some(1), "one"),
                (LineKind::Removed, Some(2), None, "two"),
                (LineKind::Added, None, Some(2), "TWO"),
                (LineKind::Context, Some(3), Some(3), "three"),
            ]
        );
    }

    #[test]
    fn a_removed_line_that_looks_like_a_header_stays_in_the_hunk() {
        let diff = parse("@@ -1,2 +1 @@\n--- not a header\n keep\n", 100);
        assert_eq!(
            texts(&diff),
            [
                (LineKind::Removed, Some(1), None, "-- not a header"),
                (LineKind::Context, Some(2), Some(1), "keep"),
            ]
        );
    }

    #[test]
    fn marks_no_newline_at_end_of_file() {
        let diff = parse(
            "@@ -1 +1 @@\n-old\n\\ No newline at end of file\n+new\n\\ No newline at end of file\n",
            100,
        );
        let lines = &diff.hunks[0].lines;
        assert!(lines[0].no_newline && lines[1].no_newline);
    }

    #[test]
    fn strips_carriage_returns() {
        let diff = parse("@@ -1 +1 @@\r\n-a\r\n+b\r\n", 100);
        assert_eq!(diff.hunks[0].lines[1].text, "b");
    }

    #[test]
    fn stops_at_the_line_limit() {
        let diff = parse("@@ -1,3 +1,3 @@\n a\n b\n c\n", 2);
        assert!(diff.truncated);
        assert_eq!(diff.hunks[0].lines.len(), 2);
    }

    #[test]
    fn detects_binary_files() {
        let diff = parse("diff --git a/x b/x\nBinary files a/x and b/x differ\n", 100);
        assert!(diff.binary && diff.hunks.is_empty());
    }

    #[tokio::test]
    async fn diff_of_a_modified_file() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        std::fs::write(dir.path().join("f.txt"), "one\ntwo\nthree\n").unwrap();
        commit(dir.path(), "add").await;
        std::fs::write(dir.path().join("f.txt"), "one\n2\nthree\n").unwrap();
        let (hash, parent) = commit(dir.path(), "change").await;

        let diff = GitCli::default()
            .commit_file_diff(dir.path(), &hash, Some(&parent), "f.txt", None)
            .await
            .unwrap();

        let changed: Vec<_> = texts(&diff)
            .into_iter()
            .filter(|l| l.0 != LineKind::Context)
            .collect();
        assert_eq!(
            changed,
            [
                (LineKind::Removed, Some(2), None, "two"),
                (LineKind::Added, None, Some(2), "2"),
            ]
        );
    }

    #[tokio::test]
    async fn diff_of_a_file_in_a_root_commit() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "--quiet"]).await;
        std::fs::write(dir.path().join("f.txt"), "hello\n").unwrap();
        git(dir.path(), &["add", "f.txt"]).await;
        git(dir.path(), &["commit", "--quiet", "-m", "root"]).await;
        let hash = git(dir.path(), &["rev-parse", "HEAD"]).await;

        let diff = GitCli::default()
            .commit_file_diff(dir.path(), hash.trim(), None, "f.txt", None)
            .await
            .unwrap();

        assert_eq!(texts(&diff), [(LineKind::Added, None, Some(1), "hello")]);
    }

    #[tokio::test]
    async fn diff_of_a_renamed_and_changed_file() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        let body: String = (1..=20).map(|n| format!("line {n}\n")).collect();
        std::fs::write(dir.path().join("old.txt"), &body).unwrap();
        commit(dir.path(), "add").await;
        std::fs::remove_file(dir.path().join("old.txt")).unwrap();
        std::fs::write(
            dir.path().join("new.txt"),
            body.replace("line 10\n", "ten\n"),
        )
        .unwrap();
        let (hash, parent) = commit(dir.path(), "rename").await;

        let diff = GitCli::default()
            .commit_file_diff(dir.path(), &hash, Some(&parent), "new.txt", Some("old.txt"))
            .await
            .unwrap();

        // A rename shows only the changed line, not a full delete and add.
        let changed: Vec<_> = texts(&diff)
            .into_iter()
            .filter(|l| l.0 != LineKind::Context)
            .map(|l| l.3)
            .collect();
        assert_eq!(changed, ["line 10", "ten"]);
    }

    #[tokio::test]
    async fn paths_are_not_patterns() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        // `[b]` is a glob that matches `ab.txt`. Windows does not allow `*` in file names.
        std::fs::write(dir.path().join("a[b].txt"), "brackets\n").unwrap();
        std::fs::write(dir.path().join("ab.txt"), "other\n").unwrap();
        let (hash, parent) = commit(dir.path(), "add").await;

        let diff = GitCli::default()
            .commit_file_diff(dir.path(), &hash, Some(&parent), "a[b].txt", None)
            .await
            .unwrap();

        assert_eq!(texts(&diff), [(LineKind::Added, None, Some(1), "brackets")]);
    }

    #[tokio::test]
    async fn binary_file_has_no_hunks() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        std::fs::write(dir.path().join("b.bin"), [0u8, 1, 2, 0, 255]).unwrap();
        let (hash, parent) = commit(dir.path(), "add").await;

        let diff = GitCli::default()
            .commit_file_diff(dir.path(), &hash, Some(&parent), "b.bin", None)
            .await
            .unwrap();

        assert!(diff.binary && diff.hunks.is_empty());
    }

    #[tokio::test]
    async fn rejects_invalid_revisions() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        let err = GitCli::default()
            .commit_file_diff(dir.path(), "abcd", Some("--output=x"), "f", None)
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::InvalidArgument(_)));
    }
}
