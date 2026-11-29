import { describe, expect, it } from 'vitest'
import type { RepoEntry } from './api/repos'
import {
  cloneFolderName,
  headLabel,
  matchesFilter,
  normalizeSlashes,
  shortenPath,
  sortEntries,
} from './repos'

const entry = (name: string, path: string): RepoEntry => ({
  name,
  path,
  status: { kind: 'missing' },
})

describe('shortenPath', () => {
  it('replaces the home folder on POSIX', () => {
    expect(shortenPath('/Users/ana/code/canopy', '/Users/ana')).toBe('~/code/canopy')
  })

  it('replaces the home folder on Windows', () => {
    expect(shortenPath('C:\\Users\\ana\\canopy', 'C:\\Users\\ana\\')).toBe('~\\canopy')
  })

  it('does not match a folder that only starts with the same text', () => {
    expect(shortenPath('/Users/anabel/x', '/Users/ana')).toBe('/Users/anabel/x')
  })

  it('keeps the path without a home folder', () => {
    expect(shortenPath('/srv/repo', null)).toBe('/srv/repo')
  })
})

describe('sortEntries', () => {
  it('sorts by name without case, then by path', () => {
    const sorted = sortEntries([entry('b', '/1'), entry('A', '/2'), entry('a', '/1')])
    expect(sorted.map((e) => `${e.name}${e.path}`)).toEqual(['a/1', 'A/2', 'b/1'])
  })
})

describe('matchesFilter', () => {
  it('matches all words in name or path', () => {
    const e = entry('canopy', '/Users/ana/Projekte/canopy')
    expect(matchesFilter(e, '')).toBe(true)
    expect(matchesFilter(e, 'proj CAN')).toBe(true)
    expect(matchesFilter(e, 'canopy other')).toBe(false)
  })
})

describe('headLabel', () => {
  it('shows a branch or a detached commit', () => {
    expect(headLabel({ kind: 'branch', name: 'main' })).toBe('main')
    expect(headLabel({ kind: 'detached', commit: '1a2b3c4' })).toBe('detached at 1a2b3c4')
  })
})

describe('normalizeSlashes', () => {
  it('compares Windows and POSIX forms of a path', () => {
    expect(normalizeSlashes('C:\\Users\\ana\\repo\\')).toBe('C:/Users/ana/repo')
    expect(normalizeSlashes('/home/ana/repo/')).toBe('/home/ana/repo')
  })
})

describe('cloneFolderName', () => {
  it('uses the last part of the URL without .git', () => {
    expect(cloneFolderName('https://example.invalid/team/app.git')).toBe('app')
    expect(cloneFolderName('git@example.invalid:team/app.git')).toBe('app')
    expect(cloneFolderName('git@example.invalid:app')).toBe('app')
    expect(cloneFolderName('/home/ana/src/lib/')).toBe('lib')
    expect(cloneFolderName('C:\\src\\tool.git')).toBe('tool')
  })
})
