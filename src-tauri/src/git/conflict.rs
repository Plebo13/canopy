//! Reads a conflicted file for the conflict editor: the three versions from
//! the index stages and the file in the working tree. Also reads the two
//! sides of the conflict for the conflict overview.

use std::ffi::{OsStr, OsString};
use std::path::Path;

use serde::Serialize;

use super::{ConflictKind, GitCli, GitError, Head, RepoPath, Sequence};

/// Larger versions are not loaded; the editor offers only "choose a side".
pub const MAX_CONFLICT_BYTES: usize = 5 * 1024 * 1024;

/// Git looks at this many bytes for a NUL byte to tell binary files.
const BINARY_CHECK_BYTES: usize = 8000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFile {
    /// The common ancestor (stage 1). `None` if both sides added the file.
    pub base: Option<String>,
    /// The current branch, `HEAD` (stage 2). `None` if it deleted the file.
    pub ours: Option<String>,
    /// The incoming side (stage 3). `None` if it deleted the file.
    pub theirs: Option<String>,
    /// The file in the working tree, with Git's conflict markers. `None` if
    /// the file is not there.
    pub working: Option<String>,
    pub has_base: bool,
    pub has_ours: bool,
    pub has_theirs: bool,
    /// One version is binary, not UTF-8, or too large. Only "choose a side"
    /// works then.
    pub binary: bool,
    /// The working file uses CRLF line endings. All text above uses LF;
    /// saving converts back.
    pub crlf: bool,
}

/// The two sides of a conflicted file, for the conflict overview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSides {
    /// What stopped with the conflict.
    pub operation: Sequence,
    /// The current branch, `HEAD`.
    pub ours: ConflictSide,
    /// The commit that is merged, cherry-picked or reverted.
    pub theirs: ConflictSide,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSide {
    /// Branch names, or the short hash if no branch points at the side.
    pub label: String,
    /// What this side did to the file.
    pub change: SideChange,
    /// The last commit on this side that changed the file. `None` if there
    /// is none.
    pub last_commit: Option<SideCommit>,
}

/// What one side did to a conflicted file, from the `XY` code of the
/// unmerged entry: `A` is added, `D` is deleted, `U` is modified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SideChange {
    Modified,
    Added,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SideCommit {
    pub hash: String,
    pub subject: String,
    /// The author name (with `.mailmap` applied).
    pub author: String,
    /// Author time, Unix time in seconds.
    pub time: i64,
}

/// The pseudo ref of each operation that can stop with conflicts. The order
/// is the same as in [`GitCli::head_info`].
const SEQUENCE_HEADS: [(Sequence, &str); 3] = [
    (Sequence::Merge, "MERGE_HEAD"),
    (Sequence::CherryPick, "CHERRY_PICK_HEAD"),
    (Sequence::Revert, "REVERT_HEAD"),
];

impl GitCli {
    /// Reads the versions of a conflicted file. Fails if the file has no
    /// conflict.
    pub async fn conflict_file(
        &self,
        repo: &Path,
        path: &RepoPath,
    ) -> Result<ConflictFile, GitError> {
        let os_path = path.to_os()?;
        let blobs = self.unmerged_stages(repo, path, &os_path).await?;

        let mut versions: Vec<Option<Vec<u8>>> = Vec::with_capacity(3);
        for blob in &blobs {
            versions.push(match blob {
                Some(object) => Some(self.blob(repo, object).await?),
                None => None,
            });
        }
        let working = match std::fs::read(repo.join(&os_path)) {
            Ok(bytes) => Some(bytes),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(err.into()),
        };

        let all = versions.iter().flatten().chain(working.iter());
        let binary = all.clone().any(|bytes| is_binary(bytes));
        let crlf = working
            .as_deref()
            .or(versions[1].as_deref())
            .is_some_and(uses_crlf);
        let text = |bytes: &Option<Vec<u8>>| -> Option<String> {
            if binary {
                return None;
            }
            bytes
                .as_ref()
                .map(|b| String::from_utf8_lossy(b).replace("\r\n", "\n"))
        };
        Ok(ConflictFile {
            base: text(&versions[0]),
            ours: text(&versions[1]),
            theirs: text(&versions[2]),
            working: text(&working),
            has_base: blobs[0].is_some(),
            has_ours: blobs[1].is_some(),
            has_theirs: blobs[2].is_some(),
            binary,
            crlf,
        })
    }

    async fn blob(&self, repo: &Path, object: &str) -> Result<Vec<u8>, GitError> {
        super::log::validate_object_id(object)?;
        Ok(self
            .run(Some(repo), ["cat-file", "blob", object])
            .await?
            .stdout)
    }

