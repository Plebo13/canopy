//! Commit history: a paged `git log` stream and commit details.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::cli::GitProcess;
use super::{GitCli, GitError};

/// Fields per commit in [`LOG_FORMAT`], each ended by a NUL byte.
pub(super) const LOG_FIELDS: usize = 10;

/// Hash, parents, author name/email/time, committer name/email/time,
/// subject, refs. `%aN`/`%cN` apply the repository's `.mailmap`.
pub(super) const LOG_FORMAT: &str =
    "--format=%H%x00%P%x00%aN%x00%aE%x00%at%x00%cN%x00%cE%x00%ct%x00%s%x00%D%x00";

/// At most this many changed files are returned for one commit.
const MAX_CHANGED_FILES: usize = 5000;

/// One commit in the history list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    /// Unix time in seconds.
    pub author_time: i64,
    pub committer_name: String,
    pub committer_email: String,
    /// Unix time in seconds.
    pub commit_time: i64,
    pub subject: String,
    pub refs: Vec<RefLabel>,
}

/// A branch, tag or other ref that points to a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefLabel {
    pub kind: RefKind,
    /// Short name, for example `main`, `origin/main` or `v1.0`.
    pub name: String,
    /// True for the branch that `HEAD` points to, and for a detached `HEAD`.
    pub current: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RefKind {
    /// A detached `HEAD`.
    Head,
    Branch,
    Remote,
    Tag,
    Other,
}

/// Which commits a history stream lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LogScope {
    /// Only the commits reachable from `HEAD`.
    #[default]
    Head,
    /// The commits of all branches, remote branches, tags and `HEAD`.
    /// Internal refs (stash, notes, `git maintenance` prefetch) are left out.
    All,
}

/// One page of history.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogPage {
    pub commits: Vec<Commit>,
    /// True when there are no more commits after this page.
    pub done: bool,
}

/// Full information about one commit, for the detail pane.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetails {
    pub hash: String,
    pub parents: Vec<String>,
    /// Full commit message: subject, blank line, body.
    pub message: String,
    /// Changes compared to the first parent (or to nothing for a root commit).
    pub files: Vec<FileChange>,
    /// True when the commit changes more than [`MAX_CHANGED_FILES`] files.
    pub files_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub kind: ChangeKind,
    pub path: String,
    /// The earlier path, for renames and copies.
    pub old_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
    Other,
}

impl ChangeKind {
    /// The kind for a `--name-status` letter, for example `M` or `R`.
    pub(super) fn from_letter(letter: char) -> Self {
        match letter {
            'A' => Self::Added,
            'M' => Self::Modified,
            'D' => Self::Deleted,
            'R' => Self::Renamed,
            'C' => Self::Copied,
            'T' => Self::TypeChanged,
            _ => Self::Other,
        }
    }
}

/// Reads the history page by page.
///
/// The `git log` process starts once and produces output only as fast as
/// pages are read, so a very large history is never held in memory. Dropping
/// the stream stops Git.
#[derive(Debug)]
pub struct LogStream {
    process: Option<GitProcess>,
}

impl LogStream {
    /// Reads up to `max` more commits.
    pub async fn next_page(&mut self, max: usize) -> Result<LogPage, GitError> {
        let mut commits = Vec::new();
        let Some(process) = self.process.as_mut() else {
            return Ok(LogPage {
                commits,
                done: true,
            });
        };

        let mut fields = Vec::with_capacity(LOG_FIELDS);
        let mut buf = Vec::new();
        while commits.len() < max {
            buf.clear();
            let read = match process.read_until(0, &mut buf).await {
                Ok(read) => read,
                Err(err) => {
                    self.process = None;
                    return Err(err);
                }
            };
            if read == 0 || buf.last() != Some(&0) {
                // End of output. Only the newline after the last record is left.
                let process = self.process.take().expect("process is present");
                process.finish().await?;
                return Ok(LogPage {
                    commits,
                    done: true,
                });
            }
            buf.pop();
            fields.push(String::from_utf8_lossy(&buf).into_owned());
            if fields.len() == LOG_FIELDS {
                commits.push(parse_commit(&fields));
                fields.clear();
            }
        }
        Ok(LogPage {
            commits,
            done: false,
        })
    }
}

