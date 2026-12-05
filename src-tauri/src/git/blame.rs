//! Blame: which commit last changed each line of a file.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use super::log::validate_full_object_id;
use super::{GitCli, GitError};

/// At most this many lines are read. Git is stopped after that.
pub const MAX_BLAME_LINES: usize = 100_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blame {
    /// Each commit once. Lines refer to it by index.
    pub commits: Vec<BlameCommit>,
    pub lines: Vec<BlameLine>,
    /// The file has more than [`MAX_BLAME_LINES`] lines.
    pub truncated: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameCommit {
    pub hash: String,
    pub author_name: String,
    pub author_email: String,
    /// Unix time in seconds.
    pub author_time: i64,
    pub summary: String,
    /// The line is changed in the working tree and not committed yet.
    pub uncommitted: bool,
    /// The path of the file in this commit (it can differ after a rename).
    pub filename: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameLine {
    /// Index into [`Blame::commits`].
    pub commit: u32,
    /// Line number in the file, from 1.
    pub line: u32,
    /// Line number in the commit that added it.
    pub orig_line: u32,
    pub text: String,
}

impl GitCli {
    /// Blames `path` as it is in the working tree, or at `commit`.
    /// `blame.ignoreRevsFile` and other user settings apply.
    pub async fn blame(
        &self,
        repo: &Path,
        path: &str,
        commit: Option<&str>,
    ) -> Result<Blame, GitError> {
        if path.is_empty() {
            return Err(GitError::InvalidArgument("the path is empty".into()));
        }
        let mut args = vec!["blame", "--porcelain", "--encoding=UTF-8"];
        if let Some(commit) = commit {
            validate_full_object_id(commit)?;
            args.push(commit);
        }
        args.extend(["--", path]);
        let mut process = self.spawn(Some(repo), args)?;
        let mut parser = BlameParser::default();
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if process.read_until(b'\n', &mut buf).await? == 0 {
                break;
            }
            if parser.blame.lines.len() >= MAX_BLAME_LINES {
                parser.blame.truncated = true;
                // Dropping the process stops Git.
                return Ok(parser.blame);
            }
            parser.line(&buf);
        }
        process.finish().await?;
        Ok(parser.blame)
    }
}

/// Reads `git blame --porcelain`: for each line a header
/// `<hash> <orig> <final> [<count>]`, the commit's details the first time
/// the commit appears, and the line text after a tab.
#[derive(Debug, Default)]
struct BlameParser {
    blame: Blame,
    index: HashMap<String, u32>,
    /// Commit index, original and final line of the current header.
    current: Option<(u32, u32, u32)>,
}

impl BlameParser {
    fn line(&mut self, raw: &[u8]) {
        let raw = raw.strip_suffix(b"\n").unwrap_or(raw);
        if let Some(text) = raw.strip_prefix(b"\t") {
            let text = text.strip_suffix(b"\r").unwrap_or(text);
            if let Some((commit, orig_line, line)) = self.current.take() {
                self.blame.lines.push(BlameLine {
                    commit,
                    line,
                    orig_line,
                    text: String::from_utf8_lossy(text).into_owned(),
                });
            }
            return;
        }
        let text = String::from_utf8_lossy(raw);
        let (key, value) = text.split_once(' ').unwrap_or((&text, ""));
        if (key.len() == 40 || key.len() == 64) && key.bytes().all(|b| b.is_ascii_hexdigit()) {
            let mut numbers = value.split(' ').map(|n| n.parse().unwrap_or(0));
            let orig = numbers.next().unwrap_or(0);
            let fin = numbers.next().unwrap_or(0);
            let index = match self.index.get(key) {
                Some(&i) => i,
                None => {
                    let i = self.blame.commits.len() as u32;
                    self.blame.commits.push(BlameCommit {
                        hash: key.to_owned(),
                        uncommitted: key.bytes().all(|b| b == b'0'),
                        ..BlameCommit::default()
                    });
                    self.index.insert(key.to_owned(), i);
                    i
                }
            };
            self.current = Some((index, orig, fin));
            return;
        }
        let Some((index, _, _)) = self.current else {
            return;
        };
        let commit = &mut self.blame.commits[index as usize];
        match key {
            "author" => commit.author_name = value.to_owned(),
            "author-mail" => {
                commit.author_email = value
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .to_owned()
            }
            "author-time" => commit.author_time = value.parse().unwrap_or(0),
            "summary" => commit.summary = value.to_owned(),
            "filename" => commit.filename = value.to_owned(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::git::test_support::Fixture;

    #[tokio::test]
    async fn blames_each_line_with_its_commit() {
        let f = Fixture::with_commit().await;
        let first = f.commit(&[("a.txt", "one\r\ntwo\r\n")], "Add a").await;
        let second = f
            .commit(&[("a.txt", "one\r\nTWO\r\nthree\r\n")], "Change a")
            .await;
        f.write("a.txt", "one\r\nTWO\r\nthree\r\nlocal\r\n");

        let blame = f.cli().blame(&f.repo, "a.txt", None).await.unwrap();

        let texts: Vec<&str> = blame.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["one", "TWO", "three", "local"]);
        let hash = |i: usize| blame.commits[blame.lines[i].commit as usize].hash.as_str();
        assert_eq!(hash(0), first);
        assert_eq!(hash(1), second);
        assert_eq!(hash(2), second);
        let local = &blame.commits[blame.lines[3].commit as usize];
        assert!(local.uncommitted);
        let c = &blame.commits[blame.lines[1].commit as usize];
        assert_eq!(c.summary, "Change a");
        assert_eq!(c.author_name, crate::git::test_support::FIXTURE_NAME);
        assert_eq!(blame.lines[3].line, 4);
    }

    #[tokio::test]
    async fn blames_a_file_at_an_older_commit() {
        let f = Fixture::with_commit().await;
        let first = f.commit(&[("a.txt", "one\n")], "Add a").await;
        f.commit(&[("a.txt", "one\ntwo\n")], "Change a").await;

        let blame = f.cli().blame(&f.repo, "a.txt", Some(&first)).await.unwrap();
        assert_eq!(blame.lines.len(), 1);
        assert_eq!(blame.commits[0].hash, first);
    }

    #[tokio::test]
    async fn rejects_a_revision_that_could_be_an_option() {
        let f = Fixture::with_commit().await;
        assert!(
            f.cli()
                .blame(&f.repo, "README.md", Some("--reverse"))
                .await
                .is_err()
        );
    }
}
