//! Stops a Git process together with everything it started.
//!
//! Git starts hooks, `ssh`, remote helpers and credential helpers. Killing
//! only Git leaves them running, for example an `ssh` that waits for a
//! password. So:
//!
//! - macOS and Linux: Git runs in its own process group, and the whole group
//!   gets `SIGKILL`.
//! - Windows: `taskkill /T /F` stops the process tree. It must run while Git
//!   still lives, because Windows finds the children through their parent.

use tokio::process::{Child, Command};

/// Kills the process tree on drop, unless [`exited`](Self::exited) was called.
#[derive(Debug)]
pub struct ProcessTree {
    pid: Option<u32>,
}

/// Do not open a console window for Git in the Windows app.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

impl ProcessTree {
    /// Sets up `cmd` so its tree can be stopped. Call before `spawn`.
    pub fn prepare(cmd: &mut Command) {
        #[cfg(unix)]
        cmd.process_group(0);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    pub fn new(child: &Child) -> Self {
        Self { pid: child.id() }
    }

    /// The process ended and was waited for. Nothing is killed on drop.
    pub fn exited(&mut self) {
        self.pid = None;
    }

    /// Stops the process and all its children now.
    pub fn kill(&mut self) {
        let Some(pid) = self.pid.take() else { return };
        #[cfg(unix)]
        {
            // The group ID is the PID of Git, because of `process_group(0)`.
            // Git was not waited for yet, so the PID cannot be reused.
            if let Some(pid) = i32::try_from(pid)
                .ok()
                .and_then(rustix::process::Pid::from_raw)
                && let Err(err) =
                    rustix::process::kill_process_group(pid, rustix::process::Signal::KILL)
            {
                log::debug!("could not stop process group {pid:?}: {err}");
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let result = std::process::Command::new("taskkill")
                .args(["/T", "/F", "/PID", &pid.to_string()])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            if let Err(err) = result {
                log::debug!("could not stop process tree {pid}: {err}");
            }
        }
    }
}

impl Drop for ProcessTree {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::Duration;

    use crate::git::test_support::Fixture;
    use crate::git::{CancelToken, GitError};

    fn alive(pid: i32) -> bool {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .is_ok_and(|s| s.success())
    }

    #[tokio::test]
    async fn cancel_stops_the_children_of_git() {
        let f = Fixture::with_commit().await;
        let pid_file = f.home.join("child.pid");
        let hook = format!("sleep 60 &\necho $! > '{}'\nwait\n", pid_file.display());
        f.hooks_path(&[("pre-commit", &hook)]).await;
        f.write("a.txt", "a\n");
        f.git(&["add", "a.txt"]).await;

        let cancel = CancelToken::new();
        let git = f.cli();
        let repo = f.repo.clone();
        let run = git.run(Some(&repo), ["commit", "-m", "x"]);
        let result = tokio::select! {
            r = run => r.map(|_| ()),
            () = async {
                while !pid_file.exists() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
                cancel.cancel();
            } => Err(GitError::Cancelled),
        };
        assert!(matches!(result, Err(GitError::Cancelled)));

        let pid: i32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        for _ in 0..50 {
            if !alive(pid) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the hook's child {pid} still runs");
    }
}
