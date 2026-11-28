import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import type { Commit } from '../api/history'
import { History } from './history.svelte'

const commit = (n: number): Commit => ({
  hash: n.toString(16).padStart(40, '0'),
  parents: [],
  authorName: 'Ana',
  authorEmail: 'ana@example.invalid',
  authorTime: 0,
  committerName: 'Ana',
  committerEmail: 'ana@example.invalid',
  commitTime: 0,
  subject: `commit ${n}`,
  refs: [],
})

/** Fake backend with `total` commits, served in pages. */
function mockBackend(total: number) {
  const calls: string[] = []
  let offset = 0
  mockIPC((cmd, args) => {
    calls.push(cmd)
    const a = args as Record<string, number>
    if (cmd === 'log_open') return 7
    if (cmd === 'log_next') {
      const commits = Array.from({ length: Math.min(a.count, total - offset) }, (_, i) =>
        commit(offset + i),
      )
      offset += commits.length
      return { commits, done: offset >= total }
    }
    if (cmd === 'head_commit') return commit(0).hash
    if (cmd === 'commit_details') {
      const hash = (args as Record<string, string>).hash
      return {
        hash,
        parents: [],
        message: 'm',
        files: [{ kind: 'modified', path: 'shared.txt', oldPath: null }],
        filesTruncated: false,
      }
    }
    if (cmd === 'commit_file_diff') {
      const { commit: hash, path } = args as Record<string, string>
      return { binary: false, truncated: false, hunks: [], tag: `${hash}:${path}` }
    }
    return null
  })
  return calls
}

afterEach(() => clearMocks())

describe('History', () => {
  it('loads the first page and selects the newest commit', async () => {
    mockBackend(5)
    const history = new History('/repo')

    await history.reload()

    expect(history.commits).toHaveLength(5)
    expect(history.done).toBe(true)
    expect(history.selectedCommit?.subject).toBe('commit 0')
  })

  it('loads more pages on request until done', async () => {
    mockBackend(450)
    const history = new History('/repo')

    await history.reload()
    expect(history.commits).toHaveLength(300)
    expect(history.done).toBe(false)

    await history.loadMore()
    expect(history.commits).toHaveLength(450)
    expect(history.done).toBe(true)
  })

  it('does not reload when HEAD did not move', async () => {
    const calls = mockBackend(3)
    const history = new History('/repo')
    await history.reload()

    await history.checkForChanges()

    expect(calls.filter((c) => c === 'log_open')).toHaveLength(1)
  })

  it('closes its stream on dispose', async () => {
    const calls = mockBackend(1000)
    const history = new History('/repo')
    await history.reload()

    history.dispose()

    expect(calls).toContain('log_close')
  })
})

const settle = () => new Promise((resolve) => setTimeout(resolve, 120))

describe('History file diffs', () => {
  it('keeps the selected file when another commit is selected', async () => {
    const calls = mockBackend(3)
    const history = new History('/repo')
    await history.reload()
    await settle()

    history.selectFile({ kind: 'modified', path: 'shared.txt', oldPath: null })
    await settle()
    expect((history.diff as unknown as { tag: string }).tag).toBe(`${commit(0).hash}:shared.txt`)

    history.select(1)
    await settle()
    expect(history.selectedFile?.path).toBe('shared.txt')
    expect((history.diff as unknown as { tag: string }).tag).toBe(`${commit(1).hash}:shared.txt`)

    // Going back uses the cache instead of asking Git again.
    const before = calls.filter((c) => c === 'commit_file_diff').length
    history.select(0)
    await settle()
    expect(calls.filter((c) => c === 'commit_file_diff')).toHaveLength(before)
  })
})
