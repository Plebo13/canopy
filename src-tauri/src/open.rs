//! "Open in": opens a repository or a file in another program.
//!
//! See "Open in" in `docs/architecture.md`. In short:
//!
//! - Canopy starts only programs that the user or the OS chose: the file
//!   manager and the default program through the OS, the terminal from a
//!   fixed list per OS or the user's setting, the editor from the user's
//!   setting. The program never comes from the repository.
//! - Nothing runs through a shell. A command from a setting is split into
//!   program and arguments once ([`split_command`]).
//! - A path must be inside the repository after symbolic links and `..` are
//!   resolved ([`resolve`]).
//! - Each start goes to the command log as a non-Git entry.
//! - In a Flatpak, terminal and editor run on the host through
//!   `flatpak-spawn --host`.
//!
//! The planning is pure ([`plan`]). The [`Launcher`] trait does the real
//! work, so tests never start a program.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use serde::Deserialize;

use crate::git::flatpak;
use crate::git::{CommandObserver, Outcome, Recorder};
use crate::paths::canonical_path;

/// Where to open the repository or the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    /// Shows the repository folder, or selects the file in the file manager.
    FileManager,
    /// Opens a terminal in the repository folder (or the folder of `path`).
    Terminal,
    /// Opens the repository or the file in the user's editor.
    Editor,
    /// Opens the file (or the folder) with the OS default program.
    DefaultApp,
}

/// The errors of "Open in". The text goes to the UI.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum OpenError {
    #[error("{0} is not the folder of a Git working tree")]
    NotARepository(String),
    #[error("The path is empty")]
    EmptyPath,
    #[error("{0} does not exist")]
    NotFound(String),
    #[error("{0} cannot be read")]
    Unreadable(String),
    #[error("{0} is outside the repository")]
    OutsideRepository(String),
    #[error("Set an editor command in the settings first, for example `code`")]
    NoEditor,
    #[error("The command is empty")]
    EmptyCommand,
    /// Without the command text: the command can contain a secret, and the
    /// error goes to the log.
    #[error("The command has a quote that is not closed")]
    UnclosedQuote,
    /// The payload is only what [`program_label`] gives: the token can
    /// contain a secret, and the error goes to the log.
    #[error("The program {0} must be a name or an absolute path")]
    RelativeProgram(String),
    #[error(
        "The program {0} is inside the repository. Canopy does not start programs from a repository"
    )]
    ProgramInRepository(String),
    /// Same payload rule as `RelativeProgram`.
    #[error("The program {0} was not found")]
    ProgramNotFound(String),
    #[error("No terminal was found. Set a terminal command in the settings")]
    NoTerminal,
    #[error(
        "{0} is a program or a script. Canopy does not open it with the default program. Use the file manager"
    )]
    Executable(String),
    /// Without the text: it can be the first token of the user's command,
    /// and the error goes to the log.
    #[error("A program or an argument cannot start with '-'")]
    OptionLike,
    /// `program` comes from [`program_label`].
    #[error("Could not start the program {program}: {message}")]
    Start { program: String, message: String },
    /// An OS call (file manager, default program). No program is started, so
    /// there is no program name to show.
    #[error("The operating system could not {call}: {message}")]
    System { call: &'static str, message: String },
}

/// The OS, for the defaults per OS. A parameter, so tests cover all three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Windows,
    Linux,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// One program start, without a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    /// A name (found on the Flatpak host) or an absolute path.
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    /// Windows only: give the program its own console window (terminals).
    /// Other programs start without a console window.
    pub new_console: bool,
}

/// What "Open in" does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Select the item in the file manager.
    Reveal(PathBuf),
    /// Open a regular file with the OS default program. The launcher checks
    /// again, right before the open, that the item is a regular file without
    /// an execute bit.
    OpenDefault(PathBuf),
    /// Open the repository folder in the file manager (Windows and Linux).
    /// The launcher checks that the item is a folder.
    OpenFolder(PathBuf),
    /// Start a program.
    Spawn(Launch),
}

impl Action {
    /// The program and the arguments for the command log. Reveal and
    /// default program are OS calls, not processes: the log shows them as
    /// `reveal <path>` and `open <path>`.
    fn log_entry(&self) -> (OsString, Option<&Path>, Vec<OsString>) {
        match self {
            Self::Reveal(path) => ("reveal".into(), None, vec![path.into()]),
            Self::OpenDefault(path) | Self::OpenFolder(path) => {
                ("open".into(), None, vec![path.into()])
            }
            Self::Spawn(launch) => (
                launch.program.clone(),
                Some(launch.cwd.as_path()),
                launch.args.clone(),
            ),
        }
    }
}

/// Starts programs. The real one is [`SystemLauncher`]; tests use a fake.
pub trait Launcher {
    /// Canopy runs in a Flatpak: programs run on the host.
    fn on_host(&self) -> bool;
    /// Finds a program by name. Outside the Flatpak this searches the
    /// absolute folders in `PATH`. In the Flatpak this checks `/usr/bin` on
    /// the host. Returns the path to start.
    fn find(&self, name: &str) -> Option<PathBuf>;
    /// `path` exists. For the fixed paths of the macOS default terminal.
    fn exists(&self, path: &Path) -> bool;
    /// The Windows folder (`%SystemRoot%`), for `cmd.exe`. `None` when it
    /// is not set.
    fn windows_folder(&self) -> Option<PathBuf>;
    fn spawn(&self, launch: &Launch) -> io::Result<()>;
    fn reveal(&self, path: &Path) -> io::Result<()>;
    /// Opens a regular file with the OS default program. Refuses a folder, a
    /// special file and a file with an execute bit.
    fn open_default(&self, path: &Path) -> io::Result<()>;
    /// Opens a folder in the file manager. Refuses an item that is not a
    /// folder.
    fn open_folder(&self, path: &Path) -> io::Result<()>;
}

/// One request from the UI.
#[derive(Debug, Clone)]
pub struct Request<'a> {
    pub repo: &'a Path,
    pub target: Target,
    /// A path relative to the repository (or absolute, but inside it).
    pub path: Option<&'a str>,
    /// For `editor`: the editor command (required). For `terminal`: the
    /// user's terminal command, if set. Ignored for the other targets.
    pub command: Option<&'a str>,
}

/// Opens the repository or the file and records the start in the command log.
pub fn open_in(
    launcher: &dyn Launcher,
    observer: Option<&Arc<dyn CommandObserver>>,
    request: &Request<'_>,
) -> Result<(), OpenError> {
    let action = plan(launcher, Os::current(), request)?;
    run(launcher, observer, &action)
}

/// Does `action` and reports it to `observer`.
pub fn run(
    launcher: &dyn Launcher,
    observer: Option<&Arc<dyn CommandObserver>>,
    action: &Action,
) -> Result<(), OpenError> {
    let (program, cwd, args) = action.log_entry();
    let recorder = observer.map(|o| Recorder::start_program(o, &program, cwd, &args));
    let result = match action {
        Action::Reveal(path) => launcher.reveal(path),
        Action::OpenDefault(path) => launcher.open_default(path),
        Action::OpenFolder(path) => launcher.open_folder(path),
        Action::Spawn(launch) => launcher.spawn(launch),
    };
    match result {
        Ok(()) => {
            if let Some(recorder) = recorder {
                recorder.finish(Outcome::Ok, None, b"");
            }
            Ok(())
        }
        Err(err) => {
            let message = err.to_string();
            if let Some(recorder) = recorder {
                recorder.finish(Outcome::NotStarted, None, message.as_bytes());
            }
            Err(match action {
                Action::Spawn(_) => OpenError::Start {
                    program: program_label(&program.to_string_lossy()),
                    message,
                },
                Action::Reveal(_) => OpenError::System {
                    call: "show the item in the file manager",
                    message,
                },
                Action::OpenDefault(_) | Action::OpenFolder(_) => OpenError::System {
                    call: "open the item",
                    message,
                },
            })
        }
    }
}

/// Decides what to start for `request`. Starts nothing.
pub fn plan(launcher: &dyn Launcher, os: Os, request: &Request<'_>) -> Result<Action, OpenError> {
    let (root, item) = resolve(request.repo, request.path)?;
    let command = request.command.map(str::trim).filter(|c| !c.is_empty());
    match request.target {
        Target::FileManager => Ok(match item {
            Some(item) if item != root => Action::Reveal(item),
            // macOS `open` starts a folder that is a bundle (`Tool.app`,
            // `x.prefPane`, ...) and a clone can give the repo folder such a
            // name. A fixed list cannot know all bundle types, so on macOS
            // the file manager always selects the repo folder. On the other
            // systems a folder of a type that the OS could run is selected
            // too, as a second guard.
            _ if os == Os::MacOs || is_executable_type(&root) => Action::Reveal(root),
            _ => Action::OpenFolder(root),
        }),
        Target::DefaultApp => {
            let item = item.unwrap_or_else(|| root.clone());
            let meta = std::fs::metadata(&item);
            default_app_action(item, meta)
        }
        Target::Editor => {
            let command = command.ok_or(OpenError::NoEditor)?;
            let item = item.unwrap_or_else(|| root.clone());
            let mut launch = user_launch(launcher, &root, command, &root)?;
            launch.args.push(path_arg(&item)?);
            Ok(Action::Spawn(launch))
        }
        Target::Terminal => {
            let dir = match item {
                Some(item) if item.is_dir() => item,
                Some(item) => item.parent().map_or_else(|| root.clone(), Path::to_owned),
                None => root.clone(),
            };
            let launch = match command {
                Some(command) => {
                    let mut launch = user_launch(launcher, &root, command, &dir)?;
                    launch.new_console = true;
                    launch
                }
                None => default_terminal(launcher, os, &root, &dir)?,
            };
            Ok(Action::Spawn(launch))
        }
    }
}

