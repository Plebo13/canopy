//! Helpers for tests that need throwaway repositories.
//!
//! Prefer [`Fixture`] for new tests. It isolates Git from the developer's
//! config completely. [`git`] and [`init_with_commit`] are kept for older
//! tests; they only override the identity and signing.

// Shared helpers: not every helper is used by every build of the tests.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::{GitCli, GitError};
use crate::paths::normalize_path;

/// Runs Git in `dir` with a fixed identity and without signing, so tests do
/// not depend on the developer's global config.
pub async fn git(dir: &Path, args: &[&str]) -> String {
    let mut all = vec![
        "-c",
        "user.name=Canopy Test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "init.defaultBranch=main",
    ];
    all.extend_from_slice(args);
    GitCli::default()
        .run(Some(dir), all)
        .await
        .unwrap()
        .stdout_string()
        .unwrap()
}

/// Creates a repository in `dir` with one empty commit.
pub async fn init_with_commit(dir: &Path) {
    git(dir, &["init", "--quiet"]).await;
    git(dir, &["commit", "--quiet", "--allow-empty", "-m", "init"]).await;
}

/// Identity in the global config of every fixture.
pub const FIXTURE_NAME: &str = "Canopy Test";
pub const FIXTURE_EMAIL: &str = "test@example.invalid";

/// A repository in a temporary folder, with its own home folder and config.
///
/// Git started through [`Fixture::cli`] reads no system config and no config
/// of the developer: `HOME`, `XDG_CONFIG_HOME` and `GIT_CONFIG_GLOBAL` point
/// into the temporary folder. Everything is deleted when the value drops.
pub struct Fixture {
    _root: TempDir,
    /// The home folder. The global config is `home/.gitconfig`.
    pub home: PathBuf,
    /// The working tree of the repository (canonical path).
    pub repo: PathBuf,
    cli: GitCli,
}

impl Fixture {
    /// Creates an empty repository on branch `main`, without commits.
    pub async fn new() -> Self {
        Self::create(None).await.unwrap()
    }

    /// Like [`new`](Self::new), with `git init --object-format=sha256`.
    /// Returns `None` if this Git cannot make such a repository.
    pub async fn new_sha256() -> Option<Self> {
        Self::create(Some("sha256")).await
    }

    async fn create(object_format: Option<&str>) -> Option<Self> {
        let root = tempfile::tempdir().unwrap();
        // Canonical paths: on macOS the temp folder is behind a symbolic link
        // (`/var` -> `/private/var`), and `includeIf "gitdir:"` must match.
        let base = normalize_path(root.path());
        let home = base.join("home");
        let repo = base.join("repo");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&repo).unwrap();
        fs::write(
            home.join(".gitconfig"),
            format!(
                "[user]\n\tname = {FIXTURE_NAME}\n\temail = {FIXTURE_EMAIL}\n\
                 [commit]\n\tgpgsign = false\n[tag]\n\tgpgsign = false\n\
                 [init]\n\tdefaultBranch = main\n[core]\n\tautocrlf = false\n"
            ),
        )
        .unwrap();

