import { describe, expect, it } from 'vitest'
import {
  buildTree,
  fileKey,
  filesUnder,
  findByPrefix,
  flattenList,
  flattenTree,
  fromChangeKind,
  fromEntryState,
  hasLazyFolders,
  parentIndex,
  selectionState,
  selectRows,
  splitPath,
  withChildren,
  withLoadError,
  type FolderNode,
  type TreeEntry,
  type TreeNode,
} from './fileTree'

const files = (...paths: string[]): TreeEntry[] => paths.map((path) => ({ path }))
const names = (nodes: TreeNode[]) => nodes.map((n) => (n.kind === 'folder' ? `${n.name}/` : n.name))
const expandAll = () => true

describe('splitPath', () => {
  it('splits at / and \\ and drops empty segments', () => {
    expect(splitPath('a/b\\c')).toEqual(['a', 'b', 'c'])
    expect(splitPath('/a//b/')).toEqual(['a', 'b'])
    expect(splitPath('')).toEqual([])
  })
})

describe('buildTree', () => {
  it('puts files into folders and lists folders before files', () => {
    const root = buildTree(files('b.txt', 'src/z.rs', 'a.txt', 'src/a.rs', 'docs/x.md'))
    expect(names(root.children)).toEqual(['docs/', 'src/', 'a.txt', 'b.txt'])
    const src = root.children[1] as FolderNode
    expect(names(src.children)).toEqual(['a.rs', 'z.rs'])
  })

  it('sorts numbers naturally', () => {
    const root = buildTree(files('f10.txt', 'f2.txt', 'f1.txt'))
    expect(names(root.children)).toEqual(['f1.txt', 'f2.txt', 'f10.txt'])
  })

  it('builds deep paths', () => {
    const deep = Array.from({ length: 60 }, (_, i) => `d${i}`).join('/')
    const root = buildTree(files(`${deep}/leaf.txt`))
    let node: FolderNode = root
    for (let i = 0; i < 60; i++) {
      expect(node.children).toHaveLength(1)
      node = node.children[0] as FolderNode
      expect(node.kind).toBe('folder')
      expect(node.name).toBe(`d${i}`)
    }
    expect(node.path).toBe(deep)
    expect(node.children[0]).toMatchObject({
      kind: 'file',
      name: 'leaf.txt',
      path: `${deep}/leaf.txt`,
    })
  })

  it('keeps the status of each file', () => {
    const root = buildTree([
      { path: 'a/new.txt', status: 'added' },
      { path: 'a/old.txt', status: 'deleted' },
      { path: 'a/same.txt' },
    ])
    const a = root.children[0] as FolderNode
    expect(a.children.map((c) => (c.kind === 'file' ? c.status : 'folder'))).toEqual([
      'added',
      'deleted',
      undefined,
    ])
  })

  it('keeps the old path of a rename at the new path', () => {
    const root = buildTree([{ path: 'new/name.txt', oldPath: 'old/name.txt', status: 'renamed' }])
    expect(names(root.children)).toEqual(['new/'])
    const file = (root.children[0] as FolderNode).children[0]
    expect(file).toMatchObject({ kind: 'file', status: 'renamed', oldPath: 'old/name.txt' })
  })

  it('treats Windows separators as folder separators and keeps the given path as id', () => {
    const root = buildTree(files('src\\ui\\App.svelte', 'src/ui/Main.svelte'))
    expect(names(root.children)).toEqual(['src/'])
    const ui = (root.children[0] as FolderNode).children[0] as FolderNode
    expect(ui.path).toBe('src/ui')
    expect(ui.children).toMatchObject([
      { name: 'App.svelte', path: 'src/ui/App.svelte', id: 'src\\ui\\App.svelte' },
      { name: 'Main.svelte', id: 'src/ui/Main.svelte' },
    ])
  })

  it('ignores entries without a path', () => {
    expect(buildTree(files('', '/', 'a')).children).toHaveLength(1)
  })

  it('keeps a file and a folder with the same name', () => {
    const root = buildTree(files('a', 'a/b'))
    expect(names(root.children)).toEqual(['a/', 'a'])
  })

  it('shows empty folders from folder entries', () => {
    const root = buildTree([{ path: 'empty', folder: true }, ...files('x')])
    expect(names(root.children)).toEqual(['empty/', 'x'])
  })

  it('builds 5000 entries fast and keeps all of them', () => {
    const entries = Array.from({ length: 5000 }, (_, i) => ({
      path: `pkg${i % 50}/mod${i % 7}/file${i}.ts`,
    }))
    const start = performance.now()
    const root = buildTree(entries)
    const rows = flattenTree(root, expandAll)
    const elapsed = performance.now() - start
    expect(filesUnder(root)).toHaveLength(5000)
    expect(rows.filter((r) => r.kind === 'file')).toHaveLength(5000)
    expect(root.children).toHaveLength(50)
    expect(elapsed).toBeLessThan(1000)
  })
})

