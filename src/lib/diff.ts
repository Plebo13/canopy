import type { DiffLine, Hunk } from './api/diff'

/** One row of a side-by-side diff. A side is `null` where it has no line. */
export interface SplitRow {
  left: DiffLine | null
  right: DiffLine | null
  /** The index of `left` in `hunk.lines`, or `null` where it has no line. */
  leftIndex: number | null
  /** The index of `right` in `hunk.lines`, or `null` where it has no line. */
  rightIndex: number | null
}

/**
 * Pairs the lines of a hunk for a side-by-side view. Context lines appear on
 * both sides. A run of removed lines and the added lines after it are shown
 * next to each other, row by row.
 */
export function toSplitRows(hunk: Hunk): SplitRow[] {
  const rows: SplitRow[] = []
  let removed: number[] = []
  let added: number[] = []

  const flush = () => {
    for (let i = 0; i < Math.max(removed.length, added.length); i++) {
      const leftIndex = removed[i] ?? null
      const rightIndex = added[i] ?? null
      rows.push({
        left: leftIndex === null ? null : hunk.lines[leftIndex],
        right: rightIndex === null ? null : hunk.lines[rightIndex],
        leftIndex,
        rightIndex,
      })
    }
    removed = []
    added = []
  }

  hunk.lines.forEach((line, index) => {
    if (line.kind === 'context') {
      flush()
      rows.push({ left: line, right: line, leftIndex: index, rightIndex: index })
    } else if (line.kind === 'removed') {
      // A removed line after added lines starts a new change block.
      if (added.length > 0) flush()
      removed.push(index)
    } else {
      added.push(index)
    }
  })
  flush()
  return rows
}

/** The `@@ -1,3 +1,4 @@` header of a hunk. */
export function hunkHeader(hunk: Hunk): string {
  return `@@ -${hunk.oldStart},${hunk.oldLines} +${hunk.newStart},${hunk.newLines} @@`
}
