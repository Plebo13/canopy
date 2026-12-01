//! The askpass bridge: lets Git and `ssh` ask the user for a password,
//! passphrase or host-key confirmation through Canopy's UI.
//!
//! See "Credentials" in `docs/architecture.md`. In short:
//!
//! - For each network operation, [`Askpass::start`] listens on a local
//!   socket (a Unix socket in a `0700` folder, or a named pipe on Windows)
//!   and makes a one-time token.
//! - Git runs with `GIT_ASKPASS`/`SSH_ASKPASS` set to the Canopy executable,
//!   but only where the user has not set their own askpass program.
//! - The Canopy executable sees `CANOPY_ASKPASS_ENDPOINT` at start and runs
//!   [`client_main`] instead of the app: it sends the token and the prompt,
//!   prints the answer and exits.
//! - The answer is never stored or logged.
//! - In a Flatpak, Git runs on the host and cannot start the app's
//!   executable. Git starts a small script in a folder that the host and
//!   the sandbox share; the script runs the app with `flatpak run`
//!   (see [`Askpass::flatpak`]).
//!
//! This module has no Tauri imports. The UI side implements [`Prompter`].

use std::ffi::OsString;
use std::fmt::Debug;
use std::future::Future;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::task::JoinSet;

/// Variables that the askpass client reads.
pub const ENDPOINT_VAR: &str = "CANOPY_ASKPASS_ENDPOINT";
pub const TOKEN_VAR: &str = "CANOPY_ASKPASS_TOKEN";

/// A prompt that gets no answer in this time is cancelled.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// The longest prompt text that is accepted. Longer text is cut.
const MAX_PROMPT_LEN: usize = 4096;

/// How the UI shows a prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PromptKind {
    /// Password, passphrase, PIN or token: hidden input.
    Secret,
    /// For example a user name: plain input.
    Text,
    /// An SSH question that needs `yes`, for example an unknown host key.
    /// The UI shows the full text, and Cancel is the default.
    Confirm,
}

/// One question from Git or `ssh`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub repo: PathBuf,
    /// What runs, for example `Push to origin`.
    pub operation: String,
    /// The prompt text, verbatim.
    pub text: String,
    pub kind: PromptKind,
}

pub type PromptFuture = Pin<Box<dyn Future<Output = Option<String>> + Send>>;

/// Shows prompts to the user. Dropping the returned future must close the
/// prompt (the operation was cancelled or timed out).
pub trait Prompter: Send + Sync + Debug {
    /// Returns the answer, or `None` when the user cancels.
    fn ask(&self, prompt: Prompt) -> PromptFuture;
}

