//! Branches, tags and remotes, for the sidebar.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use super::{GitCli, GitError, Head, mask_secrets};

/// Fields per ref in [`REF_FORMAT`], each ended by a NUL byte.
const REF_FIELDS: usize = 8;

/// Full name, object, peeled object (annotated tags), symbolic target, `*`
/// for the current branch, upstream (full and short), and ahead/behind text.
///
/// The ahead/behind text is translated by Git, so [`GitCli::refs`] reads it
/// with `LC_ALL=C`.
const REF_FORMAT: &str = "--format=%(refname)%00%(objectname)%00%(*objectname)%00%(symref)%00\
                          %(HEAD)%00%(upstream)%00%(upstream:short)%00\
                          %(upstream:track,nobracket)%00";

/// All branches, remote branches and tags of a repository.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refs {
    /// The current branch, or the commit for a detached `HEAD`.
    pub head: Option<Head>,
    /// Full hash of `HEAD`. `None` before the first commit.
    pub head_commit: Option<String>,
    /// Local branches, sorted by name.
    pub branches: Vec<LocalBranch>,
    /// Remotes with their branches, sorted by name.
    pub remotes: Vec<Remote>,
    /// Tags, sorted by name.
    pub tags: Vec<Tag>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalBranch {
    /// Short name, for example `feature/login`.
    pub name: String,
    /// Full ref name, for example `refs/heads/feature/login`.
    pub refname: String,
    pub commit: String,
    /// `HEAD` points to this branch.
    pub current: bool,
    pub upstream: Option<Upstream>,
}

/// The branch that a local branch tracks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Upstream {
    /// Short name, for example `origin/main`.
    pub name: String,
    pub refname: String,
    /// The upstream branch no longer exists (deleted on the remote and pruned).
    pub gone: bool,
    /// Commits on the local branch that the upstream does not have.
    pub ahead: u32,
    /// Commits on the upstream that the local branch does not have.
    pub behind: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub name: String,
    /// URLs as Git uses them (after `insteadOf`), with secrets masked.
    pub fetch_urls: Vec<String>,
    pub push_urls: Vec<String>,
    pub branches: Vec<RemoteBranch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteBranch {
    /// Name on the remote, for example `feature/login`.
    pub name: String,
    /// Short name with the remote, for example `origin/feature/login`.
    pub short_name: String,
    /// Full ref name, for example `refs/remotes/origin/feature/login`.
    pub refname: String,
    pub commit: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub name: String,
    pub refname: String,
    /// The commit the tag points to (peeled for annotated tags).
    pub commit: String,
    pub annotated: bool,
}

impl GitCli {
    /// Reads all branches, remote branches, tags and remotes of `repo`.
    ///
    /// Ref names that are not valid UTF-8 are shown with replacement
    /// characters; Canopy cannot act on them.
    pub async fn refs(&self, repo: &Path) -> Result<Refs, GitError> {
        // Only the message language changes; Git prints `ahead 1` and
        // `(fetch)` in English, so the output can be read.
        let git = self.clone().with_env("LC_ALL", "C");
        let out = git
            .run(
                Some(repo),
                [
                    "for-each-ref",
                    REF_FORMAT,
                    "refs/heads",
                    "refs/remotes",
                    "refs/tags",
                ],
            )
            .await?;
        let records = parse_records(&out.stdout);
        let out = git.run(Some(repo), ["remote", "-v"]).await?;
        let urls = parse_remote_urls(&String::from_utf8_lossy(&out.stdout));

        let head = match self.head(repo).await {
            Ok(head) => Some(head),
            Err(GitError::Failed { .. }) => None,
            Err(err) => return Err(err),
        };
        let head_commit = self.head_commit(repo).await?;
        Ok(build_refs(records, urls, head, head_commit))
    }

    /// A value that changes when `HEAD` or any branch, remote branch, tag or
    /// stash moves. The history compares it to know when to reload.
    pub async fn ref_fingerprint(&self, repo: &Path) -> Result<String, GitError> {
        use std::hash::{Hash, Hasher};
        let snapshot = super::ops::snapshot(self, repo).await?;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        snapshot.hash(&mut hasher);
        Ok(format!("{:016x}", hasher.finish()))
    }
}

/// One line of [`REF_FORMAT`] output.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct RefRecord {
    refname: String,
    object: String,
    peeled: String,
    symref: String,
    head: bool,
    upstream: String,
    upstream_short: String,
    track: String,
}

/// Splits `for-each-ref` output into records. Every field ends with NUL, and
/// Git adds a newline after each record, so a newline starts every record but
/// the first.
fn parse_records(output: &[u8]) -> Vec<RefRecord> {
    let mut fields: Vec<String> = Vec::with_capacity(REF_FIELDS);
    let mut records = Vec::new();
    for field in output.split(|&b| b == 0) {
        let field = if fields.is_empty() {
            field.strip_prefix(b"\n").unwrap_or(field)
        } else {
            field
        };
        fields.push(String::from_utf8_lossy(field).into_owned());
        if fields.len() == REF_FIELDS {
            let mut f = std::mem::take(&mut fields).into_iter();
            let mut next = || f.next().unwrap_or_default();
            records.push(RefRecord {
                refname: next(),
                object: next(),
                peeled: next(),
                symref: next(),
                head: next() == "*",
                upstream: next(),
                upstream_short: next(),
                track: next(),
            });
        }
    }
    records
}