describe('lazy folders', () => {
  const start: TreeEntry[] = [
    { path: 'src', folder: true, loaded: false },
    { path: 'docs', folder: true, loaded: false },
    { path: 'README.md' },
  ]

  it('marks a folder as not loaded', () => {
    const root = buildTree(start)
    expect(root.children.map((c) => c.kind === 'folder' && c.loaded)).toEqual([false, false, false])
    expect(hasLazyFolders(start)).toBe(true)
  })

  it('shows a loading row below an expanded folder until the children arrive', () => {
    const rows = flattenTree(buildTree(start), (f) => f.path === 'src')
    // docs, src, the loading row of src, README.md
    expect(rows.map((r) => r.kind)).toEqual(['folder', 'folder', 'loading', 'file'])
    expect(rows[2]).toMatchObject({ kind: 'loading', depth: 1 })
    // A collapsed folder has no loading row.
    expect(flattenTree(buildTree(start), () => false).map((r) => r.kind)).toEqual([
      'folder',
      'folder',
      'file',
    ])
  })

  it('adds the children to the lazy folder and clears the loading row', () => {
    const next = withChildren(start, 'src', [
      { path: 'src/lib', folder: true, loaded: false },
      { path: 'src/main.rs', status: 'modified' },
    ])
    expect(start).toHaveLength(3) // not changed
    expect(hasLazyFolders(next)).toBe(true) // docs and src/lib are still lazy
    const root = buildTree(next)
    const src = root.children.find((c) => c.name === 'src') as FolderNode
    expect(src.loaded).toBe(true)
    expect(names(src.children)).toEqual(['lib/', 'main.rs'])
    const rows = flattenTree(root, (f) => f.path === 'src' || f.path === 'src/lib')
    expect(rows.map((r) => `${r.kind}:${r.depth}`)).toEqual([
      'folder:0', // docs
      'folder:0', // src
      'folder:1', // src/lib
      'loading:2',
      'file:1', // src/main.rs
      'file:0', // README.md
    ])
  })

  it('adds children of a folder that was not in the input', () => {
    const next = withChildren([], 'a\\b', files('a/b/c.txt'))
    const root = buildTree(next)
    const b = (root.children[0] as FolderNode).children[0] as FolderNode
    expect(b.loaded).toBe(true)
    expect(names(b.children)).toEqual(['c.txt'])
  })

  it('shows an error row with the message after a failed load, then loads again', () => {
    const failed = withLoadError(start, 'src', 'fatal: Not a valid object name')
    const rows = flattenTree(buildTree(failed), (f) => f.path === 'src')
    expect(rows[2]).toMatchObject({
      kind: 'error',
      folder: { error: 'fatal: Not a valid object name' },
    })
    const retried = withChildren(failed, 'src', files('src/a.rs'))
    const src = buildTree(retried).children.find((c) => c.name === 'src') as FolderNode
    expect(src).toMatchObject({ loaded: true, error: null })
  })
})

describe('flattenTree and flattenList', () => {
  const root = buildTree(files('a/b/1.txt', 'a/2.txt', '3.txt'))

  it('lists the rows with depth and position among siblings', () => {
    const rows = flattenTree(root, expandAll)
    expect(
      rows.map(
        (r) =>
          `${r.depth}:${r.kind === 'file' ? r.node.name : r.kind === 'folder' ? r.node.name + '/' : r.kind}`,
      ),
    ).toEqual(['0:a/', '1:b/', '2:1.txt', '1:2.txt', '0:3.txt'])
    expect(rows[0]).toMatchObject({ pos: { index: 1, size: 2 } })
    expect(rows[4]).toMatchObject({ pos: { index: 2, size: 2 } })
  })

  it('hides the children of a collapsed folder', () => {
    const rows = flattenTree(root, (f) => f.path !== 'a/b')
    expect(rows.map((r) => r.key)).toEqual(['d:a', 'd:a/b', fileKey('a/2.txt'), fileKey('3.txt')])
  })

  it('lists all files sorted by path in list mode', () => {
    expect(flattenList(root).map((f) => f.path)).toEqual(['3.txt', 'a/2.txt', 'a/b/1.txt'])
  })
})

