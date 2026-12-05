//! Reads the file tree of a commit: one folder level at a time
//! (`git ls-tree`), and the content of one file (`git cat-file blob`).
//!
//! The name `tree.rs` is taken by the process tree.

use std::ffi::{OsStr, OsString};
use std::path::Path;

use serde::Serialize;

use super::conflict::{BINARY_CHECK_BYTES, is_binary};
use super::{GitCli, GitError, RepoPath};

/// Larger files are not loaded; [`FileBlob::truncated`] is set.
pub const MAX_FILE_AT_BYTES: usize = 5 * 1024 * 1024;

/// [`GitCli::tree_list`] returns at most this many entries of one folder.
/// If a folder has more, Git is stopped and the list ends at this length.
pub const MAX_TREE_ENTRIES: usize = 50_000;

/// One `ls-tree` record (mode, object, size and path) is at most this long.
/// A longer record is an error and Git is stopped. A path of this length is
/// far beyond what a file system allows.
pub const MAX_TREE_RECORD_BYTES: usize = 64 * 1024;

/// An error text shows at most this many bytes of a record.
const MAX_ERROR_RECORD_BYTES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TreeEntryKind {
    File,
    Folder,
    /// A symbolic link. Its content is the target path.
    Link,
    /// A submodule (a gitlink): a commit of another repository.
    Submodule,
}

/// One entry of a folder in a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeEntry {
    /// The last part of the path. Bytes that are not UTF-8 are replaced.
    pub name: String,
    /// The path from the top of the repository, with `/` between parts.
    /// Bytes that are not UTF-8 are replaced; use `path_bytes` to send the
    /// path back.
    pub path: String,
    /// The exact bytes, only if the path is not valid UTF-8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_bytes: Option<Vec<u8>>,
    pub kind: TreeEntryKind,
    /// Size in bytes for files and links. `None` for folders and submodules,
    /// and for a file or link whose object is missing (for example in a
    /// partial clone).
    pub size: Option<u64>,
}

/// One folder level of a commit, as [`GitCli::tree_list`] returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeListing {
    /// The entries in Git's tree order. At most [`MAX_TREE_ENTRIES`].
    pub entries: Vec<TreeEntry>,
    /// The folder has more than [`MAX_TREE_ENTRIES`] entries, and `entries`
    /// has only the first ones. A folder with exactly that many entries is
    /// not truncated.
    pub truncated: bool,
}

/// The content of one file in a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileBlob {
    /// The content. `None` if the file is binary, not UTF-8, or too large.
    /// Line endings are not changed.
    pub text: Option<String>,
    /// The file has a NUL byte in its first 8000 bytes, or (if it is not
    /// too large) is not valid UTF-8.
    pub binary: bool,
    /// Size in bytes.
    pub size: u64,
    /// The file is larger than [`MAX_FILE_AT_BYTES`]; `text` is `None`.
    pub truncated: bool,
}

impl GitCli {
    /// Lists the entries of the folder `dir` in `commit`, one level only, in
    /// Git's tree order. An empty `dir` is the top folder. A folder that does
    /// not exist gives an empty list. `commit` must be a full hash.
    ///
    /// A folder with more than [`MAX_TREE_ENTRIES`] entries gives only the
    /// first [`MAX_TREE_ENTRIES`], and [`TreeListing::truncated`] is set. The
    /// command log shows `ls-tree` as stopped.
    pub async fn tree_list(
        &self,
        repo: &Path,
        commit: &str,
        dir: &RepoPath,
    ) -> Result<TreeListing, GitError> {
        self.tree_list_capped(repo, commit, dir, MAX_TREE_ENTRIES, MAX_TREE_RECORD_BYTES)
            .await
    }

