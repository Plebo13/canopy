//! Raw patches for hunk and line staging.
//!
//! The display parser ([`PatchParser`](super::PatchParser)) decodes text and
//! strips line endings. To stage parts of a file, Canopy needs the exact
//! bytes, so this module keeps them. Line numbering is the same as in
//! [`FileDiff`](super::FileDiff): the `n`-th line of a hunk here is the
//! `n`-th line there.

use serde::Deserialize;

use super::{GitError, LineKind};

/// A single-file patch with its exact bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawPatch {
    /// File header lines (`diff --git`, `index`, `---`, `+++`, ...), with
    /// their line endings.
    pub header: Vec<u8>,
    pub hunks: Vec<RawHunk>,
    pub binary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawHunk {
    pub range: HunkRange,
    /// The text after the second `@@`, with its line ending.
    pub section: Vec<u8>,
    pub lines: Vec<RawLine>,
}

/// The numbers in a hunk header: `@@ -old_start,old_lines +new_start,new_lines @@`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HunkRange {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawLine {
    pub kind: LineKind,
    /// The line after its `+`/`-`/` ` prefix, with its line ending (`\n`
    /// or `\r\n`).
    pub body: Vec<u8>,
    /// Followed by `\ No newline at end of file`.
    pub no_newline: bool,
}

/// Which lines of which hunk to use. The UI sends the hunk range it showed,
/// so a file that changed in the meantime is detected.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HunkSelection {
    pub hunk: usize,
    pub range: HunkRange,
    /// Indexes of the selected lines in the hunk. `None` selects the whole hunk.
    pub lines: Option<Vec<usize>>,
}

/// How the patch is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// `git apply`: selected changes go from the old side to the new side.
    /// Used to stage.
    Forward,
    /// `git apply --reverse`: selected changes are undone. Used to unstage
    /// and to discard.
    Reverse,
}

impl RawPatch {
    /// Parses the output of `git diff` for one file.
    pub fn parse(bytes: &[u8]) -> Result<Self, GitError> {
        let mut patch = RawPatch::default();
        let (mut old_left, mut new_left) = (0u32, 0u32);
        for line in bytes.split_inclusive(|&b| b == b'\n') {
            if old_left == 0 && new_left == 0 {
                if let Some((range, section)) = parse_header(line) {
                    old_left = range.old_lines;
                    new_left = range.new_lines;
                    patch.hunks.push(RawHunk {
                        range,
                        section: section.to_owned(),
                        lines: Vec::new(),
                    });
                } else if line.starts_with(b"\\") {
                    patch.mark_no_newline();
                } else if patch.hunks.is_empty() {
                    if line.starts_with(b"Binary files ") || line.starts_with(b"GIT binary patch") {
                        patch.binary = true;
                    }
                    patch.header.extend_from_slice(line);
                } else {
                    return Err(unexpected("text after the last hunk"));
                }
                continue;
            }
            let (kind, body) = match line.first() {
                Some(b'+') => {
                    new_left = new_left.saturating_sub(1);
                    (LineKind::Added, &line[1..])
                }
                Some(b'-') => {
                    old_left = old_left.saturating_sub(1);
                    (LineKind::Removed, &line[1..])
                }
                Some(b'\\') => {
                    patch.mark_no_newline();
                    continue;
                }
                Some(b' ') => {
                    old_left = old_left.saturating_sub(1);
                    new_left = new_left.saturating_sub(1);
                    (LineKind::Context, &line[1..])
                }
                // Some tools strip the space of an empty context line.
                Some(b'\n') | Some(b'\r') => {
                    old_left = old_left.saturating_sub(1);
                    new_left = new_left.saturating_sub(1);
                    (LineKind::Context, line)
                }
                _ => return Err(unexpected("a hunk line without a prefix")),
            };
            let hunk = patch.hunks.last_mut().expect("inside a hunk");
            hunk.lines.push(RawLine {
                kind,
                body: body.to_owned(),
                no_newline: false,
            });
        }
        if old_left > 0 || new_left > 0 {
            return Err(unexpected("the last hunk is incomplete"));
        }
        Ok(patch)
    }

    fn mark_no_newline(&mut self) {
        if let Some(line) = self.hunks.last_mut().and_then(|h| h.lines.last_mut()) {
            line.no_newline = true;
        }
    }

