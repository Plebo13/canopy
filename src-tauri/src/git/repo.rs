use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{GitCli, GitError};
use crate::paths::normalize_path;

/// What `HEAD` points to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Head {
    /// On a branch. The branch can be unborn (no commits yet).
    Branch { name: String },
    /// Detached at a commit (abbreviated hash).
    Detached { commit: String },
}

impl GitCli {
    /// Returns the top-level folder of the working tree that contains `path`.
    pub async fn toplevel(&self, path: &Path) -> Result<PathBuf, GitError> {
        if !path.is_dir() {
            return Err(GitError::NotADirectory(path.to_owned()));
        }
        match self.run(Some(path), ["rev-parse", "--show-toplevel"]).await {
            Ok(out) => {
                let text = out.stdout_string()?;
                Ok(normalize_path(Path::new(
                    text.trim_end_matches(['\r', '\n']),
                )))
            }
            Err(GitError::Failed { stderr, .. }) => Err(GitError::NotARepository {
                path: path.to_owned(),
                stderr,
            }),
            Err(err) => Err(err),
        }
    }

    /// Returns the current branch, or the commit if `HEAD` is detached.
    pub async fn head(&self, repo: &Path) -> Result<Head, GitError> {
        match self
            .run(Some(repo), ["symbolic-ref", "--quiet", "--short", "HEAD"])
            .await
        {
            Ok(out) => Ok(Head::Branch {
                name: out.stdout_string()?.trim().to_owned(),
            }),
            // Exit code 1 with `--quiet` means HEAD is not a symbolic ref.
            Err(GitError::Failed { code: Some(1), .. }) => {
                let out = self
                    .run(Some(repo), ["rev-parse", "--short", "HEAD"])
                    .await?;
                Ok(Head::Detached {
                    commit: out.stdout_string()?.trim().to_owned(),
                })
            }
            Err(err) => Err(err),
        }
    }

    /// The full hash of the commit that the pseudo ref `name` (for example
    /// `MERGE_HEAD`) points to, or `None` if it does not exist.
    ///
    /// `git rev-parse MERGE_HEAD` also finds `refs/tags/MERGE_HEAD`,
    /// `refs/heads/MERGE_HEAD` and so on when the pseudo ref does not exist,
    /// and a fetch can bring such a tag. This function uses only the pseudo
    /// ref. If a branch or tag with the same name makes the name ambiguous,
    /// it fails with [`GitError::AmbiguousRef`].
    pub async fn pseudo_ref_commit(
        &self,
        repo: &Path,
        name: &str,
    ) -> Result<Option<String>, GitError> {
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_uppercase() || b == b'_') {
            return Err(GitError::InvalidArgument(format!(
                "{name} is not a pseudo ref"
            )));
        }
        // Prints the name itself for the pseudo ref, `refs/...` for a branch
        // or tag, and nothing (exit code 0) if the name is ambiguous. Works
        // with the files and the reftable backend.
        let out = match self
            .run(
                Some(repo),
                [
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    "--symbolic-full-name",
                    name,
                ],
            )
            .await
        {
            Ok(out) => out,
            // Exit code 1 with `--verify --quiet` means no ref has the name.
            Err(GitError::Failed { code: Some(1), .. }) => return Ok(None),
            Err(err) => return Err(err),
        };
        let full_name = String::from_utf8_lossy(&out.stdout);
        let full_name = full_name.trim_end_matches(['\r', '\n']);
        if full_name.is_empty() {
            return Err(GitError::AmbiguousRef(name.to_owned()));
        }
        if full_name.starts_with("refs/") {
            // Only a branch or tag has the name.
            return Ok(None);
        }
        if full_name != name {
            return Err(GitError::UnexpectedOutput(format!(
                "git rev-parse --symbolic-full-name {name} printed {full_name}"
            )));
        }

