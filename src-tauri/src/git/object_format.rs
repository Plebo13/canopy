//! The hash algorithm of a repository, and the check for full object IDs.
//!
//! A hash from the UI goes to Git as a revision argument. Git reads a string
//! of exactly the repository's hash length as an object ID, never as a ref
//! name. A string of any other length can be a ref name: in a SHA-1
//! repository, a tag can be called by 64 hex digits. So the check must know
//! the hash length of the repository.
//!
//! The format cannot change in a repository, so it is read once per path
//! (`git rev-parse --show-object-format`) and kept in memory. The cache lives
//! in [`GitCli`] and all copies of it share it. An entry is dropped when:
//!
//! - the repository leaves the list, is added again, or is created by
//!   `init` or `clone` ([`GitCli::forget_object_format`]);
//! - a hash has the length of the other format. That is the only case in
//!   which the cached value can be wrong (the folder was replaced behind
//!   Canopy's back), so Git is asked again once and the entry is renewed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{GitCli, GitError};

/// The hash algorithm of a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectFormat {
    Sha1,
    Sha256,
}

impl ObjectFormat {
    /// The number of hexadecimal digits in a full object ID.
    pub fn hex_len(self) -> usize {
        match self {
            Self::Sha1 => 40,
            Self::Sha256 => 64,
        }
    }

    fn parse(text: &str) -> Result<Self, GitError> {
        match text.trim() {
            "sha1" => Ok(Self::Sha1),
            "sha256" => Ok(Self::Sha256),
            other => Err(GitError::UnexpectedOutput(format!(
                "git rev-parse --show-object-format printed {other:?}"
            ))),
        }
    }
}

/// Object format by repository path.
#[derive(Debug, Default)]
pub(super) struct ObjectFormats(Mutex<HashMap<PathBuf, ObjectFormat>>);

impl ObjectFormats {
    fn get(&self, repo: &Path) -> Option<ObjectFormat> {
        let map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        map.get(repo).copied()
    }

    fn set(&self, repo: &Path, format: ObjectFormat) {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        map.insert(repo.to_owned(), format);
    }

    fn remove(&self, repo: &Path) {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(repo);
    }
}

impl GitCli {
    /// The hash algorithm of the repository at `repo`. The first call for a
    /// path runs Git; later calls read the cache.
    pub async fn object_format(&self, repo: &Path) -> Result<ObjectFormat, GitError> {
        if let Some(format) = self.object_formats.get(repo) {
            return Ok(format);
        }
        self.read_object_format(repo).await
    }

    async fn read_object_format(&self, repo: &Path) -> Result<ObjectFormat, GitError> {
        let out = self
            .run(Some(repo), ["rev-parse", "--show-object-format"])
            .await?;
        let format = ObjectFormat::parse(&out.stdout_string()?)?;
        self.object_formats.set(repo, format);
        Ok(format)
    }

    /// Sets the cached hash algorithm, for tests with a fake Git.
    #[cfg(test)]
    pub(super) fn set_object_format(&self, repo: &Path, format: ObjectFormat) {
        self.object_formats.set(repo, format);
    }

    /// Drops the cached hash algorithm of `repo`. Call it when the
    /// repository leaves the list, is added again, or is created.
    pub fn forget_object_format(&self, repo: &Path) {
        self.object_formats.remove(repo);
    }

    /// Accepts only a full hexadecimal object ID of the length that the
    /// repository at `repo` uses: 40 digits for SHA-1, 64 for SHA-256. This
    /// keeps values from the UI from being read as Git options, revision
    /// syntax or ref names.
    ///
    /// An abbreviated hash is refused too: Git resolves it to a ref with the
    /// same name first, so a tag named `6ba379d6` from a remote could point
    /// at another commit. The UI only sends hashes that Git printed in full
    /// (`%H`, `%P`, `rev-parse`), so they have the full length.
    pub(super) async fn validate_object_id(&self, repo: &Path, id: &str) -> Result<(), GitError> {
        if !is_hex_of_known_length(id) {
            return Err(not_a_full_hash(id));
        }
        let cached = self.object_format(repo).await?;
        if id.len() == cached.hex_len() {
            return Ok(());
        }
        // The other length. The folder can have been replaced by a
        // repository of the other format, so ask Git once more.
        let current = self.read_object_format(repo).await?;
        if id.len() == current.hex_len() {
            Ok(())
        } else {
            Err(not_a_full_hash(id))
        }
    }
}

