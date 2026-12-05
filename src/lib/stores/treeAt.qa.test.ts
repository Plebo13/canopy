import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import type { TreeEntry } from '../api/history'
import { TreeAt } from './treeAt.svelte'

const f = (path: string): TreeEntry => ({
  name: path.split('/').pop()!,
  path,
  kind: 'file',
  size: 3,
})
const d = (path: string): TreeEntry => ({ name: path, path, kind: 'folder', size: null })

afterEach(() => clearMocks())

/** The answer of `tree_list`. */
const list = (entries: unknown[]) => ({ entries, truncated: false })

describe('TreeAt (QA probes)', () => {
  it('Retry after a failed commit change loads the commit again', async () => {
    let fail = false
    const calls: string[] = []
    mockIPC((cmd, args) => {
      if (cmd !== 'tree_list') return null
      const a = args as { commit: string; dir: string }
      calls.push(`${a.commit}:${a.dir}`)
      if (a.commit === 'c2' && fail) throw new Error('fatal: bad object c2')
      return list([f(`${a.commit}.txt`)])
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    fail = true
    await store.show('c2')
    expect(store.error).toContain('bad object')
    fail = false
    // The pane calls `show(hash)` from its Retry button.
    await store.show('c2')
    expect(calls).toEqual(['c1:', 'c2:', 'c2:'])
    expect(store.error).toBeNull()
    expect(store.entries.map((e) => e.path)).toEqual(['c2.txt'])
  })

  it('does not apply a slow folder answer of an older commit', async () => {
    let release!: () => void
    const gate = new Promise<void>((r) => (release = r))
    mockIPC(async (cmd, args) => {
      if (cmd !== 'tree_list') return null
      const a = args as { commit: string; dir: string }
      if (a.dir === '') return list([d('src')])
      if (a.commit === 'c1') await gate
      return list([f(`src/${a.commit}.txt`)])
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.setExpanded('src', true)
    const slow = store.loadFolder('src')
    await store.show('c2')
    release()
    await slow
    expect(store.entries.map((e) => e.path).sort()).toEqual(['src', 'src/c2.txt'])
  })

  it('sends names with #, spaces, a leading dash and non-ASCII unchanged', async () => {
    const names = ['-rf', 'a b.txt', '#1.md', 'Über/ümlaut ✓.txt', 'x\ny.txt']
    const seen: string[] = []
    mockIPC((cmd, args) => {
      const a = args as { dir?: string; path?: string }
      if (cmd === 'tree_list')
        return list(a.dir === '' ? [d('Über'), ...names.slice(0, 3).map(f)] : [f(names[3])])
      if (cmd === 'file_at') {
        seen.push(a.path!)
        return { text: 'x', binary: false, size: 1, truncated: false }
      }
      return null
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    for (const n of names.slice(0, 3)) {
      store.select(n)
      await Promise.resolve()
    }
    expect(seen).toEqual(['-rf', 'a b.txt', '#1.md'])
  })

  it('a link is read as a file (its target text), never followed', async () => {
    const seen: string[] = []
    mockIPC((cmd, args) => {
      const a = args as { path?: string }
      if (cmd === 'tree_list') return list([{ name: 'l', path: 'l', kind: 'link', size: 9 }])
      if (cmd === 'file_at') {
        seen.push(a.path!)
        return { text: '../../etc', binary: false, size: 9, truncated: false }
      }
      return null
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.select('l')
    await new Promise((r) => setTimeout(r))
    expect(seen).toEqual(['l'])
    expect(store.blob?.text).toBe('../../etc')
  })

  it('selecting a file during a commit change does not show a blob of the wrong commit', async () => {
    let release!: () => void
    const gate = new Promise<void>((r) => (release = r))
    mockIPC(async (cmd, args) => {
      const a = args as { commit: string; path?: string }
      if (cmd === 'tree_list') {
        if (a.commit === 'c2') await gate
        return list([f('a.txt')])
      }
      if (cmd === 'file_at')
        return { text: `${a.commit}`, binary: false, size: 2, truncated: false }
      return null
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    const p = store.show('c2')
    store.select('a.txt') // the user clicks in the old tree while c2 loads
    await new Promise((r) => setTimeout(r))
    release()
    await p
    await new Promise((r) => setTimeout(r))
    expect(store.blob?.text).toBe('c2')
  })
})
