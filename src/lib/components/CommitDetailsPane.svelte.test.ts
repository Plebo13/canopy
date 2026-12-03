import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Commit, CommitDetails } from '../api/history'
import { History } from '../stores/history.svelte'
import CommitDetailsPane from './CommitDetailsPane.svelte'

vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ setTheme: vi.fn() }) }))

const hash = (n: number) => n.toString(16).padStart(40, '0')

const commit = (n: number, parent?: number): Commit => ({
  hash: hash(n),
  parents: parent === undefined ? [] : [hash(parent)],
  authorName: 'Ada Lovelace',
  authorEmail: 'ada@example.invalid',
  authorTime: 1_700_000_000,
  committerName: 'Ada Lovelace',
  committerEmail: 'ada@example.invalid',
  commitTime: 1_700_000_000,
  subject: `Subject ${n}`,
  refs: [],
})

const details = (n: number, paths: string[]): CommitDetails => ({
  hash: hash(n),
  parents: [],
  message: `Subject ${n}\n\nThe body of ${n}.\n`,
  files: paths.map((path) => ({ kind: 'modified', path, oldPath: null })),
  filesTruncated: false,
})

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined

/** A history with two loaded commits. Commit 1 changes src/a.ts and README.md. */
function setup() {
  const history = new History('/repo')
  history.commits = [commit(1, 2), commit(2)]
  history.select(0)
  history.details = details(1, ['src/a.ts', 'README.md'])
  component = mount(CommitDetailsPane, { target, props: { history } })
  flushSync()
  return history
}

const tabs = () => [...target.querySelectorAll<HTMLElement>('[role="tab"]')]
const panel = (name: string) =>
  target.querySelector<HTMLElement>(`[role="tabpanel"][aria-labelledby$="tab-${name}"]`)!
/** The text of an element with white space collapsed, as the user reads it. */
const text = (el: Element) => el.textContent!.replace(/\s+/g, ' ')
const press = (el: HTMLElement, key: string) => {
  el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
  flushSync()
}

beforeEach(() => {
  localStorage.clear()
  // jsdom has no ResizeObserver, and the tree needs one for `bind:clientHeight`.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  mockIPC((cmd) => {
    if (cmd === 'commit_file_diff') return { binary: false, truncated: false, hunks: [] }
    return null
  })
  target = document.body.appendChild(document.createElement('div'))
})

afterEach(() => {
  vi.unstubAllGlobals()
  if (component) unmount(component)
  component = undefined
  target.remove()
  clearMocks()
})

describe('CommitDetailsPane header', () => {
  it('shows the avatar initials, author, short hash and subject', () => {
    setup()
    const head = target.querySelector('.head')!
    expect(head.querySelector('.avatar')?.textContent?.trim()).toBe('AL')
    expect(head.querySelector('.avatar')?.getAttribute('aria-hidden')).toBe('true')
    expect(head.querySelector('h2')?.textContent).toBe('Subject 1')
    expect(head.textContent).toContain('Ada Lovelace')
    expect(head.textContent).toContain(hash(1).slice(0, 7))
  })

  it('asks for a commit when none is selected', () => {
    const history = new History('/repo')
    component = mount(CommitDetailsPane, { target, props: { history } })
    flushSync()
    expect(target.textContent).toContain('Select a commit')
    expect(tabs()).toHaveLength(0)
  })

  it('makes no network request for the avatar', () => {
    setup()
    expect(target.querySelector('img')).toBeNull()
  })
})

describe('CommitDetailsPane tabs', () => {
  it('has a tablist with the tabs Commit and Changes, each linked to its panel', () => {
    setup()
    expect(target.querySelector('[role="tablist"]')?.getAttribute('aria-label')).toBe(
      'Commit details',
    )
    expect(tabs().map((t) => t.textContent?.trim())).toEqual(['Commit', 'Changes'])
    for (const tab of tabs()) {
      const owned = document.getElementById(tab.getAttribute('aria-controls')!)
      expect(owned?.getAttribute('role')).toBe('tabpanel')
      expect(owned?.getAttribute('aria-labelledby')).toBe(tab.id)
    }
  })

  it('selects one tab, and only that tab is in the tab order', () => {
    const history = setup()
    expect(history.detailsTab).toBe('changes')
    expect(tabs().map((t) => t.getAttribute('aria-selected'))).toEqual(['false', 'true'])
    expect(tabs().map((t) => t.tabIndex)).toEqual([-1, 0])
    expect(panel('changes').hidden).toBe(false)
    expect(panel('commit').hidden).toBe(true)
  })

  it('moves with the arrow keys, Home and End, and moves the focus', () => {
    const history = setup()
    press(tabs()[1], 'ArrowLeft')
    expect(history.detailsTab).toBe('commit')
    expect(document.activeElement).toBe(tabs()[0])
    expect(panel('commit').hidden).toBe(false)
    expect(panel('changes').hidden).toBe(true)

    press(tabs()[0], 'ArrowLeft') // wraps to the last tab
    expect(history.detailsTab).toBe('changes')
    press(tabs()[1], 'Home')
    expect(history.detailsTab).toBe('commit')
    press(tabs()[0], 'End')
    expect(history.detailsTab).toBe('changes')
    press(tabs()[1], 'ArrowRight') // wraps to the first tab
    expect(history.detailsTab).toBe('commit')
  })

  it('selects a tab with a click', () => {
    const history = setup()
    tabs()[0].click()
    flushSync()
    expect(history.detailsTab).toBe('commit')
  })

  it('keeps the tab when another commit is selected', () => {
    const history = setup()
    tabs()[0].click()
    history.selectHash(hash(2))
    flushSync()
    expect(history.detailsTab).toBe('commit')
  })
})

