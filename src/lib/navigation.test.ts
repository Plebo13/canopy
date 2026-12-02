import { describe, expect, it } from 'vitest'
import type { LocalBranch, Refs, Upstream } from './api/branches'
import { branchChoices, currentBranch, localChangesLabel, pullBadge, pushBadge } from './navigation'

const upstream = (patch: Partial<Upstream> = {}): Upstream => ({
  name: 'origin/main',
  refname: 'refs/remotes/origin/main',
  gone: false,
  ahead: 0,
  behind: 0,
  ...patch,
})

const branch = (name: string, patch: Partial<LocalBranch> = {}): LocalBranch => ({
  name,
  refname: `refs/heads/${name}`,
  commit: 'a'.repeat(40),
  current: false,
  upstream: null,
  ...patch,
})

const refs = (branches: LocalBranch[], head: Refs['head']): Refs => ({
  head,
  headCommit: 'a'.repeat(40),
  branches,
  remotes: [],
  tags: [],
})

const onMain = (up: Upstream | null) =>
  refs([branch('main', { current: true, upstream: up })], { kind: 'branch', name: 'main' })

describe('currentBranch', () => {
  it('finds the branch that HEAD is on', () => {
    expect(currentBranch(onMain(null))?.name).toBe('main')
  })

  it('is null for a detached HEAD, no refs, or a branch that is not listed', () => {
    expect(currentBranch(refs([branch('main')], { kind: 'detached', commit: 'abc' }))).toBeNull()
    expect(currentBranch(null)).toBeNull()
    expect(currentBranch(refs([], { kind: 'branch', name: 'new' }))).toBeNull()
  })
})

describe('pullBadge and pushBadge', () => {
  it('show nothing without an upstream or when in sync', () => {
    expect(pullBadge(onMain(null))).toBeNull()
    expect(pushBadge(onMain(null))).toBeNull()
    expect(pullBadge(onMain(upstream()))).toBeNull()
    expect(pushBadge(onMain(upstream()))).toBeNull()
  })

  it('show behind on Pull and ahead on Push', () => {
    const r = onMain(upstream({ ahead: 2, behind: 3 }))
    expect(pullBadge(r)).toEqual({ text: '3', label: '3 commits behind origin/main' })
    expect(pushBadge(r)).toEqual({ text: '2', label: '2 commits ahead of origin/main' })
  })

  it('use the singular for one commit', () => {
    const r = onMain(upstream({ ahead: 1, behind: 1 }))
    expect(pullBadge(r)?.label).toBe('1 commit behind origin/main')
    expect(pushBadge(r)?.label).toBe('1 commit ahead of origin/main')
  })

  it('show nothing when the upstream is gone', () => {
    const r = onMain(upstream({ gone: true, ahead: 4, behind: 4 }))
    expect(pullBadge(r)).toBeNull()
    expect(pushBadge(r)).toBeNull()
  })

  it('show nothing for a detached HEAD or while loading', () => {
    expect(pullBadge(null)).toBeNull()
    expect(pushBadge(refs([], { kind: 'detached', commit: 'abc' }))).toBeNull()
  })
})

describe('localChangesLabel', () => {
  it('adds the count only when there are changes', () => {
    expect(localChangesLabel(0)).toBe('Local Changes')
    expect(localChangesLabel(7)).toBe('Local Changes (7)')
  })
})

describe('branchChoices', () => {
  it('puts the current branch first and sorts the rest by name', () => {
    const r = refs([branch('zeta'), branch('main', { current: true }), branch('alpha')], {
      kind: 'branch',
      name: 'main',
    })
    expect(branchChoices(r).map((c) => c.label)).toEqual(['main (current)', 'alpha', 'zeta'])
  })

  it('keeps the branch object for the checkout', () => {
    const r = refs([branch('dev')], { kind: 'detached', commit: 'abc' })
    expect(branchChoices(r)[0].branch.name).toBe('dev')
  })

  it('is empty while the refs load', () => {
    expect(branchChoices(null)).toEqual([])
  })
})