/// Picks how to show a prompt from its text.
pub fn prompt_kind(text: &str) -> PromptKind {
    let lower = text.to_lowercase();
    if lower.contains("(yes/no") {
        PromptKind::Confirm
    } else if [
        "password",
        "passphrase",
        "pin",
        "token",
        "secret",
        "passcode",
    ]
    .iter()
    .any(|w| lower.contains(w))
    {
        PromptKind::Secret
    } else {
        PromptKind::Text
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Request {
    token: String,
    prompt: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Response {
    answer: Option<String>,
}

/// Starts askpass sessions. One per app.
#[derive(Debug, Clone)]
pub struct Askpass {
    launcher: Launcher,
    prompter: Arc<dyn Prompter>,
}

/// How Git starts Canopy as its askpass program.
#[derive(Debug, Clone)]
enum Launcher {
    /// Git starts the Canopy executable.
    Exe(PathBuf),
    /// Git runs on the Flatpak host and starts `script`, which runs the app
    /// with `flatpak run`. Each session writes the script into a new folder
    /// in `shared_dir`.
    #[cfg(unix)]
    Flatpak { shared_dir: PathBuf, script: String },
}

/// What the user already set up. Canopy never replaces it.
#[derive(Debug, Clone, Default)]
pub struct UserAskpass {
    pub git_askpass_env: bool,
    pub core_askpass: bool,
    pub ssh_askpass_env: bool,
}

impl Askpass {
    /// Git starts `program` (the Canopy executable) as askpass.
    pub fn new(program: PathBuf, prompter: Arc<dyn Prompter>) -> Self {
        Self {
            launcher: Launcher::Exe(program),
            prompter,
        }
    }

    /// For Canopy in a Flatpak, where Git runs on the host and cannot
    /// start `exe`.
    ///
    /// `shared_dir` is `$XDG_RUNTIME_DIR/app/<app-id>`
    /// (see [`Flatpak::shared_dir`](super::flatpak::Flatpak::shared_dir)):
    /// the host and the sandbox see it at the same path. Each session makes
    /// a `0700` folder there with the socket and a script that runs
    /// `flatpak run --command=<file name of exe> <app_id>` with the prompt.
    /// The one-time token is not in the script: Git has it in its
    /// environment, and `flatpak run` passes the environment to the app.
    #[cfg(unix)]
    pub fn flatpak(
        shared_dir: PathBuf,
        app_id: &str,
        exe: &Path,
        prompter: Arc<dyn Prompter>,
    ) -> std::io::Result<Self> {
        let command = exe
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        Ok(Self {
            launcher: Launcher::Flatpak {
                shared_dir,
                script: flatpak_script(app_id, command)?,
            },
            prompter,
        })
    }

    /// Listens for prompts of one operation. Git must run with
    /// [`AskpassSession::env`]. Dropping the session stops listening and
    /// closes open prompts.
    pub fn start(
        &self,
        repo: &Path,
        operation: &str,
        user: &UserAskpass,
    ) -> std::io::Result<AskpassSession> {
        let token = random_hex(32)?;
        let Bound {
            endpoint,
            listener,
            program,
            guard,
        } = bind(&self.launcher)?;
        let context = Context {
            token: token.clone(),
            repo: repo.to_owned(),
            operation: operation.to_owned(),
            prompter: Arc::clone(&self.prompter),
        };
        let task = tokio::spawn(serve(listener, Arc::new(context)));

        let mut env: Vec<(OsString, OsString)> = vec![
            (ENDPOINT_VAR.into(), endpoint.into()),
            (TOKEN_VAR.into(), token.into()),
        ];
        // Git falls back to SSH_ASKPASS for its own prompts, so a user's
        // SSH_ASKPASS also counts as "the user has an askpass program".
        if !user.git_askpass_env && !user.core_askpass && !user.ssh_askpass_env {
            env.push(("GIT_ASKPASS".into(), program.clone().into()));
        }
        if !user.ssh_askpass_env {
            env.push(("SSH_ASKPASS".into(), program.into()));
            // OpenSSH 8.4 and later: use askpass even without a display.
            env.push(("SSH_ASKPASS_REQUIRE".into(), "force".into()));
        }
        Ok(AskpassSession {
            env,
            task,
            _endpoint: guard,
        })
    }
}

/// The askpass script for the Flatpak. Git and `ssh` start it with the
/// prompt as the only argument; `flatpak run` passes it to the app as is.
#[cfg(unix)]
fn flatpak_script(app_id: &str, command: &str) -> std::io::Result<String> {
    // The names go into the script without quotes, so only characters
    // that the shell takes literally are allowed.
    for name in [app_id, command] {
        let safe = !name.is_empty()
            && !name.starts_with('-')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if !safe {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("cannot use {name:?} in the askpass script"),
            ));
        }
    }
    Ok(format!(
        "#!/bin/sh\nexec flatpak run --command={command} {app_id} \"$@\"\n"
    ))
}

/// A running askpass listener for one operation.
#[derive(Debug)]
pub struct AskpassSession {
    env: Vec<(OsString, OsString)>,
    task: tokio::task::JoinHandle<()>,
    _endpoint: EndpointGuard,
}

impl AskpassSession {
    /// Variables to set for Git.
    pub fn env(&self) -> &[(OsString, OsString)] {
        &self.env
    }
}

impl Drop for AskpassSession {
    fn drop(&mut self) {
        // Aborting the task drops its JoinSet, which drops open prompts.
        self.task.abort();
    }
}

#[derive(Debug)]
struct Context {
    token: String,
    repo: PathBuf,
    operation: String,
    prompter: Arc<dyn Prompter>,
}

async fn serve(mut listener: Listener, context: Arc<Context>) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(stream) => {
                    connections.spawn(handle(stream, Arc::clone(&context)));
                }
                Err(err) => {
                    log::warn!("askpass listener stopped: {err}");
                    return;
                }
            },
            // Remove finished connections, so the set does not grow.
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    }
}

