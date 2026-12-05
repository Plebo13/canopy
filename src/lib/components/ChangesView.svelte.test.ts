import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ConflictFile, ConflictSides } from '../api/files'
import type { StatusEntry } from '../api/worktree'
import { Changes } from '../stores/changes.svelte'
import { confirm } from '../stores/confirm.svelte'
import ChangesView from './ChangesView.svelte'

const file: ConflictFile = {
  base: 'b\n',
  ours: 'o\n',
  theirs: 't\n',
  working: '<<<<<<< HEAD\no\n=======\nt\n>>>>>>> feature\n',
  hasBase: true,
  hasOurs: true,
  hasTheirs: true,
  binary: false,
  crlf: false,
}

const sides: ConflictSides = {
  operation: 'merge',
  ours: { label: ['main'], change: 'modified', lastCommit: null },
  theirs: { label: ['feature'], change: 'modified', lastCommit: null },
}

function conflicted(path: string): StatusEntry {
  return {
    kind: { type: 'unmerged', conflict: 'bothModified' },
    path,
    origPath: null,
    staged: 'unmodified',
    unstaged: 'modified',
    submodule: false,
  } as StatusEntry
}

function status(entries: StatusEntry[]) {
  return {
    branch: { oid: null, head: null, upstream: null, ahead: null, behind: null },
    entries,
    truncated: false,
  }
}

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined
/** What `status` returns. `resolve_side` removes the file from it. */
let entries: StatusEntry[]
let calls: string[]

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  calls = []
  target = document.body.appendChild(document.createElement('div'))
  mockIPC((cmd, args) => {
    calls.push(cmd)
    switch (cmd) {
      case 'status':
        return status(entries)
      case 'head_info':
        return { message: null, pushedTo: [], merging: true, sequence: 'merge' }
      case 'conflict_file':
        return file
      case 'conflict_sides':
        return sides
      case 'resolve_side': {
        const path = (args as { path: { path: string } }).path.path
        entries = entries.filter((e) => e.path !== path)
        return null
      }
      case 'worktree_diff':
        return { binary: false, hunks: [], truncated: false }
      default:
        return null
    }
  })
})

afterEach(() => {
  confirm.answer(false)
  if (component) unmount(component)
  component = undefined
  target.remove()
  clearMocks()
  document.body.focus()
})

/** Mounts the view with the focus on the conflicted file `path`, as after a click on its row. */
async function open(path: string) {
  const changes = new Changes('/repo')
  await changes.refresh()
  changes.focusFile('unstaged', path)
  component = mount(ChangesView, { target, props: { changes } })
  flushSync()
  await vi.waitFor(() =>
    expect(target.querySelector<HTMLInputElement>('input[type="checkbox"]')?.disabled).toBe(false),
  )
  return changes
}

/** Takes the side "ours" with the keyboard focus on its checkbox, and confirms. */
async function takeOurs() {
  const box = target.querySelector<HTMLInputElement>('input[type="checkbox"]')!
  box.focus()
  box.click()
  await vi.waitFor(() => expect(confirm.pending).not.toBeNull())
  confirm.answer(true)
}

const tree = (area: 'unstaged' | 'staged') =>
  target.querySelector<HTMLElement>(`[data-area="${area}"] [role="tree"]`)

describe('ChangesView focus after a whole-side resolve', () => {
  it('moves the focus to the next conflicted row in the unstaged tree', async () => {
    entries = [conflicted('a.txt'), conflicted('b.txt')]
    const changes = await open('a.txt')
    await takeOurs()
    await vi.waitFor(() => expect(document.activeElement).toBe(tree('unstaged')))
    expect(changes.focused?.entry.path).toBe('b.txt')
    const active = document.activeElement!.getAttribute('aria-activedescendant')!
    expect(document.getElementById(active)?.textContent).toContain('b.txt')
  })

  it('moves the focus to the Changes view when no file is left', async () => {
    entries = [conflicted('a.txt')]
    await open('a.txt')
    await takeOurs()
    await vi.waitFor(() => expect(calls).toContain('resolve_side'))
    // No file is left in either list. The view itself takes the focus.
    await vi.waitFor(() => expect(document.activeElement).toBe(target.querySelector('.changes')))
  })

  it('moves the focus to the unstaged tree when other changes are left', async () => {
    const plain = { ...conflicted('z.txt'), kind: { type: 'ordinary' } } as StatusEntry
    entries = [conflicted('a.txt'), plain]
    const changes = await open('a.txt')
    await takeOurs()
    await vi.waitFor(() => expect(document.activeElement).toBe(tree('unstaged')))
    expect(changes.focused?.entry.path).toBe('z.txt')
  })

  it('does not take the focus from a place that the user chose', async () => {
    entries = [conflicted('a.txt'), conflicted('b.txt')]
    await open('a.txt')
    await takeOurs()
    const other = document.body.appendChild(document.createElement('input'))
    other.focus()
    await vi.waitFor(() => expect(calls.filter((c) => c === 'status').length).toBeGreaterThan(1))
    await new Promise((r) => setTimeout(r, 20))
    expect(document.activeElement).toBe(other)
    other.remove()
  })
})
