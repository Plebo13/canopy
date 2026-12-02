//! Reads a conflicted file for the conflict editor: the three versions from
//! the index stages and the file in the working tree.

use std::path::Path;

use serde::Serialize;

use super::{GitCli, GitError, RepoPath};

/// Larger versions are not loaded; the editor offers only "choose a side".
pub const MAX_CONFLICT_BYTES: usize = 5 * 1024 * 1024;

/// Git looks at this many bytes for a NUL byte to tell binary files.
pub(super) const BINARY_CHECK_BYTES: usize = 8000;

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

impl GitCli {
    /// Reads the versions of a conflicted file. Fails if the file has no
    /// conflict.
    pub async fn conflict_file(
        &self,
        repo: &Path,
        path: &RepoPath,
    ) -> Result<ConflictFile, GitError> {
        let os_path = path.to_os()?;
        let out = self
            .run(
                Some(repo),
                [
                    std::ffi::OsStr::new("ls-files"),
                    "--unmerged".as_ref(),
                    "-z".as_ref(),
                    "--".as_ref(),
                    os_path.as_os_str(),
                ],
            )
            .await?;
        // `<mode> <object> <stage>\t<path>` per entry.
        let mut blobs: [Option<String>; 3] = [None, None, None];
        for entry in out.stdout.split(|&b| b == 0).filter(|e| !e.is_empty()) {
            let text = String::from_utf8_lossy(entry);
            let Some((meta, _)) = text.split_once('\t') else {
                continue;
            };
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
        // One byte more than the limit shows that the version is too large.
        self.read_blob(repo, object.as_ref(), MAX_CONFLICT_BYTES + 1)
            .await
    }

    /// Reads a blob with `git cat-file blob <spec>`. `spec` is an object ID
    /// or `<commit>:<path>`; the caller makes sure that it is not an option.
    /// Reads at most `limit` bytes. If it gets `limit` bytes, the blob can
    /// be larger, and Git is stopped.
    pub(super) async fn read_blob(
        &self,
        repo: &Path,
        spec: &std::ffi::OsStr,
        limit: usize,
    ) -> Result<Vec<u8>, GitError> {
        let mut process = self.spawn(Some(repo), ["cat-file".as_ref(), "blob".as_ref(), spec])?;
        let mut bytes = Vec::new();
        process.read_to_limit(&mut bytes, limit).await?;
        if bytes.len() < limit {
            // All output is read: Git's exit status tells if the blob exists.
            process.finish().await?;
        }
        // Else dropping the process stops Git.
        Ok(bytes)
    }
}

pub(super) fn is_binary(bytes: &[u8]) -> bool {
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

    #[test]
    fn detects_crlf_and_binary() {
        assert!(uses_crlf(b"a\r\nb\r\n"));
        assert!(!uses_crlf(b"a\nb\n"));
        assert!(is_binary(b"a\0b"));
        assert!(is_binary(&[0xff, 0xfe, b'a']));
        assert!(!is_binary("ü\n".as_bytes()));
    }
}
