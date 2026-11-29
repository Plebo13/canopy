import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import type { ConflictFile } from '../api/files'
import { confirm } from './confirm.svelte'
import { Resolution } from './resolution.svelte'

const file: ConflictFile = {
  base: 'base\n',
  ours: 'ours\n',
  theirs: 'theirs\n',
  working: '<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> other\n',
  hasBase: true,
  hasOurs: true,
  hasTheirs: true,
  binary: false,
  crlf: true,
}

function mockBackend() {
  const calls: { cmd: string; args: Record<string, unknown> }[] = []
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> })
    if (cmd === 'conflict_file') return file
    return null
  })
  return calls
}

const path = { path: 'c.txt' }

afterEach(() => clearMocks())

describe('Resolution', () => {
  it('resolves a conflict and saves with the line endings of the file', async () => {
    const calls = mockBackend()
    const r = new Resolution('/repo', path)
    await r.load()
    expect(r.remaining).toBe(1)

    r.choose(0, 'theirsThenOurs')
    expect(r.remaining).toBe(0)
    await r.save(true)

    const save = calls.find((c) => c.cmd === 'save_resolution')
    expect(save?.args).toMatchObject({ text: 'theirs\nours\n', crlf: true, markResolved: true })
  })

  it('asks before staging a file that still has markers', async () => {
    const calls = mockBackend()
    const r = new Resolution('/repo', path)
    await r.load()

    const done = r.save(true)
    for (let i = 0; i < 50 && !confirm.pending; i++) await new Promise((res) => setTimeout(res, 1))
    expect(confirm.pending?.title).toBe('Conflicts are left')
    confirm.answer(false)
    await done
    expect(calls.some((c) => c.cmd === 'save_resolution')).toBe(false)
  })

  it('takes a side after a confirmation', async () => {
    const calls = mockBackend()
    const r = new Resolution('/repo', path)
    await r.load()

    const done = r.takeSide('theirs', { ours: 'current', theirs: 'incoming' })
    for (let i = 0; i < 50 && !confirm.pending; i++) await new Promise((res) => setTimeout(res, 1))
    expect(confirm.pending?.title).toBe('Use the incoming version?')
    confirm.answer(true)
    await done
    expect(calls.find((c) => c.cmd === 'resolve_side')?.args.side).toBe('theirs')
  })
})
