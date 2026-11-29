import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import type { HeadInfo, Status } from '../api/worktree'
import { Changes } from './changes.svelte'
import { confirm } from './confirm.svelte'

afterEach(() => clearMocks())

const status: Status = {
  branch: { oid: 'a'.repeat(40), head: 'main', upstream: null, ahead: null, behind: null },
  entries: [
    {
      kind: { type: 'ordinary' },
      path: 'a.txt',
      origPath: null,
      staged: 'modified',
      unstaged: 'unmodified',
      submodule: false,
    },
    {
      kind: { type: 'untracked' },
      path: 'new.txt',
      origPath: null,
      staged: 'unmodified',
      unstaged: 'untracked',
      submodule: false,
    },
  ],
  truncated: false,
}

function backend(onCommit: () => unknown = () => 'b'.repeat(40)) {
  const calls: { cmd: string; args: unknown }[] = []
  mockIPC((cmd, args) => {
    calls.push({ cmd, args })
    if (cmd === 'status') return status
    if (cmd === 'head_info')
      return { message: 'Old subject\n\nOld body', pushedTo: [], merging: false }
    if (cmd === 'worktree_diff') return { binary: false, hunks: [], truncated: false }
    if (cmd === 'commit') return onCommit()
    return null
  })
  return calls
}

describe('Changes', () => {
  it('splits the status into lists', async () => {
    backend()
    const c = new Changes('/repo')
    await c.refresh()
    expect(c.lists.staged.map((i) => i.entry.path)).toEqual(['a.txt'])
    expect(c.lists.unstaged.map((i) => i.entry.path)).toEqual(['new.txt'])
  })

  it('keeps the message when a commit fails', async () => {
    backend(() => {
      throw { message: 'git commit failed (exit status: 1): lint: 2 problems' }
    })
    const c = new Changes('/repo')
    await c.refresh()
    c.subject = 'Add feature'
    c.body = 'Details'
    await c.commit()
    expect(c.subject).toBe('Add feature')
    expect(c.body).toBe('Details')
    expect(c.error?.title).toBe('Commit failed')
    expect(c.error?.message).toContain('lint: 2 problems')
    expect(c.error?.hint).toMatch(/hook/)
  })

  it('clears the editor after a commit and reports the new HEAD', async () => {
    const calls = backend()
    const c = new Changes('/repo')
    let moved = false
    c.onHeadChanged = () => (moved = true)
    await c.refresh()
    c.subject = 'Add feature'
    await c.commit()
    expect(c.subject).toBe('')
    expect(moved).toBe(true)
    const commit = calls.find((x) => x.cmd === 'commit')!.args as Record<string, unknown>
    expect(commit.message).toBe('Add feature')
    expect(commit.amend).toBe(false)
  })

  it('fills the editor with the HEAD message for amend', async () => {
    backend()
    const c = new Changes('/repo')
    await c.refresh()
    c.setAmend(true)
    expect(c.subject).toBe('Old subject')
    expect(c.body).toBe('Old body')
  })

  it('does not discard without confirmation', async () => {
    const calls = backend()
    const c = new Changes('/repo')
    await c.refresh()
    const discard = c.discard(c.lists.unstaged)
    expect(confirm.pending?.acknowledge).toMatch(/deleted/)
    confirm.answer(false)
    await discard
    expect(calls.some((x) => x.cmd === 'discard_paths')).toBe(false)
  })

  it('discards untracked files as untracked after confirmation', async () => {
    const calls = backend()
    const c = new Changes('/repo')
    await c.refresh()
    const discard = c.discard(c.lists.unstaged)
    confirm.answer(true)
    await discard
    const args = calls.find((x) => x.cmd === 'discard_paths')!.args as Record<string, unknown>
    expect(args.tracked).toEqual([])
    expect(args.untracked).toEqual([{ path: 'new.txt', pathBytes: undefined }])
  })
})

describe('Changes prepared message', () => {
  it('fills an empty editor during a merge and clears it after an abort', async () => {
    let head: HeadInfo = {
      message: 'm',
      pushedTo: [],
      merging: true,
      sequence: 'merge',
      sequenceMessage: "Merge branch 'x'\n\nConflicts:\n\ta.txt",
    }
    mockIPC((cmd) => {
      if (cmd === 'status') return { branch: {}, entries: [], truncated: false }
      if (cmd === 'head_info') return head
      return null
    })
    const changes = new Changes('/repo')
    await changes.refresh()
    expect(changes.subject).toBe("Merge branch 'x'")
    expect(changes.canCommit).toBe(true)

    head = { ...head, merging: false, sequence: null, sequenceMessage: null }
    await changes.refresh()
    expect(changes.subject).toBe('')
  })
})
