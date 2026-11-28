//! The repository list: the repositories Canopy knows about, and which of
//! them are open in tabs. No Tauri imports here.

mod entry;
mod store;

pub use entry::{RepoEntry, RepoStatus, describe, describe_all};
pub use store::{RepoList, Session, StoreError};
