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
    /// The program Git runs as askpass: the Canopy executable.
    program: PathBuf,
    prompter: Arc<dyn Prompter>,
}

/// What the user already set up. Canopy never replaces it.
#[derive(Debug, Clone, Default)]
pub struct UserAskpass {
    pub git_askpass_env: bool,
    pub core_askpass: bool,
    pub ssh_askpass_env: bool,
}

impl Askpass {
    pub fn new(program: PathBuf, prompter: Arc<dyn Prompter>) -> Self {
        Self { program, prompter }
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
        let (endpoint, listener) = Listener::bind()?;
        let context = Context {
            token: token.clone(),
            repo: repo.to_owned(),
            operation: operation.to_owned(),
            prompter: Arc::clone(&self.prompter),
        };
        let task = tokio::spawn(serve(listener, Arc::new(context)));

        let mut env: Vec<(OsString, OsString)> = vec![
            (ENDPOINT_VAR.into(), endpoint.clone().into()),
            (TOKEN_VAR.into(), token.into()),
        ];
        // Git falls back to SSH_ASKPASS for its own prompts, so a user's
        // SSH_ASKPASS also counts as "the user has an askpass program".
        if !user.git_askpass_env && !user.core_askpass && !user.ssh_askpass_env {
            env.push(("GIT_ASKPASS".into(), self.program.clone().into()));
        }
        if !user.ssh_askpass_env {
            env.push(("SSH_ASKPASS".into(), self.program.clone().into()));
            // OpenSSH 8.4 and later: use askpass even without a display.
            env.push(("SSH_ASKPASS_REQUIRE".into(), "force".into()));
        }
        Ok(AskpassSession {
            env,
            task,
            _endpoint: EndpointGuard::new(&endpoint),
        })
    }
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

impl EndpointGuard {
    fn new(endpoint: &str) -> Self {
        if cfg!(unix) {
            Self(Path::new(endpoint).parent().map(Path::to_owned))
        } else {
            Self(None)
        }
    }
}

impl Drop for EndpointGuard {
    fn drop(&mut self) {
        if let Some(dir) = &self.0 {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[cfg(unix)]
struct Listener(tokio::net::UnixListener);

#[cfg(unix)]
impl Listener {
    fn bind() -> std::io::Result<(String, Self)> {
        use std::os::unix::fs::DirBuilderExt;
        let dir = std::env::temp_dir().join(format!("canopy-{}", random_hex(8)?));
        // Only the user can reach the socket.
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let path = dir.join("askpass.sock");
        let listener = tokio::net::UnixListener::bind(&path)?;
        Ok((path.to_string_lossy().into_owned(), Self(listener)))
    }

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
impl Listener {
    fn bind() -> std::io::Result<(String, Self)> {
        let name = format!(r"\\.\pipe\canopy-askpass-{}", random_hex(16)?);
        let next = tokio::net::windows::named_pipe::ServerOptions::new()
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .create(&name)?;
        Ok((name.clone(), Self { name, next }))
    }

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
}
