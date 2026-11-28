import { describe, expect, it } from 'vitest'
import type { Commit } from './api/history'
import {
  changeLetter,
  hasSeparateCommitter,
  shortHash,
  splitMessage,
  visibleRange,
} from './history'

describe('splitMessage', () => {
  it('splits subject and body', () => {
    expect(splitMessage('Fix bug\n\nLonger text\nhere')).toEqual({
      subject: 'Fix bug',
      body: 'Longer text\nhere',
    })
  })

  it('handles a subject only', () => {
    expect(splitMessage('Fix bug')).toEqual({ subject: 'Fix bug', body: '' })
  })
})

describe('visibleRange', () => {
  it('covers the viewport plus overscan', () => {
    expect(visibleRange(260, 100, 26, 1000, 5)).toEqual({ start: 5, end: 19 })
  })

  it('stays inside the list', () => {
    expect(visibleRange(0, 100, 26, 3, 5)).toEqual({ start: 0, end: 3 })
  })
})

describe('helpers', () => {
  it('shortens hashes and maps change letters', () => {
    expect(shortHash('0123456789abcdef')).toBe('0123456')
    expect(changeLetter('renamed')).toBe('R')
  })

  it('detects a separate committer', () => {
    const base = {
      authorName: 'Ana',
      authorEmail: 'ana@example.invalid',
      committerName: 'Ana',
      committerEmail: 'ana@example.invalid',
    } as Commit
    expect(hasSeparateCommitter(base)).toBe(false)
    expect(hasSeparateCommitter({ ...base, committerName: 'Bo' })).toBe(true)
  })
})
