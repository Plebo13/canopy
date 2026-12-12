import { EditorView } from '@codemirror/view'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ConflictFile } from '../api/files'
import { confirm } from '../stores/confirm.svelte'
import { Resolution } from '../stores/resolution.svelte'
import MergeEditor from './MergeEditor.svelte'

const working = [
  'top',
  '<<<<<<< HEAD',
  'ours',
  '=======',
  'theirs',
  '>>>>>>> other',
  'mid',
  '<<<<<<< HEAD',
  'a',
  '=======',
  'b',
  '>>>>>>> other',
  'end',
  '',
].join('\n')

const file: ConflictFile = {
  base: null,
  ours: 'ours\n',
  theirs: 'theirs\n',
  working,
  hasBase: false,
  hasOurs: true,
  hasTheirs: true,
  binary: false,
  crlf: false,
}

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined
const current: ConflictFile = { ...file }
let calls: { cmd: string; args: Record<string, unknown> }[]

// jsdom has no layout. CodeMirror asks for rectangles when it measures.
beforeEach(() => {
  Range.prototype.getClientRects = () =>
    ({
      length: 0,
      item: () => null,
      [Symbol.iterator]: [][Symbol.iterator],
    }) as unknown as DOMRectList
  Range.prototype.getBoundingClientRect = () => new DOMRect()
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '')
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.removeAttribute('open')
    this.dispatchEvent(new Event('close'))
  }
  localStorage.clear()
  target = document.body.appendChild(document.createElement('div'))
  calls = []
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> })
    return cmd === 'conflict_file' ? current : null
  })
})

afterEach(() => {
  if (component) unmount(component)
  component = undefined
  target.remove()
  clearMocks()
})

const diff3 = [
  'top',
  '<<<<<<< HEAD',
  'ours',
  '||||||| base',
  'old',
  '=======',
  'theirs',
  '>>>>>>> other',
  'end',
  '',
].join('\n')

async function open(over: Partial<ConflictFile> = {}) {
  Object.assign(current, file, over)
  const resolution = new Resolution('/repo', { path: 'c.txt' })
  await resolution.load()
  const onclose = vi.fn()
  component = mount(MergeEditor, { target, props: { resolution, onclose } })
  flushSync()
  await Promise.resolve()
  flushSync()
  return { resolution, onclose }
}

const dialog = () => document.querySelector('dialog.merge') as HTMLDialogElement
const button = (name: RegExp) =>
  [...document.querySelectorAll('dialog.merge button')].find((b) =>
    name.test(b.textContent ?? ''),
  ) as HTMLButtonElement
/** The text of the CodeMirror panes: left, right, result. */
const panes = () =>
  [...document.querySelectorAll<HTMLElement>('dialog.merge .cm-content')].map(
    (el) => el.textContent ?? '',
  )

describe('MergeEditor', () => {
  it('gives each take button its own icon', async () => {
    await open({ working: diff3, base: 'old\n', hasBase: true })
    const icons = [/Take left/, /Take right/, /Take base/].map((name) => {
      const svg = button(name)?.querySelector('svg.icon')
      expect(svg, String(name)).not.toBeNull()
      expect(svg?.getAttribute('aria-hidden')).toBe('true')
      return svg?.innerHTML
    })
    expect(new Set(icons).size).toBe(3)
  })

  it('shows ours on the left, theirs on the right and the markers in the result', async () => {
    await open()
    const [left, right, result] =
      panes().length === 3 ? panes() : [panes()[0], panes()[1], panes()[3]]
    expect(left).toContain('ours')
    expect(left).not.toContain('theirs')
    expect(right).toContain('theirs')
    expect(right).not.toContain('ours')
    expect(result).toContain('<<<<<<< HEAD')
    expect(dialog().open).toBe(true)
    expect(document.querySelector('.counter')?.textContent).toContain('1/2')
    expect(button(/^Resolve$/).disabled).toBe(true)
  })

  it('takes a side, both sides and moves between the conflicts with the keyboard', async () => {
    const { resolution } = await open()
    button(/Take left/).click()
    flushSync()
    expect(resolution.text()).toBe('top\nours\nmid\n' + working.split('mid\n')[1])
    const press = (key: string) => {
      dialog().dispatchEvent(
        new KeyboardEvent('keydown', { key, altKey: true, bubbles: true, cancelable: true }),
      )
      flushSync()
    }
    press('ArrowDown')
    expect(resolution.active).toBe(1)
    press('ArrowRight')
    press('ArrowLeft')
    expect(resolution.merge?.blocks[1].picks).toEqual(['theirs', 'ours'])
    expect(resolution.text()).toBe('top\nours\nmid\nb\na\nend\n')
    // The result pane has the new text.
    expect(panes().at(-1)).toContain('b')
    expect(button(/^Resolve$/).disabled).toBe(false)
  })

  it('resolves, saves the file and closes', async () => {
    const { resolution, onclose } = await open()
    resolution.take('ours')
    resolution.select(1)
    resolution.take('theirs')
    flushSync()
    button(/^Resolve$/).click()
    await vi.waitFor(() => expect(onclose).toHaveBeenCalled())
    const save = calls.find((c) => c.cmd === 'save_resolution')
    expect(save?.args).toMatchObject({ text: 'top\nours\nmid\nb\nend\n', markResolved: true })
  })

  it('asks before it closes with changes, and closes at once without', async () => {
    const { resolution, onclose } = await open()
    button(/^Cancel$/).click()
    await vi.waitFor(() => expect(onclose).toHaveBeenCalledTimes(1))

    if (component) unmount(component)
    component = undefined
    const second = await open()
    second.resolution.take('ours')
    button(/^Cancel$/).click()
    await vi.waitFor(() => expect(confirm.pending?.title).toBe('Discard your changes?'))
    confirm.answer(false)
    await Promise.resolve()
    expect(second.onclose).not.toHaveBeenCalled()
    expect(dialog().open).toBe(true)
    expect(resolution.hasChanges()).toBe(false)
  })

  it('keeps the edits of the user outside the open conflicts and refuses edits inside them', async () => {
    const { resolution } = await open()
    const contents = document.querySelectorAll<HTMLElement>('dialog.merge .cm-content')
    const result = EditorView.findFromDOM(
      contents[contents.length - 1].closest<HTMLElement>('.cm-editor')!,
    )!

    // Inside the first open conflict: dropped.
    result.dispatch({ changes: { from: 20, insert: 'x' }, userEvent: 'input.type' })
    expect(result.state.doc.toString()).toBe(working)
    expect(resolution.hasChanges()).toBe(false)

    // On the line "mid": allowed, and the store has it.
    const mid = working.indexOf('mid')
    result.dispatch({
      changes: { from: mid, to: mid + 3, insert: 'middle' },
      userEvent: 'input.type',
    })
    expect(resolution.merge?.doc).toBe(result.state.doc.toString())
    expect(resolution.hasChanges()).toBe(true)

    // A choice keeps the edit.
    resolution.take('theirs')
    flushSync()
    expect(result.state.doc.toString()).toBe(resolution.merge?.doc)
    expect(result.state.doc.toString()).toContain('top\ntheirs\nmiddle\n')
  })
})
