import { describe, expect, it } from 'vitest'
import type { Hunk } from './api/diff'
import type { Status, StatusEntry } from './api/worktree'
import {
  inWorkingTree,
  commitMessage,
  errorHint,
  hunkSelection,
  nextChange,
  selectRange,
  splitMessage,
  splitStatus,
  subjectHint,
  toSelections,
} from './changes'

const entry = (path: string, over: Partial<StatusEntry> = {}): StatusEntry => ({
  kind: { type: 'ordinary' },
  path,
  origPath: null,
  staged: 'unmodified',
  unstaged: 'unmodified',
  submodule: false,
  ...over,
})

const status = (entries: StatusEntry[]): Status => ({
  branch: { oid: null, head: 'main', upstream: null, ahead: null, behind: null },
  entries,
  truncated: false,
})

describe('splitStatus', () => {
  it('puts a file with staged and unstaged changes in both lists', () => {
    const lists = splitStatus(
      status([
        entry('b.txt', { staged: 'modified', unstaged: 'modified' }),
        entry('a.txt', { unstaged: 'untracked', kind: { type: 'untracked' } }),
        entry('c.txt', { staged: 'added' }),
        entry('x.txt', {
          kind: { type: 'unmerged', conflict: 'bothModified' },
          staged: 'unmerged',
          unstaged: 'unmerged',
        }),
      ]),
    )
    expect(lists.unstaged.map((i) => i.entry.path)).toEqual(['a.txt', 'b.txt', 'x.txt'])
    expect(lists.staged.map((i) => i.entry.path)).toEqual(['b.txt', 'c.txt'])
    expect(lists.unstaged[0].untracked).toBe(true)
    expect(lists.unstaged[2].conflicted).toBe(true)
  })
})

const hunk = (kinds: ('context' | 'added' | 'removed')[], oldStart = 1): Hunk => ({
  oldStart,
  oldLines: kinds.filter((k) => k !== 'added').length,
  newStart: oldStart,
  newLines: kinds.filter((k) => k !== 'removed').length,
  section: '',
  lines: kinds.map((kind) => ({ kind, oldLine: null, newLine: null, text: '', noNewline: false })),
})

describe('line selection', () => {
  const hunks = [hunk(['context', 'removed', 'added', 'context', 'added']), hunk(['added'], 20)]

  it('selects only changed lines in a range', () => {
    const selected = selectRange(hunks, new Set(), { hunk: 0, line: 0 }, { hunk: 0, line: 4 })
    expect([...selected].sort()).toEqual(['0:1', '0:2', '0:4'])
  })

  it('builds sorted selections per hunk with their ranges', () => {
    const sel = toSelections(hunks, new Set(['1:0', '0:4', '0:1', '0:0']))
    expect(sel).toEqual([
      { hunk: 0, range: { oldStart: 1, oldLines: 3, newStart: 1, newLines: 4 }, lines: [1, 4] },
      { hunk: 1, range: { oldStart: 20, oldLines: 0, newStart: 20, newLines: 1 }, lines: [0] },
    ])
  })

  it('selects a whole hunk', () => {
    expect(hunkSelection(hunks, 1).lines).toBeNull()
  })

  it('moves between changed lines across hunks', () => {
    expect(nextChange(hunks, null, 1)).toEqual({ hunk: 0, line: 1 })
    expect(nextChange(hunks, { hunk: 0, line: 4 }, 1)).toEqual({ hunk: 1, line: 0 })
    expect(nextChange(hunks, { hunk: 1, line: 0 }, 1)).toEqual({ hunk: 1, line: 0 })
    expect(nextChange(hunks, { hunk: 0, line: 2 }, -1)).toEqual({ hunk: 0, line: 1 })
  })
})

describe('commit messages', () => {
  it('joins subject and body with a blank line', () => {
    expect(commitMessage(' Fix bug ', 'Details.\n\n')).toBe('Fix bug\n\nDetails.')
    expect(commitMessage('Fix bug', '  ')).toBe('Fix bug')
  })

  it('splits a message', () => {
    expect(splitMessage('Subject\n\nBody line\nmore')).toEqual({
      subject: 'Subject',
      body: 'Body line\nmore',
    })
    expect(splitMessage('Only')).toEqual({ subject: 'Only', body: '' })
  })

  it('gives subject length hints', () => {
    expect(subjectHint('x'.repeat(50)).level).toBe('ok')
    expect(subjectHint('x'.repeat(51)).level).toBe('long')
    expect(subjectHint('x'.repeat(73)).level).toBe('tooLong')
  })
})

describe('errorHint', () => {
  it('recognizes common failures', () => {
    expect(errorHint('error: gpg failed to sign the data')).toMatch(/Signing failed/)
    expect(errorHint('*** Please tell me who you are.')).toMatch(/name and email/)
    expect(errorHint("fatal: Unable to create '/r/.git/index.lock': File exists.")).toMatch(
      /Another Git process/,
    )
    expect(errorHint('error: patch failed: f.txt:1\nerror: f.txt: patch does not apply')).toMatch(
      /changed since/,
    )
  })

  it('returns null for unknown errors', () => {
    expect(errorHint('lint: 2 problems')).toBeNull()
  })
})

describe('key sets', () => {
  it('toggles keys and can keep the last one', async () => {
    const { keySet, toggleKey } = await import('./changes')
    expect([...toggleKey(keySet(['a']), 'b')]).toEqual(['a', 'b'])
    expect([...toggleKey(keySet(['a', 'b']), 'a')]).toEqual(['b'])
    expect([...toggleKey(keySet(['a']), 'a', true)]).toEqual(['a'])
    expect([...toggleKey(keySet(['a']), 'a')]).toEqual([])
  })
})

describe('errorHint for remote operations', () => {
  it('explains rejected and stale pushes', () => {
    expect(
      errorHint(' ! [rejected]        main -> main (fetch first)\nerror: failed to push'),
    ).toContain('Pull first')
    expect(errorHint(' ! [rejected]        main -> main (stale info)')).toContain('Someone pushed')
    expect(errorHint('fatal: Need to specify how to reconcile divergent branches.')).toContain(
      'pull.rebase',
    )
  })
})

describe('inWorkingTree', () => {
  const entry = (
    staged: StatusEntry['staged'],
    unstaged: StatusEntry['unstaged'],
    kind: StatusEntry['kind'] = { type: 'ordinary' },
  ) => ({ kind, path: 'a.txt', origPath: null, staged, unstaged, submodule: false }) as StatusEntry

  it('is true for a changed file', () => {
    expect(inWorkingTree(entry('unmodified', 'modified'))).toBe(true)
    expect(inWorkingTree(entry('added', 'unmodified'))).toBe(true)
    expect(inWorkingTree(entry('renamed', 'modified'))).toBe(true)
  })

  it('is false for a file that is deleted in the working tree, also when it is staged as added', () => {
    expect(inWorkingTree(entry('unmodified', 'deleted'))).toBe(false)
    expect(inWorkingTree(entry('added', 'deleted'))).toBe(false)
    expect(inWorkingTree(entry('modified', 'deleted'))).toBe(false)
  })

  it('is false for a staged deletion', () => {
    expect(inWorkingTree(entry('deleted', 'unmodified'))).toBe(false)
  })

  it('is false for a file that both sides of a conflict deleted', () => {
    expect(
      inWorkingTree(entry('unmerged', 'unmerged', { type: 'unmerged', conflict: 'bothDeleted' })),
    ).toBe(false)
    expect(
      inWorkingTree(entry('unmerged', 'unmerged', { type: 'unmerged', conflict: 'bothModified' })),
    ).toBe(true)
  })
})