    /// Reads the two sides of a conflicted file: the branch, what the side
    /// did to the file and the last commit that changed it. Fails if the
    /// file has no conflict, or if no merge, cherry-pick or revert is in
    /// progress.
    pub async fn conflict_sides(
        &self,
        repo: &Path,
        path: &RepoPath,
    ) -> Result<ConflictSides, GitError> {
        let os_path = path.to_os()?;
        let stages = self.unmerged_stages(repo, path, &os_path).await?;
        let mask = stages
            .iter()
            .enumerate()
            .filter(|(_, blob)| blob.is_some())
            .fold(0, |mask, (stage, _)| mask | 1 << stage);
        let (ours_change, theirs_change) = side_changes(conflict_kind(mask));

        let mut sequence = None;
        for (operation, name) in SEQUENCE_HEADS {
            if let Some(commit) = self.commit_of(repo, name).await? {
                sequence = Some((operation, commit));
                break;
            }
        }
        let Some((operation, theirs)) = sequence else {
            return Err(GitError::Stale(format!(
                "The conflict in {} is not from a merge, cherry-pick or revert.",
                path.path
            )));
        };

        let ours_label = match self.head(repo).await? {
            Head::Branch { name } => name,
            Head::Detached { commit } => commit,
        };
        Ok(ConflictSides {
            operation,
            ours: ConflictSide {
                label: ours_label,
                change: ours_change,
                last_commit: self.last_commit(repo, "HEAD", &os_path).await?,
            },
            theirs: ConflictSide {
                label: self.branches_at(repo, &theirs).await?,
                change: theirs_change,
                last_commit: self.last_commit(repo, &theirs, &os_path).await?,
            },
        })
    }

    /// The blob of each index stage (base, ours, theirs) of `path`. Fails
    /// with [`GitError::Stale`] if the file has no conflict.
    async fn unmerged_stages(
        &self,
        repo: &Path,
        path: &RepoPath,
        os_path: &OsStr,
    ) -> Result<[Option<String>; 3], GitError> {
        let out = self
            .run(
                Some(repo),
                [
                    OsStr::new("ls-files"),
                    "--unmerged".as_ref(),
                    "-z".as_ref(),
                    "--".as_ref(),
                    os_path,
                ],
            )
            .await?;
        let wanted = path.path_bytes.as_deref().unwrap_or(path.path.as_bytes());
        // `<mode> <object> <stage>\t<path>` per entry.
        let mut blobs: [Option<String>; 3] = [None, None, None];
        for entry in out.stdout.split(|&b| b == 0).filter(|e| !e.is_empty()) {
            let Some(tab) = entry.iter().position(|&b| b == b'\t') else {
                continue;
            };
            // A folder path also lists the files in it.
            if &entry[tab + 1..] != wanted {
                continue;
            }
            let meta = String::from_utf8_lossy(&entry[..tab]);
            let parts: Vec<&str> = meta.split(' ').collect();
            if let [_, object, stage] = parts[..]
                && let Ok(stage @ 1..=3) = stage.parse::<usize>()
            {
                blobs[stage - 1] = Some(object.to_owned());
            }
        }
        if blobs.iter().all(Option::is_none) {
            return Err(GitError::Stale(format!(
                "{} has no conflict any more. Look at the changes again.",
                path.path
            )));
        }
        Ok(blobs)
    }