describe('Commit tab', () => {
  it('shows the full hash, the author, the parent and the whole message', () => {
    const history = setup()
    history.detailsTab = 'commit'
    flushSync()
    const text = panel('commit').textContent!
    expect(text).toContain(hash(1))
    expect(text).toContain('Ada Lovelace <ada@example.invalid>')
    expect(panel('commit').querySelector('.parents')?.textContent).toContain(hash(2).slice(0, 7))
    expect(panel('commit').querySelector('.message')?.textContent).toBe(
      'Subject 1\n\nThe body of 1.',
    )
  })

  it('shows the error of a failed load in full', () => {
    const history = setup()
    history.details = null
    history.detailsError = 'fatal: bad object abc\nline two'
    flushSync()
    const alerts = [...target.querySelectorAll('[role="alert"]')].map((el) => el.textContent)
    expect(alerts).toEqual(['fatal: bad object abc\nline two', 'fatal: bad object abc\nline two'])
  })
})

describe('Changes tab', () => {
  const rowNames = () =>
    [...panel('changes').querySelectorAll('[role="treeitem"]')].map((r) =>
      r.querySelector('.name')!.textContent!.trim(),
    )

  it('shows the changed files as a tree beside the diff', () => {
    setup()
    expect(panel('changes').querySelector('[role="tree"]')).not.toBeNull()
    expect(rowNames()).toEqual(['src', 'a.ts', 'README.md'])
    expect(panel('changes').querySelector('[role="separator"]')).not.toBeNull()
    expect(panel('changes').textContent).toContain('Select a file to see its changes.')
    expect(text(panel('changes'))).toContain('2 files changed')
  })

  it('shows the diff header with icon buttons once a file is selected', async () => {
    const history = setup()
    history.selectFile(history.details!.files[0])
    flushSync()
    await vi.waitFor(() => {
      flushSync()
      expect(panel('changes').querySelector('.diff-view header')).not.toBeNull()
    })
    const labels = [...panel('changes').querySelectorAll('.diff-view header button')].map((b) =>
      b.getAttribute('aria-label'),
    )
    expect(labels).toEqual(['Inline', 'Side by side'])
  })

  it('selects a file in the tree and shows its diff when the row gets the focus', () => {
    const history = setup()
    const file = [...panel('changes').querySelectorAll<HTMLElement>('[role="treeitem"]')].find(
      (r) => r.textContent?.includes('README.md'),
    )!
    file.click()
    flushSync()
    expect(history.selectedPath).toBe('README.md')
    expect(file.getAttribute('aria-selected')).toBe('true')
  })

  it('keeps the selected file when another commit has it', () => {
    const history = setup()
    history.selectFile(history.details!.files[1]) // README.md
    flushSync()
    history.selectHash(hash(2))
    history.details = details(2, ['README.md', 'other.txt'])
    flushSync()
    expect(history.selectedPath).toBe('README.md')
    const selected = [
      ...panel('changes').querySelectorAll('[role="treeitem"][aria-selected="true"]'),
    ]
    expect(selected.map((r) => r.querySelector('.name')!.textContent!.trim())).toEqual([
      'README.md',
    ])
  })

  it('shows the file list as truncated when the commit has too many files', () => {
    const history = setup()
    history.details = { ...details(1, ['a', 'b']), filesTruncated: true }
    flushSync()
    expect(text(panel('changes'))).toContain('2+ files changed')
    expect(text(panel('changes'))).toContain('Only the first 2 files are shown.')
  })

  it('says it loads while the details are missing', () => {
    const history = setup()
    history.details = null
    history.detailsError = null
    flushSync()
    expect(panel('changes').textContent).toContain('Loading…')
    expect(panel('changes').querySelector('[role="tree"]')).toBeNull()
  })
})
