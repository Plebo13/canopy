/**
 * The model of the merge editor. It has no UI and no CodeMirror in it.
 *
 * The model is built from the conflict markers in the working file. Three
 * panes show it:
 *
 * - left: the text parts and the "ours" lines of each conflict,
 * - right: the text parts and the "theirs" lines of each conflict,
 * - result: the text parts and, for each conflict, the lines the user chose.
 *   A conflict with no choice is "open". It stays in the result with its
 *   markers, and the user cannot edit it.
 *
 * Every pane is a list of lines. Each line ends with a newline in the pane
 * text, also the last one. `MergeModel.finalNewline` says if the file had a
 * newline at its end, and `resultText` takes the extra one away again. A
 * conflict then always covers whole lines, and a conflict with no lines is an
 * empty range.
 */
import { conflictLines, parseConflicts, type Segment } from './conflicts'

export type ConflictBlock = Extract<Segment, { kind: 'conflict' }>

/** A side of a conflict. `base` exists only with the markers of diff3 or zdiff3. */
export type Pick = 'ours' | 'theirs' | 'base'

/** Lines `from` up to, but not including, `to`. The first line is 0. */
export interface LineRange {
  from: number
  to: number
}

export interface Pane {
  text: string
  /** The lines of each conflict in this pane. */
  ranges: LineRange[]
}

/**
 * One conflict in the result text, as offsets. `picks` is the order in which
 * the user took the sides. It is empty while the conflict is open.
 */
export interface Block {
  from: number
  to: number
  picks: Pick[]
}

/** The text of the result and where the conflicts are in it. */
export interface MergeState {
  doc: string
  blocks: Block[]
}

/** A replacement in the text of the result, in the offsets before the change. */
export interface Change {
  from: number
  to: number
  insert: string
}

export interface MergeModel {
  conflicts: ConflictBlock[]
  finalNewline: boolean
  left: Pane
  right: Pane
  /** `null` if no conflict has a base part. */
  base: Pane | null
  initial: MergeState
}

/** The result of a step: the new state, and the change that leads to it. */
export interface Edit {
  state: MergeState
  change: Change
}

const linesToText = (lines: string[]) => lines.map((line) => `${line}\n`).join('')

function buildPane(segments: Segment[], linesOf: (conflict: ConflictBlock) => string[]): Pane {
  const lines: string[] = []
  const ranges: LineRange[] = []
  for (const s of segments) {
    if (s.kind === 'text') {
      lines.push(...s.lines)
    } else {
      const own = linesOf(s)
      ranges.push({ from: lines.length, to: lines.length + own.length })
      lines.push(...own)
    }
  }
  return { text: linesToText(lines), ranges }
}

export function buildMergeModel(working: string): MergeModel {
  const finalNewline = working.endsWith('\n')
  const segments = working === '' ? [] : parseConflicts(working)
  // The parser ends a text with a newline with one empty line. It is no line.
  if (finalNewline) segments.pop()

  const conflicts = segments.filter((s): s is ConflictBlock => s.kind === 'conflict')
  const result: string[] = []
  const blocks: Block[] = []
  let offset = 0
  for (const s of segments) {
    const text = linesToText(s.kind === 'text' ? s.lines : conflictLines(s))
    if (s.kind === 'conflict') blocks.push({ from: offset, to: offset + text.length, picks: [] })
    result.push(text)
    offset += text.length
  }

  return {
    conflicts,
    finalNewline,
    left: buildPane(segments, (c) => c.ours),
    right: buildPane(segments, (c) => c.theirs),
    base: conflicts.some((c) => c.base !== null) ? buildPane(segments, (c) => c.base ?? []) : null,
    initial: { doc: result.join(''), blocks },
  }
}

/** The text to save. Line ends are LF; the backend writes CRLF if the file had it. */
export function resultText(model: MergeModel, state: MergeState): string {
  const { doc } = state
  return !model.finalNewline && doc.endsWith('\n') ? doc.slice(0, -1) : doc
}

export const isOpen = (block: Block) => block.picks.length === 0

export const openCount = (state: MergeState) => state.blocks.filter(isOpen).length

/** The sides that conflict `index` can take. */
export const pickOptions = (conflict: ConflictBlock): Pick[] =>
  conflict.base === null ? ['ours', 'theirs'] : ['ours', 'theirs', 'base']

/** The picks after the user takes `pick`. A side taken again is let go. Base stands alone. */
export function nextPicks(picks: Pick[], pick: Pick): Pick[] {
  if (pick === 'base') return picks.includes('base') ? [] : ['base']
  const sides = picks.filter((p) => p !== 'base')
  return sides.includes(pick) ? sides.filter((p) => p !== pick) : [...sides, pick]
}

function picksText(conflict: ConflictBlock, picks: Pick[]): string {
  if (picks.length === 0) return linesToText(conflictLines(conflict))
  return linesToText(picks.flatMap((p) => (p === 'base' ? (conflict.base ?? []) : conflict[p])))
}

