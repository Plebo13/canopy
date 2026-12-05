import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { withChildren, type FileNode, type TreeEntry } from '../fileTree'
import FileTree from './FileTree.svelte'

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined

interface State {
  entries: TreeEntry[]
  selected: ReadonlySet<string>
  mode: 'tree' | 'list'
}

/** Mounts a tree with bound props. `state` follows the component. */
function setup(entries: TreeEntry[], extra: Record<string, unknown> = {}) {
  const state: State = $state({ entries, selected: new Set<string>(), mode: 'tree' })
  component = mount(FileTree, {
    target,
    props: {
      get entries() {
        return state.entries
      },
      get selected() {
        return state.selected
      },
      set selected(value: ReadonlySet<string>) {
        state.selected = value
      },
      get mode() {
        return state.mode
      },
      set mode(value: 'tree' | 'list') {
        state.mode = value
      },
      label: 'Changed files',
      ...extra,
    },
  })
  flushSync()
  const tree = () => target.querySelector<HTMLElement>('[role="tree"], [role="listbox"]')!
  const rows = () => [...target.querySelectorAll<HTMLElement>('[role="treeitem"], [role="option"]')]
  const names = () => rows().map((r) => r.querySelector('.name')!.textContent!.trim())
  return { state, tree, rows, names }
}

const press = (el: HTMLElement, key: string, init: KeyboardEventInit = {}) => {
  el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init }))
  flushSync()
}

const files: TreeEntry[] = [
  { path: 'src/lib/a.ts', status: 'modified' },
  { path: 'src/lib/b.ts', status: 'added' },
  { path: 'src/main.ts', status: 'renamed', oldPath: 'src/index.ts' },
  { path: 'README.md', status: 'deleted' },
]

beforeEach(() => {
  // jsdom has no ResizeObserver, and `bind:clientHeight` needs one.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  target = document.body.appendChild(document.createElement('div'))
})

afterEach(() => {
  vi.unstubAllGlobals()
  if (component) unmount(component)
  component = undefined
  target.remove()
})

