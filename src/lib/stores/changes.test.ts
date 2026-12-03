import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { buildTree, flattenTree, selectRows } from '../fileTree'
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

describe('Changes folder selection', () => {
  const entry = (
    path: string,
    unstaged: 'modified' | 'unmodified',
    staged: 'modified' | 'unmodified',
  ) => ({
    kind: { type: 'ordinary' as const },
    path,
    origPath: null,
    staged,
    unstaged,
    submodule: false,
  })
  const tree: Status = {
    branch: status.branch,
    entries: [
      entry('src/a.ts', 'modified', 'unmodified'),
      entry('src/lib/b.ts', 'modified', 'unmodified'),
      entry('README.md', 'modified', 'unmodified'),
      entry('docs/c.md', 'unmodified', 'modified'),
    ],
    truncated: false,
  }

  function treeBackend() {
    const calls: { cmd: string; args: unknown }[] = []
    mockIPC((cmd, args) => {
      calls.push({ cmd, args })
      if (cmd === 'status') return tree
      if (cmd === 'head_info') return { message: null, pushedTo: [], merging: false }
      if (cmd === 'worktree_diff') return { binary: false, hunks: [], truncated: false }
      return null
    })
    return calls
  }

  /** What the file tree does when the user selects the row of a folder. */
  function selectFolder(changes: Changes, area: 'unstaged' | 'staged', folder: string) {
    const entries = changes.lists[area].map((i) => ({ path: i.entry.path }))
    const rows = flattenTree(buildTree(entries), () => true)
    const index = rows.findIndex((r) => r.kind === 'folder' && r.node.path === folder)
    changes.setSelection(area, selectRows(rows, new Set(), index, 'single', index))
  }

  it('stages all files of a selected folder', async () => {
    const calls = treeBackend()
    const c = new Changes('/repo')
    await c.refresh()
    selectFolder(c, 'unstaged', 'src')
    expect(c.selectedIn('unstaged').map((i) => i.entry.path)).toEqual(['src/a.ts', 'src/lib/b.ts'])
    await c.stage(c.selectedIn('unstaged'))
    const stage = calls.find((x) => x.cmd === 'stage_paths')!.args as { paths: { path: string }[] }
    expect(stage.paths.map((p) => p.path)).toEqual(['src/a.ts', 'src/lib/b.ts'])
  })

  it('unstages all files of a selected folder in the staged list', async () => {
    const calls = treeBackend()
    const c = new Changes('/repo')
    await c.refresh()
    selectFolder(c, 'staged', 'docs')
    await c.unstage(c.selectedIn('staged'))
    const unstage = calls.find((x) => x.cmd === 'unstage_paths')!.args as {
      paths: { path: string }[]
    }
    expect(unstage.paths.map((p) => p.path)).toEqual(['docs/c.md'])
  })

  it('clears the other list and ignores unknown paths when the selection changes', async () => {
    treeBackend()
    const c = new Changes('/repo')
    await c.refresh()
    c.setSelection('unstaged', ['README.md'])
    c.setSelection('staged', ['docs/c.md', 'missing.txt'])
    expect(c.selectedIn('unstaged')).toEqual([])
    expect(c.selectedIdsIn('staged')).toEqual(new Set(['docs/c.md']))
  })

  it('focusing a file shows its diff and keeps the selection', async () => {
    const calls = treeBackend()
    const c = new Changes('/repo')
    await c.refresh()
    c.setSelection('unstaged', ['src/a.ts', 'README.md'])
    c.focusFile('unstaged', 'README.md')
    expect(c.focused?.entry.path).toBe('README.md')
    expect(c.selectedIdsIn('unstaged')).toEqual(new Set(['src/a.ts', 'README.md']))
    await vi.waitFor(() => expect(calls.filter((x) => x.cmd === 'worktree_diff').length).toBe(1))
    c.focusFile('unstaged', 'nope.txt')
    expect(c.focused?.entry.path).toBe('README.md')
  })
})

describe('Changes folder edge cases (QA)', () => {
  const entry = (path: string) => ({
    kind: { type: 'ordinary' as const },
    path,
    origPath: null,
    staged: 'unmodified' as const,
    unstaged: 'modified' as const,
    submodule: false,
  })
  const tree: Status = {
    branch: status.branch,
    entries: [entry('a/x.ts'), entry('ab/y.ts'), entry('a b/z.ts'), entry('-dash/\u00e4.ts')],
    truncated: false,
  }

  function backend() {
    const calls: { cmd: string; args: unknown }[] = []
    mockIPC((cmd, args) => {
      calls.push({ cmd, args })
      if (cmd === 'status') return tree
      if (cmd === 'head_info') return { message: null, pushedTo: [], merging: false }
      if (cmd === 'worktree_diff') return { binary: false, hunks: [], truncated: false }
      return null
    })
    return calls
  }

  function selectFolder(changes: Changes, folder: string) {
    const entries = changes.lists.unstaged.map((i) => ({ path: i.entry.path }))
    const rows = flattenTree(buildTree(entries), () => true)
    const index = rows.findIndex((r) => r.kind === 'folder' && r.node.path === folder)
    changes.setSelection('unstaged', selectRows(rows, new Set(), index, 'single', index))
  }

  it('selecting a/ does not select ab/ or "a b/"', async () => {
    backend()
    const c = new Changes('/repo')
    await c.refresh()
    selectFolder(c, 'a')
    expect(c.selectedIn('unstaged').map((i) => i.entry.path)).toEqual(['a/x.ts'])
  })

  it('discarding a selected folder asks first and names the file count', async () => {
    const calls = backend()
    const c = new Changes('/repo')
    await c.refresh()
    c.setSelection('unstaged', ['a/x.ts', 'ab/y.ts', 'a b/z.ts'])
    const discard = c.discard(c.selectedIn('unstaged'))
    expect(confirm.pending?.title).toBe('Discard changes in 3 files?')
    expect([...(confirm.pending?.items ?? [])].sort()).toEqual(['a b/z.ts', 'a/x.ts', 'ab/y.ts'])
    expect(calls.some((x) => x.cmd === 'discard_paths')).toBe(false)
    confirm.answer(false)
    await discard
    expect(calls.some((x) => x.cmd === 'discard_paths')).toBe(false)
  })

  it('handles a leading dash and non-ASCII names in a folder stage', async () => {
    const calls = backend()
    const c = new Changes('/repo')
    await c.refresh()
    selectFolder(c, '-dash')
    await c.stage(c.selectedIn('unstaged'))
    const stage = calls.find((x) => x.cmd === 'stage_paths')!.args as { paths: { path: string }[] }
    expect(stage.paths.map((p) => p.path)).toEqual(['-dash/\u00e4.ts'])
  })
})