async fn handle<S: AsyncRead + AsyncWrite + Unpin>(stream: S, context: Arc<Context>) {
    let (read, mut write) = tokio::io::split(stream);
    let mut line = String::new();
    // Limit the request, so a client cannot make Canopy read without end.
    let limit = (MAX_PROMPT_LEN * 8) as u64;
    let mut reader = tokio::io::BufReader::new(tokio::io::AsyncReadExt::take(read, limit));
    if reader.read_line(&mut line).await.is_err() {
        return;
    }
    let answer = match serde_json::from_str::<Request>(&line) {
        Ok(request) if same(&request.token, &context.token) => {
            let mut text = request.prompt;
            if text.len() > MAX_PROMPT_LEN {
                let mut end = MAX_PROMPT_LEN;
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                text.truncate(end);
            }
            let prompt = Prompt {
                repo: context.repo.clone(),
                operation: context.operation.clone(),
                kind: prompt_kind(&text),
                text,
            };
            tokio::time::timeout(PROMPT_TIMEOUT, context.prompter.ask(prompt))
                .await
                .unwrap_or(None)
        }
        Ok(_) => {
            log::warn!("askpass request with a wrong token was rejected");
            None
        }
        Err(_) => None,
    };
    let Ok(mut reply) = serde_json::to_vec(&Response { answer }) else {
        return;
    };
    reply.push(b'\n');
    let _ = write.write_all(&reply).await;
    let _ = write.shutdown().await;
}

/// Compares in constant time, so the token cannot be guessed byte by byte.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn random_hex(bytes: usize) -> std::io::Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|err| std::io::Error::other(err.to_string()))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

// ---- Endpoints ----

/// Removes the socket folder when the session ends. A named pipe on Windows
/// goes away by itself, so there is no folder.
#[derive(Debug)]
struct EndpointGuard(Option<PathBuf>);

impl Drop for EndpointGuard {
    fn drop(&mut self) {
        if let Some(dir) = &self.0 {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// A listening endpoint and the program that Git starts as askpass.
struct Bound {
    /// The socket path or pipe name, for [`ENDPOINT_VAR`].
    endpoint: String,
    listener: Listener,
    program: PathBuf,
    guard: EndpointGuard,
}

/// Makes a new `0700` folder with the socket (and the script, in the
/// Flatpak). The folder is in the temp folder, or in the shared folder in
/// the Flatpak.
#[cfg(unix)]
fn bind(launcher: &Launcher) -> std::io::Result<Bound> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let temp_dir;
    let base = match launcher {
        Launcher::Exe(_) => {
            temp_dir = std::env::temp_dir();
            &temp_dir
        }
        Launcher::Flatpak { shared_dir, .. } => shared_dir,
    };
    let dir = base.join(format!("canopy-{}", random_hex(8)?));
    // Only the user can reach the socket and the script.
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    // Removes the folder again, also when a step below fails.
    let guard = EndpointGuard(Some(dir.clone()));
    let socket = dir.join("askpass.sock");
    let listener = Listener(tokio::net::UnixListener::bind(&socket)?);
    let program = match launcher {
        Launcher::Exe(exe) => exe.clone(),
        Launcher::Flatpak { script, .. } => {
            let path = dir.join("askpass");
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o700)
                .open(&path)?
                .write_all(script.as_bytes())?;
            path
        }
    };
    Ok(Bound {
        endpoint: socket.to_string_lossy().into_owned(),
        listener,
        program,
        guard,
    })
}

#[cfg(unix)]
struct Listener(tokio::net::UnixListener);

#[cfg(unix)]
impl Listener {
    async fn accept(&mut self) -> std::io::Result<tokio::net::UnixStream> {
        Ok(self.0.accept().await?.0)
    }
}

#[cfg(windows)]
struct Listener {
    name: String,
    next: tokio::net::windows::named_pipe::NamedPipeServer,
}

#[cfg(windows)]
fn bind(launcher: &Launcher) -> std::io::Result<Bound> {
    let Launcher::Exe(exe) = launcher;
    let name = format!(r"\\.\pipe\canopy-askpass-{}", random_hex(16)?);
    let next = tokio::net::windows::named_pipe::ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(&name)?;
    Ok(Bound {
        endpoint: name.clone(),
        listener: Listener { name, next },
        program: exe.clone(),
        guard: EndpointGuard(None),
    })
}

#[cfg(windows)]
impl Listener {
    async fn accept(
        &mut self,
    ) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
        self.next.connect().await?;
        let fresh = tokio::net::windows::named_pipe::ServerOptions::new()
            .reject_remote_clients(true)
            .create(&self.name)?;
        Ok(std::mem::replace(&mut self.next, fresh))
    }
}

