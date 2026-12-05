import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import type { LocalBranch, Refs } from '../api/branches'
import { Branches } from '../stores/branches.svelte'
import { RepoActions } from '../stores/repoActions.svelte'
import Sidebar from './Sidebar.svelte'

const local = (name: string, ahead = 0, behind = 0): LocalBranch => ({
  name,
  refname: `refs/heads/${name}`,
  commit: 'c1',
  current: name === 'main',
  upstream: {
    name: `origin/${name}`,
    refname: `refs/remotes/origin/${name}`,
    gone: false,
    ahead,
    behind,
  },
})

const refs: Refs = {
  head: { kind: 'branch', name: 'main' },
  headCommit: 'c1',
  branches: [local('main', 2, 1), local('renovate/x'), local('renovate/deps/y')],
  remotes: [
    {
      name: 'origin',
      fetchUrls: [],
      pushUrls: [],
      branches: [
        {
          name: 'dev/z',
          shortName: 'origin/dev/z',
          refname: 'refs/remotes/origin/dev/z',
          commit: 'c2',
        },
      ],
    },
  ],
  tags: [{ name: 'v1', refname: 'refs/tags/v1', commit: 'c1', annotated: false }],
}

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined

function setup(data: Refs = refs) {
  const branches = new Branches('/repo')
  branches.refs = data
  branches.collapsed = new Set()
  component = mount(Sidebar, {
    target,
    props: {
      branches,
      actions: new RepoActions('/repo'),
      repo: '/repo',
      name: 'repo',
      mode: 'history',
      changeCount: 0,
      onshow: () => {},
      onshowcommit: () => {},
    },
  })
  flushSync()
  const tree = target.querySelector<HTMLElement>('[role="tree"]')!
  const item = (text: string) =>
    Array.from(target.querySelectorAll<HTMLElement>('[role="treeitem"]')).find(
      (el) => el.querySelector('.name')?.textContent?.trim() === text,
    )
  const press = (key: string) => {
    tree.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }))
    flushSync()
  }
  return { branches, tree, item, press }
}

beforeEach(() => {
  // jsdom does not implement scrollIntoView.
  Element.prototype.scrollIntoView = () => {}
  localStorage.clear()
  target = document.body.appendChild(document.createElement('div'))
})

afterEach(() => {
  clearMocks()
  if (component) unmount(component)
  component = undefined
  target.remove()
})

describe('Sidebar folders', () => {
  it('shows branch names without their folder and nests them', () => {
    const { item } = setup()
    const folder = item('renovate')!
    expect(folder.getAttribute('aria-level')).toBe('2')
    expect(folder.getAttribute('aria-expanded')).toBe('true')
    expect(item('deps')!.getAttribute('aria-level')).toBe('3')
    expect(item('y')!.getAttribute('aria-level')).toBe('4')
    expect(item('x')!.getAttribute('aria-level')).toBe('3')
    expect(item('z')!.getAttribute('aria-level')).toBe('4')
  })

  it('gives every row kind an icon, hidden from screen readers', () => {
    const { item } = setup()
    for (const name of ['main', 'renovate', 'x', 'origin', 'z', 'v1']) {
      const icon = item(name)!.querySelector('.row-icon svg')
      expect(icon, name).not.toBeNull()
      expect(icon!.getAttribute('aria-hidden')).toBe('true')
    }
  })

  it('shows behind and ahead as 1↓ 2↑ with a spoken label', () => {
    const { item } = setup()
    const track = item('main')!.querySelector('.track')!
    expect(track.querySelector('[aria-hidden="true"]')!.textContent).toBe('1↓ 2↑')
    expect(track.querySelector('.sr-only')!.textContent).toBe('1 behind and 2 ahead of origin/main')
  })

  it('collapses and opens a folder with the arrow keys', () => {
    const { tree, item, press, branches } = setup()
    tree.focus()
    branches.focus('folder:branches:renovate')
    flushSync()
    press('ArrowLeft')
    expect(item('renovate')!.getAttribute('aria-expanded')).toBe('false')
    expect(item('x')).toBeUndefined()
    press('ArrowRight')
    expect(item('renovate')!.getAttribute('aria-expanded')).toBe('true')
    // Right on an open folder moves to its first child; Left goes back to the folder.
    press('ArrowRight')
    expect(branches.focusedKey).toBe('folder:branches:renovate/deps')
    press('ArrowLeft')
    press('ArrowLeft')
    expect(branches.focusedKey).toBe('folder:branches:renovate')
  })

  it('toggles a folder with Enter and keeps it closed after a new tab opens', () => {
    const { tree, press, branches } = setup()
    tree.focus()
    branches.focus('folder:branches:renovate')
    flushSync()
    press('Enter')
    expect(new Branches('/repo').collapsed.has('folder:branches:renovate')).toBe(true)
  })
})

