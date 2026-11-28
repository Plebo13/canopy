import type { ChangeKind, Commit } from './api/history'

const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })

/** Formats a Unix time in seconds as a local date and time. */
export function formatTime(seconds: number): string {
  return dateFormat.format(new Date(seconds * 1000))
}

export function shortHash(hash: string): string {
  return hash.slice(0, 7)
}

/** Splits a commit message into its subject (first line) and body. */
export function splitMessage(message: string): { subject: string; body: string } {
  const newline = message.indexOf('\n')
  if (newline === -1) return { subject: message, body: '' }
  return { subject: message.slice(0, newline), body: message.slice(newline + 1).trim() }
}

/** One-letter code for a file change, as `git status --short` shows it. */
export function changeLetter(kind: ChangeKind): string {
  const letters: Record<ChangeKind, string> = {
    added: 'A',
    modified: 'M',
    deleted: 'D',
    renamed: 'R',
    copied: 'C',
    typeChanged: 'T',
    other: '?',
  }
  return letters[kind]
}

/** True if the committer differs from the author (rebase, cherry-pick, patch). */
export function hasSeparateCommitter(commit: Commit): boolean {
  return commit.committerName !== commit.authorName || commit.committerEmail !== commit.authorEmail
}

/** Range of rows to render in a virtual list, with `overscan` extra rows on each side. */
export function visibleRange(
  scrollTop: number,
  viewportHeight: number,
  rowHeight: number,
  total: number,
  overscan = 10,
): { start: number; end: number } {
  const first = Math.floor(scrollTop / rowHeight)
  const count = Math.ceil(viewportHeight / rowHeight)
  return {
    start: Math.max(0, first - overscan),
    end: Math.min(total, first + count + overscan),
  }
}