impl GitCli {
    /// Starts reading the history of `scope`, newest first.
    ///
    /// Uses `--date-order`, so a commit always comes before its parents (the
    /// branch graph needs this). A repository without commits gives an empty
    /// history.
    pub async fn log(&self, repo: &Path, scope: LogScope) -> Result<LogStream, GitError> {
        let mut args = vec![
            "log",
            "--date-order",
            "--decorate=full",
            "--no-color",
            "--no-show-signature",
            "--encoding=UTF-8",
            LOG_FORMAT,
        ];
        let head_has_commit = self.head_commit(repo).await?.is_some();
        if scope == LogScope::All {
            // Name the user-facing namespaces instead of `--all`, so internal
            // refs (`refs/stash`, `refs/notes/*`, `refs/prefetch/*`, and any
            // that tools add later) never show. Without matching refs, Git
            // lists nothing; it does not fall back to `HEAD`.
            args.extend(["--branches", "--remotes", "--tags"]);
        } else if !head_has_commit {
            return Ok(LogStream { process: None });
        }
        // Also for `All`: a detached `HEAD` may be on no branch.
        if head_has_commit {
            args.push("HEAD");
        }
        args.push("--");
        let process = self.spawn(Some(repo), args)?;
        Ok(LogStream {
            process: Some(process),
        })
    }

