use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::GitError;
use crate::paths::normalize_path;

/// Folder names that never contain repositories worth listing.
const SKIPPED_DIRS: &[&str] = &["node_modules", "target"];

/// Finds Git working trees below `root`, up to `max_depth` levels deep.
///
/// - A folder with a `.git` entry (folder or file) is a repository. The scan
///   does not look inside repositories, so submodules and nested repos are
///   not listed.
/// - Hidden folders are checked but not entered.
/// - Symbolic links are not followed, to avoid cycles.
/// - Unreadable folders are skipped.
///
/// This is blocking file system work: run it on a blocking thread. Set
/// `cancel` to stop the scan early; it then returns [`GitError::Cancelled`].
pub fn find_repositories(
    root: &Path,
    max_depth: usize,
    cancel: &AtomicBool,
) -> Result<Vec<PathBuf>, GitError> {
    if !root.is_dir() {
        return Err(GitError::NotADirectory(root.to_owned()));
    }

    let mut found = Vec::new();
    let mut stack = vec![(root.to_owned(), 0usize)];

    while let Some((dir, depth)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err(GitError::Cancelled);
        }
        if is_repository(&dir) {
            found.push(normalize_path(&dir));
            continue;
        }
        if depth >= max_depth {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            // `file_type` does not follow symbolic links.
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if SKIPPED_DIRS.contains(&name.as_ref()) {
                continue;
            }
            let path = entry.path();
            if name.starts_with('.') {
                if is_repository(&path) {
                    found.push(normalize_path(&path));
                }
                continue;
            }
            stack.push((path, depth + 1));
        }
    }

    found.sort();
    Ok(found)
}

fn is_repository(dir: &Path) -> bool {
    dir.join(".git").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_repo(path: &Path) {
        fs::create_dir_all(path.join(".git")).unwrap();
    }

    fn scan(root: &Path, depth: usize) -> Vec<PathBuf> {
        find_repositories(root, depth, &AtomicBool::new(false)).unwrap()
    }

    #[test]
    fn finds_repositories_at_several_levels() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        make_repo(&root.join("a"));
        make_repo(&root.join("group").join("b"));
        fs::create_dir_all(root.join("empty")).unwrap();

        let found = scan(root, 4);

        assert_eq!(
            found,
            vec![
                normalize_path(&root.join("a")),
                normalize_path(&root.join("group").join("b")),
            ]
        );
    }

    #[test]
    fn root_can_be_a_repository() {
        let dir = tempfile::tempdir().unwrap();
        make_repo(dir.path());
        assert_eq!(scan(dir.path(), 4), vec![normalize_path(dir.path())]);
    }

    #[test]
    fn does_not_enter_repositories() {
        let dir = tempfile::tempdir().unwrap();
        make_repo(&dir.path().join("outer"));
        make_repo(&dir.path().join("outer").join("inner"));

        assert_eq!(
            scan(dir.path(), 4),
            vec![normalize_path(&dir.path().join("outer"))]
        );
    }

    #[test]
    fn respects_the_depth_limit() {
        let dir = tempfile::tempdir().unwrap();
        make_repo(&dir.path().join("1").join("2").join("deep"));

        assert!(scan(dir.path(), 2).is_empty());
        assert_eq!(scan(dir.path(), 3).len(), 1);
    }

    #[test]
    fn worktree_with_git_file_counts() {
        let dir = tempfile::tempdir().unwrap();
        let wt = dir.path().join("wt");
        fs::create_dir_all(&wt).unwrap();
        fs::write(wt.join(".git"), "gitdir: /elsewhere\n").unwrap();

        assert_eq!(scan(dir.path(), 4), vec![normalize_path(&wt)]);
    }

    #[test]
    fn checks_but_does_not_enter_hidden_and_skipped_folders() {
        let dir = tempfile::tempdir().unwrap();
        make_repo(&dir.path().join(".dotfiles"));
        make_repo(&dir.path().join(".cache").join("repo"));
        make_repo(&dir.path().join("node_modules").join("pkg"));

        assert_eq!(
            scan(dir.path(), 4),
            vec![normalize_path(&dir.path().join(".dotfiles"))]
        );
    }

    #[test]
    fn cancel_stops_the_scan() {
        let dir = tempfile::tempdir().unwrap();
        let err = find_repositories(dir.path(), 4, &AtomicBool::new(true)).unwrap_err();
        assert!(matches!(err, GitError::Cancelled));
    }

    #[test]
    fn missing_root_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err =
            find_repositories(&dir.path().join("nope"), 4, &AtomicBool::new(false)).unwrap_err();
        assert!(matches!(err, GitError::NotADirectory(_)));
    }
}
