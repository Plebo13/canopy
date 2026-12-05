import { afterEach, describe, expect, it } from 'vitest'
import type { LocalBranch, Refs, RemoteBranch } from './api/branches'
import {
  buildRows,
  DEFAULT_COLLAPSED,
  loadCollapsed,
  parentIndex,
  remoteCheckout,
  saveCollapsed,
  trackInfo,
} from './branches'

const local = (name: string, upstream: string | null = null): LocalBranch => ({
  name,
  refname: `refs/heads/${name}`,
  commit: 'c1',
  current: name === 'main',
  upstream: upstream
    ? { name: upstream, refname: `refs/remotes/${upstream}`, gone: false, ahead: 0, behind: 0 }
    : null,
})

const remoteBranch = (remote: string, name: string): RemoteBranch => ({
  name,
  shortName: `${remote}/${name}`,
  refname: `refs/remotes/${remote}/${name}`,
  commit: 'c2',
})

const refs: Refs = {
  head: { kind: 'branch', name: 'main' },
  headCommit: 'c1',
  branches: [local('feature/login'), local('main', 'origin/main')],
  remotes: [
    {
      name: 'origin',
      fetchUrls: [],
      pushUrls: [],
      branches: [remoteBranch('origin', 'main'), remoteBranch('origin', 'feature/login')],
    },
    { name: 'fork', fetchUrls: [], pushUrls: [], branches: [remoteBranch('fork', 'wip')] },
  ],
  tags: [{ name: 'v1.0', refname: 'refs/tags/v1.0', commit: 'c1', annotated: true }],
}

const keys = (rows: ReturnType<typeof buildRows>) => rows.map((r) => r.key)

describe('buildRows', () => {
  it('lists all sections and leaves collapsed lists closed', () => {
    const rows = buildRows(refs, '', new Set(['section:tags', 'remote:fork']))
    expect(keys(rows)).toEqual([
      'section:branches',
      'folder:branches:feature',
      'branch:refs/heads/feature/login',
      'branch:refs/heads/main',
      'section:remotes',
      'remote:origin',
      'folder:remote:origin:feature',
      'rref:refs/remotes/origin/feature/login',
      'rref:refs/remotes/origin/main',
      'remote:fork',
      'section:tags',
      'section:stashes',
    ])
  })

  it('lists stashes, and worktrees only when there is more than the main one', () => {
    const stash = { index: 0, commit: 's1', time: 0, message: 'On main: wip' }
    const tree = (path: string, main: boolean) => ({
      path,
      main,
      head: 'c1',
      branch: main ? 'main' : 'x',
      bare: false,
      locked: null,
      prunable: null,
    })
    const one = buildRows(refs, '', new Set(), { stashes: [stash], worktrees: [tree('/r', true)] })
    expect(keys(one)).toContain('stash:s1')
    expect(keys(one)).not.toContain('section:worktrees')

    const two = buildRows(refs, '', new Set(), {
      stashes: [],
      worktrees: [tree('/r', true), tree('/r-x', false)],
    })
    expect(keys(two).slice(-3)).toEqual(['section:worktrees', 'worktree:/r', 'worktree:/r-x'])
  })

  it('filters by name, ignores case and opens every list', () => {
    const rows = buildRows(refs, 'LOGIN', new Set(['section:branches', 'remote:origin']))
    expect(keys(rows)).toEqual([
      'section:branches',
      'folder:branches:feature',
      'branch:refs/heads/feature/login',
      'section:remotes',
      'remote:origin',
      'folder:remote:origin:feature',
      'rref:refs/remotes/origin/feature/login',
      'section:tags',
      'section:stashes',
    ])
  })

  it('shows all branches of a remote whose name matches', () => {
    const rows = buildRows(refs, 'fork', new Set())
    expect(keys(rows)).toContain('rref:refs/remotes/fork/wip')
  })

  it('caps long lists with a row that counts the rest', () => {
    const many = { ...refs, branches: Array.from({ length: 5 }, (_, i) => local(`b${i}`)) }
    const rows = buildRows(many, '', new Set(), undefined, 3)
    const more = rows.find((r) => r.kind === 'more')
    expect(more).toMatchObject({ key: 'more:branches', hidden: 2 })
  })
})

