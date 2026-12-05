//! Canopy in a Flatpak: Git runs on the host.
//!
//! See "Flatpak" in `docs/architecture.md`. In short:
//!
//! - Canopy is in a Flatpak when `/.flatpak-info` exists.
//! - Then every Git command runs as `flatpak-spawn --host git ...`, so the
//!   user's Git, `ssh`, credential helpers, hooks and signing work as in the
//!   terminal.
//! - `flatpak-spawn --host` does not pass the sandbox's environment. Each
//!   variable that Canopy sets or removes for Git goes with `--env=` or
//!   `--unset-env=`.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// Flatpak writes this file into every sandbox.
const INFO_FILE: &str = "/.flatpak-info";

/// The program that starts a command on the host.
pub(crate) const SPAWN_PROGRAM: &str = "flatpak-spawn";

/// The exit code of `env` on the host when it cannot find Git.
/// `flatpak-spawn --unset-env` runs the command through `/usr/bin/env`.
pub(crate) const HOST_NOT_FOUND: i32 = 127;

/// The Flatpak sandbox that Canopy runs in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flatpak {
    app_id: Option<String>,
}

impl Flatpak {
    /// Returns the sandbox if Canopy runs in a Flatpak, else `None`.
    pub fn detect() -> Option<Self> {
        let info = Path::new(INFO_FILE);
        if !info.exists() {
            return None;
        }
        let app_id = std::fs::read_to_string(info)
            .ok()
            .and_then(|text| app_id(&text));
        if app_id.is_none() {
            log::warn!("{INFO_FILE} has no application name");
        }
        Some(Self { app_id })
    }

    /// The application ID, for example `dev.canopy.app`.
    pub fn app_id(&self) -> std::io::Result<&str> {
        self.app_id
            .as_deref()
            .ok_or_else(|| std::io::Error::other(format!("{INFO_FILE} has no application name")))
    }

    /// `$XDG_RUNTIME_DIR/app/<app-id>`: Flatpak makes this folder for the app
    /// and shows it at the same path in the sandbox and on the host.
    pub fn shared_dir(&self) -> std::io::Result<PathBuf> {
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .ok_or_else(|| std::io::Error::other("XDG_RUNTIME_DIR is not set"))?;
        Ok(PathBuf::from(runtime_dir).join("app").join(self.app_id()?))
    }
}

/// The application ID in the text of `/.flatpak-info`: the key `name` in
/// the group `[Application]`.
fn app_id(info: &str) -> Option<String> {
    let mut in_application = false;
    for line in info.lines().map(str::trim) {
        if line.starts_with('[') {
            in_application = line == "[Application]";
        } else if in_application
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "name"
        {
            let value = value.trim();
            return (!value.is_empty()).then(|| value.to_owned());
        }
    }
    None
}

/// The arguments for `flatpak-spawn` that run `program args` on the host,
/// in `cwd`, with `env` applied in order (a later entry for the same name
/// wins; `None` removes the variable).
///
/// Every option is one argument (`--name=value`): `flatpak-spawn` reads
/// each leading argument that starts with `-` as its own option, and the
/// first other argument as the command. So Git's arguments are never read
/// as options of `flatpak-spawn`.
///
/// `--watch-bus` makes the host stop the command when `flatpak-spawn`
/// exits: the Flatpak session helper sends `SIGINT` to the process group
/// of the command on the host. So when Canopy kills `flatpak-spawn` to
/// cancel, Git and its children on the host stop too.
pub(crate) fn host_args<'a>(
    program: &Path,
    cwd: Option<&Path>,
    env: impl IntoIterator<Item = (&'a OsStr, Option<&'a OsStr>)>,
    args: &[OsString],
) -> Vec<OsString> {
    build_host_args(true, program, cwd, env, args)
}

/// Like [`host_args`], but without `--watch-bus`: the command on the host
/// keeps running when `flatpak-spawn` or Canopy exits. For programs that
/// the user opens, for example a terminal or an editor.
pub(crate) fn detached_host_args<'a>(
    program: &Path,
    cwd: Option<&Path>,
    env: impl IntoIterator<Item = (&'a OsStr, Option<&'a OsStr>)>,
    args: &[OsString],
) -> Vec<OsString> {
    build_host_args(false, program, cwd, env, args)
}

