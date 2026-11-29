//! Working-tree status: runs `git status --porcelain=v2 -z` and parses it.
//!
//! Format reference: `git help status`, section "Porcelain Format Version 2".

use std::path::Path;

use serde::Serialize;

use super::{GitCli, GitError};

/// At most this many entries are returned. Git is stopped at the limit, so a
/// folder with a million untracked files cannot fill the memory.
pub const MAX_STATUS_ENTRIES: usize = 50_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub branch: BranchStatus,
    pub entries: Vec<StatusEntry>,
    /// There are more than [`MAX_STATUS_ENTRIES`] entries; the rest is left out.
    pub truncated: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchStatus {
    /// Commit of `HEAD`. `None` before the first commit.
    pub oid: Option<String>,
    /// Current branch. `None` when `HEAD` is detached.
    pub head: Option<String>,
    /// Upstream branch, for example `origin/main`.
    pub upstream: Option<String>,
    /// Commits on the branch that are not on the upstream.
    /// `None` if there is no upstream or it is gone.
    pub ahead: Option<u32>,
    /// Commits on the upstream that are not on the branch.
    pub behind: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusEntry {
    pub kind: EntryKind,
    /// Path relative to the top of the working tree, with `/` separators.
    /// Not valid UTF-8 bytes are replaced; use `path_bytes` to send the path
    /// back to Git in that case.
    pub path: String,
    /// The exact bytes of the path, only if they are not valid UTF-8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_bytes: Option<Vec<u8>>,
    /// The old path of a rename or copy.
    pub orig_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orig_path_bytes: Option<Vec<u8>>,
    /// Change between `HEAD` and the index.
    pub staged: EntryState,
    /// Change between the index and the working tree.
    pub unstaged: EntryState,
    /// The entry is a submodule.
    pub submodule: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", content = "conflict", rename_all = "camelCase")]
pub enum EntryKind {
    Ordinary,
    Renamed,
    Copied,
    Unmerged(ConflictKind),
    Untracked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryState {
    Unmodified,
    Modified,
    TypeChanged,
    Added,
    Deleted,
    Renamed,
    Copied,
    Unmerged,
    Untracked,
}

/// The kind of a merge conflict, from the `XY` code of an unmerged entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictKind {
    BothDeleted,
    AddedByUs,
    DeletedByThem,
    AddedByThem,
    DeletedByUs,
    BothAdded,
    BothModified,
}

impl GitCli {
    /// Reads the status of the working tree that contains `repo`.
    ///
    /// Untracked files are listed one by one, unless the user set
    /// `status.showUntrackedFiles=no`. The index is not refreshed on disk
    /// (`--no-optional-locks`), so a status never blocks another Git command.
    pub async fn status(&self, repo: &Path) -> Result<Status, GitError> {
        self.status_with_limit(repo, MAX_STATUS_ENTRIES).await
    }

    pub(crate) async fn status_with_limit(
        &self,
        repo: &Path,
        limit: usize,
    ) -> Result<Status, GitError> {
        let untracked = match self.config_value(repo, "status.showUntrackedFiles").await? {
            Some(value) if value.eq_ignore_ascii_case("no") => "--untracked-files=no",
            _ => "--untracked-files=all",
        };
        let mut process = self.spawn(
            Some(repo),
            [
                "--no-optional-locks",
                "status",
                "--porcelain=v2",
                "-z",
                "--branch",
                untracked,
            ],
        )?;

        let mut parser = StatusParser::default();
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let read = process.read_until(0, &mut buf).await?;
            if read == 0 || buf.last() != Some(&0) {
                break;
            }
            buf.pop();
            parser.push(&buf)?;
            if parser.status.entries.len() > limit && !parser.expect_orig_path {
                // Dropping the process stops Git.
                let mut status = parser.finish()?;
                status.entries.truncate(limit);
                status.truncated = true;
                return Ok(status);
            }
        }
        process.finish().await?;
        parser.finish()
    }

    /// Returns the value of a config key, or `None` if it is not set.
    pub(crate) async fn config_value(
        &self,
        repo: &Path,
        key: &str,
    ) -> Result<Option<String>, GitError> {
        match self.run(Some(repo), ["config", "--get", key]).await {
            Ok(out) => Ok(Some(out.stdout_string()?.trim_end().to_owned())),
            // Exit code 1 means the key is not set.
            Err(GitError::Failed { code: Some(1), .. }) => Ok(None),
            Err(err) => Err(err),
        }
    }
}

/// Parses `git status --porcelain=v2 -z --branch` output, one NUL-terminated
/// record at a time.
#[derive(Debug, Default)]
pub struct StatusParser {
    status: Status,
    /// The last entry was a rename or copy; the next record is its old path.
    expect_orig_path: bool,
}

impl StatusParser {
    /// Adds one record (without its NUL terminator).
    pub fn push(&mut self, record: &[u8]) -> Result<(), GitError> {
        if self.expect_orig_path {
            self.expect_orig_path = false;
            let entry = self
                .status
                .entries
                .last_mut()
                .expect("a rename entry comes first");
            let (text, bytes) = path_fields(record);
            entry.orig_path = Some(text);
            entry.orig_path_bytes = bytes;
            return Ok(());
        }
        match record.first() {
            Some(b'#') => self.push_header(record),
            Some(b'1') => self.push_changed(record, 9),
            Some(b'2') => {
                self.push_changed(record, 10)?;
                self.expect_orig_path = true;
                Ok(())
            }
            Some(b'u') => self.push_unmerged(record),
            Some(b'?') => {
                let path = record.get(2..).ok_or_else(|| malformed(record))?;
                let (path, path_bytes) = path_fields(path);
                self.status.entries.push(StatusEntry {
                    kind: EntryKind::Untracked,
                    path,
                    path_bytes,
                    orig_path: None,
                    orig_path_bytes: None,
                    staged: EntryState::Unmodified,
                    unstaged: EntryState::Untracked,
                    submodule: false,
                });
                Ok(())
            }
            // Ignored files only appear with `--ignored`, which Canopy does not pass.
            Some(b'!') => Ok(()),
            _ => Err(malformed(record)),
        }
    }

    /// Returns the result. Fails if a rename was not followed by its old path.
    pub fn finish(self) -> Result<Status, GitError> {
        if self.expect_orig_path {
            return Err(GitError::UnexpectedOutput(
                "status output ended after a rename entry".into(),
            ));
        }
        Ok(self.status)
    }

    fn push_header(&mut self, record: &[u8]) -> Result<(), GitError> {
        let text = String::from_utf8_lossy(record);
        let Some(rest) = text.strip_prefix("# ") else {
            return Err(malformed(record));
        };
        let (key, value) = rest.split_once(' ').unwrap_or((rest, ""));
        let branch = &mut self.status.branch;
        match key {
            "branch.oid" => branch.oid = (value != "(initial)").then(|| value.to_owned()),
            "branch.head" => branch.head = (value != "(detached)").then(|| value.to_owned()),
            "branch.upstream" => branch.upstream = Some(value.to_owned()),
            "branch.ab" => {
                let mut counts = value.split(' ');
                let ahead = counts.next().and_then(|a| a.strip_prefix('+'));
                let behind = counts.next().and_then(|b| b.strip_prefix('-'));
                branch.ahead = ahead.and_then(|n| n.parse().ok());
                branch.behind = behind.and_then(|n| n.parse().ok());
            }
            // Newer Git versions may add headers; ignore unknown ones.
            _ => {}
        }
        Ok(())
    }

    /// `1 XY sub mH mI mW hH hI path` (9 fields) or
    /// `2 XY sub mH mI mW hH hI Xscore path` (10 fields).
    fn push_changed(&mut self, record: &[u8], fields: usize) -> Result<(), GitError> {
        let parts = split_fields(record, fields).ok_or_else(|| malformed(record))?;
        let (staged, unstaged) = xy_states(parts[1]).ok_or_else(|| malformed(record))?;
        let kind = match (fields, parts[8].first()) {
            (10, Some(b'C')) => EntryKind::Copied,
            (10, _) => EntryKind::Renamed,
            _ => EntryKind::Ordinary,
        };
        let (path, path_bytes) = path_fields(parts[fields - 1]);
        self.status.entries.push(StatusEntry {
            kind,
            path,
            path_bytes,
            orig_path: None,
            orig_path_bytes: None,
            staged,
            unstaged,
            submodule: parts[2].first() == Some(&b'S'),
        });
        Ok(())
    }

    /// `u XY sub m1 m2 m3 mW h1 h2 h3 path` (11 fields).
    fn push_unmerged(&mut self, record: &[u8]) -> Result<(), GitError> {
        let parts = split_fields(record, 11).ok_or_else(|| malformed(record))?;
        let conflict = match parts[1] {
            b"DD" => ConflictKind::BothDeleted,
            b"AU" => ConflictKind::AddedByUs,
            b"UD" => ConflictKind::DeletedByThem,
            b"UA" => ConflictKind::AddedByThem,
            b"DU" => ConflictKind::DeletedByUs,
            b"AA" => ConflictKind::BothAdded,
            b"UU" => ConflictKind::BothModified,
            _ => return Err(malformed(record)),
        };
        let (path, path_bytes) = path_fields(parts[10]);
        self.status.entries.push(StatusEntry {
            kind: EntryKind::Unmerged(conflict),
            path,
            path_bytes,
            orig_path: None,
            orig_path_bytes: None,
            staged: EntryState::Unmerged,
            unstaged: EntryState::Unmerged,
            submodule: parts[2].first() == Some(&b'S'),
        });
        Ok(())
    }
}

/// Splits `record` at the first `count - 1` spaces. The last field (the path)
/// keeps its spaces.
fn split_fields(record: &[u8], count: usize) -> Option<Vec<&[u8]>> {
    let parts: Vec<&[u8]> = record.splitn(count, |&b| b == b' ').collect();
    (parts.len() == count).then_some(parts)
}

fn xy_states(xy: &[u8]) -> Option<(EntryState, EntryState)> {
    match xy {
        [x, y] => Some((state(*x)?, state(*y)?)),
        _ => None,
    }
}

fn state(code: u8) -> Option<EntryState> {
    Some(match code {
        b'.' => EntryState::Unmodified,
        b'M' => EntryState::Modified,
        b'T' => EntryState::TypeChanged,
        b'A' => EntryState::Added,
        b'D' => EntryState::Deleted,
        b'R' => EntryState::Renamed,
        b'C' => EntryState::Copied,
        b'U' => EntryState::Unmerged,
        _ => return None,
    })
}

/// The display text of a path, and its bytes if they are not valid UTF-8.
fn path_fields(bytes: &[u8]) -> (String, Option<Vec<u8>>) {
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_owned(), None),
        Err(_) => (
            String::from_utf8_lossy(bytes).into_owned(),
            Some(bytes.to_owned()),
        ),
    }
}

