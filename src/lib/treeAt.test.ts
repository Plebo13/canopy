import { describe, expect, it } from 'vitest'
import type { TreeEntry } from './api/history'
import { ancestors, contentLines, depthOf, formatSize, toTreeEntries } from './treeAt'

const file = (path: string): TreeEntry => ({
  name: path.split('/').pop()!,
  path,
  kind: 'file',
  size: 1,
})
const folder = (path: string): TreeEntry => ({
  name: path.split('/').pop()!,
  path,
  kind: 'folder',
  size: null,
})

describe('ancestors', () => {
  it('lists the parent folders from the top', () => {
    expect(ancestors('a/b/c.txt')).toEqual(['a', 'a/b'])
    expect(ancestors('c.txt')).toEqual([])
    expect(ancestors(null)).toEqual([])
  })
})

describe('depthOf', () => {
  it('counts the folders above', () => {
    expect(depthOf('')).toBe(0)
    expect(depthOf('a')).toBe(1)
    expect(depthOf('a/b')).toBe(2)
  })
})

describe('toTreeEntries with truncated folders', () => {
  it('marks loaded folders that are cut, and the top folder', () => {
    const lists = new Map([
      ['', [folder('big'), folder('other')]],
      ['big', [file('big/a.ts')]],
    ])
    const entries = toTreeEntries(lists, new Map(), new Set(['', 'big', 'other']))
    expect(entries).toContainEqual({ path: '', folder: true, truncated: true })
    expect(entries).toContainEqual({
      path: 'big',
      folder: true,
      loaded: true,
      error: null,
      truncated: true,
    })
    // `other` is not loaded, so there is nothing to mark.
    expect(entries).toContainEqual({ path: 'other', folder: true, loaded: false, error: null })
  })
})

describe('toTreeEntries', () => {
  it('marks folders that are not listed yet as not loaded', () => {
    const lists = new Map([['', [folder('src'), file('README.md')]]])
    expect(toTreeEntries(lists, new Map())).toEqual([
      { path: 'src', folder: true, loaded: false, error: null },
      { path: 'README.md' },
    ])
  })

  it('marks listed folders as loaded and keeps the error of a failed one', () => {
    const lists = new Map([
      ['', [folder('src'), folder('docs')]],
      ['src', [file('src/a.ts')]],
    ])
    const errors = new Map([['docs', 'fatal: bad tree']])
    const entries = toTreeEntries(lists, errors)
    expect(entries).toContainEqual({ path: 'src', folder: true, loaded: true, error: null })
    expect(entries).toContainEqual({
      path: 'docs',
      folder: true,
      loaded: false,
      error: 'fatal: bad tree',
    })
    expect(entries).toContainEqual({ path: 'src/a.ts' })
  })

  it('shows links and submodules as files', () => {
    const lists = new Map([
      [
        '',
        [
          { name: 'l', path: 'l', kind: 'link', size: 3 } as TreeEntry,
          { name: 's', path: 's', kind: 'submodule', size: null } as TreeEntry,
        ],
      ],
    ])
    expect(toTreeEntries(lists, new Map())).toEqual([{ path: 'l' }, { path: 's' }])
  })
})

describe('formatSize', () => {
  it('uses the unit that fits', () => {
    expect(formatSize(0)).toBe('0 B')
    expect(formatSize(1023)).toBe('1023 B')
    expect(formatSize(1536)).toBe('1.5 KB')
    expect(formatSize(20 * 1024)).toBe('20 KB')
    expect(formatSize(5 * 1024 * 1024)).toBe('5.0 MB')
  })
})

describe('contentLines', () => {
  it('does not add a line for the final line break', () => {
    expect(contentLines('a\nb\n')).toEqual(['a', 'b'])
    expect(contentLines('a\nb')).toEqual(['a', 'b'])
    expect(contentLines('a\n\n')).toEqual(['a', ''])
  })

  it('gives no lines for an empty file', () => {
    expect(contentLines('')).toEqual([])
  })
})
