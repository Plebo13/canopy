//! The Git layer.
//!
//! - Writes (commit, merge, rebase, push, ...) go through the system `git` CLI
//!   via [`GitCli`], so hooks, config, SSH and credential helpers work as usual.
//! - Reads (log, status, diff, graph) may later use `git2` or `gix` for speed.
//!
//! This module must stay free of UI and Tauri concerns.

pub mod askpass;
mod blame;
mod cancel;
mod cli;
mod config;
mod conflict;
mod diff;
mod error;
mod file_log;
pub mod flatpak;
mod log;
mod object_format;
mod observe;
pub mod ops;
pub(crate) mod patch;
pub(crate) mod path;
mod refs;
mod repo;
mod scan;
mod stash;
mod status;
mod tree;
mod tree_at;
mod version;
mod worktree;

pub use blame::{Blame, BlameCommit, BlameLine, MAX_BLAME_LINES};
pub use cancel::CancelToken;
pub use cli::{GitCli, GitOutput, GitProcess};
pub use config::{ConfigEntry, EffectiveConfig, EnvValue, HookFile};
pub use conflict::{
    ConflictFile, ConflictSide, ConflictSides, MAX_CONFLICT_BYTES, SideChange, SideCommit,
};
pub use diff::{DiffLine, FileDiff, Hunk, LineKind, MAX_DIFF_LINES, PatchParser};
pub use error::GitError;
pub use file_log::{FileCommit, FileLogPage, FileLogStream};
pub use log::{
    ChangeKind, Commit, CommitDetails, FileChange, LogPage, LogScope, LogStream, RefKind, RefLabel,
};
pub use object_format::ObjectFormat;
pub(crate) use observe::Recorder;
pub use observe::{CommandObserver, CommandRecord, MAX_RECORDED_STDERR, Outcome, mask_secrets};
pub use patch::{Direction, HunkRange, HunkSelection, RawPatch};
pub use path::RepoPath;
pub use refs::{LocalBranch, Refs, Remote, RemoteBranch, Tag, Upstream};
pub use repo::Head;
pub use scan::find_repositories;
pub use stash::{StashEntry, Worktree};
pub use status::{
    BranchStatus, ConflictKind, EntryKind, EntryState, MAX_STATUS_ENTRIES, Status, StatusEntry,
    StatusParser,
};
pub use tree_at::{FileBlob, MAX_FILE_AT_BYTES, TreeEntry, TreeEntryKind, TreeListing};
pub use version::{GitInfo, GitVersion, MIN_GIT_VERSION, parse_version};
pub use worktree::{DiffSide, HeadInfo, ResetPreview, Sequence, untracked_file_diff};

#[cfg(test)]
pub(crate) mod test_support;
