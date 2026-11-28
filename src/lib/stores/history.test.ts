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
