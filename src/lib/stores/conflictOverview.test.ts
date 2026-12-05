import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import type { ConflictFile, ConflictSides } from '../api/files'
import type { HeadInfo } from '../api/worktree'
import { Changes } from './changes.svelte'
import { confirm } from './confirm.svelte'
import { RepoActions } from './repoActions.svelte'
import { Resolution } from './resolution.svelte'

const file: ConflictFile = {
  base: 'base\n',
  ours: 'ours\n',
  theirs: 'theirs\n',
  working: '<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> feature\n',
  hasBase: true,
  hasOurs: true,
  hasTheirs: true,
  binary: false,
  crlf: false,
}

const sides: ConflictSides = {
  operation: 'merge',
  ours: {
    label: ['main'],
    change: 'modified',
    lastCommit: { hash: 'a'.repeat(40), subject: 'Ours', author: 'A', time: 1 },
  },
  theirs: { label: ['feature'], change: 'deleted', lastCommit: null },
}

type Call = { cmd: string; args: Record<string, unknown> }

function backend(answers: Record<string, (args: Record<string, unknown>) => unknown> = {}) {
  const calls: Call[] = []
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>
    calls.push({ cmd, args: a })
    if (answers[cmd]) return answers[cmd](a)
    if (cmd === 'conflict_file') return file
    if (cmd === 'conflict_sides') return sides
    return null
  })
  return calls
}

async function asked() {
  for (let i = 0; i < 50 && !confirm.pending; i++) await new Promise((res) => setTimeout(res, 1))
  return confirm.pending
}

const path = { path: 'c.txt' }

afterEach(() => clearMocks())

describe('conflict overview state', () => {
  it('loads both sides next to the file', async () => {
    backend()
    const r = new Resolution('/repo', path)
    await r.load()
    expect(r.sides?.ours.label).toEqual(['main'])
    expect(r.sides?.theirs.change).toBe('deleted')
    expect(r.sidesError).toBeNull()
    expect(r.file).not.toBeNull()
  })

  it('keeps the file and shows the full error if the sides fail', async () => {
    backend({
      conflict_sides: () => {
        throw { message: 'fatal: ambiguous argument MERGE_HEAD\nhint: more' }
      },
    })
    const r = new Resolution('/repo', path)
    await r.load()
    expect(r.file).not.toBeNull()
    expect(r.sides).toBeNull()
    expect(r.sidesError).toBe('fatal: ambiguous argument MERGE_HEAD\nhint: more')
    expect(r.error).toBeNull()
  })

  it('keeps the card checked while the confirmation is open, and unchecks it after a no', async () => {
    const calls = backend()
    const r = new Resolution('/repo', path)
    await r.load()
    const done = r.chooseSide('ours', { ours: 'main', theirs: 'feature' })
    expect((await asked())?.title).toBe('Use the main version?')
    expect(r.taking).toBe('ours')
    confirm.answer(false)
    await done
    expect(r.taking).toBeNull()
    expect(calls.some((c) => c.cmd === 'resolve_side')).toBe(false)
  })

  it('shows that no merge tool is set up, without an error', async () => {
    backend({
      open_merge_tool: () => {
        throw { message: 'No merge tool', code: 'mergeToolNotConfigured' }
      },
    })
    const r = new Resolution('/repo', path)
    let changed = 0
    r.onChanged = () => changed++
    await r.load()
    await r.openExternal()
    expect(r.toolMissing).toBe(true)
    expect(r.error).toBeNull()
    expect(r.externalOpId).toBeNull()
    expect(changed).toBe(0)
  })

  it('refreshes and reads the file again after the external tool closed', async () => {
    const calls = backend({ open_merge_tool: () => 'done' })
    const r = new Resolution('/repo', path)
    const order: string[] = []
    r.onChanged = () => order.push('refresh')
    await r.load()
    await r.openExternal()
    const tool = calls.find((c) => c.cmd === 'open_merge_tool')
    expect(tool?.args.path).toEqual(path)
    expect(typeof tool?.args.opId).toBe('number')
    expect(order).toEqual(['refresh'])
    expect(calls.filter((c) => c.cmd === 'conflict_file')).toHaveLength(2)
  })

  it('shows a failed merge tool with its message', async () => {
    backend({
      open_merge_tool: () => {
        throw { message: 'git mergetool failed\nexit 1' }
      },
    })
    const r = new Resolution('/repo', path)
    await r.load()
    await r.openExternal()
    expect(r.error).toBe('git mergetool failed\nexit 1')
    expect(r.toolMissing).toBe(false)
  })
})