    /// [`tree_list`](Self::tree_list) with different limits, for tests.
    async fn tree_list_capped(
        &self,
        repo: &Path,
        commit: &str,
        dir: &RepoPath,
        max_entries: usize,
        max_record: usize,
    ) -> Result<TreeListing, GitError> {
        self.validate_object_id(repo, commit).await?;
        let mut args: Vec<OsString> = ["ls-tree", "-z", "--long", "--full-tree", commit, "--"]
            .into_iter()
            .map(OsString::from)
            .collect();
        if let Some(dir) = folder_arg(dir)? {
            args.push(dir);
        }
        // `--long` reads every blob for its size. In a partial clone, Git
        // would download each missing blob from the remote only for this.
        // Git 2.44 and later read this variable; older Git ignores it.
        let mut process = self
            .clone()
            .with_env("GIT_NO_LAZY_FETCH", "1")
            .spawn(Some(repo), &args)?;
        let mut entries = Vec::new();
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if process.read_until_limit(0, &mut buf, max_record).await? == 0 {
                break;
            }
            if buf.last() != Some(&0) && buf.len() >= max_record {
                // Dropping the process stops Git.
                return Err(GitError::UnexpectedOutput(format!(
                    "an ls-tree entry is longer than {max_record} bytes: {}",
                    excerpt(&buf)
                )));
            }
            let record = buf.strip_suffix(&[0]).unwrap_or(&buf);
            if record.is_empty() {
                continue;
            }
            if entries.len() >= max_entries {
                log::warn!(
                    "ls-tree: the folder has more than {max_entries} entries; showing the first {max_entries}"
                );
                // Dropping the process stops Git.
                return Ok(TreeListing {
                    entries,
                    truncated: true,
                });
            }
            entries.push(parse_entry(record)?);
        }
        process.finish().await?;
        Ok(TreeListing {
            entries,
            truncated: false,
        })
    }

    /// Reads the file at `path` in `commit`. Files larger than
    /// [`MAX_FILE_AT_BYTES`] are not loaded. `commit` must be a full hash.
    pub async fn file_at(
        &self,
        repo: &Path,
        commit: &str,
        path: &RepoPath,
    ) -> Result<FileBlob, GitError> {
        // A full hash is never read as a ref name. It has no colon, so Git
        // splits `<commit>:<path>` at the first colon, and the argument
        // cannot start with `-`.
        self.validate_object_id(repo, commit).await?;
        let mut spec = OsString::from(commit);
        spec.push(":");
        spec.push(path.to_os()?);

        let bytes = self.read_blob(repo, &spec, MAX_FILE_AT_BYTES + 1).await?;
        if bytes.len() <= MAX_FILE_AT_BYTES {
            let binary = is_binary(&bytes);
            let size = bytes.len() as u64;
            let text = if binary {
                None
            } else {
                Some(String::from_utf8(bytes)?)
            };
            return Ok(FileBlob {
                text,
                binary,
                size,
                truncated: false,
            });
        }

        let binary = bytes[..BINARY_CHECK_BYTES].contains(&0);
        let out = self
            .run(Some(repo), [OsStr::new("cat-file"), "-s".as_ref(), &spec])
            .await?;
        let size = out.stdout_string()?.trim().parse().map_err(|_| {
            GitError::UnexpectedOutput("the size of the file is not a number".into())
        })?;
        Ok(FileBlob {
            text: None,
            binary,
            size,
            truncated: true,
        })
    }
}

/// The pathspec that lists the content of `dir`: the folder with one `/` at
/// the end. `None` for the top folder.
fn folder_arg(dir: &RepoPath) -> Result<Option<OsString>, GitError> {
    let bytes: &[u8] = dir.path_bytes.as_deref().unwrap_or(dir.path.as_bytes());
    let trimmed = trim_slashes(bytes);
    if trimmed.is_empty() {
        return Ok(None);
    }
    let mut arg = RepoPath {
        path: String::from_utf8_lossy(trimmed).into_owned(),
        path_bytes: dir.path_bytes.is_some().then(|| trimmed.to_owned()),
    }
    .to_os()?;
    arg.push("/");
    Ok(Some(arg))
}

fn trim_slashes(mut bytes: &[u8]) -> &[u8] {
    while let [rest @ .., b'/'] = bytes {
        bytes = rest;
    }
    bytes
}

