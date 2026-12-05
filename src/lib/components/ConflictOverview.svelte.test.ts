import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ConflictFile, ConflictSides } from '../api/files'
import { confirm } from '../stores/confirm.svelte'
import { Resolution } from '../stores/resolution.svelte'
import ConflictOverview from './ConflictOverview.svelte'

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
  ours: {
    label: ['main'],
    change: 'modified',
    lastCommit: {
      hash: 'a'.repeat(40),
      subject: 'Fix the parser',
      author: 'Ana',
      time: 1_700_000_000,
    },
  },
  theirs: { label: ['feature'], change: 'added', lastCommit: null },
}

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined

beforeEach(() => {
  target = document.createElement('div')
  document.body.append(target)
  mockIPC((cmd) => (cmd === 'conflict_file' ? file : cmd === 'conflict_sides' ? sides : null))
})

afterEach(() => {
  confirm.answer(false)
  if (component) unmount(component)
  component = undefined
  target.remove()
  clearMocks()
})

async function show(extra: Record<string, unknown> = {}) {
  const resolution = new Resolution('/repo', { path: 'c.txt' })
  await resolution.load()
  const onopen = vi.fn()
  component = mount(ConflictOverview, { target, props: { resolution, onopen, ...extra } })
  flushSync()
  return { resolution, onopen }
}

const button = (name: string) =>
  Array.from(target.querySelectorAll('button')).find((b) => b.textContent?.trim() === name)

describe('ConflictOverview', () => {
  it('shows one card per side with the branch, the change and the last commit', async () => {
    await show()
    const cards = target.querySelectorAll('article')
    expect(cards).toHaveLength(2)
    expect(cards[0].textContent).toContain('Current branch')
    expect(cards[0].textContent).toContain('main')
    expect(cards[0].textContent).toContain('Modified')
    expect(cards[0].textContent).toContain('Fix the parser')
    expect(cards[0].textContent).toContain('Ana')
    expect(cards[1].textContent).toContain('Incoming branch')
    expect(cards[1].textContent).toContain('feature')
    expect(cards[1].textContent).toContain('Added')
  })

  it('has a labelled checkbox for each card and opens the merge editor', async () => {
    const { onopen } = await show()
    const boxes = target.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')
    expect(boxes).toHaveLength(2)
    expect(boxes[0].closest('label')?.textContent).toContain('Use this version')
    button('Merge in Canopy')!.click()
    expect(onopen).toHaveBeenCalledOnce()
  })

  it('points to the Git setup when no merge tool is set up', async () => {
    mockIPC((cmd) => {
      if (cmd === 'conflict_file') return file
      if (cmd === 'conflict_sides') return sides
      if (cmd === 'open_merge_tool') throw { message: 'none', code: 'mergeToolNotConfigured' }
      return null
    })
    const onsetup = vi.fn()
    await show({ onsetup })
    button('Merge in external tool')!.click()
    await vi.waitFor(() => {
      flushSync()
      expect(target.textContent).toContain('No merge tool is set up in Git')
    })
    button('Open the Git setup')!.click()
    expect(onsetup).toHaveBeenCalledOnce()
  })

  it('keeps a side card checked while the confirmation is open, and unchecks it after No', async () => {
    const calls: string[] = []
    mockIPC((cmd) => {
      calls.push(cmd)
      if (cmd === 'conflict_file') return file
      if (cmd === 'conflict_sides') return sides
      return null
    })
    await show()
    const boxes = () => [...target.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')]
    boxes()[0].click()
    flushSync()
    await vi.waitFor(() => expect(confirm.pending).not.toBeNull())
    // The confirmation is open: the card is checked, and both boxes are locked.
    expect(boxes()[0].checked).toBe(true)
    expect(boxes().every((box) => box.disabled)).toBe(true)

    confirm.answer(false)
    await vi.waitFor(() => {
      flushSync()
      expect(boxes()[0].checked).toBe(false)
    })
    expect(boxes().every((box) => !box.disabled)).toBe(true)
    expect(calls).not.toContain('resolve_side')
  })
})