fn malformed(record: &[u8]) -> GitError {
    GitError::UnexpectedOutput(format!(
        "unexpected status line: {}",
        String::from_utf8_lossy(record)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::Fixture;

    fn parse(output: &[u8]) -> Status {
        let mut parser = StatusParser::default();
        let mut records: Vec<&[u8]> = output.split(|&b| b == 0).collect();
        assert_eq!(records.pop(), Some(&b""[..]), "output must end with NUL");
        for record in records {
            parser.push(record).unwrap();
        }
        parser.finish().unwrap()
    }

    const OID: &str = "1111111111111111111111111111111111111111";

    #[test]
    fn parses_headers() {
        let out = format!(
            "# branch.oid {OID}\0# branch.head main\0# branch.upstream origin/main\0\
             # branch.ab +2 -3\0"
        );
        let status = parse(out.as_bytes());
        assert_eq!(
            status.branch,
            BranchStatus {
                oid: Some(OID.into()),
                head: Some("main".into()),
                upstream: Some("origin/main".into()),
                ahead: Some(2),
                behind: Some(3),
            }
        );
    }

    #[test]
    fn parses_initial_and_detached_headers() {
        let status = parse(b"# branch.oid (initial)\0# branch.head (detached)\0");
        assert_eq!(status.branch.oid, None);
        assert_eq!(status.branch.head, None);
    }

    #[test]
    fn parses_all_entry_kinds() {
        let mut out = Vec::new();
        out.extend_from_slice(
            format!("1 .M N... 100644 100644 100644 {OID} {OID} a b.txt\0").as_bytes(),
        );
        out.extend_from_slice(
            format!("2 R. N... 100644 100644 100644 {OID} {OID} R100 new name\0old name\0")
                .as_bytes(),
        );
        out.extend_from_slice(
            format!("u UU N... 100644 100644 100644 100644 {OID} {OID} {OID} c.txt\0").as_bytes(),
        );
        out.extend_from_slice(b"? line\nbreak.txt\0");
        out.extend_from_slice(b"! ignored\0");

        let status = parse(&out);
        let e = &status.entries;
        assert_eq!(e.len(), 4);
        assert_eq!(e[0].path, "a b.txt");
        assert_eq!(
            (e[0].staged, e[0].unstaged),
            (EntryState::Unmodified, EntryState::Modified)
        );
        assert_eq!(e[1].kind, EntryKind::Renamed);
        assert_eq!(e[1].path, "new name");
        assert_eq!(e[1].orig_path.as_deref(), Some("old name"));
        assert_eq!(e[2].kind, EntryKind::Unmerged(ConflictKind::BothModified));
        assert_eq!(e[3].kind, EntryKind::Untracked);
        assert_eq!(e[3].path, "line\nbreak.txt");
    }

    #[test]
    fn keeps_bytes_of_paths_that_are_not_utf8() {
        let status = parse(b"? caf\xe9.txt\0");
        let entry = &status.entries[0];
        assert_eq!(entry.path, "caf\u{fffd}.txt");
        assert_eq!(entry.path_bytes.as_deref(), Some(&b"caf\xe9.txt"[..]));
    }

    #[test]
    fn rejects_malformed_records() {
        let mut parser = StatusParser::default();
        assert!(parser.push(b"1 .M short").is_err());
        assert!(parser.push(b"x unknown").is_err());
        let mut parser = StatusParser::default();
        parser
            .push(format!("2 R. N... 100644 100644 100644 {OID} {OID} R100 new").as_bytes())
            .unwrap();
        assert!(parser.finish().is_err());
    }

    fn find<'a>(status: &'a Status, path: &str) -> &'a StatusEntry {
        status
            .entries
            .iter()
            .find(|e| e.path == path)
            .unwrap_or_else(|| panic!("{path} not in {:?}", status.entries))
    }

    #[tokio::test]
    async fn reads_a_working_tree_with_many_kinds_of_changes() {
        let f = Fixture::with_commit().await;
        f.commit(
            &[
                ("modified.txt", "a\n"),
                ("deleted.txt", "a\n"),
                ("old.txt", "rename me\n"),
            ],
            "files",
        )
        .await;
        f.write("modified.txt", "b\n");
        std::fs::remove_file(f.repo.join("deleted.txt")).unwrap();
        f.git(&["mv", "old.txt", "renamed.txt"]).await;
        f.write("added.txt", "new\n");
        f.git(&["add", "added.txt"]).await;
        f.write("dir/untracked file.txt", "u\n");

        let status = f.cli().status(&f.repo).await.unwrap();

        assert_eq!(status.branch.head.as_deref(), Some("main"));
        assert_eq!(status.branch.oid, Some(f.head().await));
        assert!(!status.truncated);
        assert_eq!(find(&status, "modified.txt").unstaged, EntryState::Modified);
        assert_eq!(find(&status, "deleted.txt").unstaged, EntryState::Deleted);
        assert_eq!(find(&status, "added.txt").staged, EntryState::Added);
        let renamed = find(&status, "renamed.txt");
        assert_eq!(renamed.kind, EntryKind::Renamed);
        assert_eq!(renamed.orig_path.as_deref(), Some("old.txt"));
        assert_eq!(
            find(&status, "dir/untracked file.txt").kind,
            EntryKind::Untracked
        );
    }

    #[tokio::test]
    async fn reads_a_repository_without_commits() {
        let f = Fixture::new().await;
        f.write("first.txt", "1\n");
        let status = f.cli().status(&f.repo).await.unwrap();
        assert_eq!(status.branch.oid, None);
        assert_eq!(status.branch.head.as_deref(), Some("main"));
        assert_eq!(status.entries.len(), 1);
    }

    #[tokio::test]
    async fn reads_a_detached_head() {
        let f = Fixture::with_commit().await;
        let head = f.head().await;
        f.git(&["switch", "--quiet", "--detach", &head]).await;
        let status = f.cli().status(&f.repo).await.unwrap();
        assert_eq!(status.branch.head, None);
        assert_eq!(status.branch.oid, Some(head));
    }

    #[tokio::test]
    async fn reads_ahead_and_behind_counts() {
        let f = Fixture::with_commit().await;
        f.add_remote("origin").await;
        f.commit(&[("a.txt", "a\n")], "ahead 1").await;
        f.commit(&[("b.txt", "b\n")], "ahead 2").await;
        let status = f.cli().status(&f.repo).await.unwrap();
        assert_eq!(status.branch.upstream.as_deref(), Some("origin/main"));
        assert_eq!(
            (status.branch.ahead, status.branch.behind),
            (Some(2), Some(0))
        );
    }

    #[tokio::test]
    async fn reads_a_merge_conflict() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;
        let status = f.cli().status(&f.repo).await.unwrap();
        assert_eq!(
            find(&status, "c.txt").kind,
            EntryKind::Unmerged(ConflictKind::BothModified)
        );
    }

    #[tokio::test]
    async fn respects_show_untracked_files_no() {
        let f = Fixture::with_commit().await;
        f.git(&["config", "status.showUntrackedFiles", "no"]).await;
        f.write("untracked.txt", "u\n");
        let status = f.cli().status(&f.repo).await.unwrap();
        assert!(status.entries.is_empty());
    }

    #[tokio::test]
    async fn stops_at_the_limit() {
        let f = Fixture::with_commit().await;
        for i in 0..5 {
            f.write(&format!("u{i}.txt"), "u\n");
        }
        let status = f.cli().status_with_limit(&f.repo, 3).await.unwrap();
        assert_eq!(status.entries.len(), 3);
        assert!(status.truncated);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn reads_paths_with_newlines_and_backslashes() {
        let f = Fixture::with_commit().await;
        f.write("new\nline.txt", "x\n");
        f.write("back\\slash.txt", "x\n");
        let status = f.cli().status(&f.repo).await.unwrap();
        find(&status, "new\nline.txt");
        find(&status, "back\\slash.txt");
    }

    /// macOS (APFS) and Windows do not allow file names that are not UTF-8.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn reads_paths_that_are_not_utf8() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let f = Fixture::with_commit().await;
        let name = OsStr::from_bytes(b"caf\xe9.txt");
        std::fs::write(f.repo.join(name), "x\n").unwrap();
        let status = f.cli().status(&f.repo).await.unwrap();
        let entry = &status.entries[0];
        assert_eq!(entry.path_bytes.as_deref(), Some(name.as_bytes()));
    }
}