const withBranches = (...names: string[]): Refs => ({
  ...refs,
  branches: names.map((name) => local(name)),
  remotes: [],
})

/** The rows as `level name` text: `2 folder:renovate`, `3 renovate/x`. */
const outline = (rows: ReturnType<typeof buildRows>) =>
  rows
    .filter((r) => r.kind === 'folder' || r.kind === 'branch' || r.kind === 'more')
    .map((r) => {
      if (r.kind === 'folder') return `${r.level} ${r.name}/ (${r.count})`
      if (r.kind === 'branch') return `${r.level} ${r.label}`
      return `${r.level} more ${r.hidden}`
    })

describe('buildRows: folders', () => {
  it('groups names at every slash, folders first', () => {
    const rows = buildRows(
      withBranches('main', 'renovate/a', 'renovate/deps/b', 'renovate/deps/c', 'zed', 'dev'),
      '',
      new Set(),
    )
    expect(outline(rows)).toEqual([
      '2 renovate/ (3)',
      '3 deps/ (2)',
      '4 b',
      '4 c',
      '3 a',
      '2 main',
      '2 zed',
      '2 dev',
    ])
    const leaf = rows.find((r) => r.key === 'branch:refs/heads/renovate/deps/b')
    // The full name stays on the branch: menus and checkout use it.
    expect(leaf).toMatchObject({ label: 'b', branch: { name: 'renovate/deps/b' } })
  })

  it('hides the content of a collapsed folder, and only that', () => {
    const names = withBranches('a/x', 'a/b/y', 'a/b/z', 'c')
    const rows = buildRows(names, '', new Set(['folder:branches:a/b']))
    expect(outline(rows)).toEqual(['2 a/ (3)', '3 b/ (2)', '3 x', '2 c'])
    const none = buildRows(names, '', new Set(['folder:branches:a']))
    expect(outline(none)).toEqual(['2 a/ (3)', '2 c'])
  })

  it('opens every folder when a filter is set, and shows only matches', () => {
    const names = withBranches('a/x', 'a/b/y', 'a/b/z', 'c')
    const rows = buildRows(names, 'y', new Set(['folder:branches:a', 'folder:branches:a/b']))
    expect(outline(rows)).toEqual(['2 a/ (1)', '3 b/ (1)', '4 y'])
  })

  it('matches the filter against the full name, folder part included', () => {
    const rows = buildRows(
      withBranches('renovate/a', 'renovate/b', 'other/c'),
      'RENOVATE',
      new Set(),
    )
    expect(outline(rows)).toEqual(['2 renovate/ (2)', '3 a', '3 b'])
  })

  it('keeps a branch and a folder with the same name apart', () => {
    const rows = buildRows(withBranches('a', 'a/b'), '', new Set())
    expect(outline(rows)).toEqual(['2 a/ (1)', '3 b', '2 a'])
    const ids = keys(rows)
    expect(new Set(ids).size).toBe(ids.length)
    expect(ids).toContain('folder:branches:a')
    expect(ids).toContain('branch:refs/heads/a')
    // Collapsing the folder leaves the branch alone.
    expect(
      outline(buildRows(withBranches('a', 'a/b'), '', new Set(['folder:branches:a']))),
    ).toEqual(['2 a/ (1)', '2 a'])
  })

  it('handles #, non-ASCII characters and a leading dash', () => {
    const rows = buildRows(
      withBranches('fix/#12', '-x/y', 'feature/ü/ß', 'ü/日本語', '--help/--force'),
      '',
      new Set(),
    )
    expect(outline(rows)).toEqual([
      '2 fix/ (1)',
      '3 #12',
      '2 -x/ (1)',
      '3 y',
      '2 feature/ (1)',
      '3 ü/ (1)',
      '4 ß',
      '2 ü/ (1)',
      '3 日本語',
      '2 --help/ (1)',
      '3 --force',
    ])
    const folder = rows.find((r) => r.kind === 'folder' && r.name === '-x')
    expect(folder).toMatchObject({ key: 'folder:branches:-x', path: '-x' })
  })

  it('treats names like constructor and __proto__ as plain names', () => {
    const rows = buildRows(
      withBranches('constructor/a', '__proto__/b', 'toString', 'hasOwnProperty/c'),
      '',
      new Set(),
    )
    expect(outline(rows)).toEqual([
      '2 constructor/ (1)',
      '3 a',
      '2 __proto__/ (1)',
      '3 b',
      '2 hasOwnProperty/ (1)',
      '3 c',
      '2 toString',
    ])
  })

  it('keeps a name with an empty part whole', () => {
    expect(outline(buildRows(withBranches('a//b', '/c', 'd/'), '', new Set()))).toEqual([
      '2 a//b',
      '2 /c',
      '2 d/',
    ])
  })

  it('groups the branches of a remote and keeps the folder keys apart per remote', () => {
    const two: Refs = {
      ...refs,
      branches: [],
      tags: [],
      remotes: [
        {
          name: 'origin',
          fetchUrls: [],
          pushUrls: [],
          branches: [remoteBranch('origin', 'dev/x')],
        },
        { name: 'fork', fetchUrls: [], pushUrls: [], branches: [remoteBranch('fork', 'dev/x')] },
      ],
    }
    const rows = buildRows(two, '', new Set(['folder:remote:fork:dev']))
    expect(keys(rows)).toEqual([
      'section:branches',
      'section:remotes',
      'remote:origin',
      'folder:remote:origin:dev',
      'rref:refs/remotes/origin/dev/x',
      'remote:fork',
      'folder:remote:fork:dev',
      'section:tags',
      'section:stashes',
    ])
    expect(rows.find((r) => r.key === 'rref:refs/remotes/origin/dev/x')).toMatchObject({
      level: 4,
      label: 'x',
    })
  })

  it('caps a list before it groups, and puts the count row at the list level', () => {
    const rows = buildRows(withBranches('a/1', 'a/2', 'a/3', 'b'), '', new Set(), undefined, 2)
    expect(outline(rows)).toEqual(['2 a/ (2)', '3 1', '3 2', '2 more 2'])
  })

  it('moves the parent index through folders', () => {
    const rows = buildRows(withBranches('a/b/c'), '', new Set())
    const index = keys(rows).indexOf('branch:refs/heads/a/b/c')
    expect(rows[parentIndex(rows, index)].key).toBe('folder:branches:a/b')
    expect(rows[parentIndex(rows, parentIndex(rows, index))].key).toBe('folder:branches:a')
  })
})