/** Replaces the text of conflict `index` with the lines of `picks`. Edits elsewhere stay. */
export function setPicks(model: MergeModel, state: MergeState, index: number, picks: Pick[]): Edit {
  const block = state.blocks[index]
  const insert = picksText(model.conflicts[index], picks)
  const delta = insert.length - (block.to - block.from)
  const blocks = state.blocks.map((b, i) => {
    if (i < index) return b
    if (i === index) return { from: block.from, to: block.from + insert.length, picks }
    return { ...b, from: b.from + delta, to: b.to + delta }
  })
  const doc = state.doc.slice(0, block.from) + insert + state.doc.slice(block.to)
  return { state: { doc, blocks }, change: { from: block.from, to: block.to, insert } }
}

/** The user takes a side. The order of the clicks is the order in the result. */
export const takePick = (model: MergeModel, state: MergeState, index: number, pick: Pick) =>
  setPicks(model, state, index, nextPicks(state.blocks[index].picks, pick))

/** Puts conflict `index` back to open. */
export const undoPick = (model: MergeModel, state: MergeState, index: number) =>
  setPicks(model, state, index, [])

/** Goes back to the file on disk. */
export function startOver(model: MergeModel, state: MergeState): Edit {
  return {
    state: model.initial,
    change: { from: 0, to: state.doc.length, insert: model.initial.doc },
  }
}

/**
 * Where a position goes through changes. `changes` are sorted and do not
 * overlap. `assoc` says where a position at an insertion goes: 1 behind the
 * inserted text, -1 before it.
 */
export function mapPosition(pos: number, changes: readonly Change[], assoc: 1 | -1): number {
  let delta = 0
  for (const c of changes) {
    if (pos < c.from) break
    if (pos > c.to) {
      delta += c.insert.length - (c.to - c.from)
    } else {
      return c.from + delta + (assoc > 0 ? c.insert.length : 0)
    }
  }
  return pos + delta
}

/**
 * May the user make these changes? Open conflicts are read-only, and a change
 * must not join a line to the first line of one.
 */
export function isEditAllowed(
  blocks: readonly Block[],
  charAt: (pos: number) => string,
  changes: readonly Change[],
): boolean {
  for (const block of blocks) {
    if (!isOpen(block)) continue
    for (const c of changes) {
      if (c.from < block.to && c.to > block.from) return false
      if (c.to === block.from) {
        // The change ends at the start of the block: it may add or remove whole lines only.
        if (c.insert !== '' && !c.insert.endsWith('\n')) return false
        if (c.from < c.to && c.from > 0 && charAt(c.from - 1) !== '\n') return false
      }
    }
  }
  return true
}

/**
 * The state after the user changed the text. The positions of the conflicts
 * move with the text. Text typed at the start of an open conflict goes in front
 * of it. Text typed at the start of a chosen conflict stays in it. Text typed
 * where a conflict ends goes behind it.
 */
export function applyChanges(state: MergeState, changes: readonly Change[]): MergeState {
  if (changes.length === 0) return state
  let doc = ''
  let at = 0
  for (const c of changes) {
    doc += state.doc.slice(at, c.from) + c.insert
    at = c.to
  }
  doc += state.doc.slice(at)
  return { doc, blocks: mapBlocks(state.blocks, changes) }
}

/** The blocks after the text changed. See `applyChanges`. */
export function mapBlocks(blocks: readonly Block[], changes: readonly Change[]): Block[] {
  return blocks.map((b) => {
    const from = mapPosition(b.from, changes, isOpen(b) ? 1 : -1)
    const to = Math.max(from, mapPosition(b.to, changes, -1))
    return { ...b, from, to }
  })
}

/** The conflict that has `line` in a pane, or -1. */
export function conflictAtLine(ranges: readonly LineRange[], line: number): number {
  return ranges.findIndex((r) => line >= r.from && line < r.to)
}

/** The lines of each conflict in the result, from the offsets. */
export function blockLineRanges(state: MergeState): LineRange[] {
  let line = 0
  let at = 0
  const countTo = (offset: number) => {
    for (
      let i = state.doc.indexOf('\n', at);
      i !== -1 && i < offset;
      i = state.doc.indexOf('\n', at)
    ) {
      line++
      at = i + 1
    }
    return line
  }
  return state.blocks.map((b) => ({ from: countTo(b.from), to: countTo(b.to) }))
}

/**
 * The lines where panes line up: the start and the end of the text, and the
 * start and the end of each conflict. Two panes of one model have the same
 * number of anchors.
 */
export function anchors(ranges: readonly LineRange[], lineCount: number): number[] {
  return [0, ...ranges.flatMap((r) => [r.from, r.to]), lineCount]
}

/**
 * The line in another pane that matches `line`. The conflicts are the fixed
 * points. Between two of them, the lines move in proportion. `line` can have a
 * fraction, so a pane can scroll smoothly.
 */
export function alignLine(from: readonly number[], to: readonly number[], line: number): number {
  const last = Math.min(from.length, to.length) - 1
  if (last < 0) return line
  if (line <= from[0]) return to[0] + (line - from[0])
  for (let k = 0; k < last; k++) {
    if (line < from[k + 1]) {
      const span = from[k + 1] - from[k]
      if (span === 0) return to[k]
      return to[k] + ((line - from[k]) * (to[k + 1] - to[k])) / span
    }
  }
  return to[last] + (line - from[last])
}
