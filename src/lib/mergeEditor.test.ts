import { describe, expect, it } from 'vitest'
import {
  alignLine,
  anchors,
  applyChanges,
  blockLineRanges,
  buildMergeModel,
  conflictAtLine,
  isEditAllowed,
  mapPosition,
  nextPicks,
  openCount,
  resultText,
  startOver,
  takePick,
  undoPick,
  type Change,
  type Edit,
  type MergeModel,
  type MergeState,
} from './mergeEditor'

const merge = [
  'top',
  '<<<<<<< HEAD',
  'ours 1',
  'ours 2',
  '=======',
  'theirs',
  '>>>>>>> feature',
  'middle',
  '<<<<<<< HEAD',
  'a',
  '=======',
  'b',
  '>>>>>>> feature',
  'end',
  '',
].join('\n')

const diff3 = [
  'one',
  '<<<<<<< HEAD',
  'o',
  '||||||| base',
  'b',
  '=======',
  't',
  '>>>>>>> other',
  'two',
  '',
].join('\n')

/** Takes sides one after the other, as the user clicks. */
function take(
  model: MergeModel,
  state: MergeState,
  steps: [number, 'ours' | 'theirs' | 'base'][],
): MergeState {
  return steps.reduce((s, [i, pick]) => takePick(model, s, i, pick).state, state)
}

const allowed = (state: MergeState, changes: Change[]) =>
  isEditAllowed(state.blocks, (pos) => state.doc[pos], changes)

/** Applies one change as a user edit, if it is allowed. */
function type(state: MergeState, change: Change): MergeState {
  expect(allowed(state, [change])).toBe(true)
  return applyChanges(state, [change])
}

describe('buildMergeModel', () => {
  it('puts ours on the left, theirs on the right and the markers in the result', () => {
    const model = buildMergeModel(merge)
    expect(model.conflicts).toHaveLength(2)
    expect(model.left.text).toBe('top\nours 1\nours 2\nmiddle\na\nend\n')
    expect(model.right.text).toBe('top\ntheirs\nmiddle\nb\nend\n')
    expect(model.base).toBeNull()
    expect(model.initial.doc).toBe(merge)
    expect(resultText(model, model.initial)).toBe(merge)
  })

  it('maps each conflict to lines in the three panes', () => {
    const model = buildMergeModel(merge)
    expect(model.left.ranges).toEqual([
      { from: 1, to: 3 },
      { from: 4, to: 5 },
    ])
    expect(model.right.ranges).toEqual([
      { from: 1, to: 2 },
      { from: 3, to: 4 },
    ])
    expect(blockLineRanges(model.initial)).toEqual([
      { from: 1, to: 7 },
      { from: 8, to: 13 },
    ])
  })

  it('reads the base part of diff3 and zdiff3 markers', () => {
    const model = buildMergeModel(diff3)
    expect(model.base?.text).toBe('one\nb\ntwo\n')
    expect(model.base?.ranges).toEqual([{ from: 1, to: 2 }])
    expect(model.initial.doc).toBe(diff3)
    const done = take(model, model.initial, [[0, 'base']])
    expect(resultText(model, done)).toBe('one\nb\ntwo\n')
  })

  it('handles a conflict at the start and at the end of the file', () => {
    const text =
      '<<<<<<< HEAD\na\n=======\nb\n>>>>>>> x\nmid\n<<<<<<< HEAD\nc\n=======\nd\n>>>>>>> x\n'
    const model = buildMergeModel(text)
    expect(model.left.text).toBe('a\nmid\nc\n')
    expect(model.left.ranges).toEqual([
      { from: 0, to: 1 },
      { from: 2, to: 3 },
    ])
    const done = take(model, model.initial, [
      [0, 'theirs'],
      [1, 'ours'],
    ])
    expect(resultText(model, done)).toBe('b\nmid\nc\n')
  })

  it('keeps a missing final newline', () => {
    const text = 'a\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> t'
    const model = buildMergeModel(text)
    expect(model.finalNewline).toBe(false)
    expect(resultText(model, model.initial)).toBe(text)
    const ours = take(model, model.initial, [[0, 'ours']])
    expect(resultText(model, ours)).toBe('a\nx')
    // An empty side at the end leaves the text of the line before.
    const empty = buildMergeModel('a\n<<<<<<< HEAD\n=======\ny\n>>>>>>> t')
    expect(resultText(empty, take(empty, empty.initial, [[0, 'ours']]))).toBe('a')
  })

  it('keeps a final newline', () => {
    const model = buildMergeModel(merge)
    expect(model.finalNewline).toBe(true)
    const done = take(model, model.initial, [
      [0, 'ours'],
      [1, 'theirs'],
    ])
    expect(resultText(model, done)).toBe('top\nours 1\nours 2\nmiddle\nb\nend\n')
  })

  it('works on text with LF only; the crlf flag is for the save', () => {
    // The backend gives LF text and a `crlf` flag. The model never sees CR.
    const model = buildMergeModel(merge)
    expect(model.initial.doc).not.toContain('\r')
    const done = take(model, model.initial, [[0, 'ours']])
    expect(resultText(model, done)).not.toContain('\r')
  })

  it('has no conflicts in a file without markers, and in an empty file', () => {
    expect(buildMergeModel('a\nb\n').conflicts).toHaveLength(0)
    const empty = buildMergeModel('')
    expect(empty.initial.doc).toBe('')
    expect(resultText(empty, empty.initial)).toBe('')
  })
})

