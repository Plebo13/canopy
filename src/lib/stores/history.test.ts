import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it, vi } from 'vitest'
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
function mockBackend(
  total: number,
  refs = { fingerprint: 'a' as string | Error },
  details = { fail: false },
) {
  const calls: string[] = []
  let offset = 0
  mockIPC((cmd, args) => {
    calls.push(cmd)
    if (cmd === 'ref_fingerprint') {
      if (refs.fingerprint instanceof Error) throw refs.fingerprint
      return refs.fingerprint
    }
    const a = args as Record<string, number>
    if (cmd === 'log_open') return 7
    if (cmd === 'log_next') {
      const commits = Array.from({ length: Math.min(a.count, total - offset) }, (_, i) =>
        commit(offset + i),
      )
      offset += commits.length
      return { commits, done: offset >= total }
    }
    if (cmd === 'commit_details') {
      if (details.fail) throw new Error('details failed')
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

  it('does not reload when no ref moved', async () => {
    const calls = mockBackend(3)
    const history = new History('/repo')
    await history.reload()

    await history.checkForChanges()

    expect(calls.filter((c) => c === 'log_open')).toHaveLength(1)
  })

  it('reloads when any ref moved, not only HEAD', async () => {
    const refs = { fingerprint: 'a' as string | Error }
    const calls = mockBackend(3, refs)
    const history = new History('/repo')
    await history.reload()

    refs.fingerprint = 'b'
    await history.checkForChanges()

    expect(calls.filter((c) => c === 'log_open')).toHaveLength(2)
  })

  it('clears a check error after the next good check', async () => {
    const refs = { fingerprint: 'a' as string | Error }
    mockBackend(3, refs)
    const history = new History('/repo')
    await history.reload()

    refs.fingerprint = new Error('git failed')
    await history.checkForChanges()
    expect(history.error).not.toBeNull()

    refs.fingerprint = 'a'
    await history.checkForChanges()
    expect(history.error).toBeNull()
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

describe('History select out of range', () => {
  afterEach(() => vi.useRealTimers())

  it.each([-1, 3])('clears an old details error on select(%i)', async (index) => {
    vi.useFakeTimers()
    mockBackend(3, { fingerprint: 'a' }, { fail: true })
    const history = new History('/repo')
    await history.reload()
    await vi.advanceTimersByTimeAsync(200)
    expect(history.detailsError).toContain('details failed')

    history.select(index)

    expect(history.detailsError).toBeNull()
    expect(history.details).toBeNull()
  })

  it('cancels the pending details timer', async () => {
    vi.useFakeTimers()
    const calls = mockBackend(3)
    const history = new History('/repo')
    await history.reload()
    await vi.advanceTimersByTimeAsync(200)
    const before = calls.filter((c) => c === 'commit_details').length

    history.select(1)
    history.select(99)
    await vi.advanceTimersByTimeAsync(200)

    expect(calls.filter((c) => c === 'commit_details')).toHaveLength(before)
    expect(history.selected).toBe(-1)
    expect(history.details).toBeNull()
  })
})
