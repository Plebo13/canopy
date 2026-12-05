import { describe, expect, it, vi } from 'vitest'
import {
  commandFor,
  fileEntries,
  fileManagerName,
  fileMenuItems,
  repoEntries,
  worktreeEntries,
} from './openIn'

const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15'
const WINDOWS = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36'
const LINUX = 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15'

describe('fileManagerName', () => {
  it('names the file manager of the OS', () => {
    expect(fileManagerName(MAC)).toBe('Finder')
    expect(fileManagerName(WINDOWS)).toBe('Explorer')
    expect(fileManagerName(LINUX)).toBe('File manager')
  })
})

describe('commandFor', () => {
  const commands = { terminalCommand: ' kitty ', editorCommand: 'code --wait' }

  it('gives the trimmed editor and terminal commands', () => {
    expect(commandFor('editor', commands)).toBe('code --wait')
    expect(commandFor('terminal', commands)).toBe('kitty')
  })

  it('gives null for an empty command, so the backend uses the OS default', () => {
    expect(commandFor('terminal', { ...commands, terminalCommand: '  ' })).toBeNull()
    expect(commandFor('editor', { ...commands, editorCommand: '' })).toBeNull()
  })

  it('gives no command for the file manager and the default app', () => {
    expect(commandFor('fileManager', commands)).toBeNull()
    expect(commandFor('defaultApp', commands)).toBeNull()
  })
})

describe('menu entries', () => {
  it('repository menu: file manager, terminal, and the editor only when it is set', () => {
    expect(repoEntries(true, MAC)).toEqual([
      { label: 'Finder', target: 'fileManager' },
      { label: 'Terminal', target: 'terminal' },
      { label: 'Editor', target: 'editor' },
    ])
    expect(repoEntries(false, WINDOWS).map((e) => e.label)).toEqual(['Explorer', 'Terminal'])
  })

  it('file menu: show, editor when set, default app', () => {
    expect(fileEntries(true, LINUX)).toEqual([
      { label: 'Show in File manager', target: 'fileManager' },
      { label: 'Open in editor', target: 'editor' },
      { label: 'Open with default app', target: 'defaultApp' },
    ])
    expect(fileEntries(false, MAC).map((e) => e.target)).toEqual(['fileManager', 'defaultApp'])
  })

  it('worktree menu: no default app, since a folder has none', () => {
    expect(worktreeEntries(true, MAC).map((e) => e.target)).toEqual([
      'fileManager',
      'terminal',
      'editor',
    ])
    expect(worktreeEntries(false, MAC).map((e) => e.target)).toEqual(['fileManager', 'terminal'])
  })
})

describe('fileMenuItems', () => {
  it('runs the handler with the target and the path of the file', () => {
    const open = vi.fn()
    const items = fileMenuItems('src/a.ts', open, { hasEditor: true, userAgent: MAC })
    expect(items.map((i) => i.label)).toEqual([
      'Show in Finder',
      'Open in editor',
      'Open with default app',
    ])
    items[1].action()
    expect(open).toHaveBeenCalledExactlyOnceWith('editor', 'src/a.ts')
  })

  it('turns every entry off for a file that is not in the working tree', () => {
    const items = fileMenuItems('gone.ts', vi.fn(), { hasEditor: true, exists: false })
    expect(items.every((i) => i.disabled)).toBe(true)
    const present = fileMenuItems('here.ts', vi.fn(), { hasEditor: true })
    expect(present.some((i) => i.disabled)).toBe(false)
  })
})