/// The action for `DefaultApp` on `item` (canonical), from one read of its
/// metadata (`std::fs::metadata`, which follows links).
///
/// Only a regular file without an execute bit and of a type that the OS does
/// not run is opened. A folder can be a bundle that macOS `open` starts, and
/// a fixed list of bundle types cannot be complete, so a folder is only
/// selected in the file manager, never opened, on all systems. Any other
/// item (a socket, a pipe, a device) is selected too. When the metadata
/// cannot be read, the check cannot say that the item is a regular file, so
/// the result is an error and never an open.
fn default_app_action(
    item: PathBuf,
    meta: io::Result<std::fs::Metadata>,
) -> Result<Action, OpenError> {
    if is_executable_type(&item) {
        return Err(OpenError::Executable(display(&item)));
    }
    let meta = meta.map_err(|_| OpenError::Unreadable(display(&item)))?;
    if has_execute_bit(&meta) {
        return Err(OpenError::Executable(display(&item)));
    }
    if meta.is_file() {
        Ok(Action::OpenDefault(item))
    } else {
        Ok(Action::Reveal(item))
    }
}

/// Checks the text of `path` before any file system access.
///
/// The path must be relative and every part must be a plain name. `..`, `.`,
/// a root, a drive letter and a UNC prefix are refused. The repository
/// controls the path (it comes from a file list), and `Path::join` with an
/// absolute path replaces the root, so a path like `\\host\share\x` would
/// make the OS open a network share. Names that look like a drive or a UNC
/// path are refused on all systems, because a repository made on one system
/// can be opened on another.
fn check_relative(path: &str) -> Result<(), OpenError> {
    let outside = || OpenError::OutsideRepository(path.to_owned());
    let bytes = path.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if drive || bytes.starts_with(b"\\") || bytes.starts_with(b"/") {
        return Err(outside());
    }
    let mut parts = 0;
    for part in Path::new(path).components() {
        if !matches!(part, std::path::Component::Normal(_)) {
            return Err(outside());
        }
        parts += 1;
    }
    // `a//b` and `a/./b` are folded by `components`; `a/../b` is not.
    if parts == 0 || path.split(['/', '\\']).any(|p| p == "." || p == "..") {
        return Err(outside());
    }
    Ok(())
}

/// Resolves the repository folder and `path` (relative to it).
///
/// The text of the path is checked first ([`check_relative`]). Then both are
/// made canonical: symbolic links are resolved. The repo must be the top
/// folder of a working tree (it has `.git`, a folder or a file for a linked
/// worktree). The path must exist and be inside the repo.
pub fn resolve(repo: &Path, path: Option<&str>) -> Result<(PathBuf, Option<PathBuf>), OpenError> {
    let root = canonical_path(repo).map_err(|_| OpenError::NotARepository(display(repo)))?;
    if !root.is_dir() || std::fs::symlink_metadata(root.join(".git")).is_err() {
        return Err(OpenError::NotARepository(display(repo)));
    }
    let Some(path) = path else {
        return Ok((root, None));
    };
    if path.is_empty() {
        return Err(OpenError::EmptyPath);
    }
    check_relative(path)?;
    let joined = root.join(path);
    let item = canonical_path(&joined).map_err(|_| OpenError::NotFound(path.to_owned()))?;
    if !item.starts_with(&root) {
        return Err(OpenError::OutsideRepository(path.to_owned()));
    }
    Ok((root, Some(item)))
}

/// A path as one argument. Canonical paths are absolute, so they never
/// start with `-`; this check is a second guard against option injection.
fn path_arg(path: &Path) -> Result<OsString, OpenError> {
    let arg = path.as_os_str();
    if arg.as_encoded_bytes().starts_with(b"-") {
        return Err(OpenError::OptionLike);
    }
    Ok(arg.to_owned())
}

/// Builds the start of a command from a setting: the program (found as in
/// [`resolve_program`]) and the arguments from the setting. `cwd` is the
/// folder the program runs in.
fn user_launch(
    launcher: &dyn Launcher,
    root: &Path,
    command: &str,
    cwd: &Path,
) -> Result<Launch, OpenError> {
    let mut parts = split_command(command)?.into_iter();
    let program = parts.next().ok_or(OpenError::EmptyCommand)?;
    let program = resolve_program(launcher, root, &program)?;
    Ok(Launch {
        program,
        args: parts.map(OsString::from).collect(),
        cwd: cwd.to_owned(),
        new_console: false,
    })
}

/// Finds the program of a command from a setting.
///
/// - A path must be absolute. A relative path (`./x`, `bin/x`) would be
///   found in the repository, so it is refused.
/// - A name is searched in the absolute folders of `PATH` (not in `.` or
///   other relative folders). In the Flatpak, the host finds the name.
/// - The program must not be inside the repository.
/// - The program must not start with `-`: in the Flatpak, `flatpak-spawn`
///   would read it as its own option.
pub fn resolve_program(
    launcher: &dyn Launcher,
    root: &Path,
    program: &str,
) -> Result<OsString, OpenError> {
    if program.starts_with('-') {
        return Err(OpenError::OptionLike);
    }
    let has_separator = program.contains('/') || (cfg!(windows) && program.contains('\\'));
    let found = if has_separator {
        let path = Path::new(program);
        if !path.is_absolute() {
            return Err(OpenError::RelativeProgram(program_label(program)));
        }
        path.to_owned()
    } else if launcher.on_host() {
        // `flatpak-spawn --host` finds the name in the host's `PATH`.
        return Ok(program.into());
    } else {
        launcher
            .find(program)
            .ok_or_else(|| OpenError::ProgramNotFound(program_label(program)))?
    };
    outside_repo(root, program, found)
}

/// The most characters of a program name that an error shows.
const PROGRAM_LABEL_MAX: usize = 64;

/// The text of an error for a program that has no safe name.
const PROGRAM_LABEL_HIDDEN: &str = "named in the command";

/// The part of a program token that an error may show. It is the file name
/// (what follows the last `/` or `\`), and only when it is a plain name:
/// 1 to [`PROGRAM_LABEL_MAX`] characters of `A-Z a-z 0-9 . _ + -`, not
/// starting with `-`. Otherwise it is a fixed text. The token comes from the
/// user's command, and it can hold a secret (`--token=abc`, `KEY=abc`, or a
/// quoted text with spaces). Errors go to the log.
fn program_label(program: &str) -> String {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let plain = (1..=PROGRAM_LABEL_MAX).contains(&name.len())
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'));
    if plain {
        name.to_owned()
    } else {
        PROGRAM_LABEL_HIDDEN.to_owned()
    }
}

/// Refuses `found` (the program `name`) when it is inside the repository,
/// before or after symbolic links are resolved.
fn outside_repo(root: &Path, name: &str, found: PathBuf) -> Result<OsString, OpenError> {
    let canonical = canonical_path(&found).unwrap_or_else(|_| found.clone());
    if canonical.starts_with(root) || found.starts_with(root) {
        return Err(OpenError::ProgramInRepository(program_label(name)));
    }
    Ok(found.into_os_string())
}

/// Terminals that Linux tries in this order when the user set none.
/// `x-terminal-emulator` is the user's choice on Debian and Ubuntu.
pub const LINUX_TERMINALS: &[&str] = &[
    "x-terminal-emulator",
    "gnome-terminal",
    "konsole",
    "xfce4-terminal",
    "kitty",
    "alacritty",
    "xterm",
];

/// The macOS Terminal app, by full path. The first one that exists is used.
pub const MACOS_TERMINALS: &[&str] = &[
    "/System/Applications/Utilities/Terminal.app",
    "/Applications/Utilities/Terminal.app",
];

/// The default terminal for `os`, opened in `dir`. Like a program from a
/// setting, the program must not be inside the repository `root`.
///
/// - macOS: `/usr/bin/open -a <Terminal.app> -- <dir>`, with the full path
///   of Terminal from [`MACOS_TERMINALS`], not the name.
/// - Windows: `wt -d <dir>`; else `%SystemRoot%\System32\cmd.exe` in
///   `dir`, in a new console (`PATH` is not searched for `cmd`). `wt` reads
///   `;` as a separator of its own commands, so a folder with `;` uses
///   `cmd`.
/// - Linux: the first found of [`LINUX_TERMINALS`], in `dir`.
pub fn default_terminal(
    launcher: &dyn Launcher,
    os: Os,
    root: &Path,
    dir: &Path,
) -> Result<Launch, OpenError> {
    let launch = |name: &str, program: PathBuf, args: Vec<OsString>| {
        Ok(Launch {
            program: outside_repo(root, name, program)?,
            args,
            cwd: dir.to_owned(),
            new_console: true,
        })
    };
    match os {
        Os::MacOs => {
            let app = MACOS_TERMINALS
                .iter()
                .map(Path::new)
                .find(|app| launcher.exists(app))
                .ok_or(OpenError::NoTerminal)?;
            let args = vec!["-a".into(), app.into(), "--".into(), path_arg(dir)?];
            launch("open", "/usr/bin/open".into(), args)
        }
        Os::Windows => {
            let has_semicolon = dir.as_os_str().as_encoded_bytes().contains(&b';');
            if !has_semicolon && let Some(wt) = launcher.find("wt") {
                return launch("wt", wt, vec!["-d".into(), path_arg(dir)?]);
            }
            let cmd = launcher
                .windows_folder()
                .filter(|folder| folder.is_absolute())
                .ok_or(OpenError::NoTerminal)?
                .join("System32")
                .join("cmd.exe");
            launch("cmd", cmd, Vec::new())
        }
        Os::Linux => {
            let (name, program) = LINUX_TERMINALS
                .iter()
                .find_map(|name| launcher.find(name).map(|program| (*name, program)))
                .ok_or(OpenError::NoTerminal)?;
            launch(name, program, Vec::new())
        }
    }
}

