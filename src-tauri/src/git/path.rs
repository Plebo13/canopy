//! Repository paths that the UI sends back to Git.

use std::ffi::OsString;

use serde::Deserialize;

use super::GitError;

/// A path relative to the top of the working tree, as the UI got it from
/// [`StatusEntry`](super::StatusEntry): the text, and the exact bytes if the
/// path is not valid UTF-8.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoPath {
    pub path: String,
    #[serde(default)]
    pub path_bytes: Option<Vec<u8>>,
}

impl RepoPath {
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            path_bytes: None,
        }
    }

    /// The path as a Git argument. Always put `--` before it.
    pub fn to_os(&self) -> Result<OsString, GitError> {
        if self.path.is_empty() && self.path_bytes.as_ref().is_none_or(|b| b.is_empty()) {
            return Err(GitError::InvalidArgument("empty path".into()));
        }
        match &self.path_bytes {
            None => Ok(OsString::from(&self.path)),
            Some(bytes) => bytes_to_os(bytes),
        }
    }
}

#[cfg(unix)]
fn bytes_to_os(bytes: &[u8]) -> Result<OsString, GitError> {
    use std::os::unix::ffi::OsStrExt;
    Ok(std::ffi::OsStr::from_bytes(bytes).to_owned())
}

#[cfg(not(unix))]
fn bytes_to_os(bytes: &[u8]) -> Result<OsString, GitError> {
    // Git for Windows stores paths as UTF-8, so other bytes cannot occur.
    String::from_utf8(bytes.to_owned())
        .map(OsString::from)
        .map_err(|_| GitError::InvalidArgument("path is not valid UTF-8".into()))
}

/// Converts many paths, failing on the first invalid one.
pub fn to_os_all(paths: &[RepoPath]) -> Result<Vec<OsString>, GitError> {
    paths.iter().map(RepoPath::to_os).collect()
}