describe('buildRows: folders, QA edge cases', () => {
  it('keeps folders with a shared prefix apart (a/ and ab/)', () => {
    const rows = buildRows(withBranches('a', 'a/x', 'ab/y', 'ab'), '', new Set())
    expect(outline(rows)).toEqual(['2 a/ (1)', '3 x', '2 ab/ (1)', '3 y', '2 a', '2 ab'])
    // Collapsing `a` leaves `ab` and both branches alone.
    expect(
      outline(
        buildRows(withBranches('a', 'a/x', 'ab/y', 'ab'), '', new Set(['folder:branches:a'])),
      ),
    ).toEqual(['2 a/ (1)', '2 ab/ (1)', '3 y', '2 a', '2 ab'])
  })

  it('nests a deep path one level per folder', () => {
    const rows = buildRows(withBranches('x/y/z/w', 'x/y/v'), '', new Set())
    expect(outline(rows)).toEqual(['2 x/ (2)', '3 y/ (2)', '4 z/ (1)', '5 w', '4 v'])
    expect(keys(rows)).toContain('folder:branches:x/y/z')
    const leaf = keys(rows).indexOf('branch:refs/heads/x/y/z/w')
    const chain: string[] = []
    for (let i = parentIndex(rows, leaf); i !== -1; i = parentIndex(rows, i))
      chain.push(rows[i].key)
    expect(chain).toEqual([
      'folder:branches:x/y/z',
      'folder:branches:x/y',
      'folder:branches:x',
      'section:branches',
    ])
  })

  it('shows a match in a collapsed folder and keeps the folder closed without a filter', () => {
    const names = withBranches('a/b/target', 'a/other', 'c')
    const collapsed = new Set(['folder:branches:a', 'folder:branches:a/b'])
    expect(outline(buildRows(names, 'TARG', collapsed))).toEqual([
      '2 a/ (1)',
      '3 b/ (1)',
      '4 target',
    ])
    expect(outline(buildRows(names, '', collapsed))).toEqual(['2 a/ (2)', '2 c'])
  })

  it('keeps the count row after the folders when the cap cuts a list', () => {
    const many = Array.from({ length: 6 }, (_, i) => `f/${i}`)
    const rows = buildRows(
      withBranches(...many, 'z'),
      '',
      new Set(['folder:branches:f']),
      undefined,
      3,
    )
    // The collapsed folder does not hide the count row.
    expect(outline(rows)).toEqual(['2 f/ (3)', '2 more 4'])
  })
})