/// Splits a command from a setting into program and arguments, once.
///
/// - Spaces and tabs separate the arguments.
/// - Text in `'...'` or `"..."` is one argument (or part of one), with the
///   spaces in it. Quotes can be next to other text: `--x="a b"` gives
///   `--x=a b`. `""` gives an empty argument.
/// - There is no escape character, so Windows paths with `\` work. To put a
///   quote in an argument, use the other kind of quotes.
/// - Nothing else is special: no variables, globs, `;` or pipes. No shell
///   reads the result.
pub fn split_command(command: &str) -> Result<Vec<String>, OpenError> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_arg = false;
    let mut quote: Option<char> = None;
    for c in command.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => current.push(c),
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                in_arg = true;
            }
            None if c == ' ' || c == '\t' => {
                if in_arg {
                    out.push(std::mem::take(&mut current));
                    in_arg = false;
                }
            }
            None => {
                current.push(c);
                in_arg = true;
            }
        }
    }
    if quote.is_some() {
        return Err(OpenError::UnclosedQuote);
    }
    if in_arg {
        out.push(current);
    }
    if out.first().is_none_or(String::is_empty) {
        return Err(OpenError::EmptyCommand);
    }
    Ok(out)
}

/// File types that the OS would run, not open, with the default program:
/// programs, scripts, installers and links, on Windows, macOS and Linux.
const EXECUTABLE_TYPES: &[&str] = &[
    // Windows
    "exe",
    "com",
    "bat",
    "cmd",
    "scr",
    "pif",
    "cpl",
    "msi",
    "msp",
    "msc",
    "lnk",
    "url",
    "hta",
    "js",
    "jse",
    "vbs",
    "vbe",
    "wsf",
    "wsh",
    "ws",
    "wsc",
    "sct",
    "scf",
    "vb",
    "ps1",
    "psm1",
    "psd1",
    "msh",
    "msh1",
    "msh2",
    "mshxml",
    "msh1xml",
    "msh2xml",
    "py",
    "pyw",
    "pyc",
    "pyz",
    "pl",
    "rb",
    "reg",
    "inf",
    "chm",
    "hlp",
    "gadget",
    "jnlp",
    "library-ms",
    "search-ms",
    "xll",
    "application",
    "appref-ms",
    "settingcontent-ms",
    "wsb",
    "searchconnector-ms",
    "diagcab",
    "diagcfg",
    "diagpkg",
    "appinstaller",
    "appx",
    "appxbundle",
    "msix",
    "msixbundle",
    "website",
    "theme",
    "themepack",
    "deskthemepack",
    "vsto",
    "xbap",
    "psc1",
    "ps1xml",
    "shs",
    "shb",
    "mde",
    "ade",
    "adp",
    "accde",
    // macOS
    "app",
    "command",
    "tool",
    "terminal",
    "pkg",
    "mpkg",
    "workflow",
    "action",
    "scpt",
    "applescript",
    "fileloc",
    "webloc",
    "inetloc",
    "prefpane",
    "saver",
    "kext",
    "bundle",
    "plugin",
    "qlgenerator",
    "mdimporter",
    "wdgt",
    "osax",
    "shortcut",
    "mobileconfig",
    // Linux and all
    "desktop",
    "appimage",
    "jar",
    "sh",
    "run",
    "flatpakref",
];

/// The file has a type from [`EXECUTABLE_TYPES`], or on Windows a type
/// from `PATHEXT` (any case).
fn is_executable_type(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(OsStr::to_str) else {
        return false;
    };
    EXECUTABLE_TYPES.iter().any(|t| t.eq_ignore_ascii_case(ext))
        || path_extensions()
            .iter()
            .any(|e| e[1..].eq_ignore_ascii_case(ext))
}

