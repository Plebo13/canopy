import { describe, expect, it } from 'vitest'
import {
  conflictCount,
  hasConflictMarkers,
  joinSegments,
  parseConflicts,
  resolveConflict,
} from './conflicts'

const merge = [
  'top',
  '<<<<<<< HEAD',
  'ours 1',
  'ours 2',
  '=======',
  'theirs',
  '>>>>>>> feature/ü',
  'middle',
  '<<<<<<< HEAD',
  'a',
  '=======',
  'b',
  '>>>>>>> feature/ü',
  'end',
  '',
].join('\n')

describe('parseConflicts', () => {
  it('finds each conflict with its sides and labels', () => {
    const segments = parseConflicts(merge)
    expect(conflictCount(segments)).toBe(2)
    expect(segments[1]).toEqual({
      kind: 'conflict',
      ours: ['ours 1', 'ours 2'],
      base: null,
      theirs: ['theirs'],
      oursLabel: 'HEAD',
      baseLabel: '',
      theirsLabel: 'feature/ü',
    })
  })

  it('reads the base part of diff3 markers', () => {
    const text = ['<<<<<<< HEAD', 'o', '||||||| base', 'b', '=======', 't', '>>>>>>> x', ''].join(
      '\n',
    )
    const [conflict] = parseConflicts(text)
    expect(conflict).toMatchObject({ ours: ['o'], base: ['b'], theirs: ['t'], baseLabel: 'base' })
    expect(joinSegments(parseConflicts(text))).toBe(text)
  })

  it('round-trips the text unchanged', () => {
    expect(joinSegments(parseConflicts(merge))).toBe(merge)
    expect(joinSegments(parseConflicts('no newline'))).toBe('no newline')
  })

  it('keeps an incomplete block as text', () => {
    const text = 'a\n<<<<<<< HEAD\nb\n=======\nc\n'
    expect(conflictCount(parseConflicts(text))).toBe(0)
    expect(joinSegments(parseConflicts(text))).toBe(text)
  })

  it('does not take longer runs or other text for markers', () => {
    expect(hasConflictMarkers('<<<<<<<< long\n=======\n>>>>>>> x\n')).toBe(false)
    expect(hasConflictMarkers('<<<<<<<x\n=======\n>>>>>>> x\n')).toBe(false)
  })
})

describe('resolveConflict', () => {
  it('replaces one conflict and leaves the others', () => {
    const once = resolveConflict(parseConflicts(merge), 0, 'oursThenTheirs')
    expect(conflictCount(once)).toBe(1)
    const done = resolveConflict(once, 0, 'theirs')
    expect(joinSegments(done)).toBe('top\nours 1\nours 2\ntheirs\nmiddle\nb\nend\n')
    expect(hasConflictMarkers(joinSegments(done))).toBe(false)
  })
})
