//! The Git version check.

use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{GitCli, GitError};

/// The oldest Git that Canopy supports. 2.34 makes `ort` the default merge
/// strategy, so conflicts look the same on every supported system.
pub const MIN_GIT_VERSION: GitVersion = GitVersion {
    major: 2,
    minor: 34,
    patch: 0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct GitVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl fmt::Display for GitVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// What Canopy knows about the Git it starts.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitInfo {
    /// The full output of `git --version`, for example
    /// `git version 2.47.1.windows.2`.
    pub version_text: String,
    /// The parsed version, if the text could be read.
    pub version: Option<GitVersion>,
    /// Where the executable was found on `PATH`, if it was found there.
    pub path: Option<PathBuf>,
    /// The oldest supported version, for example `2.34.0`.
    pub minimum: String,
    /// The version is at least [`MIN_GIT_VERSION`]. An unknown version
    /// counts as supported, so an unusual build does not lock users out.
    pub supported: bool,
}

/// Reads the version from `git --version` output.
///
/// Accepts the forms that Git builds print, for example `git version 2.34.1`,
/// `git version 2.47.1.windows.2`, `git version 2.39.5 (Apple Git-154)` and
/// `git version 2.46.0.rc1`.
pub fn parse_version(text: &str) -> Option<GitVersion> {
    let rest = text.trim().strip_prefix("git version ")?;
    let number = rest.split_whitespace().next()?;
    let mut parts = number.split('.').map(leading_number);
    let major = parts.next()??;
    let minor = parts.next()??;
    let patch = parts.next().flatten().unwrap_or(0);
    Some(GitVersion {
        major,
        minor,
        patch,
    })
}

/// The number at the start of `part` (`"0rc1"` gives 0), if there is one.
fn leading_number(part: &str) -> Option<u32> {
    let end = part
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(part.len());
    part[..end].parse().ok()
}

impl GitCli {
    /// Runs `git --version` and checks the version against the minimum.
    ///
    /// Fails with [`GitError::Spawn`] if Git cannot be started.
    pub async fn info(&self) -> Result<GitInfo, GitError> {
        let version_text = self.version().await?;
        let version = parse_version(&version_text);
        let path = self
            .env_var("PATH")
            .and_then(|paths| find_executable(self.program(), &paths));
        Ok(GitInfo {
            supported: version.is_none_or(|v| v >= MIN_GIT_VERSION),
            version_text,
            version,
            path,
            minimum: MIN_GIT_VERSION.to_string(),
        })
    }
}

/// Finds `program` the way the OS does when it starts a program by name.
/// A program given with a folder is returned as it is, if it exists.
fn find_executable(program: &Path, paths: &OsStr) -> Option<PathBuf> {
    if program.components().count() > 1 {
        return program.is_file().then(|| program.to_owned());
    }
    let extensions: &[&str] = if cfg!(windows) {
        &["exe", "cmd", "bat"]
    } else {
        &[""]
    };
    std::env::split_paths(paths).find_map(|dir| {
        extensions.iter().find_map(|ext| {
            let candidate = dir.join(program).with_extension(ext);
            candidate.is_file().then_some(candidate)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(major: u32, minor: u32, patch: u32) -> Option<GitVersion> {
        Some(GitVersion {
            major,
            minor,
            patch,
        })
    }

    #[test]
    fn parses_versions_from_all_platforms() {
        assert_eq!(parse_version("git version 2.34.1"), v(2, 34, 1));
        assert_eq!(parse_version("git version 2.34.1\n"), v(2, 34, 1));
        assert_eq!(parse_version("git version 2.47.1.windows.2"), v(2, 47, 1));
        assert_eq!(
            parse_version("git version 2.39.5 (Apple Git-154)"),
            v(2, 39, 5)
        );
        assert_eq!(parse_version("git version 2.46.0.rc1"), v(2, 46, 0));
        assert_eq!(
            parse_version("git version 2.45.2.561.g66ea1a7"),
            v(2, 45, 2)
        );
        assert_eq!(parse_version("git version 3.0"), v(3, 0, 0));
    }

    #[test]
    fn rejects_other_text() {
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("hub version 2.14.2"), None);
        assert_eq!(parse_version("git version abc"), None);
    }

    #[test]
    fn compares_against_the_minimum() {
        assert!(parse_version("git version 2.33.8").unwrap() < MIN_GIT_VERSION);
        assert!(parse_version("git version 2.34.0").unwrap() >= MIN_GIT_VERSION);
        assert!(parse_version("git version 2.100.0").unwrap() > MIN_GIT_VERSION);
    }

    #[tokio::test]
    async fn info_finds_the_installed_git() {
        let info = GitCli::default().info().await.unwrap();
        assert!(info.version.is_some(), "text: {}", info.version_text);
        assert!(info.path.is_some_and(|p| p.is_file()));
        assert_eq!(info.minimum, "2.34.0");
    }

    #[tokio::test]
    async fn info_fails_without_git() {
        let err = GitCli::new("canopy-no-such-git-binary")
            .info()
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::Spawn { .. }));
    }
}
