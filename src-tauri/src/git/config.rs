//! The effective Git setup of a repository: config values with their source
//! files, the environment that overrides them, and the hooks that run.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{GitCli, GitError};

/// Config keys that the view shows. Only these are returned: other values
/// can hold secrets (for example `http.extraHeader` with a token).
///
/// Keys are compared in lower case, as `git config --list` prints them.
const ALLOWED_KEYS: &[&str] = &[
    "user.name",
    "user.email",
    "user.signingkey",
    "commit.gpgsign",
    "tag.gpgsign",
    "gpg.format",
    "gpg.program",
    "gpg.openpgp.program",
    "gpg.ssh.program",
    "gpg.x509.program",
    "gpg.ssh.allowedsignersfile",
    "core.sshcommand",
    "core.askpass",
    "core.hookspath",
    "core.autocrlf",
    "credential.helper",
    "pull.rebase",
    "pull.ff",
    "push.default",
    "push.autosetupremote",
    "init.defaultbranch",
    "include.path",
];

/// Environment variables that change how Git behaves. Their values are paths,
/// names or commands, never secrets.
const ENV_VARS: &[&str] = &[
    "GIT_SSH_COMMAND",
    "GIT_SSH",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
    "SSH_AUTH_SOCK",
    "GIT_AUTHOR_NAME",
    "GIT_AUTHOR_EMAIL",
    "GIT_COMMITTER_NAME",
    "GIT_COMMITTER_EMAIL",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_CONFIG_NOSYSTEM",
    "HOME",
];

