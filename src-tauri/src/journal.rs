//! The mutation journal on disk: one JSON Lines file per repository.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::git::ops::{Journal, JournalEntry};

/// Each file keeps at most this many entries; older ones are removed.
pub const MAX_JOURNAL_ENTRIES: usize = 1000;

/// Writes journal entries to `<dir>/<hash of repo path>.jsonl`.
///
/// The files are in the app data folder, never in the repository. The
/// command layer runs mutations of one repository one after the other, so
/// two appends to the same file never overlap.
#[derive(Debug)]
pub struct FileJournal {
    dir: PathBuf,
    max_entries: usize,
}

impl FileJournal {
    pub fn new(dir: PathBuf) -> Self {
        Self::with_limit(dir, MAX_JOURNAL_ENTRIES)
    }

    pub fn with_limit(dir: PathBuf, max_entries: usize) -> Self {
        Self {
            dir,
            max_entries: max_entries.max(1),
        }
    }

    /// The journal file of `repo`.
    pub fn file_for(&self, repo: &Path) -> PathBuf {
        let key = fnv1a64(repo.to_string_lossy().as_bytes());
        self.dir.join(format!("{key:016x}.jsonl"))
    }

    /// Reads all entries of `repo`, oldest first. Lines that cannot be read
    /// are skipped.
    pub fn read(&self, repo: &Path) -> io::Result<Vec<JournalEntry>> {
        let text = match fs::read_to_string(self.file_for(repo)) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err),
        };
        Ok(text
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect())
    }
}

impl Journal for FileJournal {
    fn append(&self, entry: &JournalEntry) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let file = self.file_for(&entry.repo);
        let line = serde_json::to_string(entry)?;

        let existing = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(err),
        };
        let count = existing.lines().count();
        if count < self.max_entries {
            let mut out = OpenOptions::new().create(true).append(true).open(&file)?;
            return writeln!(out, "{line}");
        }

        // Full: keep the newest entries. Write a temporary file first and
        // replace the old one, so a crash cannot leave a half file.
        let keep = existing.lines().skip(count + 1 - self.max_entries);
        let mut text: String = keep.flat_map(|l| [l, "\n"]).collect();
        text.push_str(&line);
        text.push('\n');
        let tmp = file.with_extension("jsonl.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &file)
    }
}

/// FNV-1a, 64 bit. Stable across Rust versions, unlike `DefaultHasher`.
fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::ops::{HeadState, OpResult};

    fn entry(repo: &str, n: u64) -> JournalEntry {
        JournalEntry {
            time_ms: n,
            repo: PathBuf::from(repo),
            operation: format!("op-{n}"),
            commands: vec![vec!["branch".into(), format!("b{n}")]],
            head_before: HeadState::default(),
            head_after: HeadState::default(),
            ref_changes: Vec::new(),
            result: OpResult::Ok,
        }
    }

    #[test]
    fn appends_and_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let journal = FileJournal::new(dir.path().join("journal"));
        journal.append(&entry("/a", 1)).unwrap();
        journal.append(&entry("/a", 2)).unwrap();
        journal.append(&entry("/b", 3)).unwrap();

        let a = journal.read(Path::new("/a")).unwrap();
        assert_eq!(a, [entry("/a", 1), entry("/a", 2)]);
        assert_eq!(journal.read(Path::new("/b")).unwrap().len(), 1);
        assert!(journal.read(Path::new("/c")).unwrap().is_empty());
    }

    #[test]
    fn keeps_only_the_newest_entries() {
        let dir = tempfile::tempdir().unwrap();
        let journal = FileJournal::with_limit(dir.path().to_owned(), 3);
        for n in 1..=5 {
            journal.append(&entry("/a", n)).unwrap();
        }
        let times: Vec<u64> = journal
            .read(Path::new("/a"))
            .unwrap()
            .iter()
            .map(|e| e.time_ms)
            .collect();
        assert_eq!(times, [3, 4, 5]);
    }

    #[test]
    fn hash_is_stable() {
        // Known FNV-1a test vectors.
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
