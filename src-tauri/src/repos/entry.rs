use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::git::{GitCli, Head};

/// How many `git` processes may run at once when the list loads.
const MAX_CONCURRENT_GIT: usize = 8;

/// One row in the repository list, as the UI shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoEntry {
    pub path: String,
    pub name: String,
    pub status: RepoStatus,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RepoStatus {
    /// The repository exists and Git can read it.
    Ok { head: Head },
    /// The folder no longer exists (moved, deleted, or on an unmounted drive).
    Missing,
    /// The folder exists but Git reported an error.
    Error { message: String },
}

/// Reads the display information for one repository.
pub async fn describe(git: &GitCli, path: &Path) -> RepoEntry {
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();
    let status = if !path.is_dir() {
        RepoStatus::Missing
    } else {
        match git.head(path).await {
            Ok(head) => RepoStatus::Ok { head },
            Err(err) => RepoStatus::Error {
                message: err.to_string(),
            },
        }
    };
    RepoEntry {
        path: path.to_string_lossy().into_owned(),
        name,
        status,
    }
}

/// Describes many repositories with bounded concurrency. Keeps the order.
pub async fn describe_all(git: &GitCli, paths: Vec<PathBuf>) -> Vec<RepoEntry> {
    let limit = Arc::new(Semaphore::new(MAX_CONCURRENT_GIT));
    let mut tasks = JoinSet::new();
    for (index, path) in paths.into_iter().enumerate() {
        let git = git.clone();
        let limit = Arc::clone(&limit);
        tasks.spawn(async move {
            let _permit = limit.acquire_owned().await.ok();
            (index, describe(&git, &path).await)
        });
    }

    let mut results = Vec::with_capacity(tasks.len());
    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok(result) => results.push(result),
            Err(err) => log::error!("describing a repository failed: {err}"),
        }
    }
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_support::init_with_commit;

    #[tokio::test]
    async fn describes_ok_missing_and_broken_repositories() {
        let dir = tempfile::tempdir().unwrap();
        let ok = dir.path().join("ok");
        let plain = dir.path().join("plain");
        let missing = dir.path().join("missing");
        std::fs::create_dir_all(&ok).unwrap();
        std::fs::create_dir_all(&plain).unwrap();
        init_with_commit(&ok).await;

        let entries = describe_all(&GitCli::default(), vec![ok, plain, missing]).await;

        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].name, "ok");
        assert!(matches!(
            &entries[0].status,
            RepoStatus::Ok { head: Head::Branch { name } } if name == "main"
        ));
        assert!(matches!(entries[1].status, RepoStatus::Error { .. }));
        assert!(matches!(entries[2].status, RepoStatus::Missing));
    }
}