// ---- Client ----

/// Runs Canopy as askpass if Git started it as one. Returns the exit code,
/// or `None` if this is a normal start of the app.
///
/// Call this first in `main()`, before the app starts.
pub fn client_main() -> Option<i32> {
    let endpoint = std::env::var_os(ENDPOINT_VAR)?;
    let token = std::env::var(TOKEN_VAR).unwrap_or_default();
    // Git and ssh pass the prompt as the first argument.
    let prompt = std::env::args().nth(1).unwrap_or_default();
    match ask_endpoint(Path::new(&endpoint), &token, &prompt) {
        Ok(Some(answer)) => {
            println!("{answer}");
            Some(0)
        }
        Ok(None) => Some(1),
        Err(err) => {
            eprintln!("canopy askpass: {err}");
            Some(1)
        }
    }
}

fn ask_endpoint(endpoint: &Path, token: &str, prompt: &str) -> std::io::Result<Option<String>> {
    let mut stream = connect(endpoint)?;
    let mut request = serde_json::to_vec(&Request {
        token: token.to_owned(),
        prompt: prompt.to_owned(),
    })?;
    request.push(b'\n');
    stream.write_all(&request)?;
    stream.flush()?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    let response: Response = serde_json::from_str(&line)?;
    Ok(response.answer)
}

#[cfg(unix)]
fn connect(endpoint: &Path) -> std::io::Result<std::os::unix::net::UnixStream> {
    std::os::unix::net::UnixStream::connect(endpoint)
}

