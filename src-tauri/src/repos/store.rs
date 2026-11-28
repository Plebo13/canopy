use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::normalize_path;

const FORMAT_VERSION: u32 = 1;

/// Errors while reading or writing the repository list file.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("could not access {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("could not encode the repository list: {0}")]
    Encode(#[from] serde_json::Error),
}

/// Which repositories are open in tabs, and which tab is active.
/// `active_tab: None` means the repository manager is shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub open_tabs: Vec<PathBuf>,
    pub active_tab: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
struct FileFormat {
    version: u32,
    repositories: Vec<PathBuf>,
    #[serde(default)]
    session: Session,
}

/// The saved list of repositories, backed by a JSON file.
///
/// Every change is written to disk at once. Writes go to a temporary file
/// first and then replace the old file, so a crash cannot leave a half file.
#[derive(Debug)]
pub struct RepoList {
    file: PathBuf,
    repositories: Vec<PathBuf>,
    session: Session,
}

impl RepoList {
    /// Loads the list from `file`. A missing file gives an empty list.
    ///
    /// A file that cannot be parsed is renamed to `<file>.bak` and an empty
    /// list is used, so the user's data is not overwritten.
    pub fn load(file: PathBuf) -> Result<Self, StoreError> {
        let mut list = Self {
            file,
            repositories: Vec::new(),
            session: Session::default(),
        };
        let text = match fs::read_to_string(&list.file) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(list),
            Err(source) => {
                return Err(StoreError::Io {
                    path: list.file,
                    source,
                });
            }
        };
        match serde_json::from_str::<FileFormat>(&text) {
            Ok(data) => {
                list.repositories = data.repositories;
                list.session = data.session;
            }
            Err(err) => {
                let backup = list.file.with_extension("json.bak");
                log::warn!(
                    "repository list {} is unreadable ({err}); moving it to {}",
                    list.file.display(),
                    backup.display()
                );
                fs::rename(&list.file, &backup).map_err(|source| StoreError::Io {
                    path: backup,
                    source,
                })?;
            }
        }
        Ok(list)
    }

    pub fn repositories(&self) -> &[PathBuf] {
        &self.repositories
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Adds a repository. Returns `false` if it was already in the list.
    pub fn add(&mut self, path: &Path) -> Result<bool, StoreError> {
        let added = self.insert(path);
        if added {
            self.save()?;
        }
        Ok(added)
    }

    /// Adds several repositories. Returns how many were new.
    pub fn add_many(&mut self, paths: &[PathBuf]) -> Result<usize, StoreError> {
        let added = paths.iter().filter(|p| self.insert(p)).count();
        if added > 0 {
            self.save()?;
        }
        Ok(added)
    }

    /// Removes a repository from the list (never from disk), and closes its tab.
    pub fn remove(&mut self, path: &Path) -> Result<bool, StoreError> {
        let before = self.repositories.len();
        self.repositories.retain(|p| p != path);
        self.session.open_tabs.retain(|p| p != path);
        if self.session.active_tab.as_deref() == Some(path) {
            self.session.active_tab = None;
        }
        let removed = self.repositories.len() != before;
        if removed {
            self.save()?;
        }
        Ok(removed)
    }

    /// Replaces the session. Tabs for unknown repositories are dropped.
    pub fn set_session(&mut self, mut session: Session) -> Result<(), StoreError> {
        session
            .open_tabs
            .retain(|tab| self.repositories.contains(tab));
        session.open_tabs.dedup();
        if let Some(active) = &session.active_tab
            && !session.open_tabs.contains(active)
        {
            session.active_tab = None;
        }
        if session != self.session {
            self.session = session;
            self.save()?;
        }
        Ok(())
    }

    fn insert(&mut self, path: &Path) -> bool {
        let path = normalize_path(path);
        if self.repositories.contains(&path) {
            return false;
        }
        self.repositories.push(path);
        true
    }

    fn save(&self) -> Result<(), StoreError> {
        let io_err = |path: &Path| {
            let path = path.to_owned();
            move |source| StoreError::Io { path, source }
        };
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir).map_err(io_err(dir))?;
        }
        let data = FileFormat {
            version: FORMAT_VERSION,
            repositories: self.repositories.clone(),
            session: self.session.clone(),
        };
        let json = serde_json::to_string_pretty(&data)?;
        let tmp = self.file.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(io_err(&tmp))?;
        fs::rename(&tmp, &self.file).map_err(io_err(&self.file))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data").join("repositories.json");
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        (dir, file, normalize_path(&a), normalize_path(&b))
    }

    #[test]
    fn missing_file_gives_an_empty_list() {
        let (_dir, file, ..) = setup();
        let list = RepoList::load(file).unwrap();
        assert!(list.repositories().is_empty());
    }

    #[test]
    fn add_persists_and_ignores_duplicates() {
        let (_dir, file, a, b) = setup();
        let mut list = RepoList::load(file.clone()).unwrap();

        assert!(list.add(&a).unwrap());
        assert!(!list.add(&a).unwrap());
        assert_eq!(list.add_many(&[a.clone(), b.clone()]).unwrap(), 1);

        let reloaded = RepoList::load(file).unwrap();
        assert_eq!(reloaded.repositories(), &[a, b]);
    }

    #[test]
    fn remove_also_closes_the_tab() {
        let (_dir, file, a, b) = setup();
        let mut list = RepoList::load(file.clone()).unwrap();
        list.add_many(&[a.clone(), b.clone()]).unwrap();
        list.set_session(Session {
            open_tabs: vec![a.clone(), b.clone()],
            active_tab: Some(a.clone()),
        })
        .unwrap();

        assert!(list.remove(&a).unwrap());

        let reloaded = RepoList::load(file).unwrap();
        assert_eq!(reloaded.repositories(), std::slice::from_ref(&b));
        assert_eq!(
            reloaded.session(),
            &Session {
                open_tabs: vec![b],
                active_tab: None
            }
        );
    }

    #[test]
    fn session_drops_unknown_tabs() {
        let (_dir, file, a, b) = setup();
        let mut list = RepoList::load(file).unwrap();
        list.add(&a).unwrap();

        list.set_session(Session {
            open_tabs: vec![a.clone(), b.clone()],
            active_tab: Some(b),
        })
        .unwrap();

        assert_eq!(list.session().open_tabs, vec![a]);
        assert_eq!(list.session().active_tab, None);
    }

    #[test]
    fn corrupt_file_is_kept_as_backup() {
        let (_dir, file, ..) = setup();
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "{ not json").unwrap();

        let list = RepoList::load(file.clone()).unwrap();

        assert!(list.repositories().is_empty());
        let backup = file.with_extension("json.bak");
        assert_eq!(fs::read_to_string(backup).unwrap(), "{ not json");
    }
}