        let cli = isolated_cli(&home);
        let fixture = Self {
            _root: root,
            home,
            repo,
            cli,
        };
        let format_arg = object_format.map(|f| format!("--object-format={f}"));
        let mut args = vec!["init", "--quiet"];
        args.extend(format_arg.as_deref());
        match fixture.cli.run(Some(&fixture.repo), args).await {
            Ok(_) => Some(fixture),
            Err(err) if object_format.is_some() => {
                eprintln!("git cannot make a {object_format:?} repository: {err}");
                None
            }
            Err(err) => panic!("git init failed: {err}"),
        }
    }

    /// Creates a repository with one commit that adds `README.md`.
    pub async fn with_commit() -> Self {
        let fixture = Self::new().await;
        fixture.commit(&[("README.md", "hello\n")], "init").await;
        fixture
    }

    /// A [`GitCli`] that uses the isolated environment.
    pub fn cli(&self) -> GitCli {
        self.cli.clone()
    }

    /// Runs Git in the repository and returns stdout. Panics on failure.
    pub async fn git(&self, args: &[&str]) -> String {
        self.cli
            .run(Some(&self.repo), args)
            .await
            .unwrap_or_else(|err| panic!("git {args:?} failed: {err}"))
            .stdout_string()
            .unwrap()
    }

    /// Runs Git in the repository and returns the error. Panics on success.
    pub async fn git_fails(&self, args: &[&str]) -> GitError {
        match self.cli.run(Some(&self.repo), args).await {
            Ok(_) => panic!("git {args:?} succeeded, but a failure was expected"),
            Err(err) => err,
        }
    }

    /// Writes an executable shell script at `file`.
    pub fn write_script(&self, file: &Path, body: &str) {
        fs::write(file, format!("#!/bin/sh\n{body}\n")).unwrap();
        make_executable(file);
    }

    /// Writes a file in the working tree. Creates parent folders.
    pub fn write(&self, path: &str, content: &str) {
        let file = self.repo.join(path);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(file, content).unwrap();
    }

    /// Writes the files, stages all changes and commits. Returns the hash.
    pub async fn commit(&self, files: &[(&str, &str)], message: &str) -> String {
        for (path, content) in files {
            self.write(path, content);
        }
        self.git(&["add", "--all"]).await;
        self.git(&["commit", "--quiet", "--allow-empty", "-m", message])
            .await;
        self.head().await
    }

    /// Full hash of `HEAD`.
    pub async fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).await.trim().to_owned()
    }

    /// Creates a branch at `HEAD` without checking it out.
    pub async fn branch(&self, name: &str) {
        self.git(&["branch", "--", name]).await;
    }

    /// Creates a bare repository, adds it as remote `name` and pushes `main`
    /// to it with upstream tracking. Returns the path of the bare repository.
    pub async fn add_remote(&self, name: &str) -> PathBuf {
        let bare = self.home.parent().unwrap().join(format!("{name}.git"));
        self.cli
            .run(
                None,
                [
                    Path::new("init"),
                    Path::new("--quiet"),
                    Path::new("--bare"),
                    &bare,
                ],
            )
            .await
            .unwrap();
        let url = bare.to_string_lossy().into_owned();
        self.git(&["remote", "add", name, &url]).await;
        self.git(&["push", "--quiet", "--set-upstream", name, "main"])
            .await;
        bare
    }

    /// Adds an `includeIf "gitdir:<repo>/"` section to the global config. The
    /// included file sets a different identity. Returns the included file.
    pub fn include_if_identity(&self, name: &str, email: &str) -> PathBuf {
        let included = self.home.join("work.gitconfig");
        fs::write(
            &included,
            format!("[user]\n\tname = {name}\n\temail = {email}\n"),
        )
        .unwrap();
        let gitdir = git_config_path(&self.repo);
        let mut global = fs::read_to_string(self.home.join(".gitconfig")).unwrap();
        global.push_str(&format!(
            "[includeIf \"gitdir:{gitdir}/\"]\n\tpath = {}\n",
            git_config_path(&included)
        ));
        fs::write(self.home.join(".gitconfig"), global).unwrap();
        included
    }

    /// Creates a hooks folder outside the repository, writes the hooks into
    /// it and sets `core.hooksPath` in the repository config. Each hook is a
    /// shell script body; `#!/bin/sh` is added. Returns the hooks folder.
    pub async fn hooks_path(&self, hooks: &[(&str, &str)]) -> PathBuf {
        let dir = self.home.join("hooks");
        fs::create_dir_all(&dir).unwrap();
        for (name, body) in hooks {
            let file = dir.join(name);
            fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
            make_executable(&file);
        }
        let value = git_config_path(&dir);
        self.git(&["config", "core.hooksPath", &value]).await;
        dir
    }

    /// Leaves the repository in a merge conflict on `file`: branch `other`
    /// and `main` change the same line. Requires at least one commit.
    pub async fn merge_conflict(&self, file: &str) {
        self.commit(&[(file, "base\n")], "base").await;
        self.git(&["switch", "--quiet", "-c", "other"]).await;
        self.commit(&[(file, "theirs\n")], "theirs").await;
        self.git(&["switch", "--quiet", "main"]).await;
        self.commit(&[(file, "ours\n")], "ours").await;
        self.git_fails(&["merge", "--no-edit", "other"]).await;
    }
}