/// The syntax check only: 40 or 64 hexadecimal digits. It does not know the
/// repository, so it cannot tell a SHA-1 repository from a SHA-256 one. Use
/// it only when the value is read from Git output and no repository is known
/// to the caller.
pub(super) fn is_hex_of_known_length(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn not_a_full_hash(id: &str) -> GitError {
    GitError::InvalidArgument(format!("not a full commit hash: {id:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::Fixture;

    const SHA1: &str = "0123456789abcdefABCDEF0123456789abcdef01";

    fn sha256() -> String {
        "0123456789abcdef".repeat(4)
    }

    fn invalid(result: Result<(), GitError>) -> bool {
        matches!(result, Err(GitError::InvalidArgument(_)))
    }

    #[test]
    fn syntax_check_accepts_only_40_or_64_hex_digits() {
        assert!(is_hex_of_known_length(SHA1));
        assert!(is_hex_of_known_length(&sha256()));
        for bad in [
            &SHA1[..8],
            &SHA1[..39],
            &format!("{SHA1}0"),
            &sha256()[..63],
            &format!("{}0", sha256()),
            &format!("{}g", &SHA1[..39]),
            &format!("-{}", &SHA1[..39]),
            "",
        ] {
            assert!(!is_hex_of_known_length(bad), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn sha1_repository_refuses_a_64_digit_tag_name() {
        let fx = Fixture::with_commit().await;
        let git = fx.cli();
        let head = fx.head().await;
        assert_eq!(
            git.object_format(&fx.repo).await.unwrap(),
            ObjectFormat::Sha1
        );

        // A tag with 64 hex digits is a valid ref name in a SHA-1 repository.
        let tag = sha256();
        fx.git(&["tag", &tag, &head]).await;
        assert!(invalid(git.validate_object_id(&fx.repo, &tag).await));
        let err = git.commit_details(&fx.repo, &tag).await.unwrap_err();
        assert!(matches!(err, GitError::InvalidArgument(_)), "{err:?}");

        // The real hash is fine, in any letter case, and the 40-digit
        // check still refuses what is not a full hash.
        git.validate_object_id(&fx.repo, &head).await.unwrap();
        git.validate_object_id(&fx.repo, &head.to_uppercase())
            .await
            .unwrap();
        for bad in [&head[..39], &head[..8], "HEAD", "--output=/tmp/x", ""] {
            assert!(
                invalid(git.validate_object_id(&fx.repo, bad).await),
                "{bad:?}"
            );
        }
        git.commit_details(&fx.repo, &head).await.unwrap();
    }

    #[tokio::test]
    async fn sha256_repository_accepts_64_digits_and_refuses_40() {
        let Some(fx) = Fixture::new_sha256().await else {
            return; // This Git has no SHA-256 support.
        };
        let git = fx.cli();
        let head = fx.commit(&[("a.txt", "a\n")], "first").await;
        assert_eq!(head.len(), 64);
        assert_eq!(
            git.object_format(&fx.repo).await.unwrap(),
            ObjectFormat::Sha256
        );

        git.validate_object_id(&fx.repo, &head).await.unwrap();
        let details = git.commit_details(&fx.repo, &head).await.unwrap();
        assert_eq!(details.hash, head);
        for bad in [&head[..40], &head[..63], &head[..8], ""] {
            assert!(
                invalid(git.validate_object_id(&fx.repo, bad).await),
                "{bad:?}"
            );
        }
        let err = git.commit_details(&fx.repo, &head[..40]).await.unwrap_err();
        assert!(matches!(err, GitError::InvalidArgument(_)), "{err:?}");
    }

    #[tokio::test]
    async fn format_is_read_once_per_repository() {
        let fx = Fixture::with_commit().await;
        let git = fx.cli();
        let head = fx.head().await;
        git.validate_object_id(&fx.repo, &head).await.unwrap();

        // Without the repository, Git cannot run in the folder. A second
        // check that still works did not start Git.
        let moved = fx.repo.with_extension("moved");
        std::fs::rename(&fx.repo, &moved).unwrap();
        let again = git.validate_object_id(&fx.repo, &head).await;
        // A copy shares the cache.
        let copy = git.clone().validate_object_id(&fx.repo, &head).await;
        std::fs::rename(&moved, &fx.repo).unwrap();
        again.unwrap();
        copy.unwrap();

        // After `forget`, Git runs again, and fails in a missing folder.
        git.forget_object_format(&fx.repo);
        std::fs::rename(&fx.repo, &moved).unwrap();
        let err = git.validate_object_id(&fx.repo, &head).await;
        std::fs::rename(&moved, &fx.repo).unwrap();
        assert!(err.is_err());
        // A syntax error is refused before any Git call.
        assert!(invalid(git.validate_object_id(&moved, "main").await));
    }

    #[tokio::test]
    async fn a_replaced_repository_renews_the_entry() {
        if Fixture::new_sha256().await.is_none() {
            return; // This Git has no SHA-256 support.
        }
        let fx = Fixture::with_commit().await;
        let git = fx.cli();
        let old = fx.head().await;
        git.validate_object_id(&fx.repo, &old).await.unwrap();

        // The folder gets a SHA-256 repository behind Canopy's back.
        std::fs::remove_dir_all(fx.repo.join(".git")).unwrap();
        fx.git(&["init", "--quiet", "--object-format=sha256"]).await;
        let new = fx.commit(&[("a.txt", "a\n")], "again").await;
        assert_eq!(new.len(), 64);

        // The cache says SHA-1, but the 64-digit hash is right: Git is
        // asked again, and the entry is renewed.
        git.validate_object_id(&fx.repo, &new).await.unwrap();
        assert_eq!(
            git.object_format(&fx.repo).await.unwrap(),
            ObjectFormat::Sha256
        );
        assert!(invalid(git.validate_object_id(&fx.repo, &old).await));
    }
}
