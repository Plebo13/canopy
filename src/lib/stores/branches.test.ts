import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import type { LocalBranch, Refs } from '../api/branches'
import type { ParentRow } from '../branches'
import { Branches } from './branches.svelte'
import { confirm } from './confirm.svelte'

const feature: LocalBranch = {
  name: 'feature/ü',
  refname: 'refs/heads/feature/ü',
  commit: 'abcdef1234',
  current: false,
  upstream: null,
}

const refs: Refs = {
  head: { kind: 'branch', name: 'main' },
  headCommit: '1111111',
  branches: [
    feature,
    { name: 'main', refname: 'refs/heads/main', commit: '1111111', current: true, upstream: null },
  ],
  remotes: [
    {
      name: 'origin',
      fetchUrls: [],
      pushUrls: [],
      branches: [
        { name: 'wip', shortName: 'origin/wip', refname: 'refs/remotes/origin/wip', commit: 'c' },
      ],
    },
  ],
  tags: [],
}

type Call = { cmd: string; args: Record<string, unknown> }

function mockBackend(unmerged: number) {
  const calls: Call[] = []
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>
    calls.push({ cmd, args: a })
    if (cmd === 'refs') return refs
    if (cmd === 'stash_list' || cmd === 'worktrees') return []
    if (cmd === 'delete_branch' && !a.force && unmerged > 0) {
      throw { message: 'not merged', code: 'notMerged', commits: unmerged }
    }
    return null
  })
  return calls
}

/** Waits until the confirmation dialog asks, then answers. */
async function answer(ok: boolean): Promise<string> {
  for (let i = 0; i < 50 && !confirm.pending; i++) await new Promise((r) => setTimeout(r, 1))
  const title = confirm.pending?.title ?? ''
  confirm.answer(ok)
  return title
}

afterEach(() => {
  clearMocks()
  localStorage.clear()
})

describe('Branches.delete', () => {
  it('deletes a merged branch after one confirmation', async () => {
    const calls = mockBackend(0)
    const branches = new Branches('/repo')
    await branches.refresh()

    const done = branches.delete(feature)
    expect(await answer(true)).toBe('Delete branch feature/ü?')
    await done

    const deletes = calls.filter((c) => c.cmd === 'delete_branch')
    expect(deletes.map((c) => c.args.force)).toEqual([false])
    expect(branches.error).toBeNull()
  })

  it('asks a second time for an unmerged branch and then forces', async () => {
    const calls = mockBackend(3)
    const branches = new Branches('/repo')
    await branches.refresh()

    const done = branches.delete(feature)
    await answer(true)
    // The second dialog names what is lost and needs the check box.
    for (let i = 0; i < 50 && !confirm.pending; i++) await new Promise((r) => setTimeout(r, 1))
    expect(confirm.pending?.items?.[0]).toContain('3 commits')
    expect(confirm.pending?.acknowledge).toBeTruthy()
    await answer(true)
    await done

    const deletes = calls.filter((c) => c.cmd === 'delete_branch')
    expect(deletes.map((c) => c.args.force)).toEqual([false, true])
  })

  it('keeps an unmerged branch when the second dialog is cancelled', async () => {
    const calls = mockBackend(1)
    const branches = new Branches('/repo')
    await branches.refresh()

    const done = branches.delete(feature)
    await answer(true)
    expect(await answer(false)).toBe('feature/ü is not merged')
    await done

    const deletes = calls.filter((c) => c.cmd === 'delete_branch')
    expect(deletes.map((c) => c.args.force)).toEqual([false])
  })
})

describe('Branches.checkoutRemote', () => {
  it('creates a tracking branch when the name is free', async () => {
    const calls = mockBackend(0)
    const branches = new Branches('/repo')
    await branches.refresh()

    await branches.checkoutRemote(refs.remotes[0].branches[0])

    const call = calls.find((c) => c.cmd === 'checkout_remote_branch')
    expect(call?.args).toMatchObject({ remoteRef: 'refs/remotes/origin/wip', local: 'wip' })
  })
})

describe('Branches.toggle', () => {
  it('saves the collapsed folders and restores them in a new tab', async () => {
    mockBackend(0)
    const first = new Branches('/repo')
    await first.refresh()
    const folder = first.rows.find((r) => r.kind === 'folder')
    expect(folder?.key).toBe('folder:branches:feature')
    if (folder?.kind !== 'folder') throw new Error('no folder row')
    expect(first.isOpen(folder)).toBe(true)
    first.toggle(folder)
    expect(first.isOpen(folder)).toBe(false)
    expect(first.rows.some((r) => r.key === 'branch:refs/heads/feature/ü')).toBe(false)

    const second = new Branches('/repo')
    await second.refresh()
    expect(second.collapsed.has('folder:branches:feature')).toBe(true)
    expect(second.rows.some((r) => r.key === 'branch:refs/heads/feature/ü')).toBe(false)
    // Another repository is not affected.
    expect(new Branches('/other').collapsed.has('folder:branches:feature')).toBe(false)
  })
})

describe('saved folder state', () => {
  afterEach(() => localStorage.clear())

  it('remembers a new folder after 1000 keys of folders that are gone', () => {
    const stale = Array.from({ length: 1000 }, (_, i) => `folder:branches:gone${i}`)
    localStorage.setItem('canopy.sidebar.collapsed./repo', JSON.stringify(stale))
    const branches = new Branches('/repo')
    branches.refs = refs
    const folder = branches.rows.find((r) => r.kind === 'folder' && r.path === 'feature')!
    branches.toggle(folder as ParentRow)

    // The keys of folders that no longer exist are gone, and the new key is saved.
    const saved = [...new Branches('/repo').collapsed]
    expect(saved).toEqual(['folder:branches:feature'])
  })

  it('keeps the newest keys when the limit is reached', () => {
    const keys = Array.from({ length: 1000 }, (_, i) => `section:old${i}`)
    localStorage.setItem('canopy.sidebar.collapsed./repo', JSON.stringify(keys))
    const branches = new Branches('/repo')
    branches.refs = refs
    const folder = branches.rows.find((r) => r.kind === 'folder' && r.path === 'feature')!
    branches.toggle(folder as ParentRow)
    const saved = [...new Branches('/repo').collapsed]
    expect(saved).toHaveLength(1000)
    expect(saved.at(-1)).toBe('folder:branches:feature')
    expect(saved).not.toContain('section:old0')
  })

  it('keeps the state of a folder inside a closed folder', () => {
    const nested: Refs = {
      ...refs,
      branches: [{ ...feature, name: 'a/b/c', refname: 'refs/heads/a/b/c' }, ...refs.branches],
    }
    localStorage.setItem('canopy.sidebar.collapsed./repo', JSON.stringify(['folder:branches:a/b']))
    const branches = new Branches('/repo')
    branches.refs = nested
    // `a` is open, `a/b` is closed. Closing `a` hides `a/b`, but it must stay saved.
    const a = branches.rows.find((r) => r.kind === 'folder' && r.path === 'a')!
    branches.toggle(a as ParentRow)
    expect([...new Branches('/repo').collapsed].sort()).toEqual([
      'folder:branches:a',
      'folder:branches:a/b',
    ])
  })
})
