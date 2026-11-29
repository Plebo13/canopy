import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import type { FileCommit } from '../api/files'
import { FileHistory } from './fileHistory.svelte'

const commit = (n: number, path: string, oldPath: string | null = null): FileCommit => ({
  hash: n.toString(16).padStart(40, '0'),
  parents: [(n + 1).toString(16).padStart(40, '0')],
  authorName: 'Ana',
  authorEmail: 'ana@example.invalid',
  authorTime: 0,
  committerName: 'Ana',
  committerEmail: 'ana@example.invalid',
  commitTime: 0,
  subject: `commit ${n}`,
  refs: [],
  path,
  oldPath,
  change: oldPath ? 'renamed' : 'modified',
})

afterEach(() => clearMocks())

describe('FileHistory', () => {
  it('loads the history and asks for the diff with the path of each commit', async () => {
    const diffs: Record<string, unknown>[] = []
    mockIPC((cmd, args) => {
      if (cmd === 'file_log_open') return 3
      if (cmd === 'file_log_next') {
        return { commits: [commit(1, 'new.txt', 'old.txt'), commit(2, 'old.txt')], done: true }
      }
      if (cmd === 'commit_file_diff') {
        diffs.push(args as Record<string, unknown>)
        return { binary: false, truncated: false, hunks: [] }
      }
      return null
    })
    const history = new FileHistory('/repo', 'new.txt')
    await history.reload()
    expect(history.commits).toHaveLength(2)
    expect(history.done).toBe(true)

    history.select(1)
    await new Promise((r) => setTimeout(r, 0))
    expect(diffs.at(-1)).toMatchObject({ path: 'old.txt', oldPath: null })
    expect(diffs[0]).toMatchObject({ path: 'new.txt', oldPath: 'old.txt' })
  })
})

describe('blameRuns', () => {
  it('groups neighbor lines of one commit', async () => {
    const { blameRuns } = await import('./blame.svelte')
    const line = (commit: number) => ({ commit, line: 0, origLine: 0, text: '' })
    const runs = blameRuns({
      commits: [],
      lines: [line(0), line(0), line(1), line(0)],
      truncated: false,
    })
    expect(runs).toEqual([
      { start: 0, length: 2, commit: 0 },
      { start: 2, length: 1, commit: 1 },
      { start: 3, length: 1, commit: 0 },
    ])
  })
})