describe('taking sides', () => {
  it('takes one side', () => {
    const model = buildMergeModel(merge)
    const edit = takePick(model, model.initial, 0, 'theirs')
    expect(edit.state.doc).toBe(
      'top\ntheirs\nmiddle\n<<<<<<< HEAD\na\n=======\nb\n>>>>>>> feature\nend\n',
    )
    expect(openCount(edit.state)).toBe(1)
    expect(edit.change).toEqual({ from: 4, to: merge.indexOf('middle'), insert: 'theirs\n' })
    // The block of the second conflict moved with the text.
    expect(edit.state.blocks[1].from).toBe(edit.state.doc.indexOf('<<<<<<< HEAD'))
  })

  it('takes both sides in the order of the clicks', () => {
    const model = buildMergeModel(merge)
    const a = take(model, model.initial, [
      [0, 'ours'],
      [0, 'theirs'],
    ])
    expect(a.doc.startsWith('top\nours 1\nours 2\ntheirs\nmiddle\n')).toBe(true)
    expect(a.blocks[0].picks).toEqual(['ours', 'theirs'])
    const b = take(model, model.initial, [
      [0, 'theirs'],
      [0, 'ours'],
    ])
    expect(b.doc.startsWith('top\ntheirs\nours 1\nours 2\nmiddle\n')).toBe(true)
    expect(b.blocks[0].picks).toEqual(['theirs', 'ours'])
  })

  it('lets go of a side that is taken again, and of the sides when base is taken', () => {
    expect(nextPicks(['ours', 'theirs'], 'ours')).toEqual(['theirs'])
    expect(nextPicks(['ours'], 'ours')).toEqual([])
    expect(nextPicks(['ours', 'theirs'], 'base')).toEqual(['base'])
    expect(nextPicks(['base'], 'base')).toEqual([])
    expect(nextPicks(['base'], 'theirs')).toEqual(['theirs'])
  })

  it('undoes a choice for one conflict and leaves the others', () => {
    const model = buildMergeModel(merge)
    const both = take(model, model.initial, [
      [0, 'ours'],
      [1, 'theirs'],
    ])
    const undone = undoPick(model, both, 0)
    expect(undone.state.blocks[0].picks).toEqual([])
    expect(undone.state.blocks[1].picks).toEqual(['theirs'])
    expect(openCount(undone.state)).toBe(1)
    expect(undone.state.doc).toBe(
      [
        'top',
        '<<<<<<< HEAD',
        'ours 1',
        'ours 2',
        '=======',
        'theirs',
        '>>>>>>> feature',
        'middle',
        'b',
        'end',
        '',
      ].join('\n'),
    )
    // Undo of every choice brings the file back.
    const all = undoPick(model, undone.state, 1)
    expect(all.state).toEqual(model.initial)
  })

  it('goes back to the file on disk', () => {
    const model = buildMergeModel(merge)
    const done = take(model, model.initial, [[0, 'ours']])
    const edit: Edit = startOver(model, done)
    expect(edit.state).toEqual(model.initial)
    expect(edit.change).toEqual({ from: 0, to: done.doc.length, insert: merge })
  })

  it('takes a side that has no lines', () => {
    const model = buildMergeModel('<<<<<<< HEAD\n=======\nx\n>>>>>>> t\nend\n')
    const none = take(model, model.initial, [[0, 'ours']])
    expect(none.doc).toBe('end\n')
    expect(none.blocks[0]).toEqual({ from: 0, to: 0, picks: ['ours'] })
    const back = take(model, none, [[0, 'theirs']])
    expect(back.doc).toBe('x\nend\n')
  })
})