fn build_host_args<'a>(
    watch_bus: bool,
    program: &Path,
    cwd: Option<&Path>,
    env: impl IntoIterator<Item = (&'a OsStr, Option<&'a OsStr>)>,
    args: &[OsString],
) -> Vec<OsString> {
    let mut out: Vec<OsString> = vec!["--host".into()];
    if watch_bus {
        out.push("--watch-bus".into());
    }
    if let Some(dir) = cwd {
        out.push(option("--directory=", dir.as_os_str()));
    }
    // The last value of each variable, in the order of first appearance.
    let mut last: Vec<(&OsStr, Option<&OsStr>)> = Vec::new();
    for (key, value) in env {
        match last.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value,
            None => last.push((key, value)),
        }
    }
    for (key, value) in last {
        out.push(match value {
            Some(value) => {
                let mut arg = option("--env=", key);
                arg.push("=");
                arg.push(value);
                arg
            }
            None => option("--unset-env=", key),
        });
    }
    out.push(program.as_os_str().to_owned());
    out.extend(args.iter().cloned());
    out
}

fn option(name: &str, value: &OsStr) -> OsString {
    let mut arg = OsString::with_capacity(name.len() + value.len());
    arg.push(name);
    arg.push(value);
    arg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_app_id_from_the_info_file() {
        let info = "[Application]\nname=dev.canopy.app\nruntime=runtime/org.gnome.Platform/x86_64/47\n\n\
                    [Instance]\nname=other\n";
        assert_eq!(app_id(info).as_deref(), Some("dev.canopy.app"));
        assert_eq!(
            app_id("[Instance]\nname=x\n[Application]\nname = a.b.c\n").as_deref(),
            Some("a.b.c")
        );
        assert_eq!(app_id("[Instance]\nname=x\n"), None);
        assert_eq!(app_id("[Application]\nname=\n"), None);
    }

    fn os(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn builds_host_arguments_with_the_last_value_of_each_variable() {
        let env = [
            ("GIT_TERMINAL_PROMPT", Some("0")),
            ("GIT_DIR", None),
            ("GIT_LITERAL_PATHSPECS", Some("1")),
            ("TOKEN", Some("a=b c")),
            ("GIT_LITERAL_PATHSPECS", None),
            ("GIT_DIR", Some("x")),
        ];
        let args = host_args(
            Path::new("git"),
            Some(Path::new("/home/ana/my repo")),
            env.iter().map(|(k, v)| (OsStr::new(k), v.map(OsStr::new))),
            &[
                "-c".into(),
                "x=y".into(),
                "commit".into(),
                "-m".into(),
                "$(touch pwned); `id`".into(),
            ],
        );
        assert_eq!(
            os(&args),
            [
                "--host",
                "--watch-bus",
                "--directory=/home/ana/my repo",
                "--env=GIT_TERMINAL_PROMPT=0",
                "--env=GIT_DIR=x",
                "--unset-env=GIT_LITERAL_PATHSPECS",
                "--env=TOKEN=a=b c",
                "git",
                "-c",
                "x=y",
                "commit",
                "-m",
                "$(touch pwned); `id`",
            ]
        );
    }

    #[test]
    fn has_no_directory_without_cwd() {
        let args = host_args(Path::new("git"), None, [], &["--version".into()]);
        assert_eq!(os(&args), ["--host", "--watch-bus", "git", "--version"]);
    }

    #[test]
    fn detached_arguments_do_not_watch_the_bus() {
        let args = detached_host_args(
            Path::new("code"),
            Some(Path::new("/home/ana/repo")),
            [(OsStr::new("GIT_DIR"), None)],
            &["/home/ana/repo/a b.txt".into()],
        );
        assert_eq!(
            os(&args),
            [
                "--host",
                "--directory=/home/ana/repo",
                "--unset-env=GIT_DIR",
                "code",
                "/home/ana/repo/a b.txt",
            ]
        );
    }
}
