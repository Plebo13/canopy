/** Pure helpers for the changes view (status lists, line selection, messages). */

import type { Hunk } from './api/diff'
import type { DiffSide, EntryState, HunkSelection, Status, StatusEntry } from './api/worktree'

/** One row in the unstaged or staged list. */
export interface ChangeItem {
  /** Unique in the view: area and path. */
  key: string
  area: DiffSide
  entry: StatusEntry
  /** The change this row shows: `unstaged` or `staged` of the entry. */
  state: EntryState
  untracked: boolean
  conflicted: boolean
}

export interface ChangeLists {
  unstaged: ChangeItem[]
  staged: ChangeItem[]
}

const byPath = (a: ChangeItem, b: ChangeItem) => a.entry.path.localeCompare(b.entry.path)

/** Splits a status into the unstaged list (with untracked and conflicted files) and the staged list. */
export function splitStatus(status: Status): ChangeLists {
  const unstaged: ChangeItem[] = []
  const staged: ChangeItem[] = []
  for (const entry of status.entries) {
    const conflicted = entry.kind.type === 'unmerged'
    const untracked = entry.kind.type === 'untracked'
    if (conflicted || entry.unstaged !== 'unmodified') {
      unstaged.push({
        key: `unstaged:${entry.path}`,
        area: 'unstaged',
        entry,
        state: conflicted ? 'unmerged' : entry.unstaged,
        untracked,
        conflicted,
      })
    }
    if (!conflicted && entry.staged !== 'unmodified') {
      staged.push({
        key: `staged:${entry.path}`,
        area: 'staged',
        entry,
        state: entry.staged,
        untracked: false,
        conflicted: false,
      })
    }
  }
  return { unstaged: unstaged.sort(byPath), staged: staged.sort(byPath) }
}

/**
 * Whether the file of an entry is in the working tree, for "Open in". A file that is staged
 * as added but deleted in the working tree is not. A deletion that is staged is not either.
 */
export function inWorkingTree(entry: StatusEntry): boolean {
  if (entry.unstaged === 'deleted') return false
  if (entry.staged === 'deleted' && entry.unstaged === 'unmodified') return false
  return !(entry.kind.type === 'unmerged' && entry.kind.conflict === 'bothDeleted')
}

/** One letter for a change, as in `git status --short`. */
export function stateLetter(state: EntryState): string {
  const letters: Record<EntryState, string> = {
    unmodified: ' ',
    modified: 'M',
    typeChanged: 'T',
    added: 'A',
    deleted: 'D',
    renamed: 'R',
    copied: 'C',
    unmerged: 'U',
    untracked: '?',
  }
  return letters[state]
}

/** A word for a change, for screen readers and tooltips. */
export function stateLabel(state: EntryState): string {
  const labels: Record<EntryState, string> = {
    unmodified: 'unmodified',
    modified: 'modified',
    typeChanged: 'type changed',
    added: 'added',
    deleted: 'deleted',
    renamed: 'renamed',
    copied: 'copied',
    unmerged: 'conflict',
    untracked: 'new, not tracked',
  }
  return labels[state]
}

/** A frozen set of keys. The stores replace sets instead of changing them. */
export function keySet(keys: Iterable<string> = []): ReadonlySet<string> {
  return new Set(keys)
}

/** Adds or removes `key`. With `keepOne`, the last key is never removed. */
export function toggleKey(
  set: ReadonlySet<string>,
  key: string,
  keepOne = false,
): ReadonlySet<string> {
  const next = new Set(set)
  if (next.has(key)) {
    if (!keepOne || next.size > 1) next.delete(key)
  } else {
    next.add(key)
  }
  return next
}

/** Key of one diff line in a selection. */
export const lineKey = (hunk: number, line: number) => `${hunk}:${line}`

/** True if the line can be selected: only added and removed lines can. */
export function isChange(hunks: Hunk[], hunk: number, line: number): boolean {
  const kind = hunks[hunk]?.lines[line]?.kind
  return kind === 'added' || kind === 'removed'
}

/**
 * Selects the changed lines from `anchor` to `target` (inclusive) in one hunk.
 * Lines in other hunks stay as they are.
 */
export function selectRange(
  hunks: Hunk[],
  selected: ReadonlySet<string>,
  anchor: { hunk: number; line: number },
  target: { hunk: number; line: number },
): ReadonlySet<string> {
  const next = new Set(selected)
  if (anchor.hunk !== target.hunk) {
    if (isChange(hunks, target.hunk, target.line)) next.add(lineKey(target.hunk, target.line))
    return next
  }
  const [from, to] = [Math.min(anchor.line, target.line), Math.max(anchor.line, target.line)]
  for (let line = from; line <= to; line++) {
    if (isChange(hunks, target.hunk, line)) next.add(lineKey(target.hunk, line))
  }
  return next
}