describe('edits by the user', () => {
  it('keeps an edit outside the conflicts when the choice changes', () => {
    const model = buildMergeModel(merge)
    let state = take(model, model.initial, [
      [0, 'ours'],
      [1, 'ours'],
    ])
    // Edit "middle" (the text between the conflicts) and "top".
    const middle = state.doc.indexOf('middle')
    state = type(state, { from: middle, to: middle + 6, insert: 'center and more' })
    state = type(state, { from: 0, to: 3, insert: 'start' })
    expect(state.doc).toBe('start\nours 1\nours 2\ncenter and more\na\nend\n')

    // Taking the other side too gives both. The edits outside the conflicts stay.
    state = takePick(model, state, 0, 'theirs').state
    state = takePick(model, state, 1, 'theirs').state
    expect(state.doc).toBe('start\nours 1\nours 2\ntheirs\ncenter and more\na\nb\nend\n')
  })

  it('applies a choice after a manual edit above it', () => {
    const model = buildMergeModel(merge)
    let state = model.initial
    // Insert two lines above the first conflict.
    state = type(state, { from: 4, to: 4, insert: 'new 1\nnew 2\n' })
    expect(state.blocks[0].from).toBe(4 + 12)
    state = takePick(model, state, 0, 'ours').state
    state = takePick(model, state, 1, 'theirs').state
    expect(resultText(model, state)).toBe('top\nnew 1\nnew 2\nours 1\nours 2\nmiddle\nb\nend\n')
  })

  it('keeps the block of a chosen conflict when the user types in it', () => {
    const model = buildMergeModel(merge)
    let state = take(model, model.initial, [[0, 'ours']])
    // Type at the start of the first chosen line, and at its end.
    state = type(state, { from: 4, to: 4, insert: '> ' })
    state = type(state, { from: 4 + 8, to: 4 + 8, insert: '!' })
    expect(state.doc.startsWith('top\n> ours 1!\nours 2\nmiddle\n')).toBe(true)
    expect(state.blocks[0]).toEqual({ from: 4, to: 4 + 10 + 7, picks: ['ours'] })
    // Text typed where the block ends is not in the block.
    const end = state.blocks[0].to
    state = type(state, { from: end, to: end, insert: 'x' })
    expect(state.blocks[0].to).toBe(end)
    // A new choice replaces the text of the block, the edit in it included.
    state = takePick(model, state, 0, 'theirs').state
    expect(state.doc.startsWith('top\nours 1\nours 2\ntheirs\nxmiddle\n')).toBe(true)
  })

  it('does not let the user change an open conflict', () => {
    const state = buildMergeModel(merge).initial
    const [first, second] = state.blocks
    // Inside, over the whole block, and over a part of it.
    expect(allowed(state, [{ from: first.from + 3, to: first.from + 3, insert: 'x' }])).toBe(false)
    expect(allowed(state, [{ from: first.from, to: first.to, insert: '' }])).toBe(false)
    expect(allowed(state, [{ from: first.from - 2, to: first.from + 2, insert: '' }])).toBe(false)
    expect(allowed(state, [{ from: second.to - 4, to: second.to + 1, insert: '' }])).toBe(false)
    // Text before the block must not glue to its first line, in either direction.
    expect(allowed(state, [{ from: first.from, to: first.from, insert: 'x' }])).toBe(false)
    expect(allowed(state, [{ from: first.from - 1, to: first.from, insert: '' }])).toBe(false)
    expect(allowed(state, [{ from: first.from - 4, to: first.from, insert: 'x' }])).toBe(false)
  })

  it('lets the user work on the lines around an open conflict', () => {
    const state = buildMergeModel(merge).initial
    const first = state.blocks[0]
    // A new line in front of the conflict, and at its end.
    expect(allowed(state, [{ from: first.from, to: first.from, insert: '\n' }])).toBe(true)
    expect(allowed(state, [{ from: first.from, to: first.from, insert: 'new\n' }])).toBe(true)
    expect(allowed(state, [{ from: first.to, to: first.to, insert: 'x' }])).toBe(true)
    // The whole line before the conflict.
    expect(allowed(state, [{ from: 0, to: first.from, insert: '' }])).toBe(true)
    expect(allowed(state, [{ from: 0, to: 3, insert: 'start' }])).toBe(true)
    // The conflict moves behind the new text.
    const moved = applyChanges(state, [{ from: first.from, to: first.from, insert: 'new\n' }])
    expect(moved.blocks[0].from).toBe(first.from + 4)
    expect(moved.blocks[0].to).toBe(first.to + 4)
    const after = applyChanges(state, [{ from: first.to, to: first.to, insert: 'x' }])
    expect(after.blocks[0].to).toBe(first.to)
    expect(after.blocks[1].from).toBe(state.blocks[1].from + 1)
  })

  it('maps positions through several changes', () => {
    const changes: Change[] = [
      { from: 2, to: 4, insert: 'abc' },
      { from: 10, to: 10, insert: 'zz' },
    ]
    expect(mapPosition(0, changes, 1)).toBe(0)
    expect(mapPosition(3, changes, 1)).toBe(5)
    expect(mapPosition(3, changes, -1)).toBe(2)
    expect(mapPosition(6, changes, 1)).toBe(7)
    expect(mapPosition(10, changes, 1)).toBe(13)
    expect(mapPosition(10, changes, -1)).toBe(11)
    expect(mapPosition(12, changes, 1)).toBe(15)
  })

  it('applies several changes at once', () => {
    const state: MergeState = { doc: 'abcdef\n', blocks: [{ from: 4, to: 7, picks: ['ours'] }] }
    const next = applyChanges(state, [
      { from: 0, to: 1, insert: 'XY' },
      { from: 3, to: 3, insert: '-' },
    ])
    expect(next.doc).toBe('XYbc-def\n')
    expect(next.blocks[0]).toEqual({ from: 6, to: 9, picks: ['ours'] })
  })
})

