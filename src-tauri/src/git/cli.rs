use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};
use tokio::task::JoinHandle;

use super::GitError;
use super::flatpak;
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
    /// Canopy runs in a Flatpak: Git runs on the host through
    /// `flatpak-spawn --host` (see [`flatpak`]).
    on_host: bool,
    /// Hash algorithm by repository path (see [`super::object_format`]).
    /// All copies of this value share it.
    pub(super) object_formats: Arc<super::object_format::ObjectFormats>,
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
            on_host: false,
            object_formats: Arc::default(),
        }
    }

    /// Returns a copy that runs Git on the host of the Flatpak that Canopy
    /// runs in (see [`flatpak::Flatpak::detect`]).
    pub fn on_flatpak_host(mut self) -> Self {
        self.on_host = true;
        self
    }

    /// Returns a copy that reports every Git process to `observer`.
    pub fn with_observer(mut self, observer: Arc<dyn CommandObserver>) -> Self {
        self.observer = Some(observer);
        self
    }

    pub(crate) fn observer(&self) -> Option<Arc<dyn CommandObserver>> {
        self.observer.clone()
    }

    /// Git runs on the host of the Flatpak that Canopy runs in.
    pub(crate) fn on_host(&self) -> bool {
        self.on_host
    }

    /// A copy for the command layer: its commands are marked as mutations
    /// and reported to `observer`.
    pub(in crate::git) fn for_mutation(&self, observer: Arc<dyn CommandObserver>) -> Self {
        let mut git = self.clone();
        git.observer = Some(observer);
        git.mutation = true;
        git
    }

    /// A copy whose commands are marked as mutations, for changes that have
    /// no repository to journal yet (clone, init).
    pub(in crate::git) fn as_mutation(&self) -> Self {
        let mut git = self.clone();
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
            Err(exit_error(
                &args,
                output.status,
                &output.stderr,
                &output.stdout,
                self.host_program(),
            ))
        }
    }

    /// Like [`run`](Self::run), but reads stderr while Git runs and calls
    /// `on_progress` with each progress line, for example
    /// `Receiving objects:  45% (450/1000)`. Pass `--progress` in `args`.
    ///
    /// Progress lines end with `\r` and overwrite each other in a terminal.
    /// The stderr kept for errors and the command log keeps only the last
    /// state of such a line, as a terminal would show it.
    pub async fn run_with_progress<I, S>(
        &self,
        cwd: Option<&Path>,
        args: I,
        mut on_progress: impl FnMut(&str) + Send,
    ) -> Result<GitOutput, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let args = collect_args(args);
        let recorder = self.recorder(cwd, &args);
        let mut cmd = self.command(cwd, &args);
        cmd.stdout(Stdio::piped());
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(source) => {
                let err = self.spawn_error(source);
                if let Some(r) = recorder {
                    r.finish(Outcome::NotStarted, None, err.to_string().as_bytes());
                }
                return Err(err);
            }
        };
        let mut tree = ProcessTree::new(&child);
        let mut stdout = child.stdout.take().expect("stdout is piped");
        let mut stderr = child.stderr.take().expect("stderr is piped");

        let read_stdout = async {
            let mut buf = Vec::new();
            stdout.read_to_end(&mut buf).await.map(|_| buf)
        };
        let read_stderr = async {
            let mut screen = Screen::default();
            let mut chunk = [0u8; 4096];
            loop {
                match stderr.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => screen.write(&chunk[..n], &mut on_progress),
                }
            }
            screen.finish()
        };
        let (stdout, stderr) = tokio::join!(read_stdout, read_stderr);
        let status = child.wait().await;
        tree.exited();

        let (status, stdout) = match (status, stdout) {
            (Ok(status), Ok(stdout)) => (status, stdout),
            (Err(source), _) | (_, Err(source)) => {
                let err = GitError::Io(source);
                if let Some(r) = recorder {
                    r.finish(Outcome::Failed, None, &stderr);
                }
                return Err(err);
            }
        };
        if let Some(r) = recorder {
            let outcome = if status.success() {
                Outcome::Ok
            } else {
                Outcome::Failed
            };
            r.finish(outcome, status.code(), &stderr);
        }
        if status.success() {
            Ok(GitOutput { stdout, stderr })
        } else {
            Err(exit_error(
                &args,
                status,
                &stderr,
                &stdout,
                self.host_program(),
            ))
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
            host_program: self.host_program().map(Path::to_owned),
        })
    }

    /// Builds the command that runs `git <args>`, with the settings every
    /// call needs. In the Flatpak, this is `flatpak-spawn --host ... git
    /// <args>`; the command log still shows only `args`.
    fn command(&self, cwd: Option<&Path>, args: &[OsString]) -> Command {
        let mut cmd = if self.on_host {
            let mut cmd = Command::new(flatpak::SPAWN_PROGRAM);
            cmd.args(flatpak::host_args(&self.program, cwd, self.git_env(), args));
            cmd
        } else {
            let mut cmd = Command::new(&self.program);
            cmd.args(args);
            for (key, value) in self.git_env() {
                match value {
                    Some(value) => cmd.env(key, value),
                    None => cmd.env_remove(key),
                };
            }
            if let Some(dir) = cwd {
                cmd.current_dir(dir);
            }
            cmd
        };
        cmd.stdin(Stdio::null())
            .stderr(Stdio::piped())
            // `ProcessTree` kills the process and its children. On macOS and
            // Linux this is a fallback. On Windows it stays off: `taskkill /T`
            // finds the children through the parent, so the parent must
            // still run when `ProcessTree` is dropped, and the order in which
            // a cancelled future drops its parts is not fixed.
            .kill_on_drop(cfg!(unix));
        ProcessTree::prepare(&mut cmd);
        cmd
    }

    /// The environment changes for Git, in order (a later entry wins):
    /// what Canopy sets for every call, then the entries from
    /// [`with_env`](Self::with_env) and [`without_env`](Self::without_env).
    /// `None` removes the variable.
    fn git_env(&self) -> impl Iterator<Item = (&OsStr, Option<&OsStr>)> {
        const BASE: [(&str, Option<&str>); 5] = [
            // Never block on an interactive prompt that the UI cannot answer.
            ("GIT_TERMINAL_PROMPT", Some("0")),
            // Inherited values would point Git at a different repository than `cwd`.
            ("GIT_DIR", None),
            ("GIT_WORK_TREE", None),
            ("GIT_INDEX_FILE", None),
            // Paths from the UI are file names, never patterns like `*` or `:(exclude)`.
            ("GIT_LITERAL_PATHSPECS", Some("1")),
        ];
        BASE.iter()
            .map(|(key, value)| (OsStr::new(key), value.map(OsStr::new)))
            .chain(
                self.env
                    .iter()
                    .map(|(key, value)| (key.as_os_str(), value.as_deref())),
            )
    }

    /// The Git program on the Flatpak host, or `None` outside a Flatpak.
    fn host_program(&self) -> Option<&Path> {
        self.on_host.then_some(self.program.as_path())
    }

    fn spawn_error(&self, source: std::io::Error) -> GitError {
        let program = if self.on_host {
            PathBuf::from(flatpak::SPAWN_PROGRAM)
        } else {
            self.program.clone()
        };
        GitError::Spawn { program, source }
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
    /// See [`exit_error`].
    host_program: Option<PathBuf>,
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

    /// Like [`read_until`](Self::read_until), but reads at most `limit` bytes
    /// of this one record. If the record is longer, `buf` holds `limit` bytes
    /// that do not end with `delimiter`; the caller must stop Git (drop the
    /// process). Memory use is bounded by `limit`, not by Git's output.
    pub async fn read_until_limit(
        &mut self,
        delimiter: u8,
        buf: &mut Vec<u8>,
        limit: usize,
    ) -> Result<usize, GitError> {
        let mut record = (&mut self.stdout).take(limit as u64);
        Ok(record.read_until(delimiter, buf).await?)
    }

    /// Reads stdout into `buf` until the output ends or `buf` holds `limit`
    /// bytes. Returns the number of bytes read. Git can have more output
    /// when `buf` is full; drop the process to stop it.
    pub async fn read_to_limit(
        &mut self,
        buf: &mut Vec<u8>,
        limit: usize,
    ) -> Result<usize, GitError> {
        let room = limit.saturating_sub(buf.len()) as u64;
        Ok((&mut self.stdout).take(room).read_to_end(buf).await?)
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
            Err(exit_error(
                &self.args,
                status,
                &stderr,
                &[],
                self.host_program.as_deref(),
            ))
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

/// Builds the error for a non-zero exit. `host_program` is the Git program
/// on the Flatpak host, if Git ran there. A missing Git on the host does not
/// fail the start of `flatpak-spawn`: `env` on the host exits with 127.
/// This becomes the same error as a missing Git outside the Flatpak.
fn exit_error(
    args: &[OsString],
    status: ExitStatus,
    stderr: &[u8],
    stdout: &[u8],
    host_program: Option<&Path>,
) -> GitError {
    match host_program {
        Some(program) if status.code() == Some(flatpak::HOST_NOT_FOUND) => GitError::Spawn {
            program: program.to_owned(),
            source: std::io::Error::new(
                std::io::ErrorKind::NotFound,
                String::from_utf8_lossy(stderr).trim().to_owned(),
            ),
        },
        _ => failed(args, status, stderr, stdout),
    }
}

/// Builds the error for a failed command. Some commands print why they
/// failed on stdout (for example "nothing to commit"), so stdout is used
/// when stderr is empty. Git's output is never swallowed.
fn failed(args: &[OsString], status: ExitStatus, stderr: &[u8], stdout: &[u8]) -> GitError {
    let mut message = String::from_utf8_lossy(stderr).trim().to_owned();
    if message.is_empty() {
        let end = stdout.len().min(super::MAX_RECORDED_STDERR);
        message = String::from_utf8_lossy(&stdout[..end]).trim().to_owned();
    }
    GitError::Failed {
        command: subcommand(args),
        status: status.to_string(),
        code: status.code(),
        stderr: message,
    }
}

/// Keeps stderr as a terminal shows it: a line that ends with `\r` is
/// replaced by the next one.
#[derive(Debug, Default)]
struct Screen {
    done: Vec<u8>,
    line: Vec<u8>,
    /// The last line that ended with `\r`.
    overwritten: Vec<u8>,
}

impl Screen {
    fn write(&mut self, bytes: &[u8], on_line: &mut impl FnMut(&str)) {
        for &b in bytes {
            match b {
                b'\r' | b'\n' => {
                    let text = String::from_utf8_lossy(&self.line);
                    let text = text.trim();
                    if !text.is_empty() {
                        on_line(text);
                    }
                    if b == b'\n' {
                        self.done.append(&mut self.line);
                        self.done.push(b'\n');
                        self.overwritten.clear();
                    } else if !self.line.is_empty() {
                        self.overwritten = std::mem::take(&mut self.line);
                    }
                }
                _ => self.line.push(b),
            }
        }
    }

    /// The text without the overwritten lines. A `\r` line that was never
    /// ended with `\n` is kept: it is the last state of the progress.
    fn finish(mut self) -> Vec<u8> {
        if self.line.is_empty() {
            self.line = self.overwritten;
        }
        self.done.append(&mut self.line);
        self.done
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

    fn strings<'a>(args: impl Iterator<Item = &'a OsStr>) -> Vec<String> {
        args.map(|a| a.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn flatpak_runs_git_on_the_host_with_every_variable() {
        let git = GitCli::default()
            .on_flatpak_host()
            .with_env("CANOPY_ASKPASS_TOKEN", "t0k3n")
            .without_env("GIT_LITERAL_PATHSPECS");
        let cmd = git.command(
            Some(Path::new("/home/ana/repo")),
            &collect_args(["-c", "a=b", "status", "-z", "--", "-file"]),
        );
        let cmd = cmd.as_std();

        assert_eq!(cmd.get_program(), "flatpak-spawn");
        assert_eq!(
            strings(cmd.get_args()),
            [
                "--host",
                "--watch-bus",
                "--directory=/home/ana/repo",
                "--env=GIT_TERMINAL_PROMPT=0",
                "--unset-env=GIT_DIR",
                "--unset-env=GIT_WORK_TREE",
                "--unset-env=GIT_INDEX_FILE",
                "--unset-env=GIT_LITERAL_PATHSPECS",
                "--env=CANOPY_ASKPASS_TOKEN=t0k3n",
                "git",
                "-c",
                "a=b",
                "status",
                "-z",
                "--",
                "-file",
            ]
        );
        // The variables are for Git on the host, not for `flatpak-spawn`.
        assert_eq!(cmd.get_envs().count(), 0);
        assert_eq!(cmd.get_current_dir(), None);
    }

    #[test]
    fn outside_the_flatpak_git_runs_directly() {
        let git = GitCli::default().with_env("CANOPY_ASKPASS_TOKEN", "t0k3n");
        let cmd = git.command(Some(Path::new("/repo")), &collect_args(["status"]));
        let cmd = cmd.as_std();

        assert_eq!(cmd.get_program(), "git");
        assert_eq!(strings(cmd.get_args()), ["status"]);
        assert_eq!(cmd.get_current_dir(), Some(Path::new("/repo")));
        let envs: Vec<_> = cmd.get_envs().collect();
        assert!(envs.contains(&(OsStr::new("GIT_LITERAL_PATHSPECS"), Some(OsStr::new("1")))));
        assert!(envs.contains(&(OsStr::new("GIT_DIR"), None)));
        assert!(envs.contains(&(
            OsStr::new("CANOPY_ASKPASS_TOKEN"),
            Some(OsStr::new("t0k3n"))
        )));
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_git_on_the_flatpak_host_is_a_spawn_error() {
        use std::os::unix::process::ExitStatusExt;
        let status = ExitStatus::from_raw(127 << 8);
        let stderr = b"env: 'git': No such file or directory\n";
        let args = collect_args(["--version"]);

        match exit_error(&args, status, stderr, &[], Some(Path::new("git"))) {
            GitError::Spawn { program, source } => {
                assert_eq!(program, Path::new("git"));
                assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
                assert!(source.to_string().contains("No such file"));
            }
            other => panic!("unexpected error: {other:?}"),
        }
        // Outside the Flatpak, 127 is a normal exit code of Git.
        assert!(matches!(
            exit_error(&args, status, stderr, &[], None),
            GitError::Failed { .. }
        ));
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
    async fn read_until_limit_reads_at_most_the_limit() {
        // `git --version` writes one line: "git version X.Y.Z\n".
        let git = GitCli::default();
        let mut process = git.spawn(None, ["--version"]).unwrap();
        let mut buf = Vec::new();
        let read = process.read_until_limit(b'\n', &mut buf, 5).await.unwrap();
        assert_eq!(read, 5);
        assert_eq!(buf, b"git v");
        // The next call continues after the cut and finds the delimiter.
        buf.clear();
        let read = process
            .read_until_limit(b'\n', &mut buf, 1024)
            .await
            .unwrap();
        assert_eq!(read, buf.len());
        assert!(buf.starts_with(b"ersion "), "{buf:?}");
        assert_eq!(buf.last(), Some(&b'\n'));
        // At the end of the output it reads nothing.
        buf.clear();
        let read = process
            .read_until_limit(b'\n', &mut buf, 1024)
            .await
            .unwrap();
        assert_eq!(read, 0);
        assert!(buf.is_empty());
    }

    #[tokio::test]
    async fn records_a_missing_executable() {
        let collect = Arc::new(Collect::default());
        let git = GitCli::new("canopy-no-such-git-binary").with_observer(collect.clone());
        let _ = git.version().await;
        let records = collect.0.lock().unwrap();
        assert_eq!(records[0].outcome, Outcome::NotStarted);
    }

    #[tokio::test]
    async fn records_the_git_arguments_not_the_flatpak_wrapper() {
        let collect = Arc::new(Collect::default());
        let git = GitCli::default()
            .on_flatpak_host()
            .with_observer(collect.clone());
        // Without a Flatpak, `flatpak-spawn` is missing or fails. Either
        // way, the record shows Git's arguments.
        let _ = git.run(None, ["--version"]).await;
        let records = collect.0.lock().unwrap();
        assert_eq!(records[0].args, ["--version"]);
    }

    #[test]
    fn finds_the_subcommand_after_global_options() {
        let args = collect_args(["-c", "a=b", "--no-optional-locks", "status", "-z"]);
        assert_eq!(subcommand(&args), "status");
    }
}

#[cfg(test)]
mod progress_tests {
    use super::*;
    use crate::git::test_support::Fixture;

    #[test]
    fn screen_keeps_the_last_state_of_overwritten_lines() {
        let mut lines = Vec::new();
        let mut screen = Screen::default();
        screen.write(
            b"Cloning into 'x'...\nReceiving: 10%\rReceiving: 5",
            &mut |l| lines.push(l.to_owned()),
        );
        screen.write(b"0%\rReceiving: 100%, done.\nfatal: no\n", &mut |l| {
            lines.push(l.to_owned())
        });
        assert_eq!(
            lines,
            [
                "Cloning into 'x'...",
                "Receiving: 10%",
                "Receiving: 50%",
                "Receiving: 100%, done.",
                "fatal: no"
            ]
        );
        assert_eq!(
            String::from_utf8(screen.finish()).unwrap(),
            "Cloning into 'x'...\nReceiving: 100%, done.\nfatal: no\n"
        );

        let mut screen = Screen::default();
        screen.write(b"a: 1%\ra: 2%\r", &mut |_| {});
        assert_eq!(screen.finish(), b"a: 2%");
    }

    #[tokio::test]
    async fn reports_progress_lines_while_git_runs() {
        let f = Fixture::with_commit().await;
        let target = f.home.join("copy");
        let mut lines = Vec::new();
        f.cli()
            .run_with_progress(
                None,
                [
                    OsStr::new("clone"),
                    OsStr::new("--progress"),
                    f.repo.as_os_str(),
                    target.as_os_str(),
                ],
                |line| lines.push(line.to_owned()),
            )
            .await
            .unwrap();
        assert!(
            lines.iter().any(|l| l.starts_with("Cloning into")),
            "{lines:?}"
        );
        assert!(target.join("README.md").exists());
    }
}