/** Turns selected line keys into the selections the backend expects. */
export function toSelections(hunks: Hunk[], selected: ReadonlySet<string>): HunkSelection[] {
  const byHunk = new Map<number, number[]>()
  for (const key of selected) {
    const [hunk, line] = key.split(':').map(Number)
    if (!isChange(hunks, hunk, line)) continue
    byHunk.set(hunk, [...(byHunk.get(hunk) ?? []), line])
  }
  return [...byHunk.entries()]
    .sort(([a], [b]) => a - b)
    .map(([hunk, lines]) => ({
      hunk,
      range: rangeOf(hunks[hunk]),
      lines: lines.sort((a, b) => a - b),
    }))
}

/** The selection for a whole hunk. */
export function hunkSelection(hunks: Hunk[], hunk: number): HunkSelection {
  return { hunk, range: rangeOf(hunks[hunk]), lines: null }
}

function rangeOf(hunk: Hunk) {
  return {
    oldStart: hunk.oldStart,
    oldLines: hunk.oldLines,
    newStart: hunk.newStart,
    newLines: hunk.newLines,
  }
}

/** The index of the next changed line after (or before) `from`, across hunks. */
export function nextChange(
  hunks: Hunk[],
  from: { hunk: number; line: number } | null,
  step: 1 | -1,
): { hunk: number; line: number } | null {
  const flat: { hunk: number; line: number }[] = []
  hunks.forEach((h, hunk) =>
    h.lines.forEach((l, line) => {
      if (l.kind !== 'context') flat.push({ hunk, line })
    }),
  )
  if (flat.length === 0) return null
  if (!from) return step === 1 ? flat[0] : flat[flat.length - 1]
  const index = flat.findIndex((p) => p.hunk === from.hunk && p.line === from.line)
  if (index === -1) return flat[0]
  return flat[Math.max(0, Math.min(flat.length - 1, index + step))]
}

/** Joins subject and body into a commit message. */
export function commitMessage(subject: string, body: string): string {
  const s = subject.trim()
  const b = body.replace(/\s+$/, '')
  return b.trim() ? `${s}\n\n${b}` : s
}

/** Splits a commit message into subject (first line) and body (after the blank line). */
export function splitMessage(message: string): { subject: string; body: string } {
  const [subject, ...rest] = message.split('\n')
  return { subject, body: rest.join('\n').replace(/^\n+/, '') }
}

/** Advice about the subject length: Git tools cut longer subjects. */
export function subjectHint(subject: string): { level: 'ok' | 'long' | 'tooLong'; text: string } {
  const n = subject.trim().length
  if (n > 72) return { level: 'tooLong', text: `${n} characters. Keep the subject under 72.` }
  if (n > 50) return { level: 'long', text: `${n} characters. 50 or fewer is best.` }
  return { level: 'ok', text: `${n}/50` }
}

/** A short hint for a known Git error, or `null`. The full message is always shown too. */
export function errorHint(message: string): string | null {
  const rules: [RegExp, string][] = [
    [
      /gpg failed to sign|error: gpg|signing failed|ssh-keygen.*sign/i,
      'Signing failed. Canopy cannot answer a passphrase prompt in a terminal. Use a GUI pinentry or an agent, and check the signing values in Git setup.',
    ],
    [
      /Please tell me who you are|empty ident name|unable to auto-detect email/i,
      'Git does not know your name and email. Set user.name and user.email, then commit again. Git setup shows the current values.',
    ],
    [
      /index\.lock|Another git process seems to be running/i,
      'Another Git process is using this repository. Wait until it ends. If no Git process runs, delete .git/index.lock.',
    ],
    [
      /nothing to commit|no changes added to commit/i,
      'There are no staged changes. Stage changes first, or select Amend to change only the message.',
    ],
    [
      /patch does not apply|corrupt patch|while searching for/i,
      'The file changed since its diff was shown. Look at the new diff and try again.',
    ],
    [
      /terminal prompts disabled|could not read Username|could not read Password/i,
      'Git asked for input in a terminal, which Canopy cannot show. Set up a credential helper or an SSH agent, or check the askpass values in Git setup.',
    ],
    [
      /Permission denied \(publickey/i,
      'The SSH key was refused. Check that your SSH agent has the key.',
    ],
    [
      /Host key verification failed/i,
      'The SSH host key is unknown or changed. Check it in a terminal first.',
    ],
    [
      /stale info/i,
      'Someone pushed to the branch after your last fetch. Fetch, look at the new commits, and then decide again.',
    ],
    [
      /\(fetch first\)|non-fast-forward|tip of your current branch is behind/i,
      'The remote branch has commits that your branch does not have. Pull first, then push again.',
    ],
    [
      /divergent branches|Need to specify how to reconcile/i,
      'Your branch and its upstream both have new commits. Set pull.rebase (true or false) in your Git config to choose rebase or merge. Git setup shows the current value.',
    ],
    [
      /would be overwritten by (merge|checkout)|Please commit your changes or stash them/i,
      'Your local changes would be overwritten. Commit or stash them first.',
    ],
    [
      /has no upstream branch|no tracking information/i,
      'The branch has no upstream. Push it once to set one.',
    ],
  ]
  return rules.find(([re]) => re.test(message))?.[1] ?? null
}