describe('scrolling', () => {
  it('lines up the panes on the conflicts', () => {
    const model = buildMergeModel(merge)
    const left = anchors(model.left.ranges, 6)
    const result = anchors(blockLineRanges(model.initial), 14)
    expect(left).toEqual([0, 1, 3, 4, 5, 6])
    expect(result).toEqual([0, 1, 7, 8, 13, 14])
    // Before a conflict the lines are the same.
    expect(alignLine(left, result, 0)).toBe(0)
    // The start of a conflict matches the start of it in the other pane.
    expect(alignLine(left, result, 1)).toBe(1)
    expect(alignLine(left, result, 4)).toBe(8)
    // Inside a conflict, the lines move in proportion.
    expect(alignLine(left, result, 2)).toBe(4)
    // After the last anchor, one for one.
    expect(alignLine(left, result, 7)).toBe(15)
    expect(alignLine(result, left, 4)).toBe(2)
  })

  it('does not fail without conflicts', () => {
    expect(alignLine(anchors([], 3), anchors([], 3), 1.5)).toBe(1.5)
    expect(alignLine([], [], 2)).toBe(2)
  })
})

describe('conflictAtLine', () => {
  it('finds the conflict of a line', () => {
    const ranges = buildMergeModel(merge).left.ranges
    expect(conflictAtLine(ranges, 0)).toBe(-1)
    expect(conflictAtLine(ranges, 2)).toBe(0)
    expect(conflictAtLine(ranges, 3)).toBe(-1)
    expect(conflictAtLine(ranges, 4)).toBe(1)
  })
})
