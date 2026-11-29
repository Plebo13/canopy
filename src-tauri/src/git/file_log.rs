//! The history of one file, across renames (`git log --follow`).

use std::path::Path;

use serde::Serialize;

use super::cli::GitProcess;
use super::log::{LOG_FIELDS, LOG_FORMAT, parse_commit};
use super::{ChangeKind, Commit, GitCli, GitError};

/// One commit that changed the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCommit {
    #[serde(flatten)]
    pub commit: Commit,
    /// The path of the file in this commit.
    pub path: String,
    /// The path before, if this commit renamed or copied the file.
    pub old_path: Option<String>,
    pub change: ChangeKind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileLogPage {
    pub commits: Vec<FileCommit>,
    pub done: bool,
}

/// Reads the history of one file page by page, like
/// [`LogStream`](super::LogStream). Dropping it stops Git.
#[derive(Debug)]
pub struct FileLogStream {
    process: Option<GitProcess>,
    parser: FileLogParser,
}

impl FileLogStream {
    /// Reads up to `max` more commits.
    pub async fn next_page(&mut self, max: usize) -> Result<FileLogPage, GitError> {
        let mut buf = Vec::new();
        while self.parser.ready.len() < max {
            let Some(process) = self.process.as_mut() else {
                break;
            };
            buf.clear();
            let read = match process.read_until(0, &mut buf).await {
                Ok(read) => read,
                Err(err) => {
                    self.process = None;
                    return Err(err);
                }
            };
            if read == 0 || buf.last() != Some(&0) {
                let process = self.process.take().expect("process is present");
                process.finish().await?;
                self.parser.finish();
                break;
            }
            buf.pop();
            self.parser.token(&String::from_utf8_lossy(&buf));
        }
        let count = max.min(self.parser.ready.len());
        let commits = self.parser.ready.drain(..count).collect();
        Ok(FileLogPage {
            commits,
            done: self.process.is_none() && self.parser.ready.is_empty(),
        })
    }
}

impl GitCli {
    /// Starts reading the history of `path` as of `HEAD`, newest first,
    /// following renames.
    pub async fn file_log(&self, repo: &Path, path: &str) -> Result<FileLogStream, GitError> {
        if path.is_empty() {
            return Err(GitError::InvalidArgument("the path is empty".into()));
        }
        let parser = FileLogParser::new(path);
        if self.head_commit(repo).await?.is_none() {
            return Ok(FileLogStream {
                process: None,
                parser,
            });
        }
        // A 0x01 byte marks the start of each commit, before the fields.
        let format = format!("--format=%x01{}", &LOG_FORMAT["--format=".len()..]);
        let process = self.spawn(
            Some(repo),
            [
                "log",
                "--follow",
                "--name-status",
                "-z",
                "--decorate=full",
                "--no-color",
                "--no-show-signature",
                "--encoding=UTF-8",
                &format,
                "HEAD",
                "--",
                path,
            ],
        )?;
        Ok(FileLogStream {
            process: Some(process),
            parser,
        })
    }
}

/// Turns the NUL-separated tokens of `git log --name-status -z` into commits.
/// Each commit is: 0x01, the fields, then the status letter and one path (two
/// for a rename or copy). A commit without changes to the file (a merge)
/// has no status.
#[derive(Debug)]
struct FileLogParser {
    /// The path of the file in the next older commit.
    path: String,
    fields: Vec<String>,
    status: Option<(ChangeKind, Vec<String>)>,
    ready: Vec<FileCommit>,
}

impl FileLogParser {
    fn new(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            fields: Vec::new(),
            status: None,
            ready: Vec::new(),
        }
    }

    fn token(&mut self, token: &str) {
        let token = token.trim_start_matches('\n');
        if let Some(first) = token.strip_prefix('\u{1}') {
            self.flush();
            self.fields.push(first.to_owned());
            return;
        }
        if self.fields.is_empty() {
            return;
        }
        if self.fields.len() < LOG_FIELDS {
            self.fields.push(token.to_owned());
            return;
        }
        match &mut self.status {
            None if !token.is_empty() => {
                let kind = ChangeKind::from_letter(token.chars().next().unwrap_or('?'));
                self.status = Some((kind, Vec::new()));
            }
            Some((_, paths)) => paths.push(token.to_owned()),
            None => {}
        }
    }

    fn finish(&mut self) {
        self.flush();
    }

    fn flush(&mut self) {
        if self.fields.len() < LOG_FIELDS {
            self.fields.clear();
            return;
        }
        let commit = parse_commit(&self.fields);
        self.fields.clear();
        let (change, path, old_path) = match self.status.take() {
            Some((kind @ (ChangeKind::Renamed | ChangeKind::Copied), mut paths))
                if paths.len() >= 2 =>
            {
                let new = paths.pop().unwrap_or_default();
                let old = paths.pop().unwrap_or_default();
                (kind, new, Some(old))
            }
            Some((kind, mut paths)) => {
                let path = paths.pop().unwrap_or_else(|| self.path.clone());
                (kind, path, None)
            }
            None => (ChangeKind::Other, self.path.clone(), None),
        };
        // Older commits have the file under its old name.
        self.path = old_path.clone().unwrap_or_else(|| path.clone());
        self.ready.push(FileCommit {
            commit,
            path,
            old_path,
            change,
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::git::ChangeKind;
    use crate::git::test_support::Fixture;

    #[tokio::test]
    async fn follows_a_file_across_a_rename_in_pages() {
        let f = Fixture::with_commit().await;
        f.commit(&[("a.txt", "1\n")], "Add a").await;
        f.commit(&[("other.txt", "x\n")], "Other file").await;
        f.commit(&[("a.txt", "1\n2\n")], "Change a").await;
        std::fs::create_dir_all(f.repo.join("dir")).unwrap();
        f.git(&["mv", "a.txt", "dir/b ü.txt"]).await;
        f.commit(&[], "Rename").await;
        f.commit(&[("dir/b ü.txt", "1\n2\n3\n")], "Change b").await;

        let mut log = f.cli().file_log(&f.repo, "dir/b ü.txt").await.unwrap();
        let first = log.next_page(2).await.unwrap();
        assert!(!first.done);
        let rest = log.next_page(10).await.unwrap();
        assert!(rest.done);

        let all: Vec<_> = first.commits.iter().chain(&rest.commits).collect();
        let subjects: Vec<&str> = all.iter().map(|c| c.commit.subject.as_str()).collect();
        assert_eq!(subjects, ["Change b", "Rename", "Change a", "Add a"]);
        assert_eq!(all[0].path, "dir/b ü.txt");
        assert_eq!(all[1].change, ChangeKind::Renamed);
        assert_eq!(all[1].old_path.as_deref(), Some("a.txt"));
        assert_eq!(all[2].path, "a.txt");
        assert_eq!(all[3].change, ChangeKind::Added);
    }

    #[tokio::test]
    async fn empty_repository_has_no_file_history() {
        let f = Fixture::new().await;
        let mut log = f.cli().file_log(&f.repo, "a.txt").await.unwrap();
        let page = log.next_page(10).await.unwrap();
        assert!(page.done && page.commits.is_empty());
    }
}