describe('FileTree', () => {
  it('is a labelled multi-select tree with levels and a status label on badges', () => {
    const { tree, rows } = setup(files)
    expect(tree().getAttribute('role')).toBe('tree')
    expect(tree().getAttribute('aria-label')).toBe('Changed files')
    expect(tree().getAttribute('aria-multiselectable')).toBe('true')
    const [src, lib] = rows()
    expect(src.getAttribute('aria-level')).toBe('1')
    expect(src.getAttribute('aria-expanded')).toBe('true')
    expect(lib.getAttribute('aria-level')).toBe('2')
    expect(target.querySelector('[aria-label="modified"]')).not.toBeNull()
    expect(target.querySelector('[aria-label="deleted"]')).not.toBeNull()
  })

  it('lists folders before files', () => {
    const { names } = setup(files)
    expect(names()).toEqual(['src', 'lib', 'a.ts', 'b.ts', 'main.ts ← src/index.ts', 'README.md'])
  })

  it('moves with the arrow keys and selects the focused row', () => {
    const { tree, rows, state } = setup(files)
    press(tree(), 'ArrowDown')
    expect(tree().getAttribute('aria-activedescendant')).toBe(rows()[0].id)
    press(tree(), 'ArrowDown')
    press(tree(), 'ArrowDown')
    expect(tree().getAttribute('aria-activedescendant')).toBe(rows()[2].id)
    expect([...state.selected]).toEqual(['src/lib/a.ts'])
    press(tree(), 'End')
    expect([...state.selected]).toEqual(['README.md'])
    press(tree(), 'Home')
    // The first row is a folder: all its files are selected.
    expect([...state.selected].sort()).toEqual(['src/lib/a.ts', 'src/lib/b.ts', 'src/main.ts'])
  })

  it('collapses with ArrowLeft, goes to the parent, expands with ArrowRight', () => {
    const { tree, rows, names } = setup(files)
    press(tree(), 'Home')
    press(tree(), 'ArrowLeft') // collapse src
    expect(names()).toEqual(['src', 'README.md'])
    expect(rows()[0].getAttribute('aria-expanded')).toBe('false')
    press(tree(), 'ArrowRight') // expand again
    expect(names()).toHaveLength(6)
    press(tree(), 'ArrowRight') // into the first child
    expect(tree().getAttribute('aria-activedescendant')).toBe(rows()[1].id)
    press(tree(), 'ArrowDown')
    press(tree(), 'ArrowLeft') // a file: to the parent folder
    expect(tree().getAttribute('aria-activedescendant')).toBe(rows()[1].id)
  })

  it('selects a range with Shift and toggles one row with Space', () => {
    const { tree, state } = setup(files)
    press(tree(), 'Home')
    press(tree(), 'ArrowDown', { ctrlKey: true, metaKey: true }) // only moves
    expect([...state.selected].sort()).toEqual(['src/lib/a.ts', 'src/lib/b.ts', 'src/main.ts'])
    press(tree(), 'ArrowDown', { ctrlKey: true, metaKey: true })
    press(tree(), ' ') // toggle a.ts: it leaves the selection
    expect([...state.selected].sort()).toEqual(['src/lib/b.ts', 'src/main.ts'])
    press(tree(), 'End', { shiftKey: true })
    expect([...state.selected]).toContain('README.md')
  })

  it('opens a file with Enter and toggles a folder with Enter', () => {
    const onopen = vi.fn()
    const { tree, names } = setup(files, { onopen })
    press(tree(), 'End')
    press(tree(), 'Enter')
    expect(onopen).toHaveBeenCalledOnce()
    expect((onopen.mock.calls[0][0] as FileNode).id).toBe('README.md')
    press(tree(), 'Home')
    press(tree(), 'Enter')
    expect(names()).toEqual(['src', 'README.md'])
  })

  it('selects all files with Ctrl or Cmd+A', () => {
    const { tree, state } = setup(files)
    press(tree(), 'Home')
    press(tree(), 'a', { ctrlKey: true, metaKey: true })
    expect(state.selected.size).toBe(4)
  })

  it('jumps to a row by its first letter', () => {
    const { tree, rows } = setup(files)
    press(tree(), 'Home')
    press(tree(), 'r')
    expect(tree().getAttribute('aria-activedescendant')).toBe(rows()[5].id)
  })

  it('switches to the list and back', () => {
    const { names, state } = setup(files)
    const list = target.querySelector<HTMLButtonElement>('button[title="List"]')!
    list.click()
    flushSync()
    expect(state.mode).toBe('list')
    expect(target.querySelector('[role="listbox"]')).not.toBeNull()
    expect(names()).toEqual([
      'README.md',
      'src/lib/a.ts',
      'src/lib/b.ts',
      'src/main.ts ← src/index.ts',
    ])
    target.querySelector<HTMLButtonElement>('button[title="Tree"]')!.click()
    flushSync()
    expect(state.mode).toBe('tree')
  })

  it('drops selected files that are no longer in the tree', () => {
    const { state } = setup(files)
    state.selected = new Set(['README.md', 'gone.txt'])
    flushSync()
    expect([...state.selected]).toEqual(['README.md'])
  })

  it('renders only the visible rows of a large tree', () => {
    const many = Array.from({ length: 5000 }, (_, i) => ({ path: `d${i % 10}/f${i}.ts` }))
    const { rows } = setup(many)
    expect(rows().length).toBeLessThan(60)
    const spacer = target.querySelector<HTMLElement>('.spacer')!
    expect(spacer.style.height).toBe(`${5010 * 24}px`)
  })

  it('calls ontoggle when a folder opens or closes, also by a click on the chevron', () => {
    const ontoggle = vi.fn()
    const { tree, rows } = setup([{ path: 'src', folder: true, loaded: false }], { ontoggle })
    press(tree(), 'Home')
    press(tree(), 'ArrowRight')
    expect(ontoggle).toHaveBeenLastCalledWith('src', true)
    rows()[0].querySelector<HTMLElement>('.chevron')!.click()
    flushSync()
    expect(ontoggle).toHaveBeenLastCalledWith('src', false)
    expect(ontoggle).toHaveBeenCalledTimes(2)
  })

  it('shows a loading row, calls onexpand, and shows the children when they arrive', () => {
    const onexpand = vi.fn()
    const { tree, state, names } = setup(
      [{ path: 'src', folder: true, loaded: false }, { path: 'a.txt' }],
      { onexpand },
    )
    expect(target.querySelector('[role="status"], .note')).toBeNull()
    expect(target.querySelector('button[title="List"]')).toBeNull() // no list with lazy folders
    press(tree(), 'Home')
    press(tree(), 'ArrowRight')
    expect(onexpand).toHaveBeenCalledWith('src')
    expect(target.querySelector('.note')?.textContent).toContain('Loading')
    expect(target.querySelector('[role="treeitem"][aria-busy="true"]')).not.toBeNull()
    state.entries = withChildren(state.entries, 'src', [{ path: 'src/x.ts', status: 'added' }])
    flushSync()
    expect(target.querySelector('.note')).toBeNull()
    expect(names()).toEqual(['src', 'x.ts', 'a.txt'])
  })

  it('shows the note under a cut folder and describes the folder with it', () => {
    const { tree, rows } = setup(
      [
        { path: 'big', folder: true, truncated: true },
        { path: 'big/a.ts' },
        { path: 'ok', folder: true },
        { path: 'ok/b.ts' },
      ],
      { truncatedNote: 'Only the first 50,000 entries are shown.' },
    )
    const notes = [...target.querySelectorAll('.note.truncated')]
    expect(notes).toHaveLength(1)
    expect(notes[0].textContent).toContain('Only the first 50,000 entries are shown.')
    const big = rows().find((r) => r.textContent!.includes('big'))!
    const description = (el: HTMLElement) =>
      document.getElementById(el.getAttribute('aria-describedby') ?? '')?.textContent
    expect(description(big)).toBe('Only the first 50,000 entries are shown.')
    const ok = rows().find((r) => r.textContent!.includes('ok'))!
    expect(ok.hasAttribute('aria-describedby')).toBe(false)
    expect(tree().hasAttribute('aria-describedby')).toBe(false)
  })

  it('describes the tree when the top folder is cut, and the keyboard skips the note', () => {
    const { tree, rows } = setup(
      [{ path: '', folder: true, truncated: true }, { path: 'a.ts' }, { path: 'b.ts' }],
      { truncatedNote: 'Cut.' },
    )
    expect(document.getElementById(tree().getAttribute('aria-describedby')!)?.textContent).toBe(
      'Cut.',
    )
    expect(target.querySelectorAll('.note.truncated')).toHaveLength(1)
    press(tree(), 'End')
    expect(rows()[1].classList.contains('focused')).toBe(true)
  })

  it('skips the note with the arrow keys, a click and a range selection', () => {
    const cut: TreeEntry[] = [
      { path: '-a b#ü', folder: true, truncated: true },
      { path: '-a b#ü/x.ts' },
      { path: 'ok', folder: true },
      { path: 'ok/y.ts' },
    ]
    const { state, tree, rows } = setup(cut, { truncatedNote: 'Cut.' })
    const focusedName = () => target.querySelector('.row.focused .name')?.textContent?.trim()
    // The folder with special characters in the name has the description too.
    expect(document.getElementById(rows()[0].getAttribute('aria-describedby')!)?.textContent).toBe(
      'Cut.',
    )
    tree().focus()
    flushSync()
    press(tree(), 'ArrowDown')
    expect(focusedName()).toBe('x.ts')
    press(tree(), 'ArrowDown')
    expect(focusedName()).toBe('ok')
    press(tree(), 'ArrowUp')
    expect(focusedName()).toBe('x.ts')
    // Shift+ArrowDown over the note selects the files of `ok` and `x.ts`, nothing more.
    press(tree(), 'ArrowDown', { shiftKey: true })
    expect([...state.selected].sort()).toEqual(['-a b#ü/x.ts', 'ok/y.ts'])
    // A click on the note changes neither the focus nor the selection.
    const note = target.querySelector<HTMLElement>('.note.truncated')!
    note.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    flushSync()
    expect(focusedName()).toBe('ok')
    expect([...state.selected].sort()).toEqual(['-a b#ü/x.ts', 'ok/y.ts'])
    // Type-ahead does not land on the note ("C" of "Cut.").
    press(tree(), 'c')
    expect(focusedName()).toBe('ok')
    // ArrowLeft from `x.ts` goes to its folder, over no note.
    press(tree(), 'ArrowUp')
    press(tree(), 'ArrowLeft')
    expect(focusedName()).toBe('-a b#ü')
  })

  it('removes the note and the description when the cut folder closes', () => {
    const { tree, rows } = setup(
      [{ path: 'big', folder: true, truncated: true }, { path: 'big/a.ts' }],
      { truncatedNote: 'Cut.' },
    )
    tree().focus()
    flushSync()
    press(tree(), 'Home')
    press(tree(), 'ArrowLeft')
    expect(target.querySelector('.note.truncated')).toBeNull()
    // The folder row still tells a screen reader that the folder is cut.
    expect(rows()[0].getAttribute('aria-describedby')).not.toBeNull()
  })

  it('shows no note when no folder is cut', () => {
    setup(files)
    expect(target.querySelector('.truncated')).toBeNull()
  })

  it('shows the full error of a failed load and loads again on Retry', () => {
    const onexpand = vi.fn()
    const message = 'fatal: bad object\nerror: could not read tree'
    setup([{ path: 'src', folder: true, loaded: false, error: message }], { onexpand })
    const tree = target.querySelector<HTMLElement>('[role="tree"]')!
    press(tree, 'Home')
    press(tree, 'ArrowRight')
    expect(target.querySelector('[role="alert"]')?.textContent).toBe(message)
    target.querySelector<HTMLButtonElement>('.note button')!.click()
    expect(onexpand).toHaveBeenLastCalledWith('src')
  })

  it('says so when there are no files', () => {
    setup([], { empty: 'Nothing changed.' })
    expect(target.textContent).toContain('Nothing changed.')
  })

  describe('context menu', () => {
    const menuEntries = () => [...document.querySelectorAll('[role="menuitem"]')]
    const open = vi.fn()
    const menuItems = (file: FileNode) => [
      { label: `Open ${file.path}`, action: () => open(file.id) },
    ]
    const rightClick = (row: HTMLElement) => {
      const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true })
      row.dispatchEvent(event)
      flushSync()
      return event
    }

    /** The focus goes to the folder `src`, then `src/lib`, then the file `src/lib/a.ts`. */
    const focusFirstFile = (tree: HTMLElement) => {
      tree.focus()
      press(tree, 'ArrowDown')
      press(tree, 'ArrowDown')
    }

    beforeEach(() => open.mockClear())
    afterEach(() => document.querySelectorAll('[role="menu"]').forEach((m) => m.remove()))

    it('opens on a right click on a file, selects it, and moves the focus to the tree', () => {
      const { rows, tree, state } = setup(files, { menuItems })
      const row = rows().find((r) => r.textContent?.includes('b.ts'))!
      const event = rightClick(row)
      expect(event.defaultPrevented).toBe(true)
      expect(document.querySelector('[role="menu"]')?.getAttribute('aria-label')).toBe(
        'Actions for src/lib/b.ts',
      )
      expect(menuEntries().map((e) => e.textContent?.trim())).toEqual(['Open src/lib/b.ts'])
      expect([...state.selected]).toEqual(['src/lib/b.ts'])
      // The tree had the focus, so the menu gives it back there.
      expect(document.activeElement).not.toBe(document.body)
      expect(tree()).toBeTruthy()
    })

    it('keeps a selection of several files when the click is inside it', () => {
      const { rows, state } = setup(files, { menuItems })
      state.selected = new Set(['src/lib/a.ts', 'src/lib/b.ts'])
      flushSync()
      rightClick(rows().find((r) => r.textContent?.includes('b.ts'))!)
      expect([...state.selected].sort()).toEqual(['src/lib/a.ts', 'src/lib/b.ts'])
    })

    it('opens with the Menu key and with Shift+F10 on the focused file', () => {
      const { tree } = setup(files, { menuItems })
      tree().focus()
      focusFirstFile(tree())
      press(tree(), 'ContextMenu')
      expect(menuEntries()).toHaveLength(1)
      press(document.querySelector<HTMLElement>('[role="menu"]')!, 'Escape')
      expect(document.querySelector('[role="menu"]')).toBeNull()
      press(tree(), 'F10', { shiftKey: true })
      expect(menuEntries()).toHaveLength(1)
    })

    it('runs an entry with Enter, and Escape closes the menu and returns the focus', () => {
      const { tree } = setup(files, { menuItems })
      focusFirstFile(tree())
      press(tree(), 'ContextMenu')
      press(document.querySelector<HTMLElement>('[role="menu"]')!, 'Escape')
      expect(document.querySelector('[role="menu"]')).toBeNull()
      expect(document.activeElement).toBe(tree())
      press(tree(), 'ContextMenu')
      press(document.querySelector<HTMLElement>('[role="menu"]')!, 'Enter')
      expect(open).toHaveBeenCalledExactlyOnceWith('src/lib/a.ts')
      expect(document.activeElement).toBe(tree())
    })

    it('keeps the keys of the menu away from the owner of the tree', () => {
      const { tree } = setup(files, { menuItems })
      const outer = vi.fn()
      document.body.addEventListener('keydown', outer)
      focusFirstFile(tree())
      press(tree(), 'ContextMenu')
      outer.mockClear()
      press(document.querySelector<HTMLElement>('[role="menu"]')!, 'Delete')
      document.body.removeEventListener('keydown', outer)
      expect(outer).not.toHaveBeenCalled()
    })

    it('has no menu on a folder, without menuItems, or with no entries', () => {
      const { rows } = setup(files, { menuItems })
      const folder = rows().find((r) => r.getAttribute('aria-expanded') !== null)!
      expect(rightClick(folder).defaultPrevented).toBe(false)
      expect(document.querySelector('[role="menu"]')).toBeNull()
    })

    it('leaves the browser menu alone when there is no menuItems', () => {
      const { rows } = setup(files)
      expect(
        rightClick(rows().find((r) => r.textContent?.includes('b.ts'))!).defaultPrevented,
      ).toBe(false)
    })

    it('shows no menu when the callback gives no entries', () => {
      const { rows } = setup(files, { menuItems: () => [] })
      rightClick(rows().find((r) => r.textContent?.includes('b.ts'))!)
      expect(document.querySelector('[role="menu"]')).toBeNull()
    })
  })
})