/// Reads `ahead 2, behind 1`, `ahead 2`, `behind 1`, `gone` or an empty
/// text. Returns `(gone, ahead, behind)`.
fn parse_track(track: &str) -> (bool, u32, u32) {
    if track.trim() == "gone" {
        return (true, 0, 0);
    }
    let (mut ahead, mut behind) = (0, 0);
    for part in track.split(',') {
        match part.trim().split_once(' ') {
            Some(("ahead", n)) => ahead = n.parse().unwrap_or(0),
            Some(("behind", n)) => behind = n.parse().unwrap_or(0),
            _ => {}
        }
    }
    (false, ahead, behind)
}

/// Fetch and push URLs per remote.
type RemoteUrls = BTreeMap<String, (Vec<String>, Vec<String>)>;

/// Reads `git remote -v`: `name TAB url SPACE (fetch)` or `(push)` per line.
fn parse_remote_urls(output: &str) -> RemoteUrls {
    let mut remotes = RemoteUrls::new();
    for line in output.lines() {
        let Some((name, rest)) = line.split_once('\t') else {
            continue;
        };
        let entry = remotes.entry(name.to_owned()).or_default();
        if let Some(url) = rest.strip_suffix(" (fetch)") {
            entry.0.push(mask_secrets(url).into_owned());
        } else if let Some(url) = rest.strip_suffix(" (push)") {
            entry.1.push(mask_secrets(url).into_owned());
        }
    }
    remotes
}

