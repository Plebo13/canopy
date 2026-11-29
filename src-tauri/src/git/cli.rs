use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};
use tokio::task::JoinHandle;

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
    /// Extra environment for every call. `None` removes the variable.
    env: Arc<Vec<(OsString, Option<OsString>)>>,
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
            env: Arc::default(),
        }
    }

    /// Returns a copy that sets `key` to `value` for every call.
    pub fn with_env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        Arc::make_mut(&mut self.env).push((key.into(), Some(value.into())));
        self
    }

    /// Returns a copy that removes `key` from the environment of every call.
    pub fn without_env(mut self, key: impl Into<OsString>) -> Self {
        Arc::make_mut(&mut self.env).push((key.into(), None));
        self
    }

    /// Returns the value that `key` has for Git: the override from
    /// [`with_env`](Self::with_env) or [`without_env`](Self::without_env)
    /// if there is one, else the value in Canopy's own environment.
    pub fn env_var(&self, key: &str) -> Option<OsString> {
        match self.env.iter().rev().find(|(k, _)| k == key) {
            Some((_, value)) => value.clone(),
            None => std::env::var_os(key),
        }
    }

    /// The program that is started, as given (usually `git`).
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// Runs `git <args>` in `cwd` (or the current directory) and captures output.
    ///
    /// A non-zero exit becomes [`GitError::Failed`] with Git's stderr.
    pub async fn run<I, S>(&self, cwd: Option<&Path>, args: I) -> Result<GitOutput, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let args = collect_args(args);
        let output = self
            .command(cwd, &args)
            .stdout(Stdio::piped())
            .output()
            .await
            .map_err(|source| self.spawn_error(source))?;

        if output.status.success() {
            Ok(GitOutput {
                stdout: output.stdout,
                stderr: output.stderr,
            })
        } else {
            Err(failed(&args, output.status, &output.stderr))
        }
    }

    /// Starts `git <args>` with stdout as a pipe, for output that is read
    /// little by little (see [`GitProcess`]).
    pub fn spawn<I, S>(&self, cwd: Option<&Path>, args: I) -> Result<GitProcess, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let args = collect_args(args);
        let mut child = self
            .command(cwd, &args)
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|source| self.spawn_error(source))?;

        let stdout = child.stdout.take().expect("stdout is piped");
        let mut stderr = child.stderr.take().expect("stderr is piped");
        // Read stderr in the background so a full pipe can never block Git.
        let stderr = tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = stderr.read_to_end(&mut buf).await;
            buf
        });

        Ok(GitProcess {
            args,
            child,
            stdout: BufReader::new(stdout),
            stderr,
        })
    }

    /// Builds a `git` command with the settings every call needs.
    fn command(&self, cwd: Option<&Path>, args: &[OsString]) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(args)
            // Never block on an interactive prompt that the UI cannot answer.
            .env("GIT_TERMINAL_PROMPT", "0")
            // Inherited values would point Git at a different repository than `cwd`.
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            // Paths from the UI are file names, never patterns like `*` or `:(exclude)`.
            .env("GIT_LITERAL_PATHSPECS", "1")
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        for (key, value) in self.env.iter() {
            match value {
                Some(value) => cmd.env(key, value),
                None => cmd.env_remove(key),
            };
        }
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        cmd
    }

    fn spawn_error(&self, source: std::io::Error) -> GitError {
        GitError::Spawn {
            program: self.program.clone(),
            source,
        }
    }

    /// Returns the output of `git --version`, for example `git version 2.47.0`.
    pub async fn version(&self) -> Result<String, GitError> {
        let out = self.run(None, ["--version"]).await?;
        Ok(out.stdout_string()?.trim().to_owned())
    }
}

/// A running Git process whose stdout is read in parts.
///
/// Git stops when the pipe is full and nobody reads, so output is produced
/// only as fast as it is consumed. Dropping the value kills the process.
#[derive(Debug)]
pub struct GitProcess {
    args: Vec<OsString>,
    child: Child,
    stdout: BufReader<ChildStdout>,
    stderr: JoinHandle<Vec<u8>>,
}

impl GitProcess {
    /// Reads stdout up to and including the next `delimiter` byte into `buf`.
    /// Returns the number of bytes read; 0 means the end of the output.
    pub async fn read_until(
        &mut self,
        delimiter: u8,
        buf: &mut Vec<u8>,
    ) -> Result<usize, GitError> {
        Ok(self.stdout.read_until(delimiter, buf).await?)
    }

    /// Waits for Git to exit after all output was read. A non-zero exit
    /// becomes [`GitError::Failed`] with Git's stderr.
    pub async fn finish(mut self) -> Result<(), GitError> {
        let status = self.child.wait().await?;
        let stderr = (&mut self.stderr).await.unwrap_or_default();
        if status.success() {
            Ok(())
        } else {
            Err(failed(&self.args, status, &stderr))
        }
    }
}

fn collect_args<I, S>(args: I) -> Vec<OsString>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    args.into_iter().map(|a| a.as_ref().to_owned()).collect()
}

fn failed(args: &[OsString], status: ExitStatus, stderr: &[u8]) -> GitError {
    GitError::Failed {
        command: args
            .first()
            .map(|a| a.to_string_lossy().into_owned())
            .unwrap_or_default(),
        status: status.to_string(),
        code: status.code(),
        stderr: String::from_utf8_lossy(stderr).trim().to_owned(),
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