/// A [`GitCli`] that ignores the system config and uses `home` as home folder.
fn isolated_cli(home: &Path) -> GitCli {
    GitCli::default()
        .with_env("HOME", home)
        // Git for Windows falls back to USERPROFILE if HOME is not set.
        .with_env("USERPROFILE", home)
        .with_env("XDG_CONFIG_HOME", home.join(".config"))
        .with_env("GIT_CONFIG_GLOBAL", home.join(".gitconfig"))
        .with_env("GIT_CONFIG_NOSYSTEM", "1")
        .without_env("GIT_CONFIG_SYSTEM")
        .without_env("GIT_AUTHOR_NAME")
        .without_env("GIT_AUTHOR_EMAIL")
        .without_env("GIT_COMMITTER_NAME")
        .without_env("GIT_COMMITTER_EMAIL")
}

/// A path in the form Git config files expect: forward slashes on Windows.
pub fn git_config_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(unix)]
fn make_executable(file: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn make_executable(_file: &Path) {
    // Git for Windows runs hooks with its own shell; there is no mode bit.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn global_config_is_isolated() {
        let f = Fixture::new().await;
        let email = f.git(&["config", "user.email"]).await;
        assert_eq!(email.trim(), FIXTURE_EMAIL);
        // `-z` prints `scope NUL file:<path> NUL value`, without quotes.
        let out = f
            .git(&[
                "config",
                "--show-scope",
                "--show-origin",
                "-z",
                "user.email",
            ])
            .await;
        let fields: Vec<&str> = out.split('\0').collect();
        assert_eq!(fields[0], "global", "output: {out:?}");
        let file = fields[1].strip_prefix("file:").unwrap();
        assert_eq!(
            normalize_path(Path::new(file)),
            normalize_path(&f.home.join(".gitconfig"))
        );
    }

    #[tokio::test]
    async fn include_if_sets_the_identity_of_the_repository() {
        let f = Fixture::with_commit().await;
        f.include_if_identity("Work Person", "work@example.invalid");
        let email = f.git(&["config", "user.email"]).await;
        assert_eq!(email.trim(), "work@example.invalid");
        let hash = f.commit(&[("a.txt", "a\n")], "work").await;
        let author = f.git(&["show", "-s", "--format=%ae", &hash]).await;
        assert_eq!(author.trim(), "work@example.invalid");
    }

    #[tokio::test]
    async fn hooks_path_hooks_run_and_can_fail() {
        let f = Fixture::with_commit().await;
        f.hooks_path(&[("pre-commit", "echo 'blocked by hook' >&2\nexit 1")])
            .await;
        f.write("b.txt", "b\n");
        f.git(&["add", "b.txt"]).await;
        let err = f.git_fails(&["commit", "-m", "x"]).await;
        match err {
            GitError::Failed { stderr, .. } => {
                assert!(stderr.contains("blocked by hook"), "stderr: {stderr}")
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[tokio::test]
    async fn remote_tracks_main() {
        let f = Fixture::with_commit().await;
        f.add_remote("origin").await;
        let upstream = f
            .git(&["rev-parse", "--abbrev-ref", "main@{upstream}"])
            .await;
        assert_eq!(upstream.trim(), "origin/main");
    }

    #[tokio::test]
    async fn merge_conflict_leaves_an_unmerged_file() {
        let f = Fixture::with_commit().await;
        f.merge_conflict("c.txt").await;
        let unmerged = f.git(&["diff", "--name-only", "--diff-filter=U"]).await;
        assert_eq!(unmerged.trim(), "c.txt");
    }
}