    /// Builds a patch with only the selected changes, for `git apply`.
    ///
    /// Unselected changes become context or are left out, so that the patch
    /// still applies to its target:
    ///
    /// | Unselected line | [`Direction::Forward`] | [`Direction::Reverse`] |
    /// | --------------- | ---------------------- | ---------------------- |
    /// | added (`+`)     | left out               | becomes context        |
    /// | removed (`-`)   | becomes context        | left out               |
    ///
    /// Fails if a selection names a hunk that is not there or whose range is
    /// different (the file changed), or if nothing is selected.
    pub fn select(
        &self,
        selections: &[HunkSelection],
        direction: Direction,
    ) -> Result<Vec<u8>, GitError> {
        if self.binary {
            return Err(GitError::InvalidArgument(
                "parts of a binary file cannot be staged".into(),
            ));
        }
        let mut out = self.header.clone();
        // Lines added minus lines removed by the hunks written so far.
        let mut offset: i64 = 0;
        let mut written = 0;
        let mut sorted: Vec<&HunkSelection> = selections.iter().collect();
        sorted.sort_by_key(|s| s.hunk);
        sorted.dedup_by_key(|s| s.hunk);

        for selection in sorted {
            let hunk = self
                .hunks
                .get(selection.hunk)
                .filter(|h| h.range == selection.range)
                .ok_or_else(changed)?;
            let selected = |i: usize| {
                selection
                    .lines
                    .as_ref()
                    .is_none_or(|lines| lines.contains(&i))
            };

            let mut body = Vec::new();
            let (mut old_lines, mut new_lines, mut changes) = (0u32, 0u32, 0);
            for (i, line) in hunk.lines.iter().enumerate() {
                let prefix = match (line.kind, selected(i), direction) {
                    (LineKind::Context, _, _) => b' ',
                    (LineKind::Added, true, _) => b'+',
                    (LineKind::Removed, true, _) => b'-',
                    (LineKind::Added, false, Direction::Forward) => continue,
                    (LineKind::Removed, false, Direction::Reverse) => continue,
                    (LineKind::Added, false, Direction::Reverse) => b' ',
                    (LineKind::Removed, false, Direction::Forward) => b' ',
                };
                match prefix {
                    b'+' => {
                        new_lines += 1;
                        changes += 1;
                    }
                    b'-' => {
                        old_lines += 1;
                        changes += 1;
                    }
                    _ => {
                        old_lines += 1;
                        new_lines += 1;
                    }
                }
                body.push(prefix);
                body.extend_from_slice(&line.body);
                if !line.body.ends_with(b"\n") {
                    body.push(b'\n');
                }
                if line.no_newline {
                    body.extend_from_slice(b"\\ No newline at end of file\n");
                }
            }
            if changes == 0 {
                continue;
            }

            // `git apply` finds a hunk by the side it applies to: the old side
            // going forward, the new side in reverse. That side is complete
            // in the output, so its start stays as it is. The other side is
            // shifted by the hunks written before.
            let range = hunk.range;
            let (old_start, new_start) = match direction {
                Direction::Forward => (
                    i64::from(range.old_start),
                    other_start(range.old_start, old_lines, new_lines, offset),
                ),
                Direction::Reverse => (
                    other_start(range.new_start, new_lines, old_lines, offset),
                    i64::from(range.new_start),
                ),
            };
            out.extend_from_slice(
                format!("@@ -{old_start},{old_lines} +{new_start},{new_lines} @@").as_bytes(),
            );
            out.extend_from_slice(&hunk.section);
            if !hunk.section.ends_with(b"\n") {
                out.push(b'\n');
            }
            out.extend_from_slice(&body);
            offset += match direction {
                Direction::Forward => i64::from(new_lines) - i64::from(old_lines),
                Direction::Reverse => i64::from(old_lines) - i64::from(new_lines),
            };
            written += 1;
        }

        if written == 0 {
            return Err(GitError::InvalidArgument(
                "no changed lines are selected".into(),
            ));
        }
        Ok(out)
    }
}

/// The start of the other side of a hunk. A side with 0 lines gives the line
/// before the hunk instead of its first line, as in `git diff` output.
fn other_start(start: u32, lines: u32, other_lines: u32, offset: i64) -> i64 {
    let first = if lines == 0 {
        i64::from(start) + 1
    } else {
        i64::from(start)
    };
    let other = first + offset;
    if other_lines == 0 { other - 1 } else { other }.max(0)
}

/// Parses `@@ -1,2 +3,4 @@ section`. Returns the range and the rest of the
/// line after the second `@@` (with its line ending).
fn parse_header(line: &[u8]) -> Option<(HunkRange, &[u8])> {
    let rest = line.strip_prefix(b"@@ -")?;
    let end = rest.windows(3).position(|w| w == b" @@")?;
    let ranges = std::str::from_utf8(&rest[..end]).ok()?;
    let section = &rest[end + 3..];
    let (old, new) = ranges.split_once(" +")?;
    let range = |r: &str| -> Option<(u32, u32)> {
        match r.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((r.parse().ok()?, 1)),
        }
    };
    let (old_start, old_lines) = range(old)?;
    let (new_start, new_lines) = range(new)?;
    Some((
        HunkRange {
            old_start,
            old_lines,
            new_start,
            new_lines,
        },
        section,
    ))
}