        let spec = format!("{name}^{{commit}}");
        match self
            .run(Some(repo), ["rev-parse", "--quiet", "--verify", &spec])
            .await
        {
            Ok(out) => {
                let hash = out.stdout_string()?.trim().to_owned();
                self.validate_object_id(repo, &hash).await?;
                Ok(Some(hash))
            }
            // The operation ended between the two calls.
            Err(GitError::Failed { code: Some(1), .. }) => Ok(None),
            Err(err) => Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::{git, init_with_commit};

    #[tokio::test]
    async fn toplevel_from_a_subfolder() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        let sub = dir.path().join("a").join("b");
        std::fs::create_dir_all(&sub).unwrap();

        let top = GitCli::default().toplevel(&sub).await.unwrap();

        assert_eq!(top, normalize_path(dir.path()));
    }

    #[tokio::test]
    async fn toplevel_rejects_a_plain_folder() {
        let dir = tempfile::tempdir().unwrap();
        let err = GitCli::default().toplevel(dir.path()).await.unwrap_err();
        assert!(matches!(err, GitError::NotARepository { .. }), "{err:?}");
    }

    #[tokio::test]
    async fn toplevel_rejects_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let err = GitCli::default()
            .toplevel(&dir.path().join("nope"))
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::NotADirectory(_)), "{err:?}");
    }

    #[tokio::test]
    async fn head_on_a_branch() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        git(dir.path(), &["switch", "--quiet", "-c", "feature/x"]).await;

        let head = GitCli::default().head(dir.path()).await.unwrap();

        assert_eq!(
            head,
            Head::Branch {
                name: "feature/x".into()
            }
        );
    }

    #[tokio::test]
    async fn head_on_an_unborn_branch() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "--quiet"]).await;

        let head = GitCli::default().head(dir.path()).await.unwrap();

        assert_eq!(
            head,
            Head::Branch {
                name: "main".into()
            }
        );
    }

    #[tokio::test]
    async fn head_when_detached() {
        let dir = tempfile::tempdir().unwrap();
        init_with_commit(dir.path()).await;
        git(dir.path(), &["switch", "--quiet", "--detach"]).await;
        let short = git(dir.path(), &["rev-parse", "--short", "HEAD"]).await;

        let head = GitCli::default().head(dir.path()).await.unwrap();

        assert_eq!(
            head,
            Head::Detached {
                commit: short.trim().into()
            }
        );
    }

    #[tokio::test]
    async fn pseudo_ref_commit_uses_only_the_pseudo_ref() {
        use crate::git::test_support::Fixture;
        let f = Fixture::with_commit().await;
        let cli = f.cli();
        let head = f.head().await;

        assert_eq!(
            cli.pseudo_ref_commit(&f.repo, "MERGE_HEAD").await.unwrap(),
            None
        );

        // A branch or a tag with the name is not the pseudo ref.
        f.git(&["tag", "MERGE_HEAD"]).await;
        f.git(&["update-ref", "refs/heads/REVERT_HEAD", "HEAD"])
            .await;
        assert_eq!(
            cli.pseudo_ref_commit(&f.repo, "MERGE_HEAD").await.unwrap(),
            None
        );
        assert_eq!(
            cli.pseudo_ref_commit(&f.repo, "REVERT_HEAD").await.unwrap(),
            None
        );

        // Git writes pseudo refs as plain files, also with reftable.
        std::fs::write(
            f.repo.join(".git").join("CHERRY_PICK_HEAD"),
            format!("{head}\n"),
        )
        .unwrap();
        assert_eq!(
            cli.pseudo_ref_commit(&f.repo, "CHERRY_PICK_HEAD")
                .await
                .unwrap(),
            Some(head)
        );
    }

    #[tokio::test]
    async fn pseudo_ref_commit_rejects_other_names() {
        let dir = tempfile::tempdir().unwrap();
        let cli = GitCli::default();
        for name in ["", "-q", "refs/heads/x", "HEAD~1", "merge_head"] {
            let err = cli.pseudo_ref_commit(dir.path(), name).await.unwrap_err();
            assert!(
                matches!(err, GitError::InvalidArgument(_)),
                "{name}: {err:?}"
            );
        }
    }
}
