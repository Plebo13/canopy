import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { RepoEntry } from '../api/repos'
import { confirm } from '../stores/confirm.svelte'
import RepositoryView from './RepositoryView.svelte'

const entry: RepoEntry = {
  path: '/repo',
  name: 'repo',
  status: { kind: 'ok', head: { kind: 'branch', name: 'main' } },
}

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined
/** The running sequence. `continue_sequence` and `abort_sequence` end it. */
let sequence: 'merge' | null

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  sequence = 'merge'
  target = document.body.appendChild(document.createElement('div'))
  mockIPC((cmd) => {
    switch (cmd) {
      case 'status':
        return {
          branch: { oid: null, head: 'main', upstream: null, ahead: null, behind: null },
          entries: [
            {
              kind: { type: 'ordinary' },
              path: 'a.txt',
              origPath: null,
              staged: 'unmodified',
              unstaged: 'modified',
              submodule: false,
            },
          ],
          truncated: false,
        }
      case 'head_info':
        return { message: null, pushedTo: [], merging: sequence !== null, sequence }
      case 'continue_sequence':
      case 'abort_sequence':
        sequence = null
        return null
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

const button = (text: string) =>
  [...target.querySelectorAll('button')].find((b) => b.textContent?.trim().startsWith(text))!

async function open(mode: 'changes' | 'history') {
  component = mount(RepositoryView, { target, props: { entry, visible: true } })
  flushSync()
  await vi.waitFor(() => expect(button('Continue merge')).toBeDefined())
  if (mode === 'changes') {
    target.querySelector<HTMLButtonElement>('button[title^="Local Changes"]')!.click()
    flushSync()
    await vi.waitFor(() =>
      expect(target.querySelector('[data-area="unstaged"] [role="tree"]')).not.toBeNull(),
    )
  }
  await vi.waitFor(() => expect(button('Continue merge').disabled).toBe(false))
}

describe('the merge banner', () => {
  it('moves the focus to the file list when Continue ends the merge', async () => {
    await open('changes')
    button('Continue merge').focus()
    button('Continue merge').click()
    await vi.waitFor(() => expect(button('Continue merge')).toBeUndefined())
    await vi.waitFor(() =>
      expect(document.activeElement).toBe(
        target.querySelector('[data-area="unstaged"] [role="tree"]'),
      ),
    )
  })

  it('moves the focus to the file list when Abort ends the merge', async () => {
    await open('changes')
    button('Abort merge').focus()
    button('Abort merge').click()
    await vi.waitFor(() => expect(confirm.pending).not.toBeNull())
    confirm.answer(true)
    await vi.waitFor(() =>
      expect(document.activeElement).toBe(
        target.querySelector('[data-area="unstaged"] [role="tree"]'),
      ),
    )
  })

  it('moves the focus to the commit list in the history', async () => {
    await open('history')
    button('Continue merge').focus()
    button('Continue merge').click()
    await vi.waitFor(() => expect(document.activeElement?.getAttribute('role')).toBe('listbox'))
  })

  it('leaves the focus where the user put it', async () => {
    await open('changes')
    button('Continue merge').focus()
    button('Continue merge').click()
    const other = document.body.appendChild(document.createElement('input'))
    other.focus()
    await vi.waitFor(() => expect(button('Continue merge')).toBeUndefined())
    await new Promise((r) => setTimeout(r, 20))
    expect(document.activeElement).toBe(other)
    other.remove()
  })
})
