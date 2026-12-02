/**
 * Conflict markers in a file, as Git writes them:
 *
 *     <<<<<<< HEAD
 *     ours
 *     ||||||| base        (only with merge.conflictStyle diff3 or zdiff3)
 *     base
 *     =======
 *     theirs
 *     >>>>>>> other
 *
 * The file is split into text and conflict parts. A choice replaces one
 * conflict part with lines. Text uses LF line ends.
 */

export type Segment =
  | { kind: 'text'; lines: string[] }
  | {
      kind: 'conflict'
      ours: string[]
      /** `null` if the markers have no base part (conflictStyle merge). */
      base: string[] | null
      theirs: string[]
      oursLabel: string
      baseLabel: string
      theirsLabel: string
    }

export type Choice = 'ours' | 'theirs' | 'oursThenTheirs' | 'theirsThenOurs' | 'base'

/** Git's default marker length (the `conflict-marker-size` attribute). */
const SIZE = 7

function marker(line: string, char: string): string | null {
  const prefix = char.repeat(SIZE)
  if (!line.startsWith(prefix)) return null
  const rest = line.slice(SIZE)
  if (rest === '') return ''
  // A longer run of the same character is not a marker.
  return rest[0] === ' ' ? rest.slice(1) : null
}

/**
 * Splits `text` into parts. Markers that do not form a complete block stay
 * plain text, so a file is never lost by parsing it.
 */
export function parseConflicts(text: string): Segment[] {
  const lines = text.split('\n')
  // A final newline gives an empty last element; it is not a line.
  const trailingNewline = lines.length > 0 && lines[lines.length - 1] === ''
  if (trailingNewline) lines.pop()

  const segments: Segment[] = []
  let plain: string[] = []
  const flushPlain = () => {
    if (plain.length > 0) segments.push({ kind: 'text', lines: plain })
    plain = []
  }

  let i = 0
  while (i < lines.length) {
    const start = marker(lines[i], '<')
    if (start === null) {
      plain.push(lines[i++])
      continue
    }
    // Read one block; give up (keep as text) if it is not complete.
    const ours: string[] = []
    let base: string[] | null = null
    const theirs: string[] = []
    let part: 'ours' | 'base' | 'theirs' = 'ours'
    let end = -1
    let theirsLabel = ''
    let baseLabel = ''
    for (let j = i + 1; j < lines.length; j++) {
      const line = lines[j]
      if (part === 'ours' && marker(line, '|') !== null) {
        part = 'base'
        base = []
        baseLabel = marker(line, '|') ?? ''
      } else if (part !== 'theirs' && marker(line, '=') === '') {
        part = 'theirs'
      } else if (part === 'theirs' && marker(line, '>') !== null) {
        theirsLabel = marker(line, '>') ?? ''
        end = j
        break
      } else if (marker(line, '<') !== null) {
        break
      } else if (part === 'ours') {
        ours.push(line)
      } else if (part === 'base') {
        base?.push(line)
      } else {
        theirs.push(line)
      }
    }
    if (end === -1) {
      plain.push(lines[i++])
      continue
    }
    flushPlain()
    segments.push({
      kind: 'conflict',
      ours,
      base,
      theirs,
      oursLabel: start,
      baseLabel,
      theirsLabel,
    })
    i = end + 1
  }
  flushPlain()
  if (trailingNewline) segments.push({ kind: 'text', lines: [''] })
  return segments
}

/** The lines a choice puts in place of a conflict. */
export function chosenLines(segment: Extract<Segment, { kind: 'conflict' }>, choice: Choice) {
  switch (choice) {
    case 'ours':
      return segment.ours
    case 'theirs':
      return segment.theirs
    case 'oursThenTheirs':
      return [...segment.ours, ...segment.theirs]
    case 'theirsThenOurs':
      return [...segment.theirs, ...segment.ours]
    case 'base':
      return segment.base ?? []
  }
}

/** Replaces conflict number `index` (counting only conflicts) with a choice. */
export function resolveConflict(segments: Segment[], index: number, choice: Choice): Segment[] {
  let n = -1
  return segments.map((s) => {
    if (s.kind !== 'conflict') return s
    n++
    return n === index ? { kind: 'text', lines: chosenLines(s, choice) } : s
  })
}

/** The lines of one conflict with its markers, as Git wrote them. */
export function conflictLines(s: Extract<Segment, { kind: 'conflict' }>): string[] {
  const out: string[] = []
  out.push(s.oursLabel ? `${'<'.repeat(SIZE)} ${s.oursLabel}` : '<'.repeat(SIZE))
  out.push(...s.ours)
  if (s.base !== null) {
    out.push(s.baseLabel ? `${'|'.repeat(SIZE)} ${s.baseLabel}` : '|'.repeat(SIZE))
    out.push(...s.base)
  }
  out.push('='.repeat(SIZE))
  out.push(...s.theirs)
  out.push(s.theirsLabel ? `${'>'.repeat(SIZE)} ${s.theirsLabel}` : '>'.repeat(SIZE))
  return out
}

/** Writes the parts back to text. Unresolved conflicts keep their markers. */
export function joinSegments(segments: Segment[]): string {
  const out: string[] = []
  for (const s of segments) {
    out.push(...(s.kind === 'text' ? s.lines : conflictLines(s)))
  }
  return out.join('\n')
}

export const conflictCount = (segments: Segment[]) =>
  segments.filter((s) => s.kind === 'conflict').length

/** True if the text still has a complete conflict block. */
export const hasConflictMarkers = (text: string) => conflictCount(parseConflicts(text)) > 0
