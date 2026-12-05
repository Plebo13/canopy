import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { FileBlob, TreeEntry } from '../api/history'
import FileBlobView from './FileBlobView.svelte'

const blob: FileBlob = { text: 'let a = 1\n', binary: false, size: 10, truncated: false }
const entry = (path: string): TreeEntry => ({ name: path, path, kind: 'file', size: 10 })

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined
const writeText = vi.fn<(text: string) => Promise<void>>()

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  writeText.mockReset()
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
  target = document.body.appendChild(document.createElement('div'))
})

afterEach(() => {
  vi.unstubAllGlobals()
  if (component) unmount(component)
  component = undefined
  target.remove()
})

const props = $state({ path: 'a.ts', entry: entry('a.ts') })

function show(path = 'a.ts') {
  props.path = path
  props.entry = entry(path)
  component = mount(FileBlobView, {
    target,
    props: {
      get path() {
        return props.path
      },
      get entry() {
        return props.entry
      },
      blob,
      loading: false,
      error: null,
    },
  })
  flushSync()
}

const live = () => target.querySelector('[role="status"]')!
const copyButton = () =>
  target.querySelector<HTMLButtonElement>('button[aria-label^="Copy the path"]')!
const settle = () => vi.waitFor(() => flushSync())

describe('FileBlobView Copy path', () => {
  it('has a polite status region that is empty at first', () => {
    show()
    expect(live().textContent?.trim()).toBe('')
  })

  it('says that the path was copied', async () => {
    writeText.mockResolvedValue()
    show()
    copyButton().click()
    await vi.waitFor(() => {
      flushSync()
      expect(live().textContent).toContain('The path was copied.')
    })
    expect(writeText).toHaveBeenCalledWith('a.ts')
  })

  it('says that the copy failed, and clears this when another file is selected', async () => {
    writeText.mockRejectedValue(new Error('denied'))
    show()
    copyButton().click()
    await vi.waitFor(() => {
      flushSync()
      expect(live().textContent).toContain('The path was not copied')
    })
    props.path = 'b.ts'
    props.entry = entry('b.ts')
    await settle()
    expect(live().textContent?.trim()).toBe('')
    expect(copyButton().title).toBe('Copy path')
  })
})