/// The start of `record` for an error text: at most
/// [`MAX_ERROR_RECORD_BYTES`] bytes, cut on a UTF-8 boundary and marked with
/// `…` when it is cut. A record can be long and comes from an untrusted
/// repository.
fn excerpt(record: &[u8]) -> String {
    let text = String::from_utf8_lossy(&record[..record.len().min(MAX_ERROR_RECORD_BYTES + 4)]);
    if record.len() <= MAX_ERROR_RECORD_BYTES {
        return text.into_owned();
    }
    let mut end = MAX_ERROR_RECORD_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// Parses one record of `git ls-tree -z --long`:
/// `<mode> SP <type> SP <object> SP+ <size> TAB <path>`.
fn parse_entry(record: &[u8]) -> Result<TreeEntry, GitError> {
    let malformed =
        || GitError::UnexpectedOutput(format!("unexpected ls-tree entry: {}", excerpt(record)));
    let tab = record
        .iter()
        .position(|&b| b == b'\t')
        .ok_or_else(malformed)?;
    let (meta, path) = (&record[..tab], &record[tab + 1..]);
    let meta = std::str::from_utf8(meta).map_err(|_| malformed())?;
    let [mode, kind, _object, size] = meta.split_whitespace().collect::<Vec<_>>()[..] else {
        return Err(malformed());
    };
    if path.is_empty() {
        return Err(malformed());
    }
    let kind = match (mode, kind) {
        ("120000", _) => TreeEntryKind::Link,
        ("160000", _) | (_, "commit") => TreeEntryKind::Submodule,
        (_, "tree") => TreeEntryKind::Folder,
        (_, "blob") => TreeEntryKind::File,
        _ => return Err(malformed()),
    };
    let size = match kind {
        // Git prints `BAD` if it cannot read the object, for example a blob
        // that a partial clone did not download. The entry still lists.
        TreeEntryKind::File | TreeEntryKind::Link => size.parse().ok(),
        TreeEntryKind::Folder | TreeEntryKind::Submodule => None,
    };
    let name = match path.iter().rposition(|&b| b == b'/') {
        Some(slash) => &path[slash + 1..],
        None => path,
    };
    let (path, path_bytes) = match std::str::from_utf8(path) {
        Ok(text) => (text.to_owned(), None),
        Err(_) => (
            String::from_utf8_lossy(path).into_owned(),
            Some(path.to_owned()),
        ),
    };
    Ok(TreeEntry {
        name: String::from_utf8_lossy(name).into_owned(),
        path,
        path_bytes,
        kind,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::Fixture;

    fn root() -> RepoPath {
        RepoPath::new("")
    }

    /// Adds index entries without files in the working tree, so names that
    /// Windows does not allow also work. Each entry is `(mode, object, path)`.
    /// The entries go to Git's stdin, so a very long path is not limited by
    /// the length of a command line.
    async fn add_entries(f: &Fixture, entries: &[(&str, &str, &str)]) {
        let mut input = Vec::new();
        for (mode, object, path) in entries {
            input.extend_from_slice(format!("{mode} {object}\t{path}\0").as_bytes());
        }
        f.cli()
            .run_with_input(
                Some(&f.repo),
                [
                    "-c",
                    "core.protectNTFS=false",
                    "update-index",
                    "--add",
                    "-z",
                    "--index-info",
                ],
                input,
            )
            .await
            .unwrap();
    }

    /// Writes `content` as a blob into the object database.
    async fn blob(f: &Fixture, content: &str) -> String {
        f.write("blob.tmp", content);
        let id = f.git(&["hash-object", "-w", "blob.tmp"]).await;
        std::fs::remove_file(f.repo.join("blob.tmp")).unwrap();
        id.trim().to_owned()
    }

    async fn commit_index(f: &Fixture, message: &str) -> String {
        f.git(&[
            "-c",
            "core.protectNTFS=false",
            "commit",
            "--quiet",
            "-m",
            message,
        ])
        .await;
        f.head().await
    }

    fn names(entries: &[TreeEntry]) -> Vec<&str> {
        entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[tokio::test]
    async fn lists_the_top_folder_and_a_nested_folder() {
        let f = Fixture::with_commit().await;
        let commit = f
            .commit(
                &[
                    ("a.txt", "a\n"),
                    ("src/main.rs", "fn main() {}\n"),
                    ("src/git/mod.rs", "// mod\n"),
                ],
                "Add files",
            )
            .await;
        f.commit(&[("later.txt", "x\n")], "Later").await;

        let top = f
            .cli()
            .tree_list(&f.repo, &commit, &root())
            .await
            .unwrap()
            .entries;
        assert_eq!(names(&top), ["README.md", "a.txt", "src"]);
        assert_eq!(top[1].kind, TreeEntryKind::File);
        assert_eq!(top[1].size, Some(2));
        assert_eq!(top[2].kind, TreeEntryKind::Folder);
        assert_eq!(top[2].size, None);
        assert_eq!(top[2].path, "src");

        let src = f
            .cli()
            .tree_list(&f.repo, &commit, &RepoPath::new("src"))
            .await
            .unwrap()
            .entries;
        assert_eq!(names(&src), ["git", "main.rs"]);
        assert_eq!(src[0].path, "src/git");
        assert_eq!(src[1].path, "src/main.rs");

        // A slash at the end is the same folder.
        let git = f
            .cli()
            .tree_list(&f.repo, &commit, &RepoPath::new("src/git/"))
            .await
            .unwrap()
            .entries;
        assert_eq!(names(&git), ["mod.rs"]);
        assert_eq!(git[0].path, "src/git/mod.rs");

        let missing = f
            .cli()
            .tree_list(&f.repo, &commit, &RepoPath::new("nope"))
            .await
            .unwrap()
            .entries;
        assert!(missing.is_empty());
    }

    #[tokio::test]
    async fn lists_a_link_and_a_submodule() {
        let f = Fixture::with_commit().await;
        let head = f.head().await;
        let target = blob(&f, "README.md").await;
        add_entries(
            &f,
            &[("120000", &target, "link"), ("160000", &head, "deps/sub")],
        )
        .await;
        let commit = commit_index(&f, "Add a link and a submodule").await;

        let top = f
            .cli()
            .tree_list(&f.repo, &commit, &root())
            .await
            .unwrap()
            .entries;
        let link = top.iter().find(|e| e.name == "link").unwrap();
        assert_eq!(link.kind, TreeEntryKind::Link);
        assert_eq!(link.size, Some(9));

        let deps = f
            .cli()
            .tree_list(&f.repo, &commit, &RepoPath::new("deps"))
            .await
            .unwrap()
            .entries;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].kind, TreeEntryKind::Submodule);
        assert_eq!(deps[0].size, None);
        assert_eq!(deps[0].path, "deps/sub");

        let content = f
            .cli()
            .file_at(&f.repo, &commit, &RepoPath::new("link"))
            .await
            .unwrap();
        assert_eq!(content.text.as_deref(), Some("README.md"));

        // A submodule is not a file of this repository.
        assert!(
            f.cli()
                .file_at(&f.repo, &commit, &RepoPath::new("deps/sub"))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn names_with_special_characters_are_read_exactly() {
        let f = Fixture::with_commit().await;
        let names_in = [
            "new\nline.txt",
            "tab\there.txt",
            "#hash.txt",
            "grüße ü.txt",
            "-n",
            "--help",
            "a:b.txt",
            "*",
        ];
        let mut entries = Vec::new();
        for name in names_in {
            entries.push(("100644", blob(&f, name).await, format!("odd/{name}")));
        }
        let refs: Vec<(&str, &str, &str)> = entries
            .iter()
            .map(|(m, o, p)| (*m, o.as_str(), p.as_str()))
            .collect();
        add_entries(&f, &refs).await;
        let folder_blob = blob(&f, "inside\n").await;
        add_entries(&f, &[("100644", &folder_blob, "-dir/x.txt")]).await;
        let commit = commit_index(&f, "Odd names").await;

        let odd = f
            .cli()
            .tree_list(&f.repo, &commit, &RepoPath::new("odd"))
            .await
            .unwrap()
            .entries;
        let mut listed = names(&odd);
        listed.sort_unstable();
        let mut expected = names_in.to_vec();
        expected.sort_unstable();
        assert_eq!(listed, expected);

        for entry in &odd {
            assert_eq!(entry.path, format!("odd/{}", entry.name));
            let blob = f
                .cli()
                .file_at(&f.repo, &commit, &RepoPath::new(entry.path.clone()))
                .await
                .unwrap();
            // Each file contains its own name.
            assert_eq!(blob.text.as_deref(), Some(entry.name.as_str()));
        }

        // A folder that starts with `-` is not read as an option.
        let dir = f
            .cli()
            .tree_list(&f.repo, &commit, &RepoPath::new("-dir"))
            .await
            .unwrap()
            .entries;
        assert_eq!(names(&dir), ["x.txt"]);
    }

    #[tokio::test]
    async fn a_binary_file_has_no_text() {
        let f = Fixture::with_commit().await;
        std::fs::write(f.repo.join("image.bin"), b"PNG\0\x01\x02\xff").unwrap();
        let commit = f.commit(&[], "Add binary").await;

        let blob = f
            .cli()
            .file_at(&f.repo, &commit, &RepoPath::new("image.bin"))
            .await
            .unwrap();
        assert!(blob.binary);
        assert!(blob.text.is_none());
        assert_eq!(blob.size, 7);
        assert!(!blob.truncated);
    }

    #[tokio::test]
    async fn text_keeps_its_line_endings() {
        let f = Fixture::with_commit().await;
        let commit = f.commit(&[("crlf.txt", "a\r\nb\r\n")], "CRLF").await;
        let blob = f
            .cli()
            .file_at(&f.repo, &commit, &RepoPath::new("crlf.txt"))
            .await
            .unwrap();
        assert_eq!(blob.text.as_deref(), Some("a\r\nb\r\n"));
        assert!(!blob.binary);
        assert_eq!(blob.size, 6);
    }

    #[tokio::test]
    async fn a_file_over_the_limit_is_not_loaded() {
        let f = Fixture::with_commit().await;
        let at_limit = "a".repeat(MAX_FILE_AT_BYTES);
        let over = "b".repeat(MAX_FILE_AT_BYTES + 10);
        let commit = f
            .commit(&[("at.txt", &at_limit), ("over.txt", &over)], "Large")
            .await;

        let blob = f
            .cli()
            .file_at(&f.repo, &commit, &RepoPath::new("over.txt"))
            .await
            .unwrap();
        assert!(blob.truncated);
        assert!(blob.text.is_none());
        assert!(!blob.binary);
        assert_eq!(blob.size, (MAX_FILE_AT_BYTES + 10) as u64);

        let blob = f
            .cli()
            .file_at(&f.repo, &commit, &RepoPath::new("at.txt"))
            .await
            .unwrap();
        assert!(!blob.truncated);
        assert_eq!(blob.size, MAX_FILE_AT_BYTES as u64);
        assert_eq!(blob.text.map(|t| t.len()), Some(MAX_FILE_AT_BYTES));
    }

    #[derive(Debug, Default)]
    struct Collect(std::sync::Mutex<Vec<crate::git::CommandRecord>>);

    impl crate::git::CommandObserver for Collect {
        fn record(&self, record: crate::git::CommandRecord) {
            self.0.lock().unwrap().push(record);
        }
    }

    #[tokio::test]
    async fn reads_appear_in_the_command_log() {
        use crate::git::Outcome;

        let f = Fixture::with_commit().await;
        let over = "b".repeat(MAX_FILE_AT_BYTES + 1);
        let commit = f
            .commit(&[("src/a.txt", "a\n"), ("big.txt", &over)], "Files")
            .await;
        // The first check of a repository reads its hash algorithm. Do that
        // before the log starts, so it holds only the reads under test.
        let cli = f.cli();
        cli.object_format(&f.repo).await.unwrap();
        let collect = std::sync::Arc::new(Collect::default());
        let cli = cli.with_observer(collect.clone());

        cli.tree_list(&f.repo, &commit, &RepoPath::new("src"))
            .await
            .unwrap();
        cli.file_at(&f.repo, &commit, &RepoPath::new("src/a.txt"))
            .await
            .unwrap();
        cli.file_at(&f.repo, &commit, &RepoPath::new("big.txt"))
            .await
            .unwrap();

        let records = collect.0.lock().unwrap();
        let args: Vec<Vec<String>> = records.iter().map(|r| r.args.clone()).collect();
        assert_eq!(
            args,
            [
                vec![
                    "ls-tree".to_owned(),
                    "-z".into(),
                    "--long".into(),
                    "--full-tree".into(),
                    commit.clone(),
                    "--".into(),
                    "src/".into(),
                ],
                vec![
                    "cat-file".into(),
                    "blob".into(),
                    format!("{commit}:src/a.txt")
                ],
                vec![
                    "cat-file".into(),
                    "blob".into(),
                    format!("{commit}:big.txt")
                ],
                vec!["cat-file".into(), "-s".into(), format!("{commit}:big.txt")],
            ]
        );
        assert!(records.iter().all(|r| !r.mutation));
        assert_eq!(records[1].outcome, Outcome::Ok);
        // Git was stopped after the limit.
        assert_eq!(records[2].outcome, Outcome::Stopped);
    }

    #[tokio::test]
    async fn errors_carry_git_stderr() {
        let f = Fixture::with_commit().await;
        let head = f.head().await;
        let err = f
            .cli()
            .file_at(&f.repo, &head, &RepoPath::new("missing.txt"))
            .await
            .unwrap_err();
        match err {
            GitError::Failed { stderr, .. } => assert!(stderr.contains("missing.txt"), "{stderr}"),
            other => panic!("unexpected error: {other:?}"),
        }
        // A folder is not a file.
        f.commit(&[("dir/x.txt", "x\n")], "Folder").await;
        let head = f.head().await;
        assert!(
            f.cli()
                .file_at(&f.repo, &head, &RepoPath::new("dir"))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn rejects_a_commit_that_is_not_a_hash() {
        let f = Fixture::with_commit().await;
        let head = f.head().await;
        let short = &head[..8];
        let too_long = format!("{head}0");
        for commit in ["--output=x", "HEAD", "main:README.md", "", short, &too_long] {
            assert!(matches!(
                f.cli().tree_list(&f.repo, commit, &root()).await,
                Err(GitError::InvalidArgument(_))
            ));
            assert!(matches!(
                f.cli()
                    .file_at(&f.repo, commit, &RepoPath::new("README.md"))
                    .await,
                Err(GitError::InvalidArgument(_))
            ));
        }
        assert!(matches!(
            f.cli().file_at(&f.repo, &head, &root()).await,
            Err(GitError::InvalidArgument(_))
        ));
    }

    /// Git reads an abbreviated hash as a ref name first. A tag from a
    /// remote with the name of a short hash must not change what is shown.
    #[tokio::test]
    async fn a_short_hash_is_refused_even_if_a_tag_has_its_name() {
        let f = Fixture::with_commit().await;
        let shown = f.commit(&[("x.txt", "shown\n")], "Shown").await;
        let other = f.commit(&[("x.txt", "other\n")], "Other").await;
        let short = &shown[..8];
        f.git(&["tag", short, &other]).await;
        // Git itself takes the tag, not the commit.
        let resolved = f.git(&["rev-parse", "--verify", "--quiet", short]).await;
        assert_eq!(resolved.trim(), other);

        let x = RepoPath::new("x.txt");
        assert!(matches!(
            f.cli().tree_list(&f.repo, short, &root()).await,
            Err(GitError::InvalidArgument(_))
        ));
        assert!(matches!(
            f.cli().file_at(&f.repo, short, &x).await,
            Err(GitError::InvalidArgument(_))
        ));

        let top = f
            .cli()
            .tree_list(&f.repo, &shown, &root())
            .await
            .unwrap()
            .entries;
        assert_eq!(names(&top), ["README.md", "x.txt"]);
        assert_eq!(top[1].size, Some(6));
        let blob = f.cli().file_at(&f.repo, &shown, &x).await.unwrap();
        assert_eq!(blob.text.as_deref(), Some("shown\n"));
    }

    #[tokio::test]
    async fn a_missing_blob_lists_without_a_size() {
        let f = Fixture::with_commit().await;
        let commit = f
            .commit(&[("gone.txt", "only here\n"), ("kept.txt", "k\n")], "Files")
            .await;
        let object = f.git(&["rev-parse", &format!("{commit}:gone.txt")]).await;
        let object = object.trim();
        std::fs::remove_file(
            f.repo
                .join(".git/objects")
                .join(&object[..2])
                .join(&object[2..]),
        )
        .unwrap();

        let top = f
            .cli()
            .tree_list(&f.repo, &commit, &root())
            .await
            .unwrap()
            .entries;
        assert_eq!(names(&top), ["README.md", "gone.txt", "kept.txt"]);
        assert_eq!(top[1].kind, TreeEntryKind::File);
        assert_eq!(top[1].size, None);
        assert_eq!(top[2].size, Some(2));
        assert!(
            f.cli()
                .file_at(&f.repo, &commit, &RepoPath::new("gone.txt"))
                .await
                .is_err()
        );
    }

    /// `ls-tree` gets `GIT_NO_LAZY_FETCH=1`; other commands do not. A fake
    /// Git writes the value it sees, so this works with every Git version.
    #[cfg(unix)]
    #[tokio::test]
    async fn only_ls_tree_runs_without_lazy_fetch() {
        let f = Fixture::new().await;
        let seen = f.home.join("seen.txt");
        let fake = f.home.join("fake-git");
        f.write_script(
            &fake,
            &format!(
                "printf '%s %s\\n' \"$1\" \"${{GIT_NO_LAZY_FETCH-unset}}\" >> '{}'",
                seen.display()
            ),
        );
        let cli = GitCli::new(&fake).without_env("GIT_NO_LAZY_FETCH");
        // The fake Git cannot print the hash algorithm.
        cli.set_object_format(&f.repo, crate::git::ObjectFormat::Sha1);
        let commit = "0".repeat(40);

        let listed = cli
            .tree_list(&f.repo, &commit, &root())
            .await
            .unwrap()
            .entries;
        assert!(listed.is_empty());
        cli.file_at(&f.repo, &commit, &RepoPath::new("a.txt"))
            .await
            .unwrap();

        let seen = std::fs::read_to_string(seen).unwrap();
        assert_eq!(seen, "ls-tree 1\ncat-file unset\n");
    }

    /// In a blobless partial clone, listing a folder does not download the
    /// blobs to get their sizes.
    #[tokio::test]
    async fn a_partial_clone_lists_without_fetching_blobs() {
        let f = Fixture::with_commit().await;
        let version = f.cli().version().await.unwrap();
        if !git_is_at_least(&version, 2, 44) {
            eprintln!("skipped: {version} does not know GIT_NO_LAZY_FETCH");
            return;
        }
        let commit = f.commit(&[("big.txt", "content\n")], "Add").await;
        let bare = f.add_remote("origin").await;
        f.cli()
            .run(
                Some(&bare),
                ["config", "uploadpack.allowFilter", "true"].map(OsStr::new),
            )
            .await
            .unwrap();

        // A local path ignores `--filter`; a `file://` URL does not.
        let mut url = crate::git::test_support::git_config_path(&bare);
        if !url.starts_with('/') {
            url.insert(0, '/');
        }
        let url = format!("file://{url}");
        let clone = f.home.parent().unwrap().join("partial");
        f.cli()
            .run(
                None,
                [
                    OsStr::new("clone"),
                    "--quiet".as_ref(),
                    "--no-checkout".as_ref(),
                    "--filter=blob:none".as_ref(),
                    url.as_ref(),
                    clone.as_os_str(),
                ],
            )
            .await
            .unwrap();
        let missing = || async {
            let out = f
                .cli()
                .run(
                    Some(&clone),
                    ["rev-list", "--objects", "--missing=print", &commit],
                )
                .await
                .unwrap();
            String::from_utf8(out.stdout)
                .unwrap()
                .lines()
                .filter(|line| line.starts_with('?'))
                .count()
        };
        // README.md and big.txt.
        assert_eq!(missing().await, 2);

        let top = f
            .cli()
            .tree_list(&clone, &commit, &root())
            .await
            .unwrap()
            .entries;
        assert_eq!(names(&top), ["README.md", "big.txt"]);
        assert!(top.iter().all(|e| e.size.is_none()), "{top:?}");
        assert_eq!(missing().await, 2);
    }

    fn git_is_at_least(version: &str, major: u32, minor: u32) -> bool {
        let mut parts = version
            .trim_start_matches("git version ")
            .split(['.', ' '])
            .map(|p| p.parse::<u32>().unwrap_or(0));
        let found = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        found >= (major, minor)
    }

    #[tokio::test]
    async fn a_large_folder_stops_at_the_limit() {
        use crate::git::Outcome;

        let f = Fixture::new().await;
        let files: Vec<(String, String)> = (0..5)
            .map(|i| (format!("dir/f{i}.txt"), format!("{i}\n")))
            .collect();
        let refs: Vec<(&str, &str)> = files
            .iter()
            .map(|(p, c)| (p.as_str(), c.as_str()))
            .collect();
        let commit = f.commit(&refs, "Five files").await;
        let dir = RepoPath::new("dir");
        // The first check of a repository reads its hash algorithm. Do that
        // before the log starts, so it holds only the reads under test.
        let cli = f.cli();
        cli.object_format(&f.repo).await.unwrap();
        let collect = std::sync::Arc::new(Collect::default());
        let cli = cli.with_observer(collect.clone());

        let cut = cli
            .tree_list_capped(&f.repo, &commit, &dir, 3, MAX_TREE_RECORD_BYTES)
            .await
            .unwrap();
        assert_eq!(names(&cut.entries), ["f0.txt", "f1.txt", "f2.txt"]);
        assert!(cut.truncated);
        // A folder with exactly the limit is complete.
        let exact = cli
            .tree_list_capped(&f.repo, &commit, &dir, 5, MAX_TREE_RECORD_BYTES)
            .await
            .unwrap();
        assert_eq!(exact.entries.len(), 5);
        assert!(!exact.truncated);
        let all = cli.tree_list(&f.repo, &commit, &dir).await.unwrap();
        assert_eq!(all.entries.len(), 5);
        assert!(!all.truncated);

        let records = collect.0.lock().unwrap();
        assert_eq!(records.len(), 3);
        // Git was stopped after the limit.
        assert_eq!(records[0].outcome, Outcome::Stopped);
        assert_eq!(records[1].outcome, Outcome::Ok);
        assert_eq!(records[2].outcome, Outcome::Ok);
    }

    #[tokio::test]
    async fn a_record_over_the_limit_is_an_error_and_stops_git() {
        use crate::git::Outcome;

        let f = Fixture::with_commit().await;
        let id = blob(&f, "x\n").await;
        let long = format!("{}.txt", "n".repeat(70_000));
        add_entries(
            &f,
            &[
                ("100644", &id, "a.txt"),
                ("100644", &id, &long),
                ("100644", &id, "z.txt"),
            ],
        )
        .await;
        let commit = commit_index(&f, "Long name").await;
        // The first check of a repository reads its hash algorithm. Do that
        // before the log starts, so it holds only the reads under test.
        let cli = f.cli();
        cli.object_format(&f.repo).await.unwrap();
        let collect = std::sync::Arc::new(Collect::default());
        let cli = cli.with_observer(collect.clone());

        // The limit of the product is 64 KiB.
        let err = cli.tree_list(&f.repo, &commit, &root()).await.unwrap_err();
        let GitError::UnexpectedOutput(text) = &err else {
            panic!("wrong error: {err:?}");
        };
        assert!(text.contains(&MAX_TREE_RECORD_BYTES.to_string()), "{text}");
        assert!(text.ends_with('…'), "{text}");
        assert!(text.len() < 400, "the error text has {} bytes", text.len());

        // A small limit gives the same error.
        let err = cli
            .tree_list_capped(&f.repo, &commit, &root(), MAX_TREE_ENTRIES, 1000)
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::UnexpectedOutput(_)), "{err:?}");

        let records = collect.0.lock().unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].outcome, Outcome::Stopped);
        assert_eq!(records[1].outcome, Outcome::Stopped);
    }

    #[tokio::test]
    async fn a_record_at_the_limit_is_read() {
        let f = Fixture::with_commit().await;
        let id = blob(&f, "x\n").await;
        let name = "n".repeat(100);
        add_entries(&f, &[("100644", &id, &name)]).await;
        let commit = commit_index(&f, "Name").await;
        // `100644 blob <40 hex>` + 7 spaces + size + TAB + name + NUL.
        let record = "100644 blob ".len() + 40 + "       2\t".len() + name.len() + 1;
        let cli = f.cli();
        let at_limit = cli
            .tree_list_capped(&f.repo, &commit, &root(), MAX_TREE_ENTRIES, record)
            .await
            .unwrap();
        assert!(at_limit.entries.iter().any(|e| e.name == name));
        let below = cli
            .tree_list_capped(&f.repo, &commit, &root(), MAX_TREE_ENTRIES, record - 1)
            .await;
        assert!(matches!(below, Err(GitError::UnexpectedOutput(_))));
    }

    #[test]
    fn an_error_text_shows_a_short_start_of_the_record() {
        assert_eq!(excerpt(b"100644 blob abc"), "100644 blob abc");
        let exact = vec![b'a'; MAX_ERROR_RECORD_BYTES];
        assert_eq!(excerpt(&exact).len(), MAX_ERROR_RECORD_BYTES);

        let long = vec![b'a'; 5_000_000];
        assert_eq!(
            excerpt(&long),
            format!("{}…", "a".repeat(MAX_ERROR_RECORD_BYTES))
        );

        // The cut does not split a character: "é" has two bytes.
        let mut accent = vec![b'a'; MAX_ERROR_RECORD_BYTES - 1];
        accent.extend("éééé".as_bytes());
        assert_eq!(
            excerpt(&accent),
            format!("{}…", "a".repeat(MAX_ERROR_RECORD_BYTES - 1))
        );

        // Bytes that are not UTF-8 are replaced, and the text stays short.
        let text = excerpt(&vec![0xff; 5_000]);
        assert!(text.len() <= MAX_ERROR_RECORD_BYTES + '…'.len_utf8());
        assert!(text.ends_with('…'));
    }

    #[test]
    fn a_malformed_entry_error_is_short() {
        let record = format!("junk {}", "x".repeat(10_000));
        let GitError::UnexpectedOutput(text) = parse_entry(record.as_bytes()).unwrap_err() else {
            panic!("wrong error");
        };
        assert!(text.len() < 300, "{} bytes", text.len());
        assert!(text.ends_with('…'));
    }

    #[test]
    fn reads_git_versions() {
        assert!(git_is_at_least("git version 2.44.0", 2, 44));
        assert!(git_is_at_least("git version 2.54.0 (Apple Git-157)", 2, 44));
        assert!(git_is_at_least("git version 2.45.1.windows.1", 2, 44));
        assert!(git_is_at_least("git version 3.0.0", 2, 44));
        assert!(!git_is_at_least("git version 2.43.5", 2, 44));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_name_that_is_not_utf8_comes_back_as_bytes() {
        use std::os::unix::ffi::OsStrExt;

        let f = Fixture::with_commit().await;
        let raw: &[u8] = b"dir\xff/caf\xe9.txt";
        let content = blob(&f, "latin\n").await;
        let mut info = OsString::from(format!("100644,{content},"));
        info.push(OsStr::from_bytes(raw));
        f.cli()
            .run(
                Some(&f.repo),
                [
                    OsStr::new("update-index"),
                    "--add".as_ref(),
                    "--cacheinfo".as_ref(),
                    &info,
                ],
            )
            .await
            .unwrap();
        let commit = commit_index(&f, "Latin-1 names").await;

        let top = f
            .cli()
            .tree_list(&f.repo, &commit, &root())
            .await
            .unwrap()
            .entries;
        let dir = top
            .iter()
            .find(|e| e.kind == TreeEntryKind::Folder)
            .unwrap();
        assert_eq!(dir.path_bytes.as_deref(), Some(&b"dir\xff"[..]));

        let dir_path = RepoPath {
            path: dir.path.clone(),
            path_bytes: dir.path_bytes.clone(),
        };
        let inside = f
            .cli()
            .tree_list(&f.repo, &commit, &dir_path)
            .await
            .unwrap()
            .entries;
        assert_eq!(inside.len(), 1);
        assert_eq!(inside[0].path_bytes.as_deref(), Some(raw));

        let file = RepoPath {
            path: inside[0].path.clone(),
            path_bytes: inside[0].path_bytes.clone(),
        };
        let blob = f.cli().file_at(&f.repo, &commit, &file).await.unwrap();
        assert_eq!(blob.text.as_deref(), Some("latin\n"));
    }

    #[tokio::test]
    async fn folder_names_are_literal_pathspecs() {
        let f = Fixture::with_commit().await;
        let dirs = ["*", "[a]", ":(top)x", ":!x", "a b", "dir with\nnewline"];
        let mut entries = Vec::new();
        for dir in dirs {
            entries.push(("100644", blob(&f, dir).await, format!("{dir}/in.txt")));
        }
        // Folders that a glob or pathspec magic could also match.
        entries.push(("100644", blob(&f, "a").await, "a/in.txt".to_owned()));
        entries.push(("100644", blob(&f, "x").await, "x/in.txt".to_owned()));
        let refs: Vec<(&str, &str, &str)> = entries
            .iter()
            .map(|(m, o, p)| (*m, o.as_str(), p.as_str()))
            .collect();
        add_entries(&f, &refs).await;
        let commit = commit_index(&f, "Odd folders").await;

        for dir in dirs {
            let listed = f
                .cli()
                .tree_list(&f.repo, &commit, &RepoPath::new(dir))
                .await
                .unwrap()
                .entries;
            assert_eq!(names(&listed), ["in.txt"], "folder {dir:?}");
            assert_eq!(listed[0].path, format!("{dir}/in.txt"));
            let blob = f
                .cli()
                .file_at(&f.repo, &commit, &RepoPath::new(listed[0].path.clone()))
                .await
                .unwrap();
            assert_eq!(blob.text.as_deref(), Some(dir));
        }
    }

    #[tokio::test]
    async fn text_that_is_not_utf8_is_binary_without_text() {
        let f = Fixture::with_commit().await;
        std::fs::write(f.repo.join("latin.txt"), b"caf\xe9\n").unwrap();
        // A NUL byte after the first 8000 bytes does not make a file binary
        // by itself; the bytes are not valid UTF-8 here, so the file is.
        let commit = f.commit(&[], "Latin-1").await;
        let blob = f
            .cli()
            .file_at(&f.repo, &commit, &RepoPath::new("latin.txt"))
            .await
            .unwrap();
        assert!(blob.binary);
        assert!(blob.text.is_none());
        assert!(!blob.truncated);
        assert_eq!(blob.size, 5);
    }

    #[tokio::test]
    async fn a_large_binary_file_is_truncated_and_binary() {
        let f = Fixture::with_commit().await;
        let mut bytes = vec![b'x'; MAX_FILE_AT_BYTES + 10];
        bytes[5] = 0;
        std::fs::write(f.repo.join("big.bin"), &bytes).unwrap();
        let commit = f.commit(&[], "Big binary").await;
        let blob = f
            .cli()
            .file_at(&f.repo, &commit, &RepoPath::new("big.bin"))
            .await
            .unwrap();
        assert!(blob.truncated);
        assert!(blob.binary);
        assert!(blob.text.is_none());
        assert_eq!(blob.size, (MAX_FILE_AT_BYTES + 10) as u64);
    }

    #[tokio::test]
    async fn an_empty_file_is_text() {
        let f = Fixture::with_commit().await;
        let commit = f.commit(&[("empty.txt", "")], "Empty").await;
        let blob = f
            .cli()
            .file_at(&f.repo, &commit, &RepoPath::new("empty.txt"))
            .await
            .unwrap();
        assert_eq!(blob.text.as_deref(), Some(""));
        assert!(!blob.binary);
        assert_eq!(blob.size, 0);
    }

    #[test]
    fn parses_ls_tree_records() {
        let entry = parse_entry(b"100644 blob 0123abcd      12\tsrc/a b.txt").unwrap();
        assert_eq!(entry.name, "a b.txt");
        assert_eq!(entry.path, "src/a b.txt");
        assert_eq!(entry.size, Some(12));
        assert_eq!(entry.kind, TreeEntryKind::File);
        let entry = parse_entry(b"040000 tree 0123abcd       -\tsrc").unwrap();
        assert_eq!(entry.kind, TreeEntryKind::Folder);
        let entry = parse_entry(b"160000 commit 0123abcd       -\tsub").unwrap();
        assert_eq!(entry.kind, TreeEntryKind::Submodule);
        let entry = parse_entry(b"120000 blob 0123abcd       4\tl\tx").unwrap();
        assert_eq!(entry.kind, TreeEntryKind::Link);
        assert_eq!(entry.name, "l\tx");
        // A missing object has no size, but the entry lists.
        let entry = parse_entry(b"100644 blob 0123abcd     BAD\tgone.txt").unwrap();
        assert_eq!(entry.kind, TreeEntryKind::File);
        assert_eq!(entry.size, None);
        let entry = parse_entry(b"120000 blob 0123abcd     BAD\tl").unwrap();
        assert_eq!(entry.kind, TreeEntryKind::Link);
        assert_eq!(entry.size, None);
        assert!(parse_entry(b"garbage").is_err());
        assert!(parse_entry(b"100644 blob 0123\tf").is_err());
        assert!(parse_entry(b"100644 other 0123 1\tf").is_err());
    }

    #[test]
    fn folder_arg_ends_with_one_slash() {
        assert_eq!(folder_arg(&root()).unwrap(), None);
        assert_eq!(folder_arg(&RepoPath::new("/")).unwrap(), None);
        assert_eq!(
            folder_arg(&RepoPath::new("a/b//")).unwrap(),
            Some(OsString::from("a/b/"))
        );
    }
}
