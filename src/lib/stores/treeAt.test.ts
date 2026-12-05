import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import type { FileBlob, TreeEntry } from '../api/history'
import { TreeAt } from './treeAt.svelte'

const file = (path: string, size = 10): TreeEntry => ({
  name: path.split('/').pop()!,
  path,
  kind: 'file',
  size,
})
const folder = (path: string): TreeEntry => ({
  name: path.split('/').pop()!,
  path,
  kind: 'folder',
  size: null,
})

type Tree = Record<string, TreeEntry[]>

/** The trees by commit. A commit that has no entry for a folder lists it as empty. */
function mockBackend(
  trees: Record<string, Tree>,
  fail: Record<string, string> = {},
  cut: string[] = [],
) {
  const calls: { cmd: string; commit: string; path: string }[] = []
  mockIPC((cmd, args) => {
    const a = args as { commit: string; dir?: string; path?: string }
    if (cmd === 'tree_list') {
      calls.push({ cmd, commit: a.commit, path: a.dir! })
      if (fail[a.dir!]) throw new Error(fail[a.dir!])
      return { entries: trees[a.commit]?.[a.dir!] ?? [], truncated: cut.includes(a.dir!) }
    }
    if (cmd === 'file_at') {
      calls.push({ cmd, commit: a.commit, path: a.path! })
      if (fail[a.path!]) throw new Error(fail[a.path!])
      const blob: FileBlob = {
        text: `${a.commit}:${a.path}`,
        binary: false,
        size: 20,
        truncated: false,
      }
      return blob
    }
    return null
  })
  return calls
}

const listCalls = (calls: { cmd: string; commit: string; path: string }[]) =>
  calls.filter((c) => c.cmd === 'tree_list').map((c) => `${c.commit}:${c.path}`)

const paths = (store: TreeAt) => store.entries.map((e) => e.path).sort()

afterEach(() => clearMocks())

