use std::io;
use std::path::PathBuf;

/// Errors from the Git layer.
#[derive(Debug, thiserror::Error)]
pub enum GitError {
    /// The `git` executable could not be found or started.
    #[error("could not start git ({program}): {source}")]
    Spawn {
        program: PathBuf,
        #[source]
        source: io::Error,
    },

    /// Git ran but exited with a failure. `stderr` is kept verbatim.
    #[error("git {command} failed ({status}): {stderr}")]
    Failed {
        command: String,
        /// Human-readable exit status, for example `exit status: 128`.
        status: String,
        /// Exit code, if the process exited normally.
        code: Option<i32>,
        stderr: String,
    },

    /// The path exists but is not inside a Git working tree.
    #[error("{} is not a Git repository: {stderr}", path.display())]
    NotARepository { path: PathBuf, stderr: String },

    /// The path does not exist or is not a directory.
    #[error("{} is not a folder", .0.display())]
    NotADirectory(PathBuf),

    /// A value from the caller is not acceptable as a Git argument.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),

    /// The UI acted on data that is out of date, for example a diff of a file
    /// that changed since. The message tells the user what to do.
    #[error("{0}")]
    Stale(String),

    /// A branch or tag has the name of a pseudo ref such as `MERGE_HEAD`, and
    /// Git cannot tell them apart. Canopy does not guess.
    #[error(
        "A branch or tag named {0} hides the state of the operation. Rename the branch or tag."
    )]
    AmbiguousRef(String),

    /// `git branch -d` would refuse: the branch has commits that are not in
    /// its upstream (or in `HEAD` if it has no upstream). Deleting it anyway
    /// needs a second confirmation.
    #[error("the branch {branch} has {commits} commits that are not merged")]
    NotMerged { branch: String, commits: u64 },

    /// The worktree has uncommitted changes or untracked files. Removing it
    /// anyway needs a second confirmation.
    #[error("the worktree {} has {files} changed or untracked files", path.display())]
    WorktreeDirty { path: PathBuf, files: u64 },

    /// `git mergetool` was asked for, but `merge.tool` is not set. Without
    /// it, Git would guess a tool, so Canopy stops before that.
    #[error("no merge tool is set up: set merge.tool in your Git config")]
    MergeToolNotConfigured,

    /// The operation was cancelled by the user.
    #[error("the operation was cancelled")]
    Cancelled,

    /// Git printed output that Canopy cannot read.
    #[error("unexpected Git output: {0}")]
    UnexpectedOutput(String),

    /// Git output was not valid UTF-8 where text was expected.
    #[error("git produced output that is not valid UTF-8")]
    InvalidUtf8(#[from] std::string::FromUtf8Error),

    /// Any other I/O error while talking to Git.
    #[error(transparent)]
    Io(#[from] io::Error),
}