describe('selection', () => {
  const root = buildTree(files('a/1.txt', 'a/b/2.txt', 'c.txt', 'd.txt'))
  const rows = flattenTree(root, expandAll)
  // 0 a/, 1 a/b/, 2 a/b/2.txt, 3 a/1.txt, 4 c.txt, 5 d.txt
  const keys = rows.map((r) => r.key)

  it('has the expected row order', () => {
    expect(keys).toEqual([
      'd:a',
      'd:a/b',
      fileKey('a/b/2.txt'),
      fileKey('a/1.txt'),
      fileKey('c.txt'),
      fileKey('d.txt'),
    ])
  })

  it('selects all files in a selected folder', () => {
    const next = selectRows(rows, new Set(), 0, 'single', 0)
    expect([...next].sort()).toEqual(['a/1.txt', 'a/b/2.txt'])
    expect(selectionState(rows[0].kind === 'folder' ? rows[0].node : root, next)).toBe('all')
  })

  it('replaces the selection on a single select', () => {
    const next = selectRows(rows, new Set(['c.txt']), 5, 'single', 0)
    expect([...next]).toEqual(['d.txt'])
  })

  it('adds and removes a folder with toggle', () => {
    const added = selectRows(rows, new Set(['c.txt']), 1, 'toggle', 0)
    expect([...added].sort()).toEqual(['a/b/2.txt', 'c.txt'])
    const removed = selectRows(rows, added, 1, 'toggle', 0)
    expect([...removed]).toEqual(['c.txt'])
    // A folder with only some files selected is selected completely first.
    const some = selectRows(rows, new Set(['a/1.txt']), 0, 'toggle', 0)
    expect([...some].sort()).toEqual(['a/1.txt', 'a/b/2.txt'])
  })

  it('selects a range in either direction', () => {
    const down = selectRows(rows, new Set(), 4, 'range', 2)
    expect([...down].sort()).toEqual(['a/1.txt', 'a/b/2.txt', 'c.txt'])
    const up = selectRows(rows, new Set(), 2, 'range', 4)
    expect([...up].sort()).toEqual(['a/1.txt', 'a/b/2.txt', 'c.txt'])
  })

  it('reports all, some and none for a folder', () => {
    const a = root.children[0] as FolderNode
    expect(selectionState(a, new Set())).toBe('none')
    expect(selectionState(a, new Set(['a/1.txt']))).toBe('some')
    expect(selectionState(a, new Set(['a/1.txt', 'a/b/2.txt', 'c.txt']))).toBe('all')
  })

  it('ignores loading rows in a range', () => {
    const lazy = flattenTree(
      buildTree([{ path: 'x', folder: true, loaded: false }, ...files('y')]),
      expandAll,
    )
    expect(lazy.map((r) => r.kind)).toEqual(['folder', 'loading', 'file'])
    expect([...selectRows(lazy, new Set(), 2, 'range', 0)]).toEqual(['y'])
  })
})

describe('navigation helpers', () => {
  const rows = flattenTree(
    buildTree(files('a/b/1.txt', 'a/2.txt', 'Zed.txt', 'zoo.txt')),
    expandAll,
  )

  it('finds the parent folder row', () => {
    expect(parentIndex(rows, 2)).toBe(1) // 1.txt -> b/
    expect(parentIndex(rows, 1)).toBe(0) // b/ -> a/
    expect(parentIndex(rows, 3)).toBe(0) // 2.txt -> a/
    expect(parentIndex(rows, 0)).toBe(-1)
  })

  it('finds a row by name prefix, ignoring case, and wraps around', () => {
    expect(findByPrefix(rows, 0, 'z')).toBe(4)
    expect(findByPrefix(rows, 4, 'z')).toBe(5)
    expect(findByPrefix(rows, 5, 'z')).toBe(4)
    expect(findByPrefix(rows, 0, 'q')).toBe(-1)
  })
})

describe('status mapping', () => {
  it('maps working tree states and commit change kinds', () => {
    expect(fromEntryState('unmodified')).toBeUndefined()
    expect(fromEntryState('untracked')).toBe('untracked')
    expect(fromChangeKind('other')).toBeUndefined()
    expect(fromChangeKind('renamed')).toBe('renamed')
  })
})

describe('truncated folders', () => {
  it('adds a note row after the last child of a cut folder', () => {
    const root = buildTree([
      { path: 'big', folder: true, truncated: true },
      { path: 'big/a.ts' },
      { path: 'big/b.ts' },
      { path: 'z.ts' },
    ])
    const rows = flattenTree(root, () => true)
    expect(rows.map((r) => r.kind)).toEqual(['folder', 'file', 'file', 'truncated', 'file'])
    expect(rows[3]).toMatchObject({ kind: 'truncated', depth: 1 })
  })

  it('adds the note of the top folder at the end', () => {
    const root = buildTree([{ path: '', folder: true, truncated: true }, { path: 'a.ts' }])
    const rows = flattenTree(root, () => true)
    expect(rows.map((r) => r.kind)).toEqual(['file', 'truncated'])
    expect(rows[1]).toMatchObject({ depth: 0 })
  })

  it('adds no note for a normal folder or a collapsed one', () => {
    const root = buildTree([
      { path: 'big', folder: true, truncated: true },
      { path: 'big/a.ts' },
      { path: 'ok', folder: true },
      { path: 'ok/a.ts' },
    ])
    expect(flattenTree(root, (f) => f.path === 'ok').map((r) => r.kind)).toEqual([
      'folder',
      'folder',
      'file',
    ])
  })
})