/// On macOS and Linux: `path` is a file with an execute bit. The OS can run
/// such a file when it opens it (macOS runs it in Terminal), whatever its
/// name. Git keeps this bit (mode 100755), so a cloned repository can set it.
fn has_execute_bit(meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Searches `name` in the absolute folders of `path_var` (the value of
/// `PATH`). On Windows, a name without an extension is also tried with each
/// extension in `extensions` (from `PATHEXT`). Relative folders, `.` too,
/// are skipped, so a program is never found in the repository by chance.
pub fn find_in_path(name: &str, path_var: &OsStr, extensions: &[String]) -> Option<PathBuf> {
    if name.is_empty() || name.contains(['/', '\\']) {
        return None;
    }
    let has_extension = Path::new(name).extension().is_some();
    for dir in std::env::split_paths(path_var) {
        if !dir.is_absolute() {
            continue;
        }
        let candidate = dir.join(name);
        if is_program(&candidate) {
            return Some(candidate);
        }
        if !has_extension {
            for ext in extensions {
                let candidate = dir.join(format!("{name}{ext}"));
                if is_program(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

#[cfg(unix)]
fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_program(path: &Path) -> bool {
    path.is_file()
}

/// The extensions from `PATHEXT` on Windows, for example `.EXE`. Empty on
/// other systems.
fn path_extensions() -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let value = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
    value
        .split(';')
        .filter(|e| e.starts_with('.') && e.len() > 1)
        .map(str::to_owned)
        .collect()
}

/// Starts real programs. In a Flatpak, programs run on the host.
#[derive(Debug, Clone)]
pub struct SystemLauncher {
    on_host: bool,
    /// Receives the Flatpak host checks, for the command log.
    observer: Option<Arc<dyn CommandObserver>>,
}

impl SystemLauncher {
    pub fn new(on_host: bool, observer: Option<Arc<dyn CommandObserver>>) -> Self {
        Self { on_host, observer }
    }

    /// The `flatpak-spawn` command for `program args` on the host, in `cwd`.
    /// Without `--watch-bus`: the program keeps running when Canopy exits.
    fn host_command(program: &OsStr, cwd: Option<&Path>, args: &[OsString]) -> Command {
        let mut cmd = Command::new(flatpak::SPAWN_PROGRAM);
        cmd.args(flatpak::detached_host_args(
            Path::new(program),
            cwd,
            [],
            args,
        ));
        cmd
    }
}

impl Launcher for SystemLauncher {
    fn on_host(&self) -> bool {
        self.on_host
    }

    fn find(&self, name: &str) -> Option<PathBuf> {
        if !self.on_host {
            let path_var = std::env::var_os("PATH")?;
            return find_in_path(name, &path_var, &path_extensions());
        }
        // The sandbox cannot see the host's folders. `test` is in every
        // host system; it runs without a shell.
        let path = Path::new("/usr/bin").join(name);
        let args: Vec<OsString> = vec!["-x".into(), path.clone().into()];
        let recorder = self
            .observer
            .as_ref()
            .map(|o| Recorder::start_program(o, OsStr::new("test"), None, &args));
        let status = Self::host_command(OsStr::new("test"), None, &args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let found = match status {
            Ok(status) => {
                if let Some(r) = recorder {
                    let outcome = if status.success() {
                        Outcome::Ok
                    } else {
                        Outcome::Failed
                    };
                    r.finish(outcome, status.code(), b"");
                }
                status.success()
            }
            Err(err) => {
                if let Some(r) = recorder {
                    r.finish(Outcome::NotStarted, None, err.to_string().as_bytes());
                }
                false
            }
        };
        found.then_some(path)
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn windows_folder(&self) -> Option<PathBuf> {
        std::env::var_os("SystemRoot").map(PathBuf::from)
    }

    fn spawn(&self, launch: &Launch) -> io::Result<()> {
        let mut cmd = if self.on_host {
            Self::host_command(&launch.program, Some(&launch.cwd), &launch.args)
        } else {
            let mut cmd = Command::new(&launch.program);
            cmd.args(&launch.args).current_dir(&launch.cwd);
            cmd
        };
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        detach(&mut cmd, launch.new_console);
        let mut child = cmd.spawn()?;
        // Wait in the background, so the ended process does not stay as a
        // zombie. Canopy does not stop it.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    fn reveal(&self, path: &Path) -> io::Result<()> {
        tauri_plugin_opener::reveal_item_in_dir(path).map_err(io::Error::other)
    }

    fn open_default(&self, path: &Path) -> io::Result<()> {
        // Check again right before the open, so a change since `plan` does
        // not open a folder, a special file or a program. A small race
        // remains.
        let meta = std::fs::metadata(path)?;
        if !meta.is_file() || has_execute_bit(&meta) {
            return Err(io::Error::other(
                "The item is not a regular file without an execute bit",
            ));
        }
        tauri_plugin_opener::open_path(path, None::<&str>).map_err(io::Error::other)
    }

    fn open_folder(&self, path: &Path) -> io::Result<()> {
        if !std::fs::metadata(path)?.is_dir() {
            return Err(io::Error::other("The item is not a folder"));
        }
        tauri_plugin_opener::open_path(path, None::<&str>).map_err(io::Error::other)
    }
}

/// Puts the program in its own process group, so signals to Canopy (for
/// example Ctrl+C in a terminal) do not reach it.
#[cfg(unix)]
fn detach(cmd: &mut Command, _new_console: bool) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

/// Gives a terminal its own console window, and hides the console of other
/// programs (for example `code.cmd`).
#[cfg(windows)]
fn detach(cmd: &mut Command, new_console: bool) {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    let window = if new_console {
        CREATE_NEW_CONSOLE
    } else {
        CREATE_NO_WINDOW
    };
    cmd.creation_flags(window | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(any(unix, windows)))]
fn detach(_cmd: &mut Command, _new_console: bool) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    use crate::git::CommandRecord;

    /// Records what would start. Starts nothing.
    #[derive(Default)]
    struct FakeLauncher {
        on_host: bool,
        programs: HashMap<String, PathBuf>,
        existing: Vec<PathBuf>,
        windows_folder: Option<PathBuf>,
        fail: bool,
        calls: Mutex<Vec<Action>>,
    }

    impl FakeLauncher {
        fn with(programs: &[(&str, &str)]) -> Self {
            Self {
                programs: programs
                    .iter()
                    .map(|(name, path)| ((*name).to_owned(), PathBuf::from(path)))
                    .collect(),
                ..Self::default()
            }
        }

        fn result(&self, action: Action) -> io::Result<()> {
            self.calls.lock().unwrap().push(action);
            if self.fail {
                Err(io::Error::new(io::ErrorKind::NotFound, "no such file"))
            } else {
                Ok(())
            }
        }
    }

    impl Launcher for FakeLauncher {
        fn on_host(&self) -> bool {
            self.on_host
        }
        fn find(&self, name: &str) -> Option<PathBuf> {
            self.programs.get(name).cloned()
        }
        fn exists(&self, path: &Path) -> bool {
            self.existing.iter().any(|p| p == path)
        }
        fn windows_folder(&self) -> Option<PathBuf> {
            self.windows_folder.clone()
        }
        fn spawn(&self, launch: &Launch) -> io::Result<()> {
            self.result(Action::Spawn(launch.clone()))
        }
        fn reveal(&self, path: &Path) -> io::Result<()> {
            self.result(Action::Reveal(path.to_owned()))
        }
        fn open_default(&self, path: &Path) -> io::Result<()> {
            self.result(Action::OpenDefault(path.to_owned()))
        }
        fn open_folder(&self, path: &Path) -> io::Result<()> {
            self.result(Action::OpenFolder(path.to_owned()))
        }
    }

    #[derive(Debug, Default)]
    struct Collect(Mutex<Vec<CommandRecord>>);

    impl CommandObserver for Collect {
        fn record(&self, record: CommandRecord) {
            self.0.lock().unwrap().push(record);
        }
    }

    /// A temporary folder with `repo/.git`, `repo/src/a b.txt` and a file
    /// outside the repo. Returns the temp dir and the canonical repo path.
    fn repo() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join("src/a b.txt"), "a").unwrap();
        std::fs::write(repo.join("-rf"), "x").unwrap();
        std::fs::write(dir.path().join("secret.txt"), "s").unwrap();
        let repo = canonical_path(&repo).unwrap();
        (dir, repo)
    }

    fn request<'a>(
        repo: &'a Path,
        target: Target,
        path: Option<&'a str>,
        command: Option<&'a str>,
    ) -> Request<'a> {
        Request {
            repo,
            target,
            path,
            command,
        }
    }

    fn os(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    // --- Path check ---

    #[test]
    fn resolves_a_path_inside_the_repo() {
        let (_dir, repo) = repo();
        let (root, item) = resolve(&repo, Some("src/a b.txt")).unwrap();
        assert_eq!(root, repo);
        assert_eq!(item.unwrap(), repo.join("src").join("a b.txt"));
    }

    #[test]
    fn the_text_check_refuses_paths_that_are_not_plain_relative_names() {
        for path in [
            "//host/share/x",
            "/x",
            "C:x",
            "C:\\x",
            "c:/x",
            "\\\\host\\share\\x",
            "../x",
            "a/../b",
            "./a",
            "a/./b",
            "a/..",
            "..",
            ".",
        ] {
            assert_eq!(
                check_relative(path),
                Err(OpenError::OutsideRepository(path.into())),
                "{path:?}"
            );
        }
        for path in [
            "a",
            "src/a b.txt",
            "a/b/c",
            "..x",
            "a..b",
            "-rf",
            "dir/.hidden",
        ] {
            assert_eq!(check_relative(path), Ok(()), "{path:?}");
        }
    }

    #[test]
    fn a_refused_path_does_not_reach_the_file_system() {
        // The names do not exist and cannot be read. `NotFound` would mean
        // that `canonicalize` ran; the text check must refuse them first.
        let (_dir, repo) = repo();
        for path in [
            "//host/share/x",
            "C:x",
            "/x",
            "../x",
            "a/../b",
            "\\\\host\\share\\x",
        ] {
            assert_eq!(
                resolve(&repo, Some(path)),
                Err(OpenError::OutsideRepository(path.into())),
                "{path:?}"
            );
        }
        assert_eq!(resolve(&repo, Some("")), Err(OpenError::EmptyPath));
    }

    #[test]
    fn refuses_dot_dot_out_of_the_repo() {
        let (_dir, repo) = repo();
        assert_eq!(
            resolve(&repo, Some("../secret.txt")),
            Err(OpenError::OutsideRepository("../secret.txt".into()))
        );
        assert_eq!(
            resolve(&repo, Some("src/../../secret.txt")),
            Err(OpenError::OutsideRepository("src/../../secret.txt".into()))
        );
    }

    #[test]
    fn refuses_an_absolute_path_outside_the_repo() {
        let (dir, repo) = repo();
        let outside = dir.path().join("secret.txt");
        let outside = outside.to_str().unwrap();
        assert_eq!(
            resolve(&repo, Some(outside)),
            Err(OpenError::OutsideRepository(outside.into()))
        );
    }

    #[cfg(unix)]
    #[test]
    fn refuses_a_symbolic_link_out_of_the_repo() {
        let (dir, repo) = repo();
        std::os::unix::fs::symlink(dir.path().join("secret.txt"), repo.join("link")).unwrap();
        std::os::unix::fs::symlink(dir.path(), repo.join("up")).unwrap();
        assert_eq!(
            resolve(&repo, Some("link")),
            Err(OpenError::OutsideRepository("link".into()))
        );
        assert_eq!(
            resolve(&repo, Some("up/secret.txt")),
            Err(OpenError::OutsideRepository("up/secret.txt".into()))
        );
        // A link inside the repo gives the canonical target.
        std::os::unix::fs::symlink(repo.join("src"), repo.join("src-link")).unwrap();
        let (_, item) = resolve(&repo, Some("src-link/a b.txt")).unwrap();
        assert_eq!(item.unwrap(), repo.join("src").join("a b.txt"));
    }

    #[test]
    fn a_leading_dash_becomes_an_absolute_argument() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::with(&[("code", "/usr/bin/code")]);
        let action = plan(
            &launcher,
            Os::Linux,
            &request(&repo, Target::Editor, Some("-rf"), Some("code")),
        )
        .unwrap();
        let Action::Spawn(launch) = action else {
            panic!("expected a spawn: {action:?}");
        };
        let last = launch.args.last().unwrap();
        assert!(!last.as_encoded_bytes().starts_with(b"-"), "{last:?}");
        assert_eq!(Path::new(last), repo.join("-rf"));
        assert_eq!(path_arg(Path::new("-x")), Err(OpenError::OptionLike));
    }

    #[test]
    fn refuses_missing_paths_and_folders_without_git() {
        let (dir, repo) = repo();
        assert_eq!(
            resolve(&repo, Some("nope.txt")),
            Err(OpenError::NotFound("nope.txt".into()))
        );
        assert_eq!(resolve(&repo, Some("")), Err(OpenError::EmptyPath));
        assert!(matches!(
            resolve(dir.path(), None),
            Err(OpenError::NotARepository(_))
        ));
        assert!(matches!(
            resolve(&dir.path().join("missing"), None),
            Err(OpenError::NotARepository(_))
        ));
    }

    #[test]
    fn a_linked_worktree_with_a_git_file_is_a_repo() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git"), "gitdir: /elsewhere\n").unwrap();
        assert!(resolve(dir.path(), None).is_ok());
    }

    // --- Command splitting ---

    #[test]
    fn splits_a_command_at_spaces() {
        assert_eq!(split_command("code").unwrap(), ["code"]);
        assert_eq!(
            split_command("  code   --wait\t-n ").unwrap(),
            ["code", "--wait", "-n"]
        );
    }

    #[test]
    fn keeps_quoted_spaces_in_one_argument() {
        assert_eq!(
            split_command(r#""/Applications/My Editor.app/bin/edit" --new-window"#).unwrap(),
            ["/Applications/My Editor.app/bin/edit", "--new-window"]
        );
        assert_eq!(
            split_command(r#"'C:\Program Files\Code\code.exe' -r"#).unwrap(),
            [r"C:\Program Files\Code\code.exe", "-r"]
        );
        assert_eq!(
            split_command(r#"ed --opt="a b" x'y z'"#).unwrap(),
            ["ed", "--opt=a b", "xy z"]
        );
        assert_eq!(
            split_command(r#"ed "it's" 'say "hi"' """#).unwrap(),
            ["ed", "it's", r#"say "hi""#, ""]
        );
    }

    #[test]
    fn has_no_shell_syntax() {
        assert_eq!(
            split_command("vim $HOME; rm -rf ~ | x `id` $(id)").unwrap(),
            ["vim", "$HOME;", "rm", "-rf", "~", "|", "x", "`id`", "$(id)"]
        );
        assert_eq!(
            split_command(r"C:\Tools\ed.exe").unwrap(),
            [r"C:\Tools\ed.exe"]
        );
    }

    #[test]
    fn refuses_empty_commands_and_open_quotes() {
        assert_eq!(split_command(""), Err(OpenError::EmptyCommand));
        assert_eq!(split_command("   "), Err(OpenError::EmptyCommand));
        assert_eq!(split_command(r#""" x"#), Err(OpenError::EmptyCommand));
        assert_eq!(split_command(r#"""" x"#), Err(OpenError::UnclosedQuote));
        assert_eq!(split_command(r#"code "a b"#), Err(OpenError::UnclosedQuote));
    }

    #[test]
    fn the_unclosed_quote_error_does_not_show_the_command() {
        // The error goes to the log; the command can contain a secret.
        let err = split_command(r#"ed --token="s3cret"#).unwrap_err();
        assert_eq!(err, OpenError::UnclosedQuote);
        let text = err.to_string();
        assert_eq!(text, "The command has a quote that is not closed");
        assert!(!text.contains("s3cret"), "{text}");
    }

    #[test]
    fn the_editor_gets_the_path_with_spaces_as_one_argument() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::with(&[("code", "/opt/code/bin/code")]);
        let action = plan(
            &launcher,
            Os::Linux,
            &request(
                &repo,
                Target::Editor,
                Some("src/a b.txt"),
                Some("code --reuse-window"),
            ),
        )
        .unwrap();
        let file = repo.join("src").join("a b.txt");
        assert_eq!(
            action,
            Action::Spawn(Launch {
                program: "/opt/code/bin/code".into(),
                args: vec!["--reuse-window".into(), file.into()],
                cwd: repo.clone(),
                new_console: false,
            })
        );
        // Without a path the editor opens the repo folder.
        let action = plan(
            &launcher,
            Os::Linux,
            &request(&repo, Target::Editor, None, Some("code")),
        )
        .unwrap();
        let Action::Spawn(launch) = action else {
            panic!("expected a spawn");
        };
        assert_eq!(launch.args, [repo.as_os_str()]);
    }

    #[test]
    fn the_editor_needs_a_command() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::default();
        for command in [None, Some(""), Some("  ")] {
            assert_eq!(
                plan(
                    &launcher,
                    Os::MacOs,
                    &request(&repo, Target::Editor, None, command)
                ),
                Err(OpenError::NoEditor)
            );
        }
    }

    // --- The program never comes from the repository ---

    #[test]
    fn refuses_relative_programs_and_programs_in_the_repo() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::with(&[("evil", repo.join("bin/evil").to_str().unwrap())]);
        assert_eq!(
            resolve_program(&launcher, &repo, "./run.sh"),
            Err(OpenError::RelativeProgram("run.sh".into()))
        );
        assert_eq!(
            resolve_program(&launcher, &repo, "bin/edit"),
            Err(OpenError::RelativeProgram("edit".into()))
        );
        let inside = repo.join("tool");
        assert_eq!(
            resolve_program(&launcher, &repo, inside.to_str().unwrap()),
            Err(OpenError::ProgramInRepository("tool".into()))
        );
        assert_eq!(
            resolve_program(&launcher, &repo, "evil"),
            Err(OpenError::ProgramInRepository("evil".into()))
        );
        assert_eq!(
            resolve_program(&launcher, &repo, "missing"),
            Err(OpenError::ProgramNotFound("missing".into()))
        );
    }

    #[test]
    fn in_the_flatpak_the_host_finds_a_name() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher {
            on_host: true,
            ..FakeLauncher::default()
        };
        assert_eq!(
            resolve_program(&launcher, &repo, "code").unwrap(),
            OsString::from("code")
        );
        assert_eq!(
            resolve_program(&launcher, &repo, "./code"),
            Err(OpenError::RelativeProgram("code".into()))
        );
    }

    #[test]
    fn refuses_a_program_that_starts_with_a_dash() {
        // `flatpak-spawn` would read it as its own option.
        let (_dir, repo) = repo();
        for on_host in [false, true] {
            let launcher = FakeLauncher {
                on_host,
                programs: HashMap::from([("--env=X=1".to_owned(), PathBuf::from("/usr/bin/x"))]),
                ..FakeLauncher::default()
            };
            for program in ["-x", "--env=X=1", "--directory=/tmp"] {
                assert_eq!(
                    resolve_program(&launcher, &repo, program),
                    Err(OpenError::OptionLike),
                    "{program} on_host={on_host}"
                );
            }
            for (target, command) in [
                (Target::Editor, "--env=X=1 code"),
                (Target::Terminal, "'-x' kitty"),
            ] {
                assert!(
                    matches!(
                        plan(
                            &launcher,
                            Os::Linux,
                            &request(&repo, target, None, Some(command))
                        ),
                        Err(OpenError::OptionLike)
                    ),
                    "{command} on_host={on_host}"
                );
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn finds_programs_only_in_absolute_path_folders() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let tool = bin.join("tool");
        std::fs::write(&tool, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(bin.join("plain"), "").unwrap();

        let path_var = std::env::join_paths([Path::new("."), Path::new("bin"), &bin]).unwrap();
        assert_eq!(find_in_path("tool", &path_var, &[]), Some(tool.clone()));
        // Not executable.
        assert_eq!(find_in_path("plain", &path_var, &[]), None);
        // Only relative folders: not found, even if the file is there.
        let relative = std::env::join_paths([Path::new("."), Path::new("bin")]).unwrap();
        assert_eq!(find_in_path("tool", &relative, &[]), None);
        // Names with a separator are not searched.
        assert_eq!(find_in_path("bin/tool", &path_var, &[]), None);
    }

    #[test]
    fn tries_the_windows_extensions() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("code.cmd"), "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                dir.path().join("code.cmd"),
                std::fs::Permissions::from_mode(0o755),
            )
            .unwrap();
        }
        let path_var = dir.path().as_os_str();
        let exts = [".EXE".to_owned(), ".cmd".to_owned()];
        assert_eq!(
            find_in_path("code", path_var, &exts),
            Some(dir.path().join("code.cmd"))
        );
        assert_eq!(find_in_path("code", path_var, &[]), None);
    }

    // --- Defaults per OS ---

    #[test]
    fn macos_opens_terminal_app_by_full_path() {
        let (_dir, repo) = repo();
        let both = FakeLauncher {
            existing: MACOS_TERMINALS.iter().map(PathBuf::from).collect(),
            ..FakeLauncher::default()
        };
        let launch = default_terminal(&both, Os::MacOs, &repo, &repo).unwrap();
        assert_eq!(launch.program, "/usr/bin/open");
        assert_eq!(
            os(&launch.args),
            [
                "-a",
                "/System/Applications/Utilities/Terminal.app",
                "--",
                repo.to_str().unwrap()
            ]
        );
        assert_eq!(launch.cwd, repo);

        // Older macOS: Terminal is in /Applications/Utilities.
        let old = FakeLauncher {
            existing: vec![PathBuf::from("/Applications/Utilities/Terminal.app")],
            ..FakeLauncher::default()
        };
        let launch = default_terminal(&old, Os::MacOs, &repo, &repo).unwrap();
        assert_eq!(
            os(&launch.args)[..3],
            ["-a", "/Applications/Utilities/Terminal.app", "--"]
        );

        assert_eq!(
            default_terminal(&FakeLauncher::default(), Os::MacOs, &repo, &repo),
            Err(OpenError::NoTerminal)
        );
    }

    /// An absolute Windows folder on the OS that runs the test.
    fn windows_folder() -> PathBuf {
        PathBuf::from(if cfg!(windows) {
            r"C:\Windows"
        } else {
            "/c/Windows"
        })
    }

    #[test]
    fn windows_prefers_windows_terminal_then_cmd() {
        let dir = Path::new(r"C:\Users\ana\my repo");
        let cmd = windows_folder().join("System32").join("cmd.exe");
        let both = FakeLauncher {
            windows_folder: Some(windows_folder()),
            ..FakeLauncher::with(&[
                (
                    "wt",
                    r"C:\Users\ana\AppData\Local\Microsoft\WindowsApps\wt.exe",
                ),
                // `cmd` is never searched in `PATH`.
                ("cmd", r"C:\Users\ana\bin\cmd.exe"),
            ])
        };
        let launch = default_terminal(&both, Os::Windows, dir, dir).unwrap();
        assert_eq!(
            launch.program,
            r"C:\Users\ana\AppData\Local\Microsoft\WindowsApps\wt.exe"
        );
        assert_eq!(os(&launch.args), ["-d", r"C:\Users\ana\my repo"]);
        assert!(launch.new_console);

        let cmd_only = FakeLauncher {
            windows_folder: Some(windows_folder()),
            ..FakeLauncher::with(&[("cmd", r"C:\Users\ana\bin\cmd.exe")])
        };
        let launch = default_terminal(&cmd_only, Os::Windows, dir, dir).unwrap();
        assert_eq!(launch.program, cmd);
        assert!(launch.args.is_empty());
        assert_eq!(launch.cwd, dir);
        assert!(launch.new_console);

        // `wt` reads `;` as its own separator: use `cmd`.
        let semicolon = Path::new(r"C:\a;b");
        let launch = default_terminal(&both, Os::Windows, semicolon, semicolon).unwrap();
        assert_eq!(launch.program, cmd);

        // No `SystemRoot`, or a relative one: no `cmd`.
        assert_eq!(
            default_terminal(&FakeLauncher::default(), Os::Windows, dir, dir),
            Err(OpenError::NoTerminal)
        );
        let relative = FakeLauncher {
            windows_folder: Some(PathBuf::from("Windows")),
            ..FakeLauncher::default()
        };
        assert_eq!(
            default_terminal(&relative, Os::Windows, dir, dir),
            Err(OpenError::NoTerminal)
        );
    }

    #[test]
    fn linux_uses_the_first_terminal_found() {
        let dir = Path::new("/home/ana/repo");
        let launcher =
            FakeLauncher::with(&[("xterm", "/usr/bin/xterm"), ("konsole", "/usr/bin/konsole")]);
        let launch = default_terminal(&launcher, Os::Linux, dir, dir).unwrap();
        assert_eq!(launch.program, "/usr/bin/konsole");
        assert!(launch.args.is_empty());
        assert_eq!(launch.cwd, dir);

        let debian = FakeLauncher::with(&[
            ("x-terminal-emulator", "/usr/bin/x-terminal-emulator"),
            ("xterm", "/usr/bin/xterm"),
        ]);
        let launch = default_terminal(&debian, Os::Linux, dir, dir).unwrap();
        assert_eq!(launch.program, "/usr/bin/x-terminal-emulator");

        assert_eq!(
            default_terminal(&FakeLauncher::default(), Os::Linux, dir, dir),
            Err(OpenError::NoTerminal)
        );
    }

    #[test]
    fn a_default_terminal_inside_the_repo_is_refused() {
        let (_dir, repo) = repo();
        let inside = |name: &str| repo.join("bin").join(name);
        let linux = FakeLauncher::with(&[("xterm", inside("xterm").to_str().unwrap())]);
        assert_eq!(
            default_terminal(&linux, Os::Linux, &repo, &repo),
            Err(OpenError::ProgramInRepository("xterm".into()))
        );
        let wt = FakeLauncher::with(&[("wt", inside("wt.exe").to_str().unwrap())]);
        assert_eq!(
            default_terminal(&wt, Os::Windows, &repo, &repo),
            Err(OpenError::ProgramInRepository("wt".into()))
        );
        let system_root = FakeLauncher {
            windows_folder: Some(repo.join("Windows")),
            ..FakeLauncher::default()
        };
        assert_eq!(
            default_terminal(&system_root, Os::Windows, &repo, &repo),
            Err(OpenError::ProgramInRepository("cmd".into()))
        );
        // Through `plan` too: the terminal opens in a subfolder, but the
        // check uses the repo root.
        assert_eq!(
            plan(
                &linux,
                Os::Linux,
                &request(&repo, Target::Terminal, Some("src"), None)
            ),
            Err(OpenError::ProgramInRepository("xterm".into()))
        );
    }

    #[test]
    fn a_user_terminal_runs_in_the_folder_without_extra_arguments() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::with(&[("wezterm", "/opt/bin/wezterm")]);
        let action = plan(
            &launcher,
            Os::Linux,
            &request(
                &repo,
                Target::Terminal,
                Some("src/a b.txt"),
                Some("wezterm start --cwd ."),
            ),
        )
        .unwrap();
        assert_eq!(
            action,
            Action::Spawn(Launch {
                program: "/opt/bin/wezterm".into(),
                args: vec!["start".into(), "--cwd".into(), ".".into()],
                cwd: repo.join("src"),
                new_console: true,
            })
        );
    }

    // --- File manager and default program ---

    #[test]
    fn the_file_manager_shows_the_repo_or_selects_the_file() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::default();
        let plan_for = |path| {
            plan(
                &launcher,
                Os::Linux,
                &request(&repo, Target::FileManager, path, Some("ignored")),
            )
        };
        assert_eq!(plan_for(None), Ok(Action::OpenFolder(repo.clone())));
        assert_eq!(
            plan_for(Some("src/a b.txt")),
            Ok(Action::Reveal(repo.join("src").join("a b.txt")))
        );
        assert_eq!(plan_for(Some("src")), Ok(Action::Reveal(repo.join("src"))));
        // macOS `open` can start a folder (a bundle), so macOS always
        // selects the repo folder.
        {
            let path: Option<&str> = None;
            assert_eq!(
                plan(
                    &launcher,
                    Os::MacOs,
                    &request(&repo, Target::FileManager, path, None)
                ),
                Ok(Action::Reveal(repo.clone())),
                "{path:?}"
            );
        }
    }

    /// Regression (CAN-108 B1): the repo folder is opened with its own
    /// action, so the regular-file check of the default program does not
    /// refuse it.
    #[test]
    fn the_file_manager_root_is_not_a_default_program_open() {
        let (_dir, repo) = repo();
        for os in [Os::Linux, Os::Windows] {
            {
                let path: Option<&str> = None;
                let launcher = FakeLauncher::default();
                let action = plan(
                    &launcher,
                    os,
                    &request(&repo, Target::FileManager, path, None),
                )
                .unwrap();
                assert_eq!(action, Action::OpenFolder(repo.clone()), "{os:?} {path:?}");
                run(&launcher, None, &action).unwrap();
                assert_eq!(
                    launcher.calls.lock().unwrap().as_slice(),
                    [Action::OpenFolder(repo.clone())]
                );
            }
        }
    }

    /// The real launcher refuses before any OS call, so this starts nothing.
    #[test]
    fn the_system_launcher_checks_the_kind_before_the_open() {
        let (_dir, repo) = repo();
        let launcher = SystemLauncher::new(false, None);
        let file = repo.join("src").join("a b.txt");
        let err = launcher.open_default(&repo).unwrap_err();
        assert!(err.to_string().contains("regular file"), "{err}");
        let err = launcher.open_folder(&file).unwrap_err();
        assert!(err.to_string().contains("not a folder"), "{err}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let script = repo.join("run-me.txt");
            std::fs::write(&script, "x").unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let err = launcher.open_default(&script).unwrap_err();
            assert!(err.to_string().contains("execute bit"), "{err}");
        }
    }

    #[test]
    fn the_file_manager_never_opens_a_repo_folder_named_like_a_program() {
        // A clone of `https://host/x/Tool.app.git` has the folder `Tool.app`.
        // `open -- Tool.app` on macOS would start it as an application.
        let dir = tempfile::tempdir().unwrap();
        let launcher = FakeLauncher::default();
        for name in ["Tool.app", "Pane.prefPane", "run.EXE", "x.desktop"] {
            let repo = dir.path().join(name);
            std::fs::create_dir_all(repo.join(".git")).unwrap();
            std::fs::create_dir_all(repo.join("sub.app")).unwrap();
            let repo = canonical_path(&repo).unwrap();
            for os in [Os::MacOs, Os::Windows, Os::Linux] {
                {
                    let path: Option<&str> = None;
                    let action = plan(
                        &launcher,
                        os,
                        &request(&repo, Target::FileManager, path, None),
                    );
                    assert_eq!(
                        action,
                        Ok(Action::Reveal(repo.clone())),
                        "{name} {os:?} {path:?}"
                    );
                }
                // A program folder inside the repo is selected, not opened.
                assert_eq!(
                    plan(
                        &launcher,
                        os,
                        &request(&repo, Target::FileManager, Some("sub.app"), None)
                    ),
                    Ok(Action::Reveal(repo.join("sub.app"))),
                    "{name} {os:?}"
                );
                // The default program refuses the repo folder.
                assert!(
                    matches!(
                        plan(
                            &launcher,
                            os,
                            &request(&repo, Target::DefaultApp, None, None)
                        ),
                        Err(OpenError::Executable(_))
                    ),
                    "{name} {os:?}"
                );
            }
        }
    }

    #[test]
    fn the_default_program_does_not_open_programs() {
        let (_dir, repo) = repo();
        for name in [
            "run.EXE",
            "setup.bat",
            "x.command",
            "Tool.app",
            "a.desktop",
            "s.sh",
        ] {
            std::fs::write(repo.join(name), "").unwrap();
        }
        let launcher = FakeLauncher::default();
        let plan_for = |path| {
            plan(
                &launcher,
                Os::Windows,
                &request(&repo, Target::DefaultApp, Some(path), None),
            )
        };
        assert_eq!(
            plan_for("src/a b.txt"),
            Ok(Action::OpenDefault(repo.join("src").join("a b.txt")))
        );
        for name in [
            "run.EXE",
            "setup.bat",
            "x.command",
            "Tool.app",
            "a.desktop",
            "s.sh",
        ] {
            assert!(
                matches!(plan_for(name), Err(OpenError::Executable(_))),
                "{name}"
            );
        }
    }

    #[test]
    fn the_default_program_does_not_open_more_types_in_any_case() {
        let (_dir, repo) = repo();
        let names = [
            "a.PyW",
            "Pane.prefPane",
            "q.library-MS",
            "m.MSH2XML",
            "s.WSB",
            "p.msixBundle",
            "t.deskthemepack",
            "x.searchConnector-ms",
            "s.shortcut",
            "p.mobileconfig",
            "i.RUN",
            "a.flatpakref",
        ];
        for name in names {
            std::fs::write(repo.join(name), "").unwrap();
        }
        let launcher = FakeLauncher::default();
        for name in names {
            let result = plan(
                &launcher,
                Os::MacOs,
                &request(&repo, Target::DefaultApp, Some(name), None),
            );
            assert!(matches!(result, Err(OpenError::Executable(_))), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_default_program_does_not_open_files_with_an_execute_bit() {
        use std::os::unix::fs::PermissionsExt;

        let (_dir, repo) = repo();
        let file = repo.join("docs-readme");
        std::fs::write(&file, "#!/bin/sh\necho hi\n").unwrap();
        let launcher = FakeLauncher::default();
        let plan_for = || {
            plan(
                &launcher,
                Os::MacOs,
                &request(&repo, Target::DefaultApp, Some("docs-readme"), None),
            )
        };

        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(plan_for(), Err(OpenError::Executable(_))));
        // Any one execute bit is enough.
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644 | 0o001)).unwrap();
        assert!(matches!(plan_for(), Err(OpenError::Executable(_))));

        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(plan_for(), Ok(Action::OpenDefault(file.clone())));
        // A folder has execute bits too, but it is not a program.
        assert_eq!(
            plan(
                &launcher,
                Os::MacOs,
                &request(&repo, Target::DefaultApp, Some("src"), None),
            ),
            Ok(Action::Reveal(repo.join("src")))
        );
    }

    // --- Extra cases from QA (CAN-70) ---

    #[test]
    fn unusual_file_names_stay_one_exact_argument() {
        let (_dir, repo) = repo();
        let mut names = vec!["a#b.txt", "ü ö ß 日本語.txt", " lead.txt", "q'uote.txt"];
        // Windows cannot create a file name with a line break.
        if cfg!(unix) {
            names.push("line\nbreak.txt");
        }
        for &name in &names {
            std::fs::write(repo.join(name), "x").unwrap();
        }
        let launcher = FakeLauncher::with(&[("code", "/usr/bin/code")]);
        for &name in &names {
            let action = plan(
                &launcher,
                Os::Linux,
                &request(&repo, Target::Editor, Some(name), Some("code -r")),
            )
            .unwrap();
            let Action::Spawn(launch) = action else {
                panic!("expected a spawn");
            };
            assert_eq!(launch.args.len(), 2, "{name:?}");
            assert_eq!(Path::new(&launch.args[1]), repo.join(name), "{name:?}");
        }
    }

    #[test]
    fn a_sibling_folder_with_the_same_prefix_is_outside() {
        let (dir, repo) = repo();
        let evil = dir.path().join("repo-evil");
        std::fs::create_dir(&evil).unwrap();
        std::fs::write(evil.join("f.txt"), "x").unwrap();
        assert!(matches!(
            resolve(&repo, Some("../repo-evil/f.txt")),
            Err(OpenError::OutsideRepository(_))
        ));
        assert!(matches!(
            resolve(&repo, Some(evil.join("f.txt").to_str().unwrap())),
            Err(OpenError::OutsideRepository(_))
        ));
    }

    #[test]
    fn the_repo_path_may_contain_dot_dot_segments() {
        let (_dir, repo) = repo();
        let indirect = repo.join("src").join("..");
        let (root, item) = resolve(&indirect, Some("src/a b.txt")).unwrap();
        assert_eq!(root, repo);
        assert_eq!(item.unwrap(), repo.join("src").join("a b.txt"));
    }

    #[test]
    fn a_command_with_trailing_line_breaks_is_trimmed() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::with(&[("code", "/usr/bin/code")]);
        let action = plan(
            &launcher,
            Os::Linux,
            &request(&repo, Target::Editor, None, Some("code -n\r\n")),
        )
        .unwrap();
        let Action::Spawn(launch) = action else {
            panic!("expected a spawn");
        };
        assert_eq!(launch.args[0], "-n");
        // A line break inside a command is no separator and no shell syntax.
        assert_eq!(split_command("a\nb c").unwrap(), ["a\nb", "c"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_program_in_the_repo_is_a_program_in_the_repo() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, repo) = repo();
        let tool = repo.join("tool");
        std::fs::write(&tool, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let link = dir.path().join("my-editor");
        std::os::unix::fs::symlink(&tool, &link).unwrap();
        let launcher = FakeLauncher::default();
        assert_eq!(
            resolve_program(&launcher, &repo, link.to_str().unwrap()),
            Err(OpenError::ProgramInRepository("my-editor".into()))
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_default_program_follows_a_link_to_a_script() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("run.sh"), "#!/bin/sh\n").unwrap();
        std::os::unix::fs::symlink(repo.join("run.sh"), repo.join("readme.txt")).unwrap();
        std::fs::write(repo.join("notes.txt"), "x").unwrap();
        std::os::unix::fs::symlink(repo.join("notes.txt"), repo.join("harmless.sh")).unwrap();
        let launcher = FakeLauncher::default();
        let plan_for = |path| {
            plan(
                &launcher,
                Os::Linux,
                &request(&repo, Target::DefaultApp, Some(path), None),
            )
        };
        // The name `readme.txt` does not hide the script behind it.
        assert!(matches!(
            plan_for("readme.txt"),
            Err(OpenError::Executable(_))
        ));
        // A link named `.sh` to a text file opens the text file.
        assert_eq!(
            plan_for("harmless.sh"),
            Ok(Action::OpenDefault(repo.join("notes.txt")))
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_terminal_uses_the_target_folder_of_a_link_inside_the_repo() {
        let (_dir, repo) = repo();
        std::os::unix::fs::symlink(repo.join("src"), repo.join("src-link")).unwrap();
        let launcher = FakeLauncher::with(&[("xterm", "/usr/bin/xterm")]);
        let action = plan(
            &launcher,
            Os::Linux,
            &request(&repo, Target::Terminal, Some("src-link"), None),
        )
        .unwrap();
        let Action::Spawn(launch) = action else {
            panic!("expected a spawn");
        };
        assert_eq!(launch.cwd, repo.join("src"));
    }

    // --- Command log ---

    #[test]
    fn each_start_goes_to_the_command_log() {
        let (_dir, repo) = repo();
        let collect = Arc::new(Collect::default());
        let observer: Arc<dyn CommandObserver> = collect.clone();
        let launcher = FakeLauncher::with(&[("code", "/usr/bin/code")]);
        let action = plan(
            &launcher,
            Os::Linux,
            &request(&repo, Target::Editor, Some("src/a b.txt"), Some("code -n")),
        )
        .unwrap();
        run(&launcher, Some(&observer), &action).unwrap();

        let records = collect.0.lock().unwrap();
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.program.as_deref(), Some("/usr/bin/code"));
        let file = repo.join("src").join("a b.txt");
        assert_eq!(record.args, ["-n", file.to_str().unwrap()]);
        assert_eq!(record.cwd.as_deref(), repo.to_str());
        assert_eq!(record.outcome, Outcome::Ok);
        assert!(!record.mutation);
        assert_eq!(launcher.calls.lock().unwrap().as_slice(), [action]);
    }

    #[test]
    fn a_failed_start_is_logged_and_returned() {
        let (_dir, repo) = repo();
        let collect = Arc::new(Collect::default());
        let observer: Arc<dyn CommandObserver> = collect.clone();
        let launcher = FakeLauncher {
            fail: true,
            ..FakeLauncher::default()
        };
        let action = Action::Reveal(repo.clone());
        let err = run(&launcher, Some(&observer), &action).unwrap_err();
        assert!(matches!(err, OpenError::System { call, .. } if call.contains("file manager")));
        assert!(!err.to_string().contains("program"), "{err}");
        let records = collect.0.lock().unwrap();
        assert_eq!(records[0].program.as_deref(), Some("reveal"));
        assert_eq!(records[0].outcome, Outcome::NotStarted);
        assert_eq!(records[0].stderr, "no such file");
    }

    #[test]
    fn targets_use_camel_case_names() {
        let targets: Vec<Target> =
            serde_json::from_str(r#"["fileManager","terminal","editor","defaultApp"]"#).unwrap();
        assert_eq!(
            targets,
            [
                Target::FileManager,
                Target::Terminal,
                Target::Editor,
                Target::DefaultApp
            ]
        );
    }

    // --- N9: the default program never opens a folder (CAN-97) ---

    #[test]
    fn the_default_program_only_selects_a_folder() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::default();
        for os in [Os::MacOs, Os::Windows, Os::Linux] {
            // `path: null` is the repo folder.
            assert_eq!(
                plan(
                    &launcher,
                    os,
                    &request(&repo, Target::DefaultApp, None, None)
                ),
                Ok(Action::Reveal(repo.clone())),
                "{os:?}"
            );
            // A folder inside the repo, for example a submodule path.
            assert_eq!(
                plan(
                    &launcher,
                    os,
                    &request(&repo, Target::DefaultApp, Some("src"), None)
                ),
                Ok(Action::Reveal(repo.join("src"))),
                "{os:?}"
            );
        }
    }

    #[test]
    fn the_default_program_does_not_open_a_folder_behind_a_link() {
        let (_dir, repo) = repo();
        // `Thing.bundle` is a type in the list, so it is refused as a
        // program. `Thing.zzpkg` is a bundle type that is not in the list.
        let folders = [("Thing.bundle", "x.txt"), ("Thing.zzpkg", "y.txt")];
        let mut made = true;
        for (folder, name) in folders {
            let folder = repo.join(folder);
            std::fs::create_dir(&folder).unwrap();
            let link = repo.join(name);
            #[cfg(unix)]
            let ok = std::os::unix::fs::symlink(&folder, &link).is_ok();
            #[cfg(windows)]
            let ok = std::os::windows::fs::symlink_dir(&folder, &link).is_ok();
            #[cfg(not(any(unix, windows)))]
            let ok = false;
            made &= ok;
        }
        // Skip when the OS cannot make a link (Windows without the right).
        if !made {
            return;
        }
        let launcher = FakeLauncher::default();
        for os in [Os::MacOs, Os::Windows, Os::Linux] {
            for (folder, name) in folders {
                let action = plan(
                    &launcher,
                    os,
                    &request(&repo, Target::DefaultApp, Some(name), None),
                );
                // `resolve` follows the link, so the item is the folder.
                assert!(
                    !matches!(action, Ok(Action::OpenDefault(_))),
                    "{folder} {os:?}: {action:?}"
                );
                if folder == "Thing.zzpkg" {
                    let target = canonical_path(&repo.join(folder)).unwrap();
                    assert_eq!(action, Ok(Action::Reveal(target)), "{os:?}");
                } else {
                    assert!(
                        matches!(action, Err(OpenError::Executable(_))),
                        "{os:?}: {action:?}"
                    );
                }
            }
        }
    }

    // --- N10: no program token in errors (CAN-97) ---

    #[test]
    fn errors_do_not_show_an_option_like_program_token() {
        let (_dir, repo) = repo();
        let secret = "s3cret";
        for on_host in [false, true] {
            let launcher = FakeLauncher {
                on_host,
                ..FakeLauncher::default()
            };
            for command in ["--token=s3cret code", "'--token=s3cret' code"] {
                for target in [Target::Editor, Target::Terminal] {
                    let err = plan(
                        &launcher,
                        Os::Linux,
                        &request(&repo, target, None, Some(command)),
                    )
                    .unwrap_err();
                    assert_eq!(err, OpenError::OptionLike, "{command} on_host={on_host}");
                    let shown = format!("{err} {err:?}");
                    assert!(!shown.contains(secret), "{shown}");
                    assert!(!shown.contains("--token"), "{shown}");
                }
            }
        }
        // A path that starts with `-` has no payload either.
        let err = path_arg(Path::new("--token=s3cret")).unwrap_err();
        assert_eq!(err, OpenError::OptionLike);
        assert!(!format!("{err} {err:?}").contains(secret));
    }

    #[test]
    fn a_program_error_shows_only_a_plain_file_name() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::default();
        let hidden = PROGRAM_LABEL_HIDDEN;
        assert_eq!(program_label("./run.sh"), "run.sh");
        assert_eq!(program_label("C:\\tools\\edit.exe"), "edit.exe");
        for name in ["plain", "code", "subl", "idea64.exe", "g++", "a_b-c.1"] {
            assert_eq!(program_label(name), name);
        }
        assert_eq!(program_label(&"x".repeat(64)), "x".repeat(64));
        // Not plain: too long, empty, an option, or other characters.
        for token in [
            "x".repeat(65),
            String::new(),
            "ü".repeat(10),
            "-x".to_owned(),
            "a b".to_owned(),
            "A=b".to_owned(),
            "dir/".to_owned(),
        ] {
            assert_eq!(program_label(&token), hidden, "{token:?}");
        }

        let long = "x".repeat(200);
        assert_eq!(
            resolve_program(&launcher, &repo, &long),
            Err(OpenError::ProgramNotFound(hidden.into()))
        );
        assert_eq!(
            resolve_program(&launcher, &repo, &format!("rel/dir/{long}")),
            Err(OpenError::RelativeProgram(hidden.into()))
        );
        // The folders of a path token do not show, whatever they hold.
        let err = resolve_program(&launcher, &repo, "s3cret-dir/edit").unwrap_err();
        assert_eq!(err, OpenError::RelativeProgram("edit".into()));
        assert!(!format!("{err} {err:?}").contains("s3cret"));
        // A program in the repo: the file name only, not the full path.
        let inside = repo.join("s3cret-dir").join("tool");
        let err = resolve_program(&launcher, &repo, inside.to_str().unwrap()).unwrap_err();
        assert_eq!(err, OpenError::ProgramInRepository("tool".into()));
        assert!(!format!("{err} {err:?}").contains("s3cret"));
    }

    // --- No command text in errors, only regular files (CAN-107) ---

    #[test]
    fn errors_do_not_show_command_text() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::default();
        let hidden = PROGRAM_LABEL_HIDDEN;
        // The probes of CAN-105: the first token is the program.
        for (command, editor) in [
            ("GITHUB_TOKEN=s3cret code", true),
            ("\"code --token=s3cret\"", true),
            ("\"code --token=s3cret\"", false),
            ("\"rel/code --token=s3cret\"", true),
        ] {
            let target = if editor {
                Target::Editor
            } else {
                Target::Terminal
            };
            let err = plan(
                &launcher,
                Os::Linux,
                &request(&repo, target, None, Some(command)),
            )
            .unwrap_err();
            let shown = format!("{err} {err:?}");
            assert!(!shown.contains("s3cret"), "{command}: {shown}");
            assert!(!shown.contains("--token"), "{command}: {shown}");
            assert!(shown.contains(hidden), "{command}: {shown}");
        }
        // A failed start of an absolute path with text in the file name.
        let failing = FakeLauncher {
            fail: true,
            ..FakeLauncher::default()
        };
        let action = Action::Spawn(Launch {
            program: "/opt/x/code --token=s3cret".into(),
            args: vec!["--token=s3cret".into()],
            cwd: repo.clone(),
            new_console: false,
        });
        let err = run(&failing, None, &action).unwrap_err();
        let shown = format!("{err} {err:?}");
        assert!(!shown.contains("s3cret"), "{shown}");
        assert!(!shown.contains("--token"), "{shown}");
        assert!(matches!(err, OpenError::Start { ref program, .. } if program == hidden));
    }

    #[test]
    fn errors_still_show_a_plain_program_name() {
        let (_dir, repo) = repo();
        let launcher = FakeLauncher::default();
        for name in ["code", "subl", "idea64.exe"] {
            let err = plan(
                &launcher,
                Os::Linux,
                &request(&repo, Target::Editor, None, Some(name)),
            )
            .unwrap_err();
            assert_eq!(err, OpenError::ProgramNotFound(name.into()));
            assert!(err.to_string().contains(name), "{err}");
        }
        let failing = FakeLauncher {
            fail: true,
            ..FakeLauncher::default()
        };
        let action = Action::Spawn(Launch {
            program: "/opt/x/code".into(),
            args: Vec::new(),
            cwd: repo.clone(),
            new_console: false,
        });
        let err = run(&failing, None, &action).unwrap_err();
        assert!(
            err.to_string()
                .starts_with("Could not start the program code:")
        );
    }

    #[test]
    fn the_default_app_never_opens_when_the_metadata_cannot_be_read() {
        let (_dir, repo) = repo();
        let file = repo.join("src").join("a b.txt");
        let unreadable = || Err(io::Error::from(io::ErrorKind::PermissionDenied));
        assert_eq!(
            default_app_action(file.clone(), unreadable()),
            Err(OpenError::Unreadable(display(&file)))
        );
        // The name check comes first and needs no metadata.
        let script = repo.join("run.sh");
        assert!(matches!(
            default_app_action(script, unreadable()),
            Err(OpenError::Executable(_))
        ));
        // A regular file is opened, a folder is only selected.
        assert_eq!(
            default_app_action(file.clone(), std::fs::metadata(&file)),
            Ok(Action::OpenDefault(file.clone()))
        );
        let folder = repo.join("src");
        assert_eq!(
            default_app_action(folder.clone(), std::fs::metadata(&folder)),
            Ok(Action::Reveal(folder))
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_default_app_only_selects_an_item_that_is_not_a_regular_file() {
        let (_dir, repo) = repo();
        // A socket file is not a regular file. The path is short, because
        // a socket path has a small limit.
        let short = tempfile::Builder::new()
            .prefix("c")
            .tempdir_in("/tmp")
            .unwrap();
        let socket = short.path().join("s");
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        assert_eq!(
            default_app_action(socket.clone(), std::fs::metadata(&socket)),
            Ok(Action::Reveal(socket))
        );
        // The check in the plan goes through the same function.
        let launcher = FakeLauncher::default();
        let action = plan(
            &launcher,
            Os::Linux,
            &request(&repo, Target::DefaultApp, Some("src"), None),
        );
        assert_eq!(action, Ok(Action::Reveal(repo.join("src"))));
    }
}
