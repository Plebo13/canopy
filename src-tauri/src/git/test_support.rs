//! Helpers for tests that need throwaway repositories.

use std::path::Path;

use super::GitCli;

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
