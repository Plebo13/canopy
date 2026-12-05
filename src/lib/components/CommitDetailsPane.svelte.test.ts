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

  it('lets the browser pick the text direction of the subject, the author and the message', () => {
    setup()
    expect(target.querySelector('h2')?.getAttribute('dir')).toBe('auto')
    expect(target.querySelector('.head .author')?.getAttribute('dir')).toBe('auto')
    const authorLine = [...target.querySelectorAll('.commit-tab dd')].find((d) =>
      d.textContent?.includes('ada@example.invalid'),
    )
    expect(authorLine?.getAttribute('dir')).toBe('auto')
    expect(target.querySelector('.message')?.getAttribute('dir')).toBe('auto')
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
  it('has a tablist with the tabs Commit, Changes and File Tree, each linked to its panel', () => {
    setup()
    expect(target.querySelector('[role="tablist"]')?.getAttribute('aria-label')).toBe(
      'Commit details',
    )
    expect(tabs().map((t) => t.textContent?.trim())).toEqual(['Commit', 'Changes', 'File Tree'])
    for (const tab of tabs()) {
      const owned = document.getElementById(tab.getAttribute('aria-controls')!)
      expect(owned?.getAttribute('role')).toBe('tabpanel')
      expect(owned?.getAttribute('aria-labelledby')).toBe(tab.id)
    }
  })

  it('selects one tab, and only that tab is in the tab order', () => {
    const history = setup()
    expect(history.detailsTab).toBe('changes')
    expect(tabs().map((t) => t.getAttribute('aria-selected'))).toEqual(['false', 'true', 'false'])
    expect(tabs().map((t) => t.tabIndex)).toEqual([-1, 0, -1])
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
    expect(history.detailsTab).toBe('tree')
    press(tabs()[2], 'Home')
    expect(history.detailsTab).toBe('commit')
    press(tabs()[0], 'End')
    expect(history.detailsTab).toBe('tree')
    press(tabs()[2], 'ArrowRight') // wraps to the first tab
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

describe('File Tree tab', () => {
  const entry = (path: string, kind: 'file' | 'folder', size: number | null = 5) => ({
    name: path.split('/').pop(),
    path,
    kind,
    size,
  })

  /** Commit 1 and 2 have `src/a.ts` and `logo.png` (binary). Commit 2 lacks `README.md`. */
  function mockTree() {
    const calls: string[] = []
    mockIPC((cmd, args) => {
      const a = args as { commit: string; dir: string; path: string }
      if (cmd === 'tree_list') {
        calls.push(`tree_list ${a.commit.slice(-1)} ${a.dir}`)
        if (a.dir === '') {
          return {
            entries: [
              entry('src', 'folder', null),
              entry('logo.png', 'file', 2048),
              ...(a.commit === hash(1) ? [entry('README.md', 'file')] : []),
            ],
            truncated: false,
          }
        }
        if (a.dir === 'src') return { entries: [entry('src/a.ts', 'file')], truncated: false }
        return { entries: [], truncated: false }
      }
      if (cmd === 'file_at') {
        calls.push(`file_at ${a.commit.slice(-1)} ${a.path}`)
        if (a.path === 'logo.png') return { text: null, binary: true, size: 2048, truncated: false }
        return {
          text: `const n = ${a.commit.slice(-1)}\r\nexport {}\n`,
          binary: false,
          size: 30,
          truncated: false,
        }
      }
      return null
    })
    return calls
  }

  const rows = () => [...panel('tree').querySelectorAll<HTMLElement>('[role="treeitem"]')]
  const rowNames = () => rows().map((r) => r.querySelector('.name')!.textContent!.trim())
  const rowOf = (name: string) =>
    rows().find((r) => r.querySelector('.name')!.textContent!.trim() === name)!
  const flush = async (check: () => void) =>
    vi.waitFor(() => {
      flushSync()
      check()
    })
  const showTab = () => {
    tabs()[2].click()
    flushSync()
  }

  it('does not call Git until the tab is shown, then lists the top folder', async () => {
    const calls = mockTree()
    setup()
    flushSync()
    expect(calls).toEqual([])

    showTab()
    await flush(() => expect(rowNames()).toEqual(['src', 'logo.png', 'README.md']))
    expect(calls).toEqual([`tree_list 1 `])
    expect(panel('tree').querySelector('[role="tree"]')?.getAttribute('aria-label')).toBe(
      `Files of ${hash(1).slice(0, 7)}`,
    )
    expect(panel('tree').textContent).toContain('Select a file to see its content.')
  })

  it('opens a folder with the keyboard and loads it then', async () => {
    const calls = mockTree()
    setup()
    showTab()
    await flush(() => expect(rows()).toHaveLength(3))

    const tree = panel('tree').querySelector<HTMLElement>('[role="tree"]')!
    tree.focus()
    flushSync()
    press(tree, 'ArrowRight')
    await flush(() => expect(rowNames()).toEqual(['src', 'a.ts', 'logo.png', 'README.md']))
    expect(calls).toContain('tree_list 1 src')
  })

  it('shows the file with line numbers, without the CR of a CRLF line', async () => {
    mockTree()
    setup()
    showTab()
    await flush(() => expect(rows()).toHaveLength(3))
    rowOf('README.md').click()
    await flush(() => expect(panel('tree').querySelector('.code')).not.toBeNull())

    const lines = [...panel('tree').querySelectorAll('.code .row')].map((r) => text(r).trim())
    expect(lines).toEqual(['1 const n = 1', '2 export {}'])
    expect(panel('tree').querySelector('.code')?.getAttribute('aria-label')).toBe(
      'Content of README.md',
    )
  })

  it('moves with the arrow keys and shows each file', async () => {
    const calls = mockTree()
    setup()
    showTab()
    await flush(() => expect(rows()).toHaveLength(3))

    const tree = panel('tree').querySelector<HTMLElement>('[role="tree"]')!
    tree.focus()
    flushSync()
    press(tree, 'ArrowDown') // logo.png
    await flush(() => expect(calls).toContain('file_at 1 logo.png'))
    expect(rowOf('logo.png').getAttribute('aria-selected')).toBe('true')
  })

  it('shows the size only for a binary file', async () => {
    mockTree()
    setup()
    showTab()
    await flush(() => expect(rows()).toHaveLength(3))
    rowOf('logo.png').click()
    await flush(() => expect(panel('tree').textContent).toContain('Binary file (2.0 KB)'))
    expect(panel('tree').querySelector('.code')).toBeNull()
  })

  it('has the buttons Copy path, History and Blame', async () => {
    mockTree()
    const onhistory = vi.fn()
    const onblame = vi.fn()
    const writeText = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
    const history = new History('/repo')
    history.commits = [commit(1, 2), commit(2)]
    history.select(0)
    history.details = details(1, ['src/a.ts'])
    component = mount(CommitDetailsPane, { target, props: { history, onhistory, onblame } })
    flushSync()
    showTab()
    await flush(() => expect(rows()).toHaveLength(3))
    rowOf('README.md').click()
    await flush(() => expect(panel('tree').querySelector('.blob header')).not.toBeNull())

    const buttons = [...panel('tree').querySelectorAll<HTMLButtonElement>('.blob header button')]
    expect(buttons.map((b) => b.getAttribute('aria-label'))).toEqual([
      'Copy the path README.md',
      'Show the history of README.md',
      'Show the blame of README.md at this commit',
    ])
    buttons[0].click()
    buttons[1].click()
    buttons[2].click()
    expect(writeText).toHaveBeenCalledWith('README.md')
    expect(onhistory).toHaveBeenCalledWith('README.md')
    expect(onblame).toHaveBeenCalledWith('README.md')
  })

  it('keeps the open folder and the selected file for the next commit', async () => {
    const calls = mockTree()
    const history = setup()
    showTab()
    await flush(() => expect(rows()).toHaveLength(3))
    const tree = panel('tree').querySelector<HTMLElement>('[role="tree"]')!
    tree.focus()
    flushSync()
    press(tree, 'ArrowRight') // opens src
    await flush(() => expect(rowNames()).toContain('a.ts'))
    rowOf('a.ts').click()
    await flush(() => expect(calls).toContain('file_at 1 src/a.ts'))

    history.selectHash(hash(2))
    history.details = details(2, ['src/a.ts'])
    await flush(() => expect(calls).toContain('file_at 2 src/a.ts'))
    expect(rowNames()).toEqual(['src', 'a.ts', 'logo.png'])
    expect(rowOf('a.ts').getAttribute('aria-selected')).toBe('true')
    expect(panel('tree').querySelector('.code .row')?.textContent).toContain('const n = 2')
  })

  it('says so when the selected file is not in the next commit', async () => {
    mockTree()
    const history = setup()
    showTab()
    await flush(() => expect(rows()).toHaveLength(3))
    rowOf('README.md').click()
    await flush(() => expect(panel('tree').querySelector('.code')).not.toBeNull())

    history.selectHash(hash(2))
    history.details = details(2, [])
    await flush(() => expect(panel('tree').textContent).toContain('does not exist in this commit'))
    expect(panel('tree').querySelector('.code')).toBeNull()
  })

  it('shows the full error when the top folder fails', async () => {
    mockIPC((cmd) => {
      if (cmd === 'tree_list') throw new Error('fatal: bad object\nline two')
      return null
    })
    setup()
    showTab()
    await flush(() =>
      expect(panel('tree').querySelector('[role="alert"]')?.textContent).toContain(
        'fatal: bad object\nline two',
      ),
    )
  })
})

describe('CommitDetailsPane while the history reloads', () => {
  /** A backend that gives the same two commits again after a reload. */
  function mockReload() {
    mockIPC((cmd) => {
      if (cmd === 'ref_fingerprint') return 'a'
      if (cmd === 'log_open') return 7
      if (cmd === 'log_next') return { commits: [commit(1, 2), commit(2)], done: true }
      if (cmd === 'commit_details') return details(1, ['src/a.ts', 'README.md'])
      if (cmd === 'commit_file_diff') return { binary: false, truncated: false, hunks: [] }
      return null
    })
  }

  it('keeps the pane, and the focus on a tab', async () => {
    mockReload()
    const history = setup()
    const tab = tabs()[1]
    tab.focus()
    const reload = history.reload()
    flushSync()
    // The history list is empty now, but the pane and its focused tab are still there.
    expect(history.commits).toHaveLength(0)
    expect(tabs()[1]).toBe(tab)
    expect(document.activeElement).toBe(tab)
    await reload
    flushSync()
    expect(tabs()[1]).toBe(tab)
    expect(document.activeElement).toBe(tab)
    expect(target.querySelector('h2')?.textContent).toBe('Subject 1')
  })

  it('keeps the focus on the file tree', async () => {
    mockReload()
    const history = setup()
    const tree = panel('changes').querySelector<HTMLElement>('[role="tree"]')!
    tree.focus()
    const reload = history.reload()
    flushSync()
    expect(panel('changes').querySelector('[role="tree"]')).toBe(tree)
    expect(document.activeElement).toBe(tree)
    await reload
    flushSync()
    expect(panel('changes').querySelector('[role="tree"]')).toBe(tree)
    expect(document.activeElement).toBe(tree)
  })

  it('shows the first commit when the selected commit is gone after the reload', async () => {
    mockIPC((cmd) => {
      if (cmd === 'ref_fingerprint') return 'a'
      if (cmd === 'log_open') return 7
      if (cmd === 'log_next') return { commits: [commit(9)], done: true }
      if (cmd === 'commit_details') return details(9, ['x.ts'])
      return null
    })
    const history = setup()
    await history.reload()
    await vi.waitFor(() => expect(target.querySelector('h2')?.textContent).toBe('Subject 9'))
  })
})

describe('CommitDetailsPane "Open in" menu', () => {
  const rightClick = (name: string) => {
    const row = [...panel('changes').querySelectorAll<HTMLElement>('[data-index]')].find((r) =>
      r.textContent?.includes(name),
    )!
    row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))
    flushSync()
  }
  const entries = () => [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')]

  afterEach(() => document.querySelectorAll('[role="menu"]').forEach((m) => m.remove()))

  it('turns the entries off for a file that the commit deleted, and keeps them for a changed file', () => {
    const history = new History('/repo')
    history.commits = [commit(1, 2), commit(2)]
    history.select(0)
    history.details = {
      ...details(1, []),
      files: [
        { kind: 'deleted', path: 'gone.ts', oldPath: null },
        { kind: 'modified', path: 'kept.ts', oldPath: null },
      ],
    }
    component = mount(CommitDetailsPane, { target, props: { history, onopenin: vi.fn() } })
    flushSync()

    rightClick('gone.ts')
    expect(entries().length).toBeGreaterThan(0)
    expect(entries().every((e) => e.getAttribute('aria-disabled') === 'true')).toBe(true)
    document
      .querySelector('[role="menu"]')!
      .dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    flushSync()
    rightClick('kept.ts')
    expect(entries().every((e) => e.getAttribute('aria-disabled') === 'false')).toBe(true)
  })
})