    /// The full hash of the commit that the pseudo ref `name` points to, or
    /// `None` if the ref does not exist.
    async fn commit_of(&self, repo: &Path, name: &str) -> Result<Option<String>, GitError> {
        let spec = format!("{name}^{{commit}}");
        match self
            .run(Some(repo), ["rev-parse", "--quiet", "--verify", &spec])
            .await
        {
            Ok(out) => {
                let hash = out.stdout_string()?.trim().to_owned();
                super::log::validate_object_id(&hash)?;
                Ok(Some(hash))
            }
            // Exit code 1 with `--verify --quiet` means the ref does not exist.
            Err(GitError::Failed { code: Some(1), .. }) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// The local branches that point at `commit`, separated by commas. If
    /// there are none, the remote branches; if there are none, the short
    /// hash.
    async fn branches_at(&self, repo: &Path, commit: &str) -> Result<String, GitError> {
        super::log::validate_object_id(commit)?;
        let points_at = format!("--points-at={commit}");
        let out = self
            .run(
                Some(repo),
                [
                    "for-each-ref",
                    &points_at,
                    "--format=%(refname)%00%(symref)",
                    "refs/heads/",
                    "refs/remotes/",
                ],
            )
            .await?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut local = Vec::new();
        let mut remote = Vec::new();
        for line in text.lines() {
            let (refname, symref) = line.split_once('\0').unwrap_or((line, ""));
            if !symref.is_empty() {
                // `origin/HEAD` is a pointer, not a branch.
                continue;
            }
            if let Some(name) = refname.strip_prefix("refs/heads/") {
                local.push(name);
            } else if let Some(name) = refname.strip_prefix("refs/remotes/") {
                remote.push(name);
            }
        }
        let names = if local.is_empty() { remote } else { local };
        if !names.is_empty() {
            return Ok(names.join(", "));
        }
        let out = self
            .run(Some(repo), ["rev-parse", "--short", commit])
            .await?;
        Ok(out.stdout_string()?.trim().to_owned())
    }

    /// The last commit reachable from `rev` that changed `path`.
    async fn last_commit(
        &self,
        repo: &Path,
        rev: &str,
        path: &OsStr,
    ) -> Result<Option<SideCommit>, GitError> {
        let args: Vec<OsString> = [
            OsStr::new("log"),
            "-1".as_ref(),
            "--no-color".as_ref(),
            "--no-show-signature".as_ref(),
            "--encoding=UTF-8".as_ref(),
            "--format=%H%x00%s%x00%aN%x00%at".as_ref(),
            "--end-of-options".as_ref(),
            rev.as_ref(),
            "--".as_ref(),
            path,
        ]
        .map(OsString::from)
        .into();
        let out = self.run(Some(repo), args).await?;
        let text = String::from_utf8_lossy(&out.stdout);
        let text = text.trim_end_matches(['\r', '\n']);
        if text.is_empty() {
            return Ok(None);
        }
        let fields: Vec<&str> = text.split('\0').collect();
        let [hash, subject, author, time] = fields[..] else {
            return Err(GitError::UnexpectedOutput(format!(
                "git log printed {} fields, expected 4",
                fields.len()
            )));
        };
        Ok(Some(SideCommit {
            hash: hash.to_owned(),
            subject: subject.to_owned(),
            author: author.to_owned(),
            time: time.parse().unwrap_or(0),
        }))
    }
}

/// The conflict kind for a set of index stages: bit 0 is the base, bit 1
/// ours, bit 2 theirs. This is how Git computes the `XY` code of
/// `git status`.
fn conflict_kind(mask: u8) -> ConflictKind {
    match mask {
        1 => ConflictKind::BothDeleted,
        2 => ConflictKind::AddedByUs,
        3 => ConflictKind::DeletedByThem,
        4 => ConflictKind::AddedByThem,
        5 => ConflictKind::DeletedByUs,
        6 => ConflictKind::BothAdded,
        _ => ConflictKind::BothModified,
    }
}

/// The change of ours and theirs: the `X` and the `Y` letter of the code.
fn side_changes(kind: ConflictKind) -> (SideChange, SideChange) {
    use SideChange::{Added, Deleted, Modified};
    match kind {
        ConflictKind::BothDeleted => (Deleted, Deleted),
        ConflictKind::AddedByUs => (Added, Modified),
        ConflictKind::DeletedByThem => (Modified, Deleted),
        ConflictKind::AddedByThem => (Modified, Added),
        ConflictKind::DeletedByUs => (Deleted, Modified),
        ConflictKind::BothAdded => (Added, Added),
        ConflictKind::BothModified => (Modified, Modified),
    }
}

fn is_binary(bytes: &[u8]) -> bool {
    bytes.len() > MAX_CONFLICT_BYTES
        || bytes[..bytes.len().min(BINARY_CHECK_BYTES)].contains(&0)
        || std::str::from_utf8(bytes).is_err()
}

/// More CRLF than plain LF line ends.
fn uses_crlf(bytes: &[u8]) -> bool {
    let crlf = bytes.windows(2).filter(|w| w == b"\r\n").count();
    let lf = bytes.iter().filter(|&&b| b == b'\n').count();
    crlf > 0 && crlf * 2 >= lf
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::Fixture;

    fn path(p: &str) -> RepoPath {
        RepoPath {
            path: p.into(),
            path_bytes: None,
        }
    }

    #[tokio::test]
    async fn reads_the_three_versions_and_the_markers() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;

        let file = f
            .cli()
            .conflict_file(&f.repo, &path("c.txt"))
            .await
            .unwrap();

        assert!(file.has_base && file.has_ours && file.has_theirs);
        assert!(!file.binary);
        assert!(file.working.unwrap().contains("<<<<<<<"));
        assert_ne!(file.ours, file.theirs);
    }

    #[tokio::test]
    async fn a_file_without_conflict_is_stale() {
        let f = Fixture::with_commit().await;
        let err = f
            .cli()
            .conflict_file(&f.repo, &path("README.md"))
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::Stale(_)), "{err:?}");
    }

    async fn sides(f: &Fixture, file: &str) -> ConflictSides {
        f.cli().conflict_sides(&f.repo, &path(file)).await.unwrap()
    }

    async fn short(f: &Fixture, rev: &str) -> String {
        f.git(&["rev-parse", "--short", rev])
            .await
            .trim()
            .to_owned()
    }

    #[tokio::test]
    async fn merge_sides_name_the_branches_and_the_last_commits() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;
        let theirs_hash = f.git(&["rev-parse", "other"]).await.trim().to_owned();

        let s = sides(&f, "c.txt").await;

        assert_eq!(s.operation, Sequence::Merge);
        assert_eq!(s.ours.label, "main");
        assert_eq!(s.ours.change, SideChange::Modified);
        let ours = s.ours.last_commit.unwrap();
        assert_eq!(ours.hash, f.head().await);
        assert_eq!(ours.subject, "ours");
        assert_eq!(ours.author, crate::git::test_support::FIXTURE_NAME);
        assert!(ours.time > 0);
        assert_eq!(s.theirs.label, "other");
        assert_eq!(s.theirs.change, SideChange::Modified);
        let theirs = s.theirs.last_commit.unwrap();
        assert_eq!(theirs.hash, theirs_hash);
        assert_eq!(theirs.subject, "theirs");
    }

    #[tokio::test]
    async fn merge_of_a_remote_branch_names_the_remote_branch() {
        let f = Fixture::with_commit().await;
        f.add_remote("origin").await;
        f.commit(&[("c.txt", "base\n")], "base").await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        f.commit(&[("c.txt", "theirs\n")], "theirs").await;
        f.git(&["push", "--quiet", "origin", "other"]).await;
        // `origin/HEAD` points at the commit too, but it is not a branch.
        f.git(&["remote", "set-head", "origin", "other"]).await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.git(&["branch", "--quiet", "-D", "other"]).await;
        f.commit(&[("c.txt", "ours\n")], "ours").await;
        f.git_fails(&["merge", "--no-edit", "origin/other"]).await;

        assert_eq!(sides(&f, "c.txt").await.theirs.label, "origin/other");
    }

    #[tokio::test]
    async fn cherry_pick_on_a_detached_head_uses_short_hashes() {
        let f = Fixture::with_commit().await;
        f.commit(&[("c.txt", "base\n")], "base").await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        let picked = f.commit(&[("c.txt", "picked\n")], "pick me").await;
        // No branch points at the picked commit any more.
        f.commit(&[("d.txt", "d\n")], "later").await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.commit(&[("c.txt", "ours\n")], "ours").await;
        f.git(&["switch", "--quiet", "--detach"]).await;
        f.git_fails(&["cherry-pick", &picked]).await;

        let s = sides(&f, "c.txt").await;

        assert_eq!(s.operation, Sequence::CherryPick);
        assert_eq!(s.ours.label, short(&f, "HEAD").await);
        assert_eq!(s.ours.last_commit.unwrap().subject, "ours");
        assert_eq!(s.theirs.label, short(&f, &picked).await);
        let theirs = s.theirs.last_commit.unwrap();
        assert_eq!(theirs.hash, picked);
        assert_eq!(theirs.subject, "pick me");
    }

    #[tokio::test]
    async fn revert_sides() {
        let f = Fixture::with_commit().await;
        f.commit(&[("c.txt", "one\n")], "one").await;
        let reverted = f.commit(&[("c.txt", "two\n")], "two").await;
        f.commit(&[("c.txt", "three\n")], "three").await;
        f.git_fails(&["revert", "--no-edit", &reverted]).await;

        let s = sides(&f, "c.txt").await;

        assert_eq!(s.operation, Sequence::Revert);
        assert_eq!(s.ours.label, "main");
        assert_eq!(s.ours.change, SideChange::Modified);
        assert_eq!(s.ours.last_commit.unwrap().subject, "three");
        assert_eq!(s.theirs.label, short(&f, &reverted).await);
        assert_eq!(s.theirs.change, SideChange::Modified);
        assert_eq!(s.theirs.last_commit.unwrap().hash, reverted);
    }

    #[tokio::test]
    async fn delete_modify_conflict() {
        let f = Fixture::with_commit().await;
        f.commit(&[("c.txt", "base\n")], "base").await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        f.commit(&[("c.txt", "theirs\n")], "change it").await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.git(&["rm", "--quiet", "c.txt"]).await;
        f.git(&["commit", "--quiet", "-m", "delete it"]).await;
        f.git_fails(&["merge", "--no-edit", "other"]).await;

        let s = sides(&f, "c.txt").await;

        assert_eq!(s.ours.change, SideChange::Deleted);
        assert_eq!(s.ours.last_commit.unwrap().subject, "delete it");
        assert_eq!(s.theirs.change, SideChange::Modified);
        assert_eq!(s.theirs.last_commit.unwrap().subject, "change it");
    }

    #[tokio::test]
    async fn branch_names_with_a_hash_sign_and_a_leading_dash() {
        let f = Fixture::with_commit().await;
        f.commit(&[("-x.txt", "base\n")], "base").await;
        f.git(&["switch", "--quiet", "-c", "#theirs"]).await;
        let theirs = f.commit(&[("-x.txt", "theirs\n")], "# theirs").await;
        // `git branch` refuses a name with a leading `-`, but a fetch or
        // `update-ref` can create one.
        f.git(&["update-ref", "refs/heads/-theirs", &theirs]).await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.git(&["update-ref", "refs/heads/-ours", "main"]).await;
        f.git(&["symbolic-ref", "HEAD", "refs/heads/-ours"]).await;
        f.git(&["branch", "--quiet", "-D", "main"]).await;
        f.commit(&[("-x.txt", "ours\n")], "ours").await;
        f.git_fails(&["merge", "--no-edit", &theirs]).await;

        let s = sides(&f, "-x.txt").await;

        assert_eq!(s.ours.label, "-ours");
        assert_eq!(s.ours.last_commit.unwrap().subject, "ours");
        assert_eq!(s.theirs.label, "#theirs, -theirs");
        assert_eq!(s.theirs.last_commit.unwrap().subject, "# theirs");
    }

    #[tokio::test]
    async fn a_path_is_not_a_pattern() {
        let f = Fixture::with_commit().await;
        f.commit(&[("a*.txt", "base\n")], "base").await;
        f.git(&["switch", "--quiet", "-c", "other"]).await;
        f.commit(&[("a*.txt", "theirs\n")], "theirs").await;
        f.git(&["switch", "--quiet", "main"]).await;
        f.commit(&[("a*.txt", "ours\n")], "ours").await;
        // A later commit on `HEAD` that `a*.txt` matches as a pattern.
        f.commit(&[("ab.txt", "b\n")], "not this one").await;
        f.git_fails(&["merge", "--no-edit", "other"]).await;

        let s = sides(&f, "a*.txt").await;

        assert_eq!(s.ours.last_commit.unwrap().subject, "ours");
    }

    #[tokio::test]
    async fn a_conflict_without_a_sequence_head_is_an_error() {
        let f = Fixture::with_commit().await;
        f.commit(&[("c.txt", "base\n")], "base").await;
        f.write("c.txt", "stashed\n");
        f.git(&["stash", "push", "--quiet"]).await;
        f.commit(&[("c.txt", "ours\n")], "ours").await;
        f.git_fails(&["stash", "apply", "--quiet"]).await;

        let err = f
            .cli()
            .conflict_sides(&f.repo, &path("c.txt"))
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::Stale(_)), "{err:?}");
    }

    #[tokio::test]
    async fn sides_of_a_file_without_conflict_are_stale() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;
        let err = f
            .cli()
            .conflict_sides(&f.repo, &path("README.md"))
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::Stale(_)), "{err:?}");
    }

    #[test]
    fn stage_masks_match_the_status_codes() {
        use SideChange::{Added, Deleted, Modified};
        let expected = [
            (1, (Deleted, Deleted)),   // DD
            (2, (Added, Modified)),    // AU
            (3, (Modified, Deleted)),  // UD
            (4, (Modified, Added)),    // UA
            (5, (Deleted, Modified)),  // DU
            (6, (Added, Added)),       // AA
            (7, (Modified, Modified)), // UU
        ];
        for (mask, changes) in expected {
            assert_eq!(side_changes(conflict_kind(mask)), changes, "mask {mask}");
        }
    }

    #[test]
    fn detects_crlf_and_binary() {
        assert!(uses_crlf(b"a\r\nb\r\n"));
        assert!(!uses_crlf(b"a\nb\n"));
        assert!(is_binary(b"a\0b"));
        assert!(is_binary(&[0xff, 0xfe, b'a']));
        assert!(!is_binary("ü\n".as_bytes()));
    }
}
