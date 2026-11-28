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
}