describe('Sidebar folders: QA edge cases', () => {
  const plain = (name: string): LocalBranch => ({ ...local(name), upstream: null })
  const edge: Refs = {
    ...refs,
    branches: [plain('a'), plain('a/b'), plain('x/y/z/w'), plain('main')],
    remotes: [],
    tags: [],
  }
  /** True when the tree's active row (aria-activedescendant) is the row with `key`. */
  const row = (key: string) => {
    const id = target.querySelector('[role="tree"]')!.getAttribute('aria-activedescendant')
    return (
      id !== null && id.endsWith(`-${encodeURIComponent(key)}`) && !!document.getElementById(id)
    )
  }

  it('shows a branch and a folder with the same name, and checks out both', async () => {
    const checkouts: unknown[] = []
    mockIPC((cmd, args) => {
      if (cmd === 'checkout_branch') checkouts.push((args as { name: string }).name)
      if (cmd === 'refs') return edge
      if (cmd === 'stash_list' || cmd === 'worktrees') return []
      return null
    })
    const { tree, press, branches } = setup(edge)
    const items = Array.from(target.querySelectorAll<HTMLElement>('[role="treeitem"]'))
    const named = items.filter((el) => el.querySelector('.name')?.textContent?.trim() === 'a')
    expect(named.map((el) => el.getAttribute('aria-expanded'))).toEqual(['true', null])
    tree.focus()
    branches.focus('branch:refs/heads/a/b')
    flushSync()
    press('Enter')
    await new Promise((r) => setTimeout(r, 0))
    branches.focus('branch:refs/heads/a')
    flushSync()
    press('Enter')
    await new Promise((r) => setTimeout(r, 0))
    expect(checkouts).toEqual(['a/b', 'a'])
  })

  it('walks up a deep path with Left and keeps focus on a folder after collapse', () => {
    const { tree, press, branches } = setup(edge)
    tree.focus()
    branches.focus('branch:refs/heads/x/y/z/w')
    flushSync()
    press('ArrowLeft')
    expect(branches.focusedKey).toBe('folder:branches:x/y/z')
    press('ArrowLeft')
    expect(branches.focusedKey).toBe('folder:branches:x/y/z')
    expect(row('folder:branches:x/y/z')).toBe(true)
    press('ArrowLeft')
    press('ArrowLeft')
    expect(branches.focusedKey).toBe('folder:branches:x/y')
  })

  it('keeps focus on the row after a refresh', () => {
    const { tree, branches } = setup(edge)
    tree.focus()
    branches.focus('folder:branches:x/y')
    flushSync()
    branches.refs = { ...edge, branches: [...edge.branches, plain('x/y/new')] }
    flushSync()
    expect(row('folder:branches:x/y')).toBe(true)
  })

  it('shows a match in a collapsed folder and restores the folder when the filter is cleared', () => {
    const { item, branches } = setup(edge)
    branches.collapsed = new Set(['folder:branches:x', 'folder:branches:x/y'])
    flushSync()
    expect(item('w')).toBeUndefined()
    const filter = target.querySelector<HTMLInputElement>('input')!
    filter.value = 'w'
    filter.dispatchEvent(new Event('input', { bubbles: true }))
    flushSync()
    expect(item('w')).toBeDefined()
    expect(item('x')!.getAttribute('aria-expanded')).toBe('true')
    filter.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    flushSync()
    expect(item('w')).toBeUndefined()
    expect(item('x')!.getAttribute('aria-expanded')).toBe('false')
  })

  it('does not change the saved folder state while a filter is set', () => {
    const { tree, item, press, branches } = setup()
    const before = new Set(branches.collapsed)
    branches.filter = 'renovate'
    flushSync()
    tree.focus()
    branches.focus('folder:branches:renovate')
    flushSync()

    // Left, Enter and a click on the arrow have no effect on screen, and not on the saved state.
    press('ArrowLeft')
    expect(branches.collapsed).toEqual(before)
    press('Enter')
    expect(branches.collapsed).toEqual(before)
    item('renovate')!.querySelector<HTMLElement>('.twisty')!.click()
    flushSync()
    expect(branches.collapsed).toEqual(before)
    expect(localStorage.getItem('canopy.sidebar.collapsed./repo')).toBeNull()

    // After Escape the user sees the state that they had before.
    branches.filter = ''
    flushSync()
    expect(item('renovate')!.getAttribute('aria-expanded')).toBe('true')
  })

  it('moves Left to the parent row while a filter is set, as on a leaf', () => {
    const { tree, press, branches } = setup()
    branches.filter = 'renovate'
    flushSync()
    tree.focus()
    branches.focus('folder:branches:renovate/deps')
    flushSync()
    press('ArrowLeft')
    expect(branches.focusedKey).toBe('folder:branches:renovate')
  })

  it('does not toggle a section or a remote while a filter is set', () => {
    const { tree, press, branches } = setup()
    // `v` matches the tag v1 and the remote branch dev/z.
    branches.filter = 'v'
    flushSync()
    tree.focus()
    for (const key of ['section:tags', 'remote:origin']) {
      branches.focus(key)
      flushSync()
      expect(branches.focused?.key).toBe(key)
      press('ArrowLeft')
      expect(branches.collapsed.has(key)).toBe(false)
      press('Enter')
      expect(branches.collapsed.has(key)).toBe(false)
    }
  })

  it('says the count of a folder and of a section in words', () => {
    const { item } = setup()
    expect(item('renovate')!.querySelector('.sr-only')!.textContent).toBe('2 branches')
    expect(item('renovate')!.querySelector('.count')!.getAttribute('aria-hidden')).toBe('true')
    expect(item('Tags')!.querySelector('.sr-only')!.textContent).toBe('1 tag')
    expect(item('Branches')!.querySelector('.sr-only')!.textContent).toBe('3 branches')
  })
})
