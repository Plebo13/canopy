use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};
use tokio::task::JoinHandle;

use super::GitError;
use super::observe::{CommandObserver, Outcome, Recorder};
use super::tree::ProcessTree;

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
    /// Receives a record of every process, for the command log.
    observer: Option<Arc<dyn CommandObserver>>,
    /// Records from this instance are marked as part of a mutation.
    mutation: bool,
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
            observer: None,
            mutation: false,
        }
    }

    /// Returns a copy that reports every Git process to `observer`.
    pub fn with_observer(mut self, observer: Arc<dyn CommandObserver>) -> Self {
        self.observer = Some(observer);
        self
    }

    pub(in crate::git) fn observer(&self) -> Option<Arc<dyn CommandObserver>> {
        self.observer.clone()
    }

    /// A copy for the command layer: its commands are marked as mutations
    /// and reported to `observer`.
    pub(in crate::git) fn for_mutation(&self, observer: Arc<dyn CommandObserver>) -> Self {
        let mut git = self.clone();
        git.observer = Some(observer);
        git.mutation = true;
        git
    }

    /// Starts recording one command, if there is an observer.
    fn recorder(&self, cwd: Option<&Path>, args: &[OsString]) -> Option<Recorder> {
        self.observer
            .as_ref()
            .map(|observer| Recorder::start(observer, cwd, args, self.mutation))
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
        self.run_inner(cwd, collect_args(args), None).await
    }

    /// Like [`run`](Self::run), but writes `input` to Git's stdin, for
    /// example a patch for `git apply -` or a message for `git commit -F -`.
    pub async fn run_with_input<I, S>(
        &self,
        cwd: Option<&Path>,
        args: I,
        input: Vec<u8>,
    ) -> Result<GitOutput, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.run_inner(cwd, collect_args(args), Some(input)).await
    }

    async fn run_inner(
        &self,
        cwd: Option<&Path>,
        args: Vec<OsString>,
        input: Option<Vec<u8>>,
    ) -> Result<GitOutput, GitError> {
        // Dropping this future drops the recorder too; it then reports "stopped".
        let recorder = self.recorder(cwd, &args);
        let mut cmd = self.command(cwd, &args);
        cmd.stdout(Stdio::piped());
        if input.is_some() {
            cmd.stdin(Stdio::piped());
        }
        let result = match cmd.spawn() {
            Ok(mut child) => {
                // Kills Git and everything it started (hooks, ssh, helpers)
                // if this future is dropped before Git exits.
                let mut tree = ProcessTree::new(&child);
                if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
                    // Write in the background: Git may fill its output pipes
                    // before it has read all input.
                    tokio::spawn(async move {
                        let _ = stdin.write_all(&input).await;
                        // Dropping `stdin` closes it, so Git sees the end.
                    });
                }
                let result = child.wait_with_output().await;
                tree.exited();
                result
            }
            Err(err) => Err(err),
        };
        let output = match result {
            Ok(output) => output,
            Err(source) => {
                let err = self.spawn_error(source);
                if let Some(r) = recorder {
                    r.finish(Outcome::NotStarted, None, err.to_string().as_bytes());
                }
                return Err(err);
            }
        };
        if let Some(r) = recorder {
            let outcome = if output.status.success() {
                Outcome::Ok
            } else {
                Outcome::Failed
            };
            r.finish(outcome, output.status.code(), &output.stderr);
        }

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
        let recorder = self.recorder(cwd, &args);
        let mut child = match self.command(cwd, &args).stdout(Stdio::piped()).spawn() {
            Ok(child) => child,
            Err(source) => {
                let err = self.spawn_error(source);
                if let Some(r) = recorder {
                    r.finish(Outcome::NotStarted, None, err.to_string().as_bytes());
                }
                return Err(err);
            }
        };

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
            tree: ProcessTree::new(&child),
            child,
            stdout: BufReader::new(stdout),
            stderr,
            recorder,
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
            // `ProcessTree` kills the process and its children; this is the
            // fallback if it could not.
            .kill_on_drop(true);
        ProcessTree::prepare(&mut cmd);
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
    /// Declared before `child`, so the tree is killed before the child is
    /// dropped (Windows needs the parent to find the children).
    tree: ProcessTree,
    child: Child,
    stdout: BufReader<ChildStdout>,
    stderr: JoinHandle<Vec<u8>>,
    /// Reports the process when it ends, or as "stopped" when dropped early.
    recorder: Option<Recorder>,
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
        self.tree.exited();
        let stderr = (&mut self.stderr).await.unwrap_or_default();
        if let Some(r) = self.recorder.take() {
            let outcome = if status.success() {
                Outcome::Ok
            } else {
                Outcome::Failed
            };
            r.finish(outcome, status.code(), &stderr);
        }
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