describe('resolve a side, refresh, continue', () => {
  it('runs in this order', async () => {
    const order: string[] = []
    const calls = backend({
      resolve_side: () => void order.push('resolve_side'),
      continue_sequence: () => void order.push('continue_sequence'),
    })
    const r = new Resolution('/repo', path)
    const actions = new RepoActions('/repo')
    r.onChanged = () => order.push('refresh')
    await r.load()

    const take = r.chooseSide('theirs', { ours: 'main', theirs: 'feature' })
    await asked()
    confirm.answer(true)
    await take
    await actions.continueSequence('merge')

    // The status refresh comes before Continue, and Continue comes last.
    expect(order).toEqual(['resolve_side', 'refresh', 'continue_sequence'])
    const continued = calls.find((c) => c.cmd === 'continue_sequence')
    expect(continued?.args.sequence).toBe('merge')
  })
})

describe('banner sides in the Changes store', () => {
  const head: HeadInfo = {
    message: null,
    pushedTo: [],
    merging: true,
    sequence: 'merge',
    sequenceMessage: null,
  }
  const entry = {
    kind: { type: 'unmerged' },
    path: 'c.txt',
    origPath: null,
    staged: 'unmodified',
    unstaged: 'unmodified',
    submodule: false,
  }

  it('reads the sides once from the first conflicted file, and clears them after the merge', async () => {
    let current: HeadInfo = head
    let entries: unknown[] = [entry]
    const calls = backend({
      status: () => ({ branch: {}, entries, truncated: false }),
      head_info: () => current,
    })
    const changes = new Changes('/repo')
    await changes.refresh()
    await new Promise((res) => setTimeout(res, 5))
    expect(changes.sequenceSides?.theirs.label).toEqual(['feature'])
    await changes.refresh()
    await new Promise((res) => setTimeout(res, 5))
    expect(calls.filter((c) => c.cmd === 'conflict_sides')).toHaveLength(1)

    current = { ...head, merging: false, sequence: null }
    entries = []
    await changes.refresh()
    expect(changes.sequenceSides).toBeNull()
  })

  it('reads the sides again when the next commit of a cherry-pick starts', async () => {
    // `git cherry-pick A B` in a terminal: the commit of A is made, then B stops.
    let current: HeadInfo = { ...head, sequence: 'cherryPick', sequenceMessage: 'Pick A' }
    let oid = 'a'.repeat(40)
    let label = 'aaaaaaa'
    const calls = backend({
      status: () => ({ branch: { oid }, entries: [entry], truncated: false }),
      head_info: () => current,
      conflict_sides: () => ({ ...sides, theirs: { ...sides.theirs, label: [label] } }),
    })
    const changes = new Changes('/repo')
    await changes.refresh()
    await new Promise((res) => setTimeout(res, 5))
    expect(changes.sequenceSides?.theirs.label).toEqual(['aaaaaaa'])

    oid = 'b'.repeat(40)
    label = 'bbbbbbb'
    current = { ...current, sequenceMessage: 'Pick B' }
    await changes.refresh()
    await new Promise((res) => setTimeout(res, 5))
    expect(changes.sequenceSides?.theirs.label).toEqual(['bbbbbbb'])
    expect(calls.filter((c) => c.cmd === 'conflict_sides')).toHaveLength(2)
  })

  it('reads the sides again when a pick is skipped and HEAD stays', async () => {
    let current: HeadInfo = { ...head, sequence: 'revert', sequenceMessage: 'Revert A' }
    let label = 'aaaaaaa'
    backend({
      status: () => ({ branch: { oid: 'c'.repeat(40) }, entries: [entry], truncated: false }),
      head_info: () => current,
      conflict_sides: () => ({ ...sides, theirs: { ...sides.theirs, label: [label] } }),
    })
    const changes = new Changes('/repo')
    await changes.refresh()
    await new Promise((res) => setTimeout(res, 5))
    expect(changes.sequenceSides?.theirs.label).toEqual(['aaaaaaa'])

    label = 'bbbbbbb'
    current = { ...current, sequenceMessage: 'Revert B' }
    await changes.refresh()
    await new Promise((res) => setTimeout(res, 5))
    expect(changes.sequenceSides?.theirs.label).toEqual(['bbbbbbb'])
  })
})
