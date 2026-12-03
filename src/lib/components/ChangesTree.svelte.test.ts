import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { EntryState, StatusEntry } from '../api/worktree'
import { Changes } from '../stores/changes.svelte'
import { settings } from '../stores/settings.svelte'
import ChangesTree from './ChangesTree.svelte'

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined

function entry(path: string, staged: EntryState, unstaged: EntryState): StatusEntry {
  return {
    kind: { type: 'ordinary' },
    path,
    origPath: null,
    staged,
    unstaged,
    submodule: false,
  } as StatusEntry
}

function setup(entries: StatusEntry[], area: 'staged' | 'unstaged', onopenin?: () => void) {
  const changes = new Changes('/repo')
  changes.status = {
    branch: { oid: null, head: null, upstream: null, ahead: null, behind: null },
    entries,
    truncated: false,
  } as never
  component = mount(ChangesTree, { target, props: { changes, area, onopenin } })
  flushSync()
}

function rightClick(name: string) {
  const row = [...target.querySelectorAll<HTMLElement>('[data-index]')].find((r) =>
    r.textContent?.includes(name),
  )!
  row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))
  flushSync()
}

function closeMenu() {
  document
    .querySelector('[role="menu"]')!
    .dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
  flushSync()
}

const items = () => [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')]

beforeEach(() => {
  // jsdom has no ResizeObserver, and `bind:clientHeight` needs one.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  settings.editorCommand = ''
  target = document.body.appendChild(document.createElement('div'))
})

afterEach(() => {
  if (component) unmount(component)
  component = undefined
  document.querySelectorAll('[role="menu"]').forEach((m) => m.remove())
  settings.editorCommand = ''
  target.remove()
})

describe('ChangesTree "Open in" menu', () => {
  it('turns every entry off for a deleted file and keeps them on for a changed file', () => {
    setup(
      [entry('gone.txt', 'unmodified', 'deleted'), entry('here.txt', 'unmodified', 'modified')],
      'unstaged',
      vi.fn(),
    )
    rightClick('gone.txt')
    expect(items().length).toBeGreaterThan(0)
    expect(items().every((i) => i.getAttribute('aria-disabled') === 'true')).toBe(true)
    closeMenu()
    rightClick('here.txt')
    expect(items().every((i) => i.getAttribute('aria-disabled') === 'false')).toBe(true)
  })

  it('shows the editor entry only when an editor command is set', () => {
    setup([entry('a.txt', 'unmodified', 'modified')], 'unstaged', vi.fn())
    rightClick('a.txt')
    expect(items().map((i) => i.textContent?.trim())).not.toContain('Open in editor')
    closeMenu()
    settings.editorCommand = 'code'
    flushSync()
    rightClick('a.txt')
    expect(items().map((i) => i.textContent?.trim())).toContain('Open in editor')
  })

  it('has no menu without onopenin', () => {
    setup([entry('a.txt', 'unmodified', 'modified')], 'unstaged')
    rightClick('a.txt')
    expect(items()).toHaveLength(0)
  })

  it('opens with the path of the file and the target of the entry', () => {
    const open = vi.fn()
    setup([entry('dir/a b.txt', 'modified', 'unmodified')], 'staged', open)
    rightClick('a b.txt')
    items()
      .find((i) => i.textContent?.includes('default app'))!
      .click()
    expect(open).toHaveBeenCalledExactlyOnceWith('defaultApp', 'dir/a b.txt')
  })
})