/// Hook names from `git help hooks`.
const KNOWN_HOOKS: &[&str] = &[
    "applypatch-msg",
    "pre-applypatch",
    "post-applypatch",
    "pre-commit",
    "pre-merge-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "pre-rebase",
    "post-checkout",
    "post-merge",
    "pre-push",
    "pre-receive",
    "update",
    "proc-receive",
    "post-receive",
    "post-update",
    "reference-transaction",
    "push-to-checkout",
    "pre-auto-gc",
    "post-rewrite",
    "sendemail-validate",
    "fsmonitor-watchman",
    "post-index-change",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveConfig {
    /// Allowed config values, in the order Git reads them. For a key that is
    /// set more than once, the last value wins (except multi-value keys like
    /// `credential.helper`, where all are used).
    pub entries: Vec<ConfigEntry>,
    pub environment: Vec<EnvValue>,
    /// The folder Git runs hooks from (`core.hooksPath` or `.git/hooks`).
    pub hooks_dir: PathBuf,
    pub hooks: Vec<HookFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigEntry {
    /// The key as Git prints it: section and name in lower case, for example
    /// `user.email` or `credential.https://example.com.helper`.
    pub key: String,
    pub value: String,
    /// `system`, `global`, `local`, `worktree`, `command` or `unknown`.
    pub scope: String,
    /// Where the value comes from, for example `file:/home/ana/.gitconfig`
    /// or `command line:`.
    pub origin: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvValue {
    pub name: String,
    /// `None` if the variable is not set.
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookFile {
    pub name: String,
    /// Git runs the hook. On macOS and Linux it must be executable; a hook
    /// file without the executable bit is ignored by Git (with a warning).
    pub active: bool,
}

impl GitCli {
    /// Reads the effective setup of `repo`, including values that come from
    /// `includeIf` sections.
    pub async fn effective_config(&self, repo: &Path) -> Result<EffectiveConfig, GitError> {
        let out = self
            .run(
                Some(repo),
                ["config", "--list", "--show-scope", "--show-origin", "-z"],
            )
            .await?;
        let entries = parse_config_list(&out.stdout)
            .into_iter()
            .filter(|e| is_allowed(&e.key))
            .collect();

        let environment = ENV_VARS
            .iter()
            .map(|name| EnvValue {
                name: (*name).to_owned(),
                value: self.env_var(name).map(|v| v.to_string_lossy().into_owned()),
            })
            .collect();

        let out = self
            .run(Some(repo), ["rev-parse", "--git-path", "hooks"])
            .await?;
        let hooks_dir = repo.join(out.stdout_string()?.trim_end_matches(['\r', '\n']));
        let hooks = list_hooks(&hooks_dir);

        Ok(EffectiveConfig {
            entries,
            environment,
            hooks_dir,
            hooks,
        })
    }
}

fn is_allowed(key: &str) -> bool {
    if ALLOWED_KEYS.contains(&key) {
        return true;
    }
    // `credential.<url>.helper` and `includeIf.<condition>.path`.
    (key.starts_with("credential.") && key.ends_with(".helper"))
        || (key.starts_with("includeif.") && key.ends_with(".path"))
}

/// Parses `git config --list --show-scope --show-origin -z` output:
/// `scope NUL origin NUL key LF value NUL` per entry. A key without a value
/// (`[section] flag`) has no LF and no value.
fn parse_config_list(output: &[u8]) -> Vec<ConfigEntry> {
    let mut fields = output.split(|&b| b == 0);
    let mut entries = Vec::new();
    while let (Some(scope), Some(origin), Some(item)) =
        (fields.next(), fields.next(), fields.next())
    {
        let item = String::from_utf8_lossy(item);
        let (key, value) = item.split_once('\n').unwrap_or((&item, ""));
        entries.push(ConfigEntry {
            key: key.to_owned(),
            value: value.to_owned(),
            scope: String::from_utf8_lossy(scope).into_owned(),
            origin: String::from_utf8_lossy(origin).into_owned(),
        });
    }
    entries
}

/// The known hooks in `dir`, sorted by name. Sample files are skipped.
fn list_hooks(dir: &Path) -> Vec<HookFile> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut hooks: Vec<HookFile> = read
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            if !KNOWN_HOOKS.contains(&name.as_str()) {
                return None;
            }
            let meta = std::fs::metadata(entry.path()).ok()?;
            meta.is_file().then(|| HookFile {
                active: is_executable(&meta),
                name,
            })
        })
        .collect();
    hooks.sort_by(|a, b| a.name.cmp(&b.name));
    hooks
}

#[cfg(unix)]
fn is_executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_meta: &std::fs::Metadata) -> bool {
    // Git for Windows runs every hook file; there is no executable bit.
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::{FIXTURE_EMAIL, Fixture};

    #[test]
    fn parses_entries_with_and_without_values() {
        let out = b"global\0file:/h/.gitconfig\0user.name\nAna Lee\0\
                    local\0file:.git/config\0core.bare\nfalse\0\
                    local\0file:.git/config\0section.flag\0";
        let entries = parse_config_list(out);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].key, "user.name");
        assert_eq!(entries[0].value, "Ana Lee");
        assert_eq!(entries[0].scope, "global");
        assert_eq!(entries[0].origin, "file:/h/.gitconfig");
        assert_eq!(entries[2].key, "section.flag");
        assert_eq!(entries[2].value, "");
    }

    #[test]
    fn allows_only_known_keys() {
        assert!(is_allowed("user.email"));
        assert!(is_allowed("credential.https://example.com.helper"));
        assert!(is_allowed("includeif.gitdir:~/work/.path"));
        assert!(!is_allowed("http.extraheader"));
        assert!(!is_allowed("remote.origin.url"));
        assert!(!is_allowed("credential.https://example.com.username"));
    }

    fn values<'a>(config: &'a EffectiveConfig, key: &str) -> Vec<&'a ConfigEntry> {
        config.entries.iter().filter(|e| e.key == key).collect()
    }

    #[tokio::test]
    async fn shows_the_identity_from_include_if_with_its_source_file() {
        let f = Fixture::with_commit().await;
        let included = f.include_if_identity("Work Person", "work@example.invalid");

        let config = f.cli().effective_config(&f.repo).await.unwrap();

        let emails = values(&config, "user.email");
        // The global value comes first, the included one wins.
        assert_eq!(emails.len(), 2);
        assert_eq!(emails[0].value, FIXTURE_EMAIL);
        let last = emails.last().unwrap();
        assert_eq!(last.value, "work@example.invalid");
        assert_eq!(last.scope, "global");
        let origin = last.origin.strip_prefix("file:").unwrap();
        assert_eq!(
            crate::paths::normalize_path(Path::new(origin)),
            crate::paths::normalize_path(&included)
        );
        assert!(
            config
                .entries
                .iter()
                .any(|e| e.key.starts_with("includeif.gitdir:"))
        );
    }

    #[tokio::test]
    async fn shows_the_custom_hooks_folder_and_its_hooks() {
        let f = Fixture::with_commit().await;
        let dir = f
            .hooks_path(&[("pre-commit", "exit 0"), ("commit-msg", "exit 0")])
            .await;
        std::fs::write(dir.join("pre-push.sample"), "").unwrap();
        std::fs::write(dir.join("notes.txt"), "").unwrap();

        let config = f.cli().effective_config(&f.repo).await.unwrap();

        assert_eq!(
            crate::paths::normalize_path(&config.hooks_dir),
            crate::paths::normalize_path(&dir)
        );
        let names: Vec<&str> = config.hooks.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["commit-msg", "pre-commit"]);
        assert!(config.hooks.iter().all(|h| h.active));
        assert_eq!(values(&config, "core.hookspath")[0].scope, "local");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn marks_hooks_without_the_executable_bit_as_inactive() {
        let f = Fixture::with_commit().await;
        let hooks = f.repo.join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        std::fs::write(hooks.join("pre-commit"), "#!/bin/sh\n").unwrap();

        let config = f.cli().effective_config(&f.repo).await.unwrap();

        assert_eq!(
            config.hooks,
            [HookFile {
                name: "pre-commit".into(),
                active: false
            }]
        );
    }

    #[tokio::test]
    async fn leaves_out_values_that_can_hold_secrets() {
        let f = Fixture::with_commit().await;
        f.git(&["config", "http.extraHeader", "Authorization: Bearer secret"])
            .await;
        let config = f.cli().effective_config(&f.repo).await.unwrap();
        assert!(config.entries.iter().all(|e| !e.value.contains("secret")));
    }

    #[tokio::test]
    async fn shows_environment_overrides() {
        let f = Fixture::with_commit().await;
        let git = f.cli().with_env("GIT_SSH_COMMAND", "ssh -i key");
        let config = git.effective_config(&f.repo).await.unwrap();
        let ssh = config
            .environment
            .iter()
            .find(|e| e.name == "GIT_SSH_COMMAND")
            .unwrap();
        assert_eq!(ssh.value.as_deref(), Some("ssh -i key"));
    }
}
