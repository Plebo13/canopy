//! Stash entries and worktrees, for the sidebar.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{GitCli, GitError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StashEntry {
    /// Position in the stash list: `stash@{index}`. Changes when entries are
    /// added or dropped, so actions also pass `commit`.
    pub index: usize,
    pub commit: String,
    /// Unix time in seconds.
    pub time: i64,
    /// For example `On main: my message` or `WIP on main: 1a2b3c4 Subject`.
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: PathBuf,
    /// The first worktree: the one with the `.git` folder.
    pub main: bool,
    /// `None` for a bare repository.
    pub head: Option<String>,
    /// Short branch name; `None` when detached.
    pub branch: Option<String>,
    pub bare: bool,
    /// Set if the worktree is locked, with the reason (may be empty).
    pub locked: Option<String>,
    /// Set if Git would prune it, for example because the folder is gone.
    pub prunable: Option<String>,
}

impl GitCli {
    /// Lists the stash, newest first.
    pub async fn stash_list(&self, repo: &Path) -> Result<Vec<StashEntry>, GitError> {
        let out = self
            .run(
                Some(repo),
                [
                    "stash",
                    "list",
                    "--no-show-signature",
                    "--format=%H%x00%ct%x00%gs%x00",
                ],
            )
            .await?;
        Ok(parse_stash(&out.stdout))
    }

    /// Lists all worktrees of the repository. The first is the main one.
    pub async fn worktrees(&self, repo: &Path) -> Result<Vec<Worktree>, GitError> {
        let out = self
            .run(Some(repo), ["worktree", "list", "--porcelain"])
            .await?;
        Ok(parse_worktrees(&String::from_utf8_lossy(&out.stdout)))
    }
}

fn parse_stash(output: &[u8]) -> Vec<StashEntry> {
    let mut fields = Vec::with_capacity(3);
    let mut entries = Vec::new();
    for field in output.split(|&b| b == 0) {
        let field = if fields.is_empty() {
            field.strip_prefix(b"\n").unwrap_or(field)
        } else {
            field
        };
        fields.push(String::from_utf8_lossy(field).into_owned());
        if fields.len() == 3 {
            let mut f = std::mem::take(&mut fields).into_iter();
            let commit = f.next().unwrap_or_default();
            let time = f.next().unwrap_or_default().parse().unwrap_or(0);
            let message = f.next().unwrap_or_default();
            if !commit.is_empty() {
                entries.push(StashEntry {
                    index: entries.len(),
                    commit,
                    time,
                    message,
                });
            }
        }
    }
    entries
}

/// Parses `git worktree list --porcelain`: blocks of `key value` lines,
/// separated by an empty line.
fn parse_worktrees(output: &str) -> Vec<Worktree> {
    let mut list = Vec::new();
    for block in output.split("\n\n") {
        let mut tree: Option<Worktree> = None;
        for line in block.lines() {
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            if key == "worktree" {
                tree = Some(Worktree {
                    path: PathBuf::from(value),
                    main: list.is_empty(),
                    head: None,
                    branch: None,
                    bare: false,
                    locked: None,
                    prunable: None,
                });
                continue;
            }
            let Some(t) = tree.as_mut() else { continue };
            match key {
                "HEAD" => t.head = Some(value.to_owned()),
                "branch" => {
                    t.branch = Some(
                        value
                            .strip_prefix("refs/heads/")
                            .unwrap_or(value)
                            .to_owned(),
                    )
                }
                "bare" => t.bare = true,
                "locked" => t.locked = Some(value.to_owned()),
                "prunable" => t.prunable = Some(value.to_owned()),
                _ => {}
            }
        }
        if let Some(t) = tree {
            list.push(t);
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stash_entries() {
        let out = b"aaa\x001700000000\x00On main: first\x00\nbbb\x001600000000\x00WIP on main: 1234567 x\x00\n";
        let entries = parse_stash(out);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].index, 0);
        assert_eq!(entries[0].message, "On main: first");
        assert_eq!(entries[1].commit, "bbb");
        assert_eq!(entries[1].index, 1);
    }

    #[test]
    fn parses_worktrees() {
        let out = "worktree /r\nHEAD 111\nbranch refs/heads/main\n\n\
                   worktree /r-wt\nHEAD 222\ndetached\nlocked\n\n\
                   worktree /gone\nHEAD 333\nbranch refs/heads/feature/x\nprunable gitdir file points to non-existent location\n";
        let list = parse_worktrees(out);
        assert_eq!(list.len(), 3);
        assert!(list[0].main);
        assert_eq!(list[0].branch.as_deref(), Some("main"));
        assert_eq!(list[1].branch, None);
        assert_eq!(list[1].locked.as_deref(), Some(""));
        assert_eq!(list[2].branch.as_deref(), Some("feature/x"));
        assert!(list[2].prunable.is_some());
    }
}
