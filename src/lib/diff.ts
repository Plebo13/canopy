import type { DiffLine, Hunk } from './api/diff'

/** One row of a side-by-side diff. A side is `null` where it has no line. */
export interface SplitRow {
  left: DiffLine | null
  right: DiffLine | null
}

/**
 * Pairs the lines of a hunk for a side-by-side view. Context lines appear on
 * both sides. A run of removed lines and the added lines after it are shown
 * next to each other, row by row.
 */
export function toSplitRows(hunk: Hunk): SplitRow[] {
  const rows: SplitRow[] = []
  let removed: DiffLine[] = []
  let added: DiffLine[] = []

  const flush = () => {
    for (let i = 0; i < Math.max(removed.length, added.length); i++) {
      rows.push({ left: removed[i] ?? null, right: added[i] ?? null })
    }
    removed = []
    added = []
  }

  for (const line of hunk.lines) {
    if (line.kind === 'context') {
      flush()
      rows.push({ left: line, right: line })
    } else if (line.kind === 'removed') {
      // A removed line after added lines starts a new change block.
      if (added.length > 0) flush()
      removed.push(line)
    } else {
      added.push(line)
    }
  }
  flush()
  return rows
}

/** The `@@ -1,3 +1,4 @@` header of a hunk. */
export function hunkHeader(hunk: Hunk): string {
  return `@@ -${hunk.oldStart},${hunk.oldLines} +${hunk.newStart},${hunk.newLines} @@`
}
