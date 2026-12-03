//! Path helpers shared by the backend modules.

use std::path::{Path, PathBuf};

/// Returns a canonical form of `path` that is safe to compare and to show.
///
/// Resolves symbolic links and `..`. On Windows, removes the `\\?\` prefix
/// from drive paths. If the path cannot be resolved (for example because it
/// no longer exists), returns it unchanged.
pub fn normalize_path(path: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    strip_verbatim_prefix(canonical)
}

/// Like [`normalize_path`], but fails if the path cannot be resolved, for
/// example because it does not exist.
pub fn canonical_path(path: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(strip_verbatim_prefix)
}

#[cfg(windows)]
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    let stripped = path
        .to_str()
        .and_then(|s| s.strip_prefix(r"\\?\"))
        .filter(|rest| rest.as_bytes().get(1) == Some(&b':'))
        .map(PathBuf::from);
    stripped.unwrap_or(path)
}

#[cfg(not(windows))]
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    path
}
