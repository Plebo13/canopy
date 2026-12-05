//! Reports every Git process to an observer, for the command log.

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::fmt::Debug;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

/// At most this many bytes of stderr are kept per command.
pub const MAX_RECORDED_STDERR: usize = 64 * 1024;

/// Receives one record for every Git process that Canopy starts.
///
/// `record` runs on the async runtime; it must return quickly.
pub trait CommandObserver: Send + Sync + Debug {
    fn record(&self, record: CommandRecord);
}

/// One Git process, as the command log shows it. Secrets are masked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandRecord {
    /// Increases with every command, starting at 1.
    pub id: u64,
    /// Start time in milliseconds since the Unix epoch.
    pub started_at_ms: u64,
    pub duration_ms: u64,
    /// The program, if it is not Git: for example a terminal or an editor
    /// that the user opened. Not sent for Git commands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// The folder the process ran in, if one was given.
    pub cwd: Option<String>,
    /// The arguments after `git`, or after `program` if it is set.
    pub args: Vec<String>,
    /// The command was part of an operation that changes a repository.
    pub mutation: bool,
    pub outcome: Outcome,
    pub exit_code: Option<i32>,
    /// Git's stderr, at most [`MAX_RECORDED_STDERR`] bytes, or the reason
    /// why Git could not start.
    pub stderr: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Ok,
    Failed,
    /// Canopy stopped Git before it ended: a cancel, or enough output was read.
    Stopped,
    /// The `git` executable could not be started.
    NotStarted,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Tracks one running command and reports it once. If it is dropped before
/// [`finish`](Self::finish), it reports the command as stopped.
#[derive(Debug)]
pub(crate) struct Recorder {
    observer: Arc<dyn CommandObserver>,
    started: Instant,
    record: Option<CommandRecord>,
}

impl Recorder {
    pub(crate) fn start(
        observer: &Arc<dyn CommandObserver>,
        cwd: Option<&Path>,
        args: &[OsString],
        mutation: bool,
    ) -> Self {
        Self::start_with(observer, None, cwd, args, mutation)
    }

    /// Starts recording a program that is not Git, for example a terminal
    /// that the user opens. `args` are the arguments after `program`.
    pub(crate) fn start_program(
        observer: &Arc<dyn CommandObserver>,
        program: &OsStr,
        cwd: Option<&Path>,
        args: &[OsString],
    ) -> Self {
        Self::start_with(observer, Some(program), cwd, args, false)
    }

    fn start_with(
        observer: &Arc<dyn CommandObserver>,
        program: Option<&OsStr>,
        cwd: Option<&Path>,
        args: &[OsString],
        mutation: bool,
    ) -> Self {
        let started_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        Self {
            observer: Arc::clone(observer),
            started: Instant::now(),
            record: Some(CommandRecord {
                id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
                started_at_ms,
                duration_ms: 0,
                program: program.map(|p| mask_secrets(&p.to_string_lossy()).into_owned()),
                cwd: cwd.map(|p| p.to_string_lossy().into_owned()),
                args: args
                    .iter()
                    .map(|a| mask_secrets(&a.to_string_lossy()).into_owned())
                    .collect(),
                mutation,
                outcome: Outcome::Stopped,
                exit_code: None,
                stderr: String::new(),
            }),
        }
    }

    pub(crate) fn finish(mut self, outcome: Outcome, exit_code: Option<i32>, stderr: &[u8]) {
        if let Some(mut record) = self.record.take() {
            record.outcome = outcome;
            record.exit_code = exit_code;
            record.stderr = stderr_text(stderr);
            record.duration_ms = self.started.elapsed().as_millis() as u64;
            self.observer.record(record);
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if let Some(mut record) = self.record.take() {
            record.duration_ms = self.started.elapsed().as_millis() as u64;
            self.observer.record(record);
        }
    }
}

/// Lossy text of `stderr`, cut at [`MAX_RECORDED_STDERR`] bytes, with secrets masked.
fn stderr_text(stderr: &[u8]) -> String {
    let cut = &stderr[..stderr.len().min(MAX_RECORDED_STDERR)];
    let text = String::from_utf8_lossy(cut);
    let mut text = mask_secrets(text.trim_end()).into_owned();
    if stderr.len() > MAX_RECORDED_STDERR {
        text.push_str("\n[output cut]");
    }
    text
}

/// Masks credentials in URLs: `https://user:secret@host` becomes
/// `https://user:***@host`.
///
/// For `http` and `https` URLs a user name without a password is masked too,
/// because access tokens are often given as the user name.
pub fn mask_secrets(text: &str) -> Cow<'_, str> {
    if !text.contains("://") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("://") {
        let (before, after) = rest.split_at(pos + 3);
        out.push_str(before);
        let authority_end = after
            .find(|c: char| c == '/' || c == '?' || c == '#' || c.is_whitespace())
            .unwrap_or(after.len());
        let authority = &after[..authority_end];
        match authority.rfind('@') {
            Some(at) => {
                let userinfo = &authority[..at];
                let scheme = scheme_before(before);
                match userinfo.split_once(':') {
                    Some((user, _)) => {
                        out.push_str(user);
                        out.push_str(":***");
                    }
                    None if scheme.starts_with("http") => out.push_str("***"),
                    None => out.push_str(userinfo),
                }
                out.push_str(&authority[at..]);
            }
            None => out.push_str(authority),
        }
        rest = &after[authority_end..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// The URL scheme at the end of `before` (which ends with `://`), in lower case.
fn scheme_before(before: &str) -> String {
    let head = &before[..before.len() - 3];
    let start = head
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.'))
        .map_or(0, |i| i + 1);
    head[start..].to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_passwords_in_urls() {
        assert_eq!(
            mask_secrets("https://alice:s3cret@example.com/repo.git"),
            "https://alice:***@example.com/repo.git"
        );
        assert_eq!(
            mask_secrets("fatal: unable to access 'http://bob:pw@host:8080/x/': error"),
            "fatal: unable to access 'http://bob:***@host:8080/x/': error"
        );
    }

    #[test]
    fn masks_tokens_given_as_user_name() {
        assert_eq!(
            mask_secrets("https://ghp_abc123@github.com/o/r.git"),
            "https://***@github.com/o/r.git"
        );
    }

    #[test]
    fn keeps_urls_without_secrets() {
        assert_eq!(mask_secrets("ssh://git@host/repo"), "ssh://git@host/repo");
        assert_eq!(
            mask_secrets("git@github.com:o/r.git"),
            "git@github.com:o/r.git"
        );
        assert_eq!(
            mask_secrets("https://example.com/a@b"),
            "https://example.com/a@b"
        );
        assert_eq!(mask_secrets("no url here"), "no url here");
    }

    #[test]
    fn masks_every_url_in_a_text() {
        assert_eq!(
            mask_secrets("a https://u:p@h/x and https://v:q@i/y"),
            "a https://u:***@h/x and https://v:***@i/y"
        );
    }

    #[test]
    fn cuts_long_stderr() {
        let long = vec![b'x'; MAX_RECORDED_STDERR + 10];
        let text = stderr_text(&long);
        assert!(text.ends_with("[output cut]"));
        assert!(text.len() < MAX_RECORDED_STDERR + 20);
    }
}
