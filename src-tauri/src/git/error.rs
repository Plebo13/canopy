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
        status: String,
        stderr: String,
    },

    /// Git output was not valid UTF-8 where text was expected.
    #[error("git produced output that is not valid UTF-8")]
    InvalidUtf8(#[from] std::string::FromUtf8Error),

    /// Any other I/O error while talking to Git.
    #[error(transparent)]
    Io(#[from] io::Error),
}
