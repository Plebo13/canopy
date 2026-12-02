import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import type { ConflictFile } from '../api/files'
import { confirm } from './confirm.svelte'
import { Resolution } from './resolution.svelte'

const two =
  'top\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> other\nmid\n<<<<<<< HEAD\na\n=======\nb\n>>>>>>> other\nend\n'

const file: ConflictFile = {
  base: 'base\n',
  ours: 'ours\n',
  theirs: 'theirs\n',
  working: two,
  hasBase: true,
  hasOurs: true,
  hasTheirs: true,
  binary: false,
  crlf: true,
}

function mockBackend(version: Partial<ConflictFile> = {}, fail?: string) {
  const calls: { cmd: string; args: Record<string, unknown> }[] = []
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> })
    if (cmd === 'conflict_file') return { ...file, ...version }
    if (cmd === 'save_resolution' && fail) throw fail
    return null
  })
  return calls
}

const path = { path: 'c.txt' }

/** Waits for the confirmation dialog to be asked. */
async function asked() {
  for (let i = 0; i < 50 && !confirm.pending; i++) await new Promise((res) => setTimeout(res, 1))
  return confirm.pending
}

async function loaded(version: Partial<ConflictFile> = {}, fail?: string) {
  const calls = mockBackend(version, fail)
  const r = new Resolution('/repo', path)
  await r.load()
  return { r, calls }
}

afterEach(() => clearMocks())

describe('Resolution', () => {
  it('builds the panes from the markers, with the names of the sides', async () => {
    const { r } = await loaded()
    expect(r.sideOnly).toBe(false)
    expect(r.total).toBe(2)
    expect(r.remaining).toBe(2)
    expect(r.labels).toEqual({ ours: 'HEAD', theirs: 'other' })
    expect(r.model?.left.text).toBe('top\nours\nmid\na\nend\n')
    expect(r.hasChanges()).toBe(false)
  })

  it('resolves and saves with the line endings of the file', async () => {
    const { r, calls } = await loaded()
    r.take('theirs')
    r.take('ours')
    r.select(1)
    r.take('ours')
    expect(r.remaining).toBe(0)
    expect(r.push?.change.insert).toBe('a\n')

    expect(await r.save(true)).toBe(true)
    const save = calls.find((c) => c.cmd === 'save_resolution')
    expect(save?.args).toMatchObject({
      text: 'top\ntheirs\nours\nmid\na\nend\n',
      crlf: true,
      markResolved: true,
    })
    expect(r.hasChanges()).toBe(false)
  })

  it('asks before staging a file that still has markers', async () => {
    const { r, calls } = await loaded()
    r.take('ours')

    const done = r.save(true)
    expect((await asked())?.title).toBe('Conflicts are left')
    expect(confirm.pending?.message).toContain('1 conflict is not resolved')
    confirm.answer(false)
    expect(await done).toBe(false)
    expect(calls.some((c) => c.cmd === 'save_resolution')).toBe(false)

    const again = r.save(true)
    await asked()
    confirm.answer(true)
    expect(await again).toBe(true)
    expect(calls.find((c) => c.cmd === 'save_resolution')?.args.text).toContain('<<<<<<< HEAD\na\n')
  })

  it('saves without marking the file as resolved', async () => {
    const { r, calls } = await loaded()
    r.take('ours')
    expect(r.hasChanges()).toBe(true)
    expect(await r.save(false)).toBe(true)
    expect(calls.find((c) => c.cmd === 'save_resolution')?.args.markResolved).toBe(false)
    expect(r.hasChanges()).toBe(false)
    expect(confirm.pending).toBeNull()
  })

  it('keeps the whole stderr of a failed save and stays open', async () => {
    const { r } = await loaded({}, 'error: unable to write c.txt\nfatal: disk full')
    r.take('ours')
    expect(await r.save(false)).toBe(false)
    expect(r.error).toContain('disk full')
    expect(r.hasChanges()).toBe(true)
    expect(r.busy).toBe(false)
  })

  it('takes both sides, undoes one conflict and starts over', async () => {
    const { r } = await loaded()
    r.take('ours')
    r.take('theirs')
    expect(r.merge?.blocks[0].picks).toEqual(['ours', 'theirs'])
    r.undo()
    expect(r.remaining).toBe(2)
    expect(r.hasChanges()).toBe(false)
    r.take('theirs')
    r.select(1)
    r.take('ours')
    r.startOver()
    expect(r.remaining).toBe(2)
    expect(r.active).toBe(0)
    expect(r.hasChanges()).toBe(false)
    expect(r.push?.change.insert).toBe(two)
  })

  it('applies an edit of the user and keeps it when a choice changes', async () => {
    const { r } = await loaded()
    r.take('ours')
    const mid = r.merge!.doc.indexOf('mid')
    const change = { from: mid, to: mid + 3, insert: 'middle' }
    expect(r.allowEdit([change])).toBe(true)
    r.edit([change])
    r.select(1)
    r.take('theirs')
    expect(r.text()).toBe('top\nours\nmiddle\nb\nend\n')
  })

  it('does not allow an edit inside an open conflict', async () => {
    const { r } = await loaded()
    const at = r.merge!.doc.indexOf('ours')
    expect(r.allowEdit([{ from: at, to: at, insert: 'x' }])).toBe(false)
  })

  it('moves between the conflicts and stays inside the list', async () => {
    const { r } = await loaded()
    r.previous()
    expect(r.active).toBe(0)
    r.next()
    r.next()
    expect(r.active).toBe(1)
    r.select(7)
    expect(r.active).toBe(1)
  })

  it('closes without a question if nothing changed, and asks if something did', async () => {
    const { r } = await loaded()
    expect(await r.confirmClose()).toBe(true)
    expect(confirm.pending).toBeNull()

    r.take('ours')
    const keep = r.confirmClose()
    expect((await asked())?.title).toBe('Discard your changes?')
    confirm.answer(false)
    expect(await keep).toBe(false)

    const discard = r.confirmClose()
    await asked()
    confirm.answer(true)
    expect(await discard).toBe(true)
  })

  it('has no editor for a binary file or a delete/modify conflict', async () => {
    const binary = await loaded({ binary: true, working: null })
    expect(binary.r.sideOnly).toBe(true)
    expect(binary.r.model).toBeNull()
    const deleted = await loaded({ hasTheirs: false, theirs: null })
    expect(deleted.r.sideOnly).toBe(true)
    expect(deleted.r.model).toBeNull()
  })

  it('takes a side after a confirmation', async () => {
    const { r, calls } = await loaded()

    const done = r.takeSide('theirs', { ours: 'current', theirs: 'incoming' })
    expect((await asked())?.title).toBe('Use the incoming version?')
    confirm.answer(true)
    await done
    expect(calls.find((c) => c.cmd === 'resolve_side')?.args.side).toBe('theirs')
  })
})
