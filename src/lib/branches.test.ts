import { describe, expect, it } from 'vitest'
import type { LocalBranch, Refs, RemoteBranch } from './api/branches'
import { buildRows, parentIndex, remoteCheckout, trackInfo } from './branches'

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
      'branch:refs/heads/feature/login',
      'branch:refs/heads/main',
      'section:remotes',
      'remote:origin',
      'rref:refs/remotes/origin/main',
      'rref:refs/remotes/origin/feature/login',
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
      'branch:refs/heads/feature/login',
      'section:remotes',
      'remote:origin',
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
      text: '↑2 ↓1',
      label: '2 ahead of and 1 behind origin/main',
    })
    expect(trackInfo({ ...up, ahead: 0, behind: 3 })?.text).toBe('↓3')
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
