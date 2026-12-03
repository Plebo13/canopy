import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { FileDiff } from '../api/diff'
import { settings } from '../stores/settings.svelte'
import DiffView from './DiffView.svelte'

vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ setTheme: vi.fn() }) }))

const diff: FileDiff = {
  binary: false,
  truncated: false,
  hunks: [
    {
      oldStart: 1,
      oldLines: 2,
      newStart: 1,
      newLines: 2,
      section: '',
      lines: [
        { kind: 'context', oldLine: 1, newLine: 1, text: 'fn main() {', noNewline: false },
        {
          kind: 'removed',
          oldLine: 2,
          newLine: null,
          text: '    let a = "<b>";',
          noNewline: false,
        },
        {
          kind: 'added',
          oldLine: null,
          newLine: 2,
          text: '    let b = 1; // <i>x</i>',
          noNewline: false,
        },
      ],
    },
  ],
}

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined

async function show(path: string, expectColour = path.endsWith('.rs')) {
  component = mount(DiffView, {
    target,
    props: { file: { kind: 'modified', path, oldPath: null }, diff, error: null },
  })
  flushSync()
  // The language loads with a dynamic import.
  await vi.waitFor(() => {
    flushSync()
    if (expectColour) expect(target.querySelector('.tok-keyword')).not.toBeNull()
  })
}

const rowText = () => [...target.querySelectorAll('.row .text')].map((el) => el.textContent)

beforeEach(() => {
  localStorage.clear()
  settings.syntaxHighlighting = true
  settings.diffMode = 'inline'
  target = document.body.appendChild(document.createElement('div'))
})

afterEach(() => {
  if (component) unmount(component)
  component = undefined
  target.remove()
})

describe('DiffView syntax highlighting', () => {
  it('colours the lines of a known language and keeps the text', async () => {
    await show('src/main.rs')
    expect(target.querySelectorAll('.tok-keyword').length).toBeGreaterThan(0)
    expect(rowText()).toEqual([
      ' fn main() {',
      '-    let a = "<b>";',
      '+    let b = 1; // <i>x</i>',
    ])
  })

  it('never creates elements from the file content', async () => {
    await show('src/main.rs')
    expect(target.querySelector('b')).toBeNull()
    expect(target.querySelector('i')).toBeNull()
  })

  it('shows plain text for an unknown extension', async () => {
    await show('notes.txt')
    expect(target.querySelector('[class*="tok-"]')).toBeNull()
    expect(rowText()).toEqual([
      ' fn main() {',
      '-    let a = "<b>";',
      '+    let b = 1; // <i>x</i>',
    ])
  })

  it('shows plain text when the setting is off', async () => {
    settings.syntaxHighlighting = false
    await show('src/main.rs', false)
    await new Promise((resolve) => setTimeout(resolve, 20))
    flushSync()
    expect(target.querySelector('[class*="tok-"]')).toBeNull()
  })

  it('colours the split view too', async () => {
    settings.diffMode = 'split'
    await show('src/main.rs')
    expect(target.querySelectorAll('.split-row .tok-keyword').length).toBeGreaterThan(0)
    expect(target.querySelector('.split-row')?.textContent).toContain('fn main() {')
  })
})
