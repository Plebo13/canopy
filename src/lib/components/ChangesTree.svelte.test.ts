import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { EntryState, StatusEntry } from '../api/worktree'
import { Changes } from '../stores/changes.svelte'
import { confirm } from '../stores/confirm.svelte'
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

let changes: Changes

function setup(entries: StatusEntry[], area: 'staged' | 'unstaged', onopenin?: () => void) {
  changes = new Changes('/repo')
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
  confirm.answer(false)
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

  it('turns the entries off for a staged file that is deleted in the working tree', () => {
    setup(
      [entry('a.txt', 'added', 'deleted'), entry('kept.txt', 'modified', 'unmodified')],
      'staged',
      vi.fn(),
    )
    rightClick('a.txt')
    expect(items().length).toBeGreaterThan(0)
    expect(items().every((i) => i.getAttribute('aria-disabled') === 'true')).toBe(true)
    closeMenu()
    rightClick('kept.txt')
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

function tree() {
  return target.querySelector<HTMLElement>('[role="tree"]')!
}

/** Sends a key to `el` and lets Svelte update. */
function press(el: Element, key: string, init: KeyboardEventInit = {}) {
  el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init }))
  flushSync()
}

describe('ChangesTree Delete and Backspace', () => {
  const files = [
    entry('dir/a.txt', 'unmodified', 'modified'),
    entry('dir/b.txt', 'unmodified', 'modified'),
    entry('z.txt', 'unmodified', 'modified'),
  ]

  it('discards the row that the tree has focused, not the last file shown in the diff', () => {
    setup(files, 'unstaged')
    tree().focus()
    flushSync()
    // The focus goes to the folder `dir`, then to `dir/a.txt` (the diff shows it).
    press(tree(), 'ArrowDown', { ctrlKey: true })
    expect(changes.focused?.entry.path).toBe('dir/a.txt')
    // Back to the folder. The platform key only moves; it keeps the selection empty.
    press(tree(), 'ArrowUp', { ctrlKey: true })
    expect(changes.selectedIn('unstaged')).toHaveLength(0)
    press(tree(), 'Delete')
    expect(confirm.pending?.items).toEqual(['dir/a.txt', 'dir/b.txt'])
  })

  it('does nothing when the tree has no focused row and nothing is selected', () => {
    setup(files, 'unstaged')
    press(tree(), 'Delete')
    press(tree(), 'Backspace')
    expect(confirm.pending).toBeNull()
  })

  it('ignores Backspace and Delete on the Tree and List buttons', () => {
    setup(files, 'unstaged')
    tree().focus()
    press(tree(), 'ArrowDown')
    expect(changes.selectedIn('unstaged')).toHaveLength(1)
    const list = target.querySelector<HTMLButtonElement>('button[title="List"]')!
    press(list, 'Backspace')
    press(list, 'Delete')
    expect(confirm.pending).toBeNull()
  })

  it('ignores Backspace on a row button', () => {
    setup(files, 'unstaged')
    tree().focus()
    press(tree(), 'ArrowDown')
    const button = target.querySelector<HTMLButtonElement>('button[aria-label^="Discard"]')!
    press(button, 'Backspace')
    expect(confirm.pending).toBeNull()
  })

  it('asks before it discards the selected files', () => {
    setup(files, 'unstaged')
    tree().focus()
    press(tree(), 'End')
    press(tree(), 'Backspace')
    expect(confirm.pending?.items).toEqual(['z.txt'])
  })

  it('asks before a row button discards a folder, and names its files', () => {
    setup(files, 'unstaged')
    const button = target.querySelector<HTMLButtonElement>(
      'button[aria-label^="Discard the files"]',
    )!
    button.click()
    flushSync()
    expect(confirm.pending?.items).toEqual(['dir/a.txt', 'dir/b.txt'])
  })

  it('does not discard staged files', () => {
    setup([entry('a.txt', 'modified', 'unmodified')], 'staged')
    tree().focus()
    press(tree(), 'Delete')
    expect(confirm.pending).toBeNull()
  })
})
