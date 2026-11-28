use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::Command;

use super::GitError;

/// Thin async wrapper around the system `git` executable.
///
/// Arguments are always passed as an argument vector, never through a shell,
/// so branch names, paths and URLs cannot inject commands.
///
/// The child process is killed when the returned future is dropped, which
/// makes every call cancellable (for example with `tokio::select!` or by
/// aborting the task).
#[derive(Debug, Clone)]
pub struct GitCli {
    program: PathBuf,
}

/// Captured output of a successful Git invocation.
#[derive(Debug, Clone)]
pub struct GitOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl GitOutput {
    /// Returns stdout as UTF-8 text.
    pub fn stdout_string(self) -> Result<String, GitError> {
        Ok(String::from_utf8(self.stdout)?)
    }
}

impl Default for GitCli {
    /// Uses `git` from `PATH`. Do not hard-code an install location.
    fn default() -> Self {
        Self::new("git")
    }
}

impl GitCli {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
        }
    }

    /// Runs `git <args>` in `cwd` (or the current directory) and captures output.
    ///
    /// A non-zero exit becomes [`GitError::Failed`] with Git's stderr.
    pub async fn run<I, S>(&self, cwd: Option<&Path>, args: I) -> Result<GitOutput, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let args: Vec<_> = args.into_iter().map(|a| a.as_ref().to_owned()).collect();

        let mut cmd = Command::new(&self.program);
        cmd.args(&args)
            // Never block on an interactive prompt that the UI cannot answer.
            .env("GIT_TERMINAL_PROMPT", "0")
            // Inherited values would point Git at a different repository than `cwd`.
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }

        let output = cmd.output().await.map_err(|source| GitError::Spawn {
            program: self.program.clone(),
            source,
        })?;

        if output.status.success() {
            Ok(GitOutput {
                stdout: output.stdout,
                stderr: output.stderr,
            })
        } else {
            Err(GitError::Failed {
                command: args
                    .first()
                    .map(|a| a.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                status: output.status.to_string(),
                code: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            })
        }
    }

    /// Returns the output of `git --version`, for example `git version 2.47.0`.
    pub async fn version(&self) -> Result<String, GitError> {
        let out = self.run(None, ["--version"]).await?;
        Ok(out.stdout_string()?.trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn version_reports_git() {
        let version = GitCli::default().version().await.unwrap();
        assert!(version.starts_with("git version"), "got: {version}");
    }

    #[tokio::test]
    async fn runs_inside_a_throwaway_repository() {
        let dir = tempfile::tempdir().unwrap();
        let git = GitCli::default();

        git.run(Some(dir.path()), ["init", "--quiet"])
            .await
            .unwrap();
        let out = git
            .run(Some(dir.path()), ["rev-parse", "--is-inside-work-tree"])
            .await
            .unwrap()
            .stdout_string()
            .unwrap();

        assert_eq!(out.trim(), "true");
    }

    #[tokio::test]
    async fn failure_keeps_stderr() {
        let dir = tempfile::tempdir().unwrap();
        let err = GitCli::default()
            .run(Some(dir.path()), ["rev-parse", "HEAD"])
            .await
            .unwrap_err();

        match err {
            GitError::Failed {
                command, stderr, ..
            } => {
                assert_eq!(command, "rev-parse");
                assert!(!stderr.is_empty());
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[tokio::test]
    async fn arguments_are_not_interpreted_by_a_shell() {
        let dir = tempfile::tempdir().unwrap();
        let git = GitCli::default();
        git.run(Some(dir.path()), ["init", "--quiet"])
            .await
            .unwrap();

        // A shell would run `touch pwned`; Git must just reject the ref name.
        let result = git
            .run(
                Some(dir.path()),
                ["check-ref-format", "--branch", "x; touch pwned"],
            )
            .await;

        assert!(result.is_err());
        assert!(!dir.path().join("pwned").exists());
    }

    #[tokio::test]
    async fn missing_executable_is_a_spawn_error() {
        let err = GitCli::new("canopy-no-such-git-binary")
            .version()
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::Spawn { .. }));
    }
}
