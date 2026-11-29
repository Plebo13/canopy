//! End-to-end test of the askpass bridge: real Git asks the real Canopy
//! executable, which asks a test prompter through the socket.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use canopy_lib::git::askpass::{Askpass, Prompt, PromptFuture, Prompter, UserAskpass};

#[derive(Debug, Default)]
struct TestPrompter {
    prompts: Mutex<Vec<String>>,
}

impl Prompter for TestPrompter {
    fn ask(&self, prompt: Prompt) -> PromptFuture {
        self.prompts.lock().unwrap().push(prompt.text.clone());
        let answer = if prompt.text.starts_with("Username") {
            "ana"
        } else {
            "s3cret"
        };
        Box::pin(async move { Some(answer.to_owned()) })
    }
}

/// Runs `git credential fill` for an HTTPS URL with the session's
/// variables and the given extra config. Returns Git's stdout.
fn credential_fill(env: &[(std::ffi::OsString, std::ffi::OsString)], config: &[&str]) -> String {
    let home = tempfile::tempdir().unwrap();
    let global = home.path().join("gitconfig");
    std::fs::write(&global, "").unwrap();
    let mut cmd = Command::new("git");
    // Clear every helper, also one from a built-in system config.
    cmd.args(["-c", "credential.helper="]);
    for c in config {
        cmd.args(["-c", c]);
    }
    cmd.args(["credential", "fill"])
        .env("HOME", home.path())
        .env("GIT_CONFIG_GLOBAL", &global)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_ASKPASS")
        .env_remove("SSH_ASKPASS")
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"protocol=https\nhost=example.invalid\n\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "git credential fill failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn start(prompter: Arc<TestPrompter>) -> canopy_lib::git::askpass::AskpassSession {
    let exe = Path::new(env!("CARGO_BIN_EXE_canopy")).to_owned();
    Askpass::new(exe, prompter)
        .start(
            Path::new("/repo"),
            "Fetch from origin",
            &UserAskpass::default(),
        )
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn git_prompts_reach_the_prompter_through_the_canopy_executable() {
    let prompter = Arc::new(TestPrompter::default());
    let session = start(prompter.clone());
    let env = session.env().to_vec();

    let out = tokio::task::spawn_blocking(move || credential_fill(&env, &[]))
        .await
        .unwrap();

    assert!(out.contains("username=ana\n"), "{out}");
    assert!(out.contains("password=s3cret\n"), "{out}");
    let prompts = prompter.prompts.lock().unwrap();
    assert_eq!(prompts.len(), 2, "{prompts:?}");
    assert!(prompts[0].starts_with("Username for 'https://example.invalid'"));
    assert!(prompts[1].starts_with("Password for 'https://ana@example.invalid'"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_credential_helper_answers_without_a_prompt() {
    let prompter = Arc::new(TestPrompter::default());
    let session = start(prompter.clone());
    let env = session.env().to_vec();

    let out = tokio::task::spawn_blocking(move || {
        credential_fill(
            &env,
            &["credential.helper=!f() { echo username=helper; echo password=fromhelper; }; f"],
        )
    })
    .await
    .unwrap();

    assert!(out.contains("password=fromhelper\n"), "{out}");
    assert!(prompter.prompts.lock().unwrap().is_empty());
}