fn build_refs(
    records: Vec<RefRecord>,
    urls: RemoteUrls,
    head: Option<Head>,
    head_commit: Option<String>,
) -> Refs {
    let mut remotes: Vec<Remote> = urls
        .into_iter()
        .map(|(name, (fetch_urls, push_urls))| Remote {
            name,
            fetch_urls,
            push_urls,
            branches: Vec::new(),
        })
        .collect();
    // Remote names can contain `/`, so the longest matching name wins.
    let mut by_length: Vec<usize> = (0..remotes.len()).collect();
    by_length.sort_by_key(|&i| std::cmp::Reverse(remotes[i].name.len()));

    let mut refs = Refs {
        head,
        head_commit,
        ..Refs::default()
    };
    for r in records {
        if let Some(name) = r.refname.strip_prefix("refs/heads/") {
            let upstream = (!r.upstream.is_empty()).then(|| {
                let (gone, ahead, behind) = parse_track(&r.track);
                Upstream {
                    name: r.upstream_short.clone(),
                    refname: r.upstream.clone(),
                    gone,
                    ahead,
                    behind,
                }
            });
            refs.branches.push(LocalBranch {
                name: name.to_owned(),
                refname: r.refname.clone(),
                commit: r.object,
                current: r.head,
                upstream,
            });
        } else if let Some(short) = r.refname.strip_prefix("refs/remotes/") {
            // `refs/remotes/origin/HEAD` points to the default branch; skip it.
            if !r.symref.is_empty() {
                continue;
            }
            let index = by_length.iter().copied().find(|&i| {
                short
                    .strip_prefix(remotes[i].name.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
            });
            let index = index.unwrap_or_else(|| {
                // A remote-tracking ref without a configured remote.
                let name = short.split('/').next().unwrap_or(short).to_owned();
                remotes.push(Remote {
                    name,
                    fetch_urls: Vec::new(),
                    push_urls: Vec::new(),
                    branches: Vec::new(),
                });
                by_length.push(remotes.len() - 1);
                remotes.len() - 1
            });
            let remote = &mut remotes[index];
            remote.branches.push(RemoteBranch {
                name: short[remote.name.len() + 1..].to_owned(),
                short_name: short.to_owned(),
                refname: r.refname.clone(),
                commit: r.object,
            });
        } else if let Some(name) = r.refname.strip_prefix("refs/tags/") {
            let annotated = !r.peeled.is_empty();
            refs.tags.push(Tag {
                name: name.to_owned(),
                refname: r.refname.clone(),
                commit: if annotated { r.peeled } else { r.object },
                annotated,
            });
        }
    }
    remotes.sort_by(|a, b| a.name.cmp(&b.name));
    refs.remotes = remotes;
    refs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::Fixture;

    #[test]
    fn parses_track_texts() {
        assert_eq!(parse_track(""), (false, 0, 0));
        assert_eq!(parse_track("gone"), (true, 0, 0));
        assert_eq!(parse_track("ahead 3"), (false, 3, 0));
        assert_eq!(parse_track("behind 2"), (false, 0, 2));
        assert_eq!(parse_track("ahead 3, behind 2"), (false, 3, 2));
    }

    #[test]
    fn parses_records_with_a_newline_between_them() {
        let out = b"refs/heads/a\0oid1\0\0\0*\0\0\0\0\nrefs/tags/t\0oid2\0oid3\0\0 \0\0\0\0\n";
        let records = parse_records(out);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].refname, "refs/heads/a");
        assert!(records[0].head);
        assert_eq!(records[1].refname, "refs/tags/t");
        assert_eq!(records[1].peeled, "oid3");
        assert!(!records[1].head);
    }

    #[test]
    fn masks_passwords_in_remote_urls() {
        let urls = parse_remote_urls(
            "origin\thttps://example.invalid/r.git (fetch)\n\
             origin\thttps://ana:secret@example.invalid/r.git (push)\n",
        );
        let (fetch, push) = &urls["origin"];
        assert_eq!(fetch, &["https://example.invalid/r.git"]);
        assert!(!push[0].contains("secret"), "{push:?}");
    }

    #[tokio::test]
    async fn reads_branches_tags_and_remotes() {
        let f = Fixture::with_commit().await;
        f.add_remote("origin").await;
        f.branch("feature/ü#1").await;
        f.git(&["tag", "light"]).await;
        f.git(&["tag", "-a", "v1.0", "-m", "Release"]).await;
        f.commit(&[("a.txt", "two\n")], "Second").await;

        let refs = f.cli().refs(&f.repo).await.unwrap();

        let names: Vec<&str> = refs.branches.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["feature/ü#1", "main"]);
        let main = &refs.branches[1];
        assert!(main.current);
        assert_eq!(
            refs.head,
            Some(Head::Branch {
                name: "main".into()
            })
        );
        assert_eq!(refs.head_commit.as_deref(), Some(main.commit.as_str()));
        let upstream = main.upstream.as_ref().unwrap();
        assert_eq!(upstream.name, "origin/main");
        assert_eq!(
            (upstream.gone, upstream.ahead, upstream.behind),
            (false, 1, 0)
        );

        assert_eq!(refs.remotes.len(), 1);
        let origin = &refs.remotes[0];
        assert_eq!(origin.name, "origin");
        assert_eq!(origin.fetch_urls.len(), 1);
        assert_eq!(origin.push_urls.len(), 1);
        let remote_names: Vec<&str> = origin.branches.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(remote_names, ["main"]);
        assert_eq!(origin.branches[0].short_name, "origin/main");

        let tags: Vec<(&str, bool)> = refs
            .tags
            .iter()
            .map(|t| (t.name.as_str(), t.annotated))
            .collect();
        assert_eq!(tags, [("light", false), ("v1.0", true)]);
        // The annotated tag points to the first commit, not to the tag object.
        assert_eq!(refs.tags[0].commit, refs.tags[1].commit);
    }

    #[tokio::test]
    async fn groups_branches_of_a_remote_with_a_slash_in_its_name() {
        let f = Fixture::with_commit().await;
        let head = f.head().await;
        f.git(&["remote", "add", "team/a", "https://example.invalid/a.git"])
            .await;
        f.git(&["update-ref", "refs/remotes/team/a/fix/x", &head])
            .await;
        f.git(&["update-ref", "refs/remotes/stray/b", &head]).await;

        let refs = f.cli().refs(&f.repo).await.unwrap();

        let groups: Vec<(&str, Vec<&str>)> = refs
            .remotes
            .iter()
            .map(|r| {
                (
                    r.name.as_str(),
                    r.branches.iter().map(|b| b.name.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(groups, [("stray", vec!["b"]), ("team/a", vec!["fix/x"])]);
    }

    #[tokio::test]
    async fn marks_a_gone_upstream() {
        let f = Fixture::with_commit().await;
        f.add_remote("origin").await;
        f.git(&["update-ref", "-d", "refs/remotes/origin/main"])
            .await;

        let refs = f.cli().refs(&f.repo).await.unwrap();

        assert!(refs.branches[0].upstream.as_ref().unwrap().gone);
    }

    #[tokio::test]
    async fn detached_head_and_an_empty_repository() {
        let f = Fixture::with_commit().await;
        f.git(&["switch", "--quiet", "--detach"]).await;
        let refs = f.cli().refs(&f.repo).await.unwrap();
        assert!(matches!(refs.head, Some(Head::Detached { .. })));
        assert!(refs.branches.iter().all(|b| !b.current));

        let empty = Fixture::new().await;
        let refs = empty.cli().refs(&empty.repo).await.unwrap();
        assert!(refs.branches.is_empty());
        assert_eq!(
            refs.head,
            Some(Head::Branch {
                name: "main".into()
            })
        );
        assert_eq!(refs.head_commit, None);
    }

    #[tokio::test]
    async fn fingerprint_changes_when_a_branch_moves_or_head_switches() {
        let f = Fixture::with_commit().await;
        let git = f.cli();
        let first = git.ref_fingerprint(&f.repo).await.unwrap();
        assert_eq!(first, git.ref_fingerprint(&f.repo).await.unwrap());

        f.branch("other").await;
        let second = git.ref_fingerprint(&f.repo).await.unwrap();
        assert_ne!(first, second);

        // Same commit, other branch: only the symbolic HEAD changes.
        f.git(&["switch", "--quiet", "other"]).await;
        assert_ne!(second, git.ref_fingerprint(&f.repo).await.unwrap());
    }
}