fn unexpected(what: &str) -> GitError {
    GitError::UnexpectedOutput(format!("diff output: {what}"))
}

/// The error when the UI's hunks no longer match the file.
pub fn changed() -> GitError {
    GitError::Stale(
        "The file changed since its diff was shown. Look at the new diff and try again.".into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "diff --git a/f b/f\nindex 1..2 100644\n--- a/f\n+++ b/f\n";

    fn patch(body: &str) -> RawPatch {
        RawPatch::parse(format!("{HEADER}{body}").as_bytes()).unwrap()
    }

    fn sel(p: &RawPatch, hunk: usize, lines: Option<Vec<usize>>) -> HunkSelection {
        HunkSelection {
            hunk,
            range: p.hunks[hunk].range,
            lines,
        }
    }

    fn text(bytes: Vec<u8>) -> String {
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn whole_hunk_is_copied() {
        let p = patch("@@ -1,2 +1,2 @@ fn\n a\n-b\n+B\n");
        let out = text(p.select(&[sel(&p, 0, None)], Direction::Forward).unwrap());
        assert_eq!(out, format!("{HEADER}@@ -1,2 +1,2 @@ fn\n a\n-b\n+B\n"));
    }

    #[test]
    fn forward_drops_unselected_additions_and_keeps_unselected_removals() {
        let p = patch("@@ -1,3 +1,3 @@\n a\n-b\n-c\n+B\n+C\n");
        // Select only `-b` (line 1) and `+B` (line 3).
        let out = text(
            p.select(&[sel(&p, 0, Some(vec![1, 3]))], Direction::Forward)
                .unwrap(),
        );
        assert_eq!(out, format!("{HEADER}@@ -1,3 +1,3 @@\n a\n-b\n c\n+B\n"));
    }

    #[test]
    fn reverse_keeps_unselected_additions_and_drops_unselected_removals() {
        let p = patch("@@ -1,3 +1,3 @@\n a\n-b\n-c\n+B\n+C\n");
        let out = text(
            p.select(&[sel(&p, 0, Some(vec![1, 3]))], Direction::Reverse)
                .unwrap(),
        );
        assert_eq!(out, format!("{HEADER}@@ -1,3 +1,3 @@\n a\n-b\n+B\n C\n"));
    }

    #[test]
    fn later_hunks_get_shifted_start_lines() {
        let p = patch("@@ -1,1 +1,2 @@\n a\n+new\n@@ -10,1 +11,1 @@\n-x\n+y\n");
        // First hunk not selected, second hunk selected.
        let out = text(p.select(&[sel(&p, 1, None)], Direction::Forward).unwrap());
        assert!(out.contains("@@ -10,1 +10,1 @@\n-x\n+y\n"), "{out}");
        // Both selected: the second starts one line later on the new side.
        let out = text(
            p.select(&[sel(&p, 0, None), sel(&p, 1, None)], Direction::Forward)
                .unwrap(),
        );
        assert!(out.contains("@@ -10,1 +11,1 @@"), "{out}");
    }

    #[test]
    fn keeps_crlf_and_no_newline_markers() {
        let p = patch("@@ -1 +1 @@\n-a\r\n\\ No newline at end of file\n+a\r\n");
        assert!(p.hunks[0].lines[0].no_newline);
        assert_eq!(p.hunks[0].lines[1].body, b"a\r\n");
        let out = text(p.select(&[sel(&p, 0, None)], Direction::Forward).unwrap());
        assert!(
            out.ends_with("-a\r\n\\ No newline at end of file\n+a\r\n"),
            "{out:?}"
        );
    }

    #[test]
    fn detects_a_changed_file() {
        let p = patch("@@ -1,2 +1,2 @@\n a\n-b\n+B\n");
        let mut s = sel(&p, 0, None);
        s.range.old_lines = 3;
        assert!(matches!(
            p.select(&[s], Direction::Forward),
            Err(GitError::Stale(_))
        ));
        let missing = HunkSelection {
            hunk: 5,
            range: p.hunks[0].range,
            lines: None,
        };
        assert!(p.select(&[missing], Direction::Forward).is_err());
    }

    #[test]
    fn fails_when_only_context_is_selected() {
        let p = patch("@@ -1,2 +1,2 @@\n a\n-b\n+B\n");
        assert!(
            p.select(&[sel(&p, 0, Some(vec![0]))], Direction::Forward)
                .is_err()
        );
    }

    #[test]
    fn rejects_binary_files() {
        let p = RawPatch::parse(b"diff --git a/f b/f\nBinary files a/f and b/f differ\n").unwrap();
        assert!(p.binary);
        assert!(p.select(&[], Direction::Forward).is_err());
    }
}