    /// Returns the full hash of `HEAD`, or `None` if there are no commits yet.
    pub async fn head_commit(&self, repo: &Path) -> Result<Option<String>, GitError> {
        match self
            .run(Some(repo), ["rev-parse", "--verify", "--quiet", "HEAD"])
            .await
        {
            Ok(out) => Ok(Some(out.stdout_string()?.trim().to_owned())),
            // Exit code 1 with `--verify --quiet` means HEAD has no commit.
            Err(GitError::Failed { code: Some(1), .. }) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Returns the message and the changed files of one commit.
    pub async fn commit_details(&self, repo: &Path, hash: &str) -> Result<CommitDetails, GitError> {
        validate_full_object_id(hash)?;

        let out = self
            .run(
                Some(repo),
                [
                    "show",
                    "--no-patch",
                    "--no-color",
                    "--no-show-signature",
                    "--encoding=UTF-8",
                    "--format=%P%x00%B",
                    hash,
                    "--",
                ],
            )
            .await?;
        let text = String::from_utf8_lossy(&out.stdout);
        let (parents, message) = text.split_once('\0').unwrap_or((&text, ""));
        let parents: Vec<String> = parents.split_whitespace().map(str::to_owned).collect();

        let mut args = vec!["diff-tree", "-r", "-z", "--name-status", "-M", "--no-color"];
        match parents.first() {
            Some(first) => args.extend([first.as_str(), hash]),
            None => args.extend(["--root", "--no-commit-id", hash]),
        }
        args.push("--");
        let out = self.run(Some(repo), args).await?;
        let (files, files_truncated) = parse_name_status(&out.stdout, MAX_CHANGED_FILES);

        Ok(CommitDetails {
            hash: hash.to_owned(),
            parents,
            message: message.trim_end().to_owned(),
            files,
            files_truncated,
        })
    }
}

/// Accepts only a full hexadecimal object ID: 40 digits (SHA-1) or 64
/// digits (SHA-256). This keeps values from the UI from being read as Git
/// options or revision syntax.
///
/// An abbreviated hash is refused: Git resolves it to a ref with the same
/// name first, so a tag named `6ba379d6` from a remote could point at
/// another commit. Git reads a hash of the repository's full length as an
/// object ID, never as a ref. The UI only sends hashes that Git printed in
/// full (`%H`, `%P`, `rev-parse`), so they have that length.
pub(super) fn validate_full_object_id(id: &str) -> Result<(), GitError> {
    if matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(GitError::InvalidArgument(format!(
            "not a full commit hash: {id:?}"
        )))
    }
}

pub(super) fn parse_commit(fields: &[String]) -> Commit {
    let time = |s: &str| s.parse().unwrap_or(0);
    Commit {
        // Git puts a newline between records, so it starts every hash but the first.
        hash: fields[0].trim_start_matches('\n').to_owned(),
        parents: fields[1].split_whitespace().map(str::to_owned).collect(),
        author_name: fields[2].clone(),
        author_email: fields[3].clone(),
        author_time: time(&fields[4]),
        committer_name: fields[5].clone(),
        committer_email: fields[6].clone(),
        commit_time: time(&fields[7]),
        subject: fields[8].clone(),
        refs: parse_refs(&fields[9]),
    }
}

/// Parses `%D` output with `--decorate=full`, for example
/// `HEAD -> refs/heads/main, tag: refs/tags/v1, refs/remotes/origin/main`.
/// Ref names cannot contain spaces, so splitting on `", "` is safe.
fn parse_refs(decoration: &str) -> Vec<RefLabel> {
    let mut refs = Vec::new();
    for part in decoration.split(", ").filter(|p| !p.is_empty()) {
        if part == "HEAD" {
            refs.push(RefLabel {
                kind: RefKind::Head,
                name: "HEAD".into(),
                current: true,
            });
            continue;
        }
        let (current, full) = match part.strip_prefix("HEAD -> ") {
            Some(rest) => (true, rest),
            None => (false, part),
        };
        let full = full.strip_prefix("tag: ").unwrap_or(full);
        let (kind, name) = if let Some(name) = full.strip_prefix("refs/heads/") {
            (RefKind::Branch, name)
        } else if let Some(name) = full.strip_prefix("refs/remotes/") {
            // `origin/HEAD` only repeats the remote's default branch.
            if name.ends_with("/HEAD") {
                continue;
            }
            (RefKind::Remote, name)
        } else if let Some(name) = full.strip_prefix("refs/tags/") {
            (RefKind::Tag, name)
        } else {
            (RefKind::Other, full)
        };
        refs.push(RefLabel {
            kind,
            name: name.to_owned(),
            current,
        });
    }
    refs
}

/// Parses `git diff-tree -z --name-status` output.
fn parse_name_status(output: &[u8], max: usize) -> (Vec<FileChange>, bool) {
    let mut tokens = output
        .split(|&b| b == 0)
        .map(|t| String::from_utf8_lossy(t).into_owned());
    let mut files = Vec::new();
    while let Some(status) = tokens.next() {
        let status = status.trim_start_matches('\n');
        let Some(letter) = status.chars().next() else {
            continue;
        };
        if files.len() == max {
            return (files, true);
        }
        let kind = ChangeKind::from_letter(letter);
        let first = tokens.next().unwrap_or_default();
        let (path, old_path) = if matches!(kind, ChangeKind::Renamed | ChangeKind::Copied) {
            (tokens.next().unwrap_or_default(), Some(first))
        } else {
            (first, None)
        };
        files.push(FileChange {
            kind,
            path,
            old_path,
        });
    }
    (files, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::{Fixture, git, init_with_commit};

    /// Reads the whole stream and returns the commit hashes.
    async fn all_hashes(cli: &GitCli, repo: &Path, scope: LogScope) -> Vec<String> {
        let mut log = cli.log(repo, scope).await.unwrap();
        let mut hashes = Vec::new();
        loop {
            let page = log.next_page(2).await.unwrap();
            hashes.extend(page.commits.into_iter().map(|c| c.hash));
            if page.done {
                return hashes;
            }
        }
    }

    async fn commit_file(dir: &Path, name: &str, content: &str, message: &str) -> String {
        std::fs::write(dir.join(name), content).unwrap();
        git(dir, &["add", "--", name]).await;
        git(dir, &["commit", "--quiet", "-m", message]).await;
        git(dir, &["rev-parse", "HEAD"]).await.trim().to_owned()
    }

    #[tokio::test]
    async fn reads_history_in_pages() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        git(dir.path(), &["tag", "v1"]).await;
        commit_file(dir.path(), "a.txt", "a", "second").await;
        commit_file(dir.path(), "b.txt", "b", "third").await;

        let mut log = GitCli::default()
            .log(dir.path(), LogScope::Head)
            .await
            .unwrap();

        let first = log.next_page(2).await.unwrap();
        assert!(!first.done);
        let subjects: Vec<_> = first.commits.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(subjects, ["third", "second"]);
        assert_eq!(first.commits[0].author_name, "Canopy Test");
        assert_eq!(first.commits[0].parents, [first.commits[1].hash.clone()]);
        assert_eq!(
            first.commits[0].refs,
            [RefLabel {
                kind: RefKind::Branch,
                name: "main".into(),
                current: true
            }]
        );

        let second = log.next_page(2).await.unwrap();
        assert!(second.done);
        assert_eq!(second.commits.len(), 1);
        assert_eq!(second.commits[0].subject, "init");
        assert!(second.commits[0].parents.is_empty());
        assert_eq!(second.commits[0].refs[0].kind, RefKind::Tag);

        let after = log.next_page(2).await.unwrap();
        assert!(after.done && after.commits.is_empty());
    }

    #[tokio::test]
    async fn exact_page_size_reports_done_on_next_page() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;

        let mut log = GitCli::default()
            .log(dir.path(), LogScope::Head)
            .await
            .unwrap();

        assert_eq!(log.next_page(1).await.unwrap().commits.len(), 1);
        let next = log.next_page(1).await.unwrap();
        assert!(next.done && next.commits.is_empty());
    }