#[cfg(windows)]
fn connect(endpoint: &Path) -> std::io::Result<std::fs::File> {
    // ERROR_PIPE_BUSY: another prompt is connecting; try again shortly.
    const PIPE_BUSY: i32 = 231;
    let mut tries = 0;
    loop {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(endpoint)
        {
            Err(err) if err.raw_os_error() == Some(PIPE_BUSY) && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Answers every prompt with a fixed value and records the prompts.
    #[derive(Debug, Default)]
    pub struct FixedPrompter {
        pub answer: Option<String>,
        pub prompts: Mutex<Vec<Prompt>>,
    }

    impl Prompter for FixedPrompter {
        fn ask(&self, prompt: Prompt) -> PromptFuture {
            self.prompts.lock().unwrap().push(prompt);
            let answer = self.answer.clone();
            Box::pin(async move { answer })
        }
    }

    #[test]
    fn picks_the_prompt_kind() {
        assert_eq!(
            prompt_kind("Password for 'https://ana@example.invalid': "),
            PromptKind::Secret
        );
        assert_eq!(
            prompt_kind("Enter passphrase for key '/home/ana/.ssh/id_ed25519': "),
            PromptKind::Secret
        );
        assert_eq!(
            prompt_kind("Username for 'https://example.invalid': "),
            PromptKind::Text
        );
        assert_eq!(
            prompt_kind(
                "The authenticity of host 'example.invalid' can't be established.\n\
                 Are you sure you want to continue connecting (yes/no/[fingerprint])? "
            ),
            PromptKind::Confirm
        );
    }

    fn askpass(answer: Option<&str>) -> (Askpass, Arc<FixedPrompter>) {
        let prompter = Arc::new(FixedPrompter {
            answer: answer.map(str::to_owned),
            ..FixedPrompter::default()
        });
        (Askpass::new("canopy".into(), prompter.clone()), prompter)
    }

    fn var<'a>(session: &'a AskpassSession, name: &str) -> Option<&'a OsString> {
        session
            .env()
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn answers_a_prompt_with_the_right_token() {
        let (askpass, prompter) = askpass(Some("s3cret"));
        let session = askpass
            .start(
                Path::new("/repo"),
                "Push to origin",
                &UserAskpass::default(),
            )
            .unwrap();
        let endpoint = PathBuf::from(var(&session, ENDPOINT_VAR).unwrap());
        let token = var(&session, TOKEN_VAR)
            .unwrap()
            .to_string_lossy()
            .into_owned();

        let answer = tokio::task::spawn_blocking(move || {
            ask_endpoint(
                &endpoint,
                &token,
                "Password for 'https://example.invalid': ",
            )
        })
        .await
        .unwrap()
        .unwrap();

        assert_eq!(answer.as_deref(), Some("s3cret"));
        let prompts = prompter.prompts.lock().unwrap();
        assert_eq!(prompts[0].operation, "Push to origin");
        assert_eq!(prompts[0].kind, PromptKind::Secret);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rejects_a_wrong_token() {
        let (askpass, prompter) = askpass(Some("s3cret"));
        let session = askpass
            .start(Path::new("/repo"), "Fetch", &UserAskpass::default())
            .unwrap();
        let endpoint = PathBuf::from(var(&session, ENDPOINT_VAR).unwrap());

        let answer =
            tokio::task::spawn_blocking(move || ask_endpoint(&endpoint, "wrong", "Password: "))
                .await
                .unwrap()
                .unwrap();

        assert_eq!(answer, None);
        assert!(prompter.prompts.lock().unwrap().is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn keeps_the_users_own_askpass_programs() {
        let (askpass, _) = askpass(None);
        let user = UserAskpass {
            core_askpass: true,
            ..UserAskpass::default()
        };
        let session = askpass.start(Path::new("/repo"), "Fetch", &user).unwrap();
        assert!(var(&session, "GIT_ASKPASS").is_none());
        assert!(var(&session, "SSH_ASKPASS").is_some());

        let user = UserAskpass {
            ssh_askpass_env: true,
            ..UserAskpass::default()
        };
        let session = askpass.start(Path::new("/repo"), "Fetch", &user).unwrap();
        assert!(var(&session, "GIT_ASKPASS").is_none());
        assert!(var(&session, "SSH_ASKPASS").is_none());
        assert!(var(&session, "SSH_ASKPASS_REQUIRE").is_none());
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn removes_the_socket_folder_when_the_session_ends() {
        let (askpass, _) = askpass(None);
        let session = askpass
            .start(Path::new("/repo"), "Fetch", &UserAskpass::default())
            .unwrap();
        let endpoint = PathBuf::from(var(&session, ENDPOINT_VAR).unwrap());
        let dir = endpoint.parent().unwrap().to_owned();
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        drop(session);
        assert!(!dir.exists());
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn flatpak_puts_the_script_and_socket_into_a_private_shared_folder() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let shared = tempfile::tempdir().unwrap();
        let askpass = Askpass::flatpak(
            shared.path().to_owned(),
            "dev.canopy.app",
            Path::new("/app/bin/canopy"),
            Arc::new(FixedPrompter::default()),
        )
        .unwrap();
        let session = askpass
            .start(Path::new("/repo"), "Fetch", &UserAskpass::default())
            .unwrap();

        let script = PathBuf::from(var(&session, "GIT_ASKPASS").unwrap());
        assert_eq!(var(&session, "SSH_ASKPASS"), var(&session, "GIT_ASKPASS"));
        let dir = script.parent().unwrap().to_owned();
        assert_eq!(dir.parent(), Some(shared.path()));
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&script), 0o700);
        let endpoint = PathBuf::from(var(&session, ENDPOINT_VAR).unwrap());
        assert_eq!(endpoint.parent(), Some(dir.as_path()));
        // The token stays in the environment; the script has no secret.
        assert_eq!(
            std::fs::read_to_string(&script).unwrap(),
            "#!/bin/sh\nexec flatpak run --command=canopy dev.canopy.app \"$@\"\n"
        );

        drop(session);
        assert!(!dir.exists());
    }

    #[cfg(unix)]
    #[test]
    fn flatpak_rejects_names_that_the_shell_would_read() {
        for (app_id, exe) in [
            ("dev.canopy.app; rm -rf ~", "/app/bin/canopy"),
            ("$(id)", "/app/bin/canopy"),
            ("-dev.canopy.app", "/app/bin/canopy"),
            ("dev.canopy.app", "/app/bin/can opy"),
            ("dev.canopy.app", "/"),
        ] {
            let result = Askpass::flatpak(
                "/run/user/1000/app/x".into(),
                app_id,
                Path::new(exe),
                Arc::new(FixedPrompter::default()),
            );
            assert!(result.is_err(), "{app_id} {exe}");
        }
    }
}