describe('TreeAt', () => {
  it('loads only the top folder at first', async () => {
    const calls = mockBackend({
      c1: { '': [folder('src'), file('README.md')], src: [file('src/a.ts')] },
    })
    const store = new TreeAt('/repo')
    await store.show('c1')

    expect(listCalls(calls)).toEqual(['c1:'])
    expect(store.entries).toEqual([
      { path: 'src', folder: true, loaded: false, error: null },
      { path: 'README.md' },
    ])
    expect(store.loading).toBe(false)
  })

  it('loads a folder when it opens, and not twice', async () => {
    const calls = mockBackend({
      c1: { '': [folder('src')], src: [file('src/a.ts')] },
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    await store.loadFolder('src')

    expect(paths(store)).toEqual(['src', 'src/a.ts'])
    expect(store.entries.find((e) => e.path === 'src')).toMatchObject({ loaded: true })

    // Show the same commit again: nothing loads.
    await store.show('c1')
    expect(listCalls(calls)).toEqual(['c1:', 'c1:src'])
  })

  it('keeps the full message of a failed folder, and loads it again on retry', async () => {
    const fail: Record<string, string> = { src: 'fatal: not a tree object\nsecond line' }
    mockBackend({ c1: { '': [folder('src')], src: [file('src/a.ts')] } }, fail)
    const store = new TreeAt('/repo')
    await store.show('c1')
    await store.loadFolder('src')

    expect(store.entries.find((e) => e.path === 'src')).toMatchObject({
      loaded: false,
      error: 'fatal: not a tree object\nsecond line',
    })

    delete fail.src
    await store.loadFolder('src')
    expect(store.entries.find((e) => e.path === 'src')).toMatchObject({ loaded: true, error: null })
  })

  it('shows the full message when the top folder fails', async () => {
    mockBackend({}, { '': 'fatal: bad object c1' })
    const store = new TreeAt('/repo')
    await store.show('c1')
    expect(store.error).toBe('fatal: bad object c1')
    expect(store.loading).toBe(false)
  })

  it('serves a folder of an earlier commit from the cache', async () => {
    const calls = mockBackend({
      c1: { '': [folder('src')], src: [file('src/a.ts')] },
      c2: { '': [folder('src')], src: [file('src/b.ts')] },
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.setExpanded('src', true)
    await store.loadFolder('src')
    await store.show('c2')
    expect(paths(store)).toEqual(['src', 'src/b.ts'])

    await store.show('c1')
    expect(paths(store)).toEqual(['src', 'src/a.ts'])
    // c1 top, c1 src, c2 top, c2 src. The second visit of c1 calls nothing.
    expect(listCalls(calls)).toEqual(['c1:', 'c1:src', 'c2:', 'c2:src'])
  })

  it('keeps the open folders when another commit is shown', async () => {
    const calls = mockBackend({
      c1: {
        '': [folder('src')],
        src: [folder('src/deep'), file('src/a.ts')],
        'src/deep': [file('src/deep/x')],
      },
      c2: { '': [folder('src')], src: [folder('src/deep')], 'src/deep': [file('src/deep/y')] },
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    for (const dir of ['src', 'src/deep']) {
      store.setExpanded(dir, true)
      await store.loadFolder(dir)
    }
    await store.show('c2')

    expect(paths(store)).toEqual(['src', 'src/deep', 'src/deep/y'])
    expect(listCalls(calls).slice(-3)).toEqual(['c2:', 'c2:src', 'c2:src/deep'])
  })

  it('does not load a folder that the user closed', async () => {
    const calls = mockBackend({
      c1: { '': [folder('src')], src: [file('src/a.ts')] },
      c2: { '': [folder('src')], src: [file('src/a.ts')] },
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.setExpanded('src', true)
    await store.loadFolder('src')
    store.setExpanded('src', false)
    await store.show('c2')

    expect(listCalls(calls)).toEqual(['c1:', 'c1:src', 'c2:'])
    expect(store.entries.find((e) => e.path === 'src')).toMatchObject({ loaded: false })
  })

  it('loads the file of the selection', async () => {
    mockBackend({ c1: { '': [file('a.txt')] } })
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.select('a.txt')
    expect(store.blobLoading).toBe(true)
    await vi_flush()

    expect(store.blob?.text).toBe('c1:a.txt')
    expect(store.blobLoading).toBe(false)
  })

  it('keeps the selected file when the next commit has it', async () => {
    const calls = mockBackend({
      c1: { '': [folder('src')], src: [file('src/a.ts')] },
      c2: { '': [folder('src')], src: [file('src/a.ts'), file('src/b.ts')] },
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.setExpanded('src', true)
    await store.loadFolder('src')
    store.select('src/a.ts')
    await vi_flush()

    await store.show('c2')
    await vi_flush()
    expect(store.selectedPath).toBe('src/a.ts')
    expect(store.vanished).toBeNull()
    expect(store.blob?.text).toBe('c2:src/a.ts')
    expect(calls.filter((c) => c.cmd === 'file_at').map((c) => c.commit)).toEqual(['c1', 'c2'])
  })

  it('finds the selected file in a folder that is closed', async () => {
    mockBackend({
      c1: { '': [folder('src')], src: [file('src/a.ts')] },
      c2: { '': [folder('src')], src: [file('src/a.ts')] },
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.setExpanded('src', true)
    await store.loadFolder('src')
    store.select('src/a.ts')
    store.setExpanded('src', false)

    await store.show('c2')
    await vi_flush()
    expect(store.selectedPath).toBe('src/a.ts')
  })

  it('clears the selection and says so when the next commit lacks the file', async () => {
    mockBackend({
      c1: { '': [file('a.txt')] },
      c2: { '': [file('b.txt')] },
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.select('a.txt')
    await vi_flush()

    await store.show('c2')
    expect(store.selectedPath).toBeNull()
    expect(store.blob).toBeNull()
    expect(store.vanished).toBe('a.txt')

    store.select('b.txt')
    expect(store.vanished).toBeNull()
  })

  it('drops the selection when its folder is gone', async () => {
    mockBackend({
      c1: { '': [folder('src')], src: [file('src/a.ts')] },
      c2: { '': [file('x')] },
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    await store.loadFolder('src')
    store.select('src/a.ts')
    await vi_flush()

    await store.show('c2')
    expect(store.selectedPath).toBeNull()
    expect(store.vanished).toBe('src/a.ts')
  })

  it('does not read a submodule', async () => {
    const calls = mockBackend({
      c1: { '': [{ name: 'sub', path: 'sub', kind: 'submodule', size: null }] },
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.select('sub')
    await vi_flush()

    expect(calls.filter((c) => c.cmd === 'file_at')).toEqual([])
    expect(store.selectedEntry?.kind).toBe('submodule')
    expect(store.blob).toBeNull()
  })

  it('shows the full message when a file fails, and ignores a late answer', async () => {
    const fail: Record<string, string> = { 'a.txt': 'fatal: bad blob\nmore' }
    mockBackend({ c1: { '': [file('a.txt'), file('b.txt')] } }, fail)
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.select('a.txt')
    await vi_flush()
    expect(store.blobError).toBe('fatal: bad blob\nmore')

    store.select('b.txt')
    store.select('a.txt')
    await vi_flush()
    expect(store.blobError).toBe('fatal: bad blob\nmore')
    expect(store.blob).toBeNull()
  })

  it('does not apply the answer of an older commit', async () => {
    let release!: () => void
    const gate = new Promise<void>((resolve) => (release = resolve))
    mockIPC(async (cmd, args) => {
      const a = args as { commit: string }
      if (cmd === 'tree_list') {
        if (a.commit === 'slow') await gate
        return {
          entries: [{ name: a.commit, path: a.commit, kind: 'file', size: 1 }],
          truncated: false,
        }
      }
      return null
    })
    const store = new TreeAt('/repo')
    const slow = store.show('slow')
    await store.show('fast')
    release()
    await slow

    expect(paths(store)).toEqual(['fast'])
    expect(store.commit).toBe('fast')
  })

  it('sends the exact bytes of a path that is not UTF-8', async () => {
    const seen: unknown[] = []
    mockIPC((cmd, args) => {
      if (cmd === 'tree_list') {
        return {
          entries: [{ name: '�', path: '�', pathBytes: [255], kind: 'file', size: 1 }],
          truncated: false,
        }
      }
      if (cmd === 'file_at') {
        seen.push((args as { pathBytes: unknown }).pathBytes)
        return { text: 'x', binary: false, size: 1, truncated: false }
      }
      return null
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    store.select('�')
    await vi_flush()
    expect(seen).toEqual([[255]])
  })
})

/** Lets pending promises settle. */
const vi_flush = () => new Promise((resolve) => setTimeout(resolve, 0))

describe('TreeAt with a folder that Git cut at 50,000 entries', () => {
  const tree: Tree = {
    '': [folder('big'), folder('small'), file('README.md')],
    big: [file('big/a.ts')],
    small: [file('small/a.ts')],
  }
  const flagOf = (store: TreeAt, path: string) =>
    store.entries.find((e) => e.path === path)?.truncated

  it('marks the cut folder and not a normal one', async () => {
    mockBackend({ c1: tree }, {}, ['big'])
    const store = new TreeAt('/repo')
    await store.show('c1')
    await store.loadFolder('big')
    await store.loadFolder('small')
    expect(flagOf(store, 'big')).toBe(true)
    expect(flagOf(store, 'small')).toBeUndefined()
  })

  it('marks the top folder with an entry for the path ""', async () => {
    mockBackend({ c1: tree }, {}, [''])
    const store = new TreeAt('/repo')
    await store.show('c1')
    expect(store.entries).toContainEqual({ path: '', folder: true, truncated: true })
  })

  it('does not mark a folder that is not loaded yet', async () => {
    mockBackend({ c1: tree }, {}, ['big'])
    const store = new TreeAt('/repo')
    await store.show('c1')
    expect(flagOf(store, 'big')).toBeUndefined()
  })

  it('keeps the mark when the lists come from the cache', async () => {
    const calls = mockBackend({ c1: tree, c2: tree }, {}, ['big'])
    const store = new TreeAt('/repo')
    await store.show('c1')
    await store.loadFolder('big')
    store.setExpanded('big', true)
    await store.show('c2')
    expect(flagOf(store, 'big')).toBe(true)
    // Back to c1: all lists come from the cache.
    const before = calls.length
    await store.show('c1')
    expect(flagOf(store, 'big')).toBe(true)
    expect(calls.length).toBe(before)
  })

  it('keeps the mark when one folder loads again from the cache', async () => {
    const calls = mockBackend({ c1: tree }, {}, ['big'])
    const store = new TreeAt('/repo')
    await store.show('c1')
    await store.loadFolder('big')
    await store.loadFolder('big')
    expect(listCalls(calls)).toEqual(['c1:', 'c1:big'])
    expect(flagOf(store, 'big')).toBe(true)
  })

  it('drops the mark when the next commit lists the folder in full', async () => {
    // `big` is cut in c1 only.
    mockIPC((cmd, args) => {
      const a = args as { commit: string; dir: string }
      if (cmd !== 'tree_list') return null
      return { entries: tree[a.dir] ?? [], truncated: a.commit === 'c1' && a.dir === 'big' }
    })
    const store = new TreeAt('/repo')
    await store.show('c1')
    await store.loadFolder('big')
    store.setExpanded('big', true)
    expect(flagOf(store, 'big')).toBe(true)
    await store.show('c2')
    expect(flagOf(store, 'big')).toBeUndefined()
    // Back to c1 from the cache: the mark comes back.
    await store.show('c1')
    expect(flagOf(store, 'big')).toBe(true)
  })

  it('marks a cut folder with spaces, "#" and non-ASCII characters in the path', async () => {
    const odd = '-a b#ü'
    mockBackend({ c1: { '': [folder(odd)], [odd]: [file(`${odd}/x.ts`)] } }, {}, [odd])
    const store = new TreeAt('/repo')
    await store.show('c1')
    await store.loadFolder(odd)
    expect(flagOf(store, odd)).toBe(true)
  })

  it('does not mark a folder with exactly 50,000 entries', async () => {
    // The backend sends `truncated: false` for it. The flag follows the backend.
    const entries = Array.from({ length: 50_000 }, (_, i) => file(`big/f${i}`))
    mockBackend({ c1: { '': [folder('big')], big: entries } })
    const store = new TreeAt('/repo')
    await store.show('c1')
    await store.loadFolder('big')
    expect(store.entries.filter((e) => e.path.startsWith('big/'))).toHaveLength(50_000)
    expect(flagOf(store, 'big')).toBeUndefined()
  })
})