    #[tokio::test]
    async fn empty_repository_has_no_history() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "--quiet"]).await;

        let mut log = GitCli::default()
            .log(dir.path(), LogScope::Head)
            .await
            .unwrap();
        let page = log.next_page(10).await.unwrap();

        assert!(page.done && page.commits.is_empty());
        assert_eq!(
            GitCli::default().head_commit(dir.path()).await.unwrap(),
            None
        );
        let all = all_hashes(&GitCli::default(), dir.path(), LogScope::All).await;
        assert!(all.is_empty());
    }

    #[tokio::test]
    async fn all_scope_lists_user_refs_but_not_internal_refs() {
        let fx = Fixture::with_commit().await;
        let base = fx.head().await;
        let rev = async |spec: &str| fx.git(&["rev-parse", spec]).await.trim().to_owned();
        // A commit on top of `base` that no branch contains.
        let loose = async |message: &str| {
            fx.git(&["commit-tree", "-p", &base, "-m", message, "HEAD^{tree}"])
                .await
                .trim()
                .to_owned()
        };

        fx.git(&["switch", "--quiet", "-c", "feature"]).await;
        let feature = fx.commit(&[("feature.txt", "f\n")], "feature").await;
        fx.git(&["switch", "--quiet", "main"]).await;
        let main = fx.commit(&[("main.txt", "m\n")], "main work").await;

        let remote = loose("remote only").await;
        fx.git(&["update-ref", "refs/remotes/origin/only", &remote])
            .await;
        let tagged = loose("tag only").await;
        fx.git(&["tag", "--annotate", "-m", "t", "v1", &tagged])
            .await;

        // Internal refs.
        fx.write("README.md", "changed\n");
        fx.git(&["stash", "push", "--quiet"]).await;
        let stash = rev("refs/stash").await;
        let stash_index = rev("refs/stash^2").await;
        fx.git(&["notes", "add", "-m", "a note", &main]).await;
        let notes = rev("refs/notes/commits").await;
        let prefetch = loose("prefetch only").await;
        fx.git(&["update-ref", "refs/prefetch/remotes/origin/main", &prefetch])
            .await;

        let cli = fx.cli();
        let head = all_hashes(&cli, &fx.repo, LogScope::Head).await;
        assert_eq!(head, [main.clone(), base.clone()]);

        // A detached `HEAD` that no branch contains.
        fx.git(&["switch", "--quiet", "--detach", "main"]).await;
        let detached = fx.commit(&[("detached.txt", "d\n")], "detached").await;

        let all = all_hashes(&cli, &fx.repo, LogScope::All).await;
        let expected = [&main, &feature, &remote, &tagged, &detached, &base];
        assert_eq!(all.len(), expected.len(), "{all:?}");
        for hash in expected {
            assert!(all.contains(hash), "{hash} missing in {all:?}");
        }
        for hash in [&stash, &stash_index, &notes, &prefetch] {
            assert!(!all.contains(hash), "{hash} listed in {all:?}");
        }
        // `--date-order`: every commit comes before its parent.
        assert_eq!(all.last(), Some(&base));
    }

    #[tokio::test]
    async fn all_scope_reads_branches_when_head_has_no_commit() {
        let fx = Fixture::with_commit().await;
        let base = fx.head().await;
        fx.git(&["switch", "--quiet", "--orphan", "empty"]).await;

        let cli = fx.cli();
        assert!(all_hashes(&cli, &fx.repo, LogScope::Head).await.is_empty());
        assert_eq!(all_hashes(&cli, &fx.repo, LogScope::All).await, [base]);
    }

    #[test]
    fn scope_comes_from_the_frontend_in_camel_case() {
        let parse = |s: &str| serde_json::from_str::<LogScope>(s);
        assert_eq!(parse("\"head\"").unwrap(), LogScope::Head);
        assert_eq!(parse("\"all\"").unwrap(), LogScope::All);
        assert!(parse("\"All\"").is_err());
        assert_eq!(LogScope::default(), LogScope::Head);
    }

    #[tokio::test]
    async fn details_of_a_normal_commit_with_a_rename() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        commit_file(dir.path(), "old.txt", "same content\n", "add").await;
        git(dir.path(), &["mv", "old.txt", "new.txt"]).await;
        std::fs::write(dir.path().join("other.txt"), "x").unwrap();
        git(dir.path(), &["add", "other.txt"]).await;
        git(
            dir.path(),
            &["commit", "--quiet", "-m", "move\n\nlonger body"],
        )
        .await;
        let hash = git(dir.path(), &["rev-parse", "HEAD"]).await;

        let details = GitCli::default()
            .commit_details(dir.path(), hash.trim())
            .await
            .unwrap();

        assert_eq!(details.message, "move\n\nlonger body");
        assert_eq!(details.parents.len(), 1);
        assert_eq!(
            details.files,
            [
                FileChange {
                    kind: ChangeKind::Renamed,
                    path: "new.txt".into(),
                    old_path: Some("old.txt".into())
                },
                FileChange {
                    kind: ChangeKind::Added,
                    path: "other.txt".into(),
                    old_path: None
                },
            ]
        );
    }

    #[tokio::test]
    async fn details_of_a_root_commit() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "--quiet"]).await;
        let hash = commit_file(dir.path(), "a.txt", "a", "root").await;

        let details = GitCli::default()
            .commit_details(dir.path(), &hash)
            .await
            .unwrap();

        assert!(details.parents.is_empty());
        assert_eq!(details.files.len(), 1);
        assert_eq!(details.files[0].kind, ChangeKind::Added);
    }

    #[tokio::test]
    async fn details_of_a_merge_compare_to_the_first_parent() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        git(dir.path(), &["switch", "--quiet", "-c", "feature"]).await;
        commit_file(dir.path(), "feature.txt", "f", "feature").await;
        git(dir.path(), &["switch", "--quiet", "main"]).await;
        commit_file(dir.path(), "main.txt", "m", "main work").await;
        git(
            dir.path(),
            &["merge", "--quiet", "--no-ff", "-m", "merge", "feature"],
        )
        .await;
        let hash = git(dir.path(), &["rev-parse", "HEAD"]).await;

        let details = GitCli::default()
            .commit_details(dir.path(), hash.trim())
            .await
            .unwrap();

        assert_eq!(details.parents.len(), 2);
        let paths: Vec<_> = details.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["feature.txt"]);
    }

    #[tokio::test]
    async fn details_reject_values_that_are_not_hashes() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        for bad in ["--output=/tmp/x", "HEAD", "abc", "main~1", ""] {
            let err = GitCli::default()
                .commit_details(dir.path(), bad)
                .await
                .unwrap_err();
            assert!(
                matches!(err, GitError::InvalidArgument(_)),
                "{bad}: {err:?}"
            );
        }
    }

    #[test]
    fn only_full_hashes_are_object_ids() {
        let sha1 = "0123456789abcdefABCDEF0123456789abcdef01";
        let sha256 = "0123456789abcdef".repeat(4);
        assert!(validate_full_object_id(sha1).is_ok());
        assert!(validate_full_object_id(&sha256).is_ok());
        for bad in [
            &sha1[..8],
            &sha1[..39],
            &format!("{sha1}0"),
            &sha256[..63],
            &format!("{sha256}0"),
            &format!("{}g", &sha1[..39]),
            &format!("-{}", &sha1[..39]),
            "",
        ] {
            assert!(
                matches!(
                    validate_full_object_id(bad),
                    Err(GitError::InvalidArgument(_))
                ),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn parses_decorations() {
        let refs = parse_refs(
            "HEAD -> refs/heads/main, tag: refs/tags/v1.0, refs/remotes/origin/main, \
             refs/remotes/origin/HEAD, refs/stash",
        );
        let short: Vec<_> = refs
            .iter()
            .map(|r| (r.kind, r.name.as_str(), r.current))
            .collect();
        assert_eq!(
            short,
            [
                (RefKind::Branch, "main", true),
                (RefKind::Tag, "v1.0", false),
                (RefKind::Remote, "origin/main", false),
                (RefKind::Other, "refs/stash", false),
            ]
        );
        assert_eq!(parse_refs("HEAD, refs/heads/x")[0].kind, RefKind::Head);
        assert!(parse_refs("").is_empty());
    }

    #[test]
    fn name_status_output_is_capped() {
        let (files, truncated) = parse_name_status(b"M\0a\0M\0b\0M\0c\0", 2);
        assert_eq!(files.len(), 2);
        assert!(truncated);
    }
}