/// The Git subcommand in `args`: the first argument after the global
/// options, for example `status` in `--no-optional-locks status`.
fn subcommand(args: &[OsString]) -> String {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let text = arg.to_string_lossy();
        if text == "-c" || text == "-C" {
            iter.next();
        } else if !text.starts_with('-') {
            return text.into_owned();
        }
    }
    String::new()
}

fn failed(args: &[OsString], status: ExitStatus, stderr: &[u8]) -> GitError {
    GitError::Failed {
        command: subcommand(args),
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
    async fn passes_input_on_stdin() {
        let dir = tempfile::tempdir().unwrap();
        let git = GitCli::default();
        git.run(Some(dir.path()), ["init", "--quiet"])
            .await
            .unwrap();
        let out = git
            .run_with_input(
                Some(dir.path()),
                ["hash-object", "--stdin"],
                b"hello\n".to_vec(),
            )
            .await
            .unwrap()
            .stdout_string()
            .unwrap();
        // `git hash-object` of "hello\n" with SHA-1.
        assert_eq!(out.trim(), "ce013625030ba8dba906f756967f9e9ca394464a");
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

#[cfg(test)]
mod observer_tests {
    use std::sync::Mutex;

    use super::*;
    use crate::git::{CommandRecord, Outcome};

    #[derive(Debug, Default)]
    struct Collect(Mutex<Vec<CommandRecord>>);

    impl CommandObserver for Collect {
        fn record(&self, record: CommandRecord) {
            self.0.lock().unwrap().push(record);
        }
    }

    fn observed() -> (GitCli, Arc<Collect>) {
        let collect = Arc::new(Collect::default());
        let git = GitCli::default().with_observer(collect.clone());
        (git, collect)
    }

    #[tokio::test]
    async fn records_a_failed_command() {
        let dir = tempfile::tempdir().unwrap();
        let (git, collect) = observed();
        let _ = git.run(Some(dir.path()), ["rev-parse", "HEAD"]).await;

        let records = collect.0.lock().unwrap();
        assert_eq!(records.len(), 1);
        let r = &records[0];
        assert_eq!(r.args, ["rev-parse", "HEAD"]);
        assert_eq!(r.outcome, Outcome::Failed);
        assert_eq!(r.exit_code, Some(128));
        assert!(!r.stderr.is_empty());
        assert!(!r.mutation);
    }

    #[tokio::test]
    async fn records_masked_arguments() {
        // `rev-parse` fails locally; no network is used.
        let (git, collect) = observed();
        let _ = git
            .run(
                None,
                ["rev-parse", "https://user:hunter2@example.invalid/x.git"],
            )
            .await;
        let records = collect.0.lock().unwrap();
        assert_eq!(records[0].args[1], "https://user:***@example.invalid/x.git");
        assert!(!records[0].stderr.contains("hunter2"));
    }

    #[tokio::test]
    async fn records_a_stream_that_was_dropped_as_stopped() {
        let (git, collect) = observed();
        let process = git.spawn(None, ["--version"]).unwrap();
        drop(process);
        let records = collect.0.lock().unwrap();
        assert_eq!(records[0].outcome, Outcome::Stopped);
    }

    #[tokio::test]
    async fn records_a_missing_executable() {
        let collect = Arc::new(Collect::default());
        let git = GitCli::new("canopy-no-such-git-binary").with_observer(collect.clone());
        let _ = git.version().await;
        let records = collect.0.lock().unwrap();
        assert_eq!(records[0].outcome, Outcome::NotStarted);
    }

    #[test]
    fn finds_the_subcommand_after_global_options() {
        let args = collect_args(["-c", "a=b", "--no-optional-locks", "status", "-z"]);
        assert_eq!(subcommand(&args), "status");
    }
}