describe('saved collapsed state', () => {
  afterEach(() => localStorage.clear())

  it('gives the default when nothing is saved', () => {
    expect([...loadCollapsed('/repo')]).toEqual(DEFAULT_COLLAPSED)
  })

  it('saves per repository and loads it again', () => {
    saveCollapsed('/a', new Set(['folder:branches:x#y', 'section:tags']))
    saveCollapsed('/b', new Set())
    expect([...loadCollapsed('/a')]).toEqual(['folder:branches:x#y', 'section:tags'])
    expect([...loadCollapsed('/b')]).toEqual([])
  })

  it('gives the default for values that are not a list of text', () => {
    for (const bad of ['{', '"x"', '{"a":1}', '[1,2]', '[null]']) {
      localStorage.setItem('canopy.sidebar.collapsed./r', bad)
      expect([...loadCollapsed('/r')]).toEqual(DEFAULT_COLLAPSED)
    }
  })

  it('reads a limited number of keys', () => {
    const many = Array.from({ length: 5000 }, (_, i) => `folder:branches:${i}`)
    localStorage.setItem('canopy.sidebar.collapsed./r', JSON.stringify(many))
    expect(loadCollapsed('/r').size).toBe(1000)
  })
})

describe('parentIndex', () => {
  it('finds the row one level up', () => {
    const rows = buildRows(refs, '', new Set())
    const index = keys(rows).indexOf('rref:refs/remotes/origin/main')
    expect(rows[parentIndex(rows, index)].key).toBe('remote:origin')
    expect(rows[parentIndex(rows, parentIndex(rows, index))].key).toBe('section:remotes')
    expect(parentIndex(rows, 0)).toBe(-1)
  })
})

describe('trackInfo', () => {
  const up = { name: 'origin/main', refname: 'refs/remotes/origin/main', gone: false }
  it('shows ahead and behind', () => {
    expect(trackInfo({ ...up, ahead: 2, behind: 1 })).toEqual({
      text: '1↓ 2↑',
      label: '1 behind and 2 ahead of origin/main',
    })
    expect(trackInfo({ ...up, ahead: 0, behind: 3 })).toEqual({
      text: '3↓',
      label: '3 behind origin/main',
    })
    expect(trackInfo({ ...up, ahead: 4, behind: 0 })).toEqual({
      text: '4↑',
      label: '4 ahead of origin/main',
    })
  })
  it('is empty when in sync or without upstream', () => {
    expect(trackInfo({ ...up, ahead: 0, behind: 0 })).toBeNull()
    expect(trackInfo(null)).toBeNull()
  })
  it('marks a gone upstream', () => {
    expect(trackInfo({ ...up, gone: true, ahead: 0, behind: 0 })?.text).toBe('gone')
  })
})

describe('remoteCheckout', () => {
  it('uses the local branch that tracks it', () => {
    expect(remoteCheckout(refs, remoteBranch('origin', 'main'))).toEqual({
      kind: 'local',
      name: 'main',
    })
  })
  it('creates a branch when the name is free', () => {
    expect(remoteCheckout(refs, remoteBranch('fork', 'wip'))).toEqual({
      kind: 'create',
      name: 'wip',
    })
  })
  it('asks when a local branch with the name tracks something else', () => {
    expect(remoteCheckout(refs, remoteBranch('origin', 'feature/login'))).toEqual({
      kind: 'ask',
      name: 'feature/login',
    })
  })
})
