import { describe, expect, it } from 'vitest'
import type { DiffLine, Hunk, LineKind } from './api/diff'
import { hunkHeader, toSplitRows } from './diff'

const line = (kind: LineKind, text: string): DiffLine => ({
  kind,
  text,
  oldLine: null,
  newLine: null,
  noNewline: false,
})

const hunk = (lines: DiffLine[]): Hunk => ({
  oldStart: 1,
  oldLines: 3,
  newStart: 1,
  newLines: 4,
  section: '',
  lines,
})

const show = (h: Hunk) => toSplitRows(h).map((r) => [r.left?.text ?? null, r.right?.text ?? null])

describe('toSplitRows', () => {
  it('pairs removed and added lines', () => {
    const h = hunk([
      line('context', 'a'),
      line('removed', 'b'),
      line('removed', 'c'),
      line('added', 'B'),
      line('context', 'd'),
    ])
    expect(show(h)).toEqual([
      ['a', 'a'],
      ['b', 'B'],
      ['c', null],
      ['d', 'd'],
    ])
  })

  it('shows pure additions on the right only', () => {
    expect(show(hunk([line('added', 'x'), line('added', 'y')]))).toEqual([
      [null, 'x'],
      [null, 'y'],
    ])
  })

  it('starts a new block when a removal follows an addition', () => {
    const h = hunk([line('added', 'x'), line('removed', 'y'), line('added', 'z')])
    expect(show(h)).toEqual([
      [null, 'x'],
      ['y', 'z'],
    ])
  })
})

describe('hunkHeader', () => {
  it('formats the ranges', () => {
    expect(hunkHeader(hunk([]))).toBe('@@ -1,3 +1,4 @@')
  })
})

describe('toSplitRows indexes', () => {
  it('gives the index of each line in the hunk', () => {
    const h = hunk([
      line('context', 'a'),
      line('removed', 'b'),
      line('removed', 'c'),
      line('added', 'B'),
      line('context', 'd'),
    ])
    expect(toSplitRows(h).map((r) => [r.leftIndex, r.rightIndex])).toEqual([
      [0, 0],
      [1, 3],
      [2, null],
      [4, 4],
    ])
  })
})
