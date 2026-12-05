/**
 * Lane layout of the branch graph. Pure functions, no UI.
 *
 * Commits arrive newest first in `--date-order`, so a commit always comes
 * before its parents. The layout keeps one entry per lane: the hash of the
 * commit that the lane waits for. A row reads and updates this state, so the
 * layout can run one page at a time. The state is all that moves from one
 * page to the next; the full history is never needed.
 */

/** The number of lane colours (`--lane-1` to `--lane-8`). */
export const LANE_COLORS = 8

/** The part of a commit that the layout needs. */
export interface GraphCommit {
  hash: string
  parents: string[]
}

/**
 * One line segment of a row. A row is `top`, the dot in the middle and `bottom`.
 * Columns count from 0 on the left.
 *
 * - `through`: a lane that passes the row. `from` and `to` are the same column.
 * - `in`: from the top of the row, in column `from`, to the dot in column `to`.
 *   More than one `in` edge: a fork, several lanes wait for this commit.
 * - `out`: from the dot in column `from` to the bottom of the row, in column
 *   `to`. More than one `out` edge: a merge.
 */
export interface GraphEdge {
  kind: 'through' | 'in' | 'out'
  from: number
  to: number
  /** Colour index, 0 to `LANE_COLORS - 1`. */
  color: number
}

export interface GraphRow {
  /** The column of the commit dot. */
  lane: number
  /** The colour index of the dot. */
  color: number
  /** The commit has more than one parent. */
  merge: boolean
  edges: GraphEdge[]
  /** The number of columns this row uses. */
  width: number
}

interface Lane {
  /** The hash of the commit this lane waits for. */
  hash: string
  color: number
}

/** The state that moves from one page to the next. */
export interface GraphState {
  /** `null` is a free column. There is no free column at the end. */
  lanes: readonly (Lane | null)[]
  /** The colour that the search for the next new lane starts at. */
  nextColor: number
}

export const emptyGraph: GraphState = { lanes: [], nextColor: 0 }

/** A colour that no active lane uses, if there is one. Round robin from `start`. */
function freeColor(lanes: readonly (Lane | null)[], start: number): number {
  const used = new Set<number>()
  for (const lane of lanes) if (lane) used.add(lane.color)
  for (let i = 0; i < LANE_COLORS; i++) {
    const color = (start + i) % LANE_COLORS
    if (!used.has(color)) return color
  }
  return start % LANE_COLORS
}

/**
 * Lays out the next page of commits. `state` comes from the page before (or
 * `emptyGraph` for the first page). Returns one row per commit and the state
 * for the page after. `state` is not changed.
 */
export function layoutPage(
  state: GraphState,
  commits: readonly GraphCommit[],
): { rows: GraphRow[]; state: GraphState } {
  const lanes: (Lane | null)[] = state.lanes.slice()
  let nextColor = state.nextColor
  const rows: GraphRow[] = []

  /** The first free column, or a new one at the end. */
  const freeColumn = (): number => {
    const free = lanes.indexOf(null)
    if (free !== -1) return free
    lanes.push(null)
    return lanes.length - 1
  }

  for (const commit of commits) {
    const edges: GraphEdge[] = []
    let width = lanes.length

    // The lanes that wait for this commit. The leftmost one is the commit's.
    const waiting: number[] = []
    lanes.forEach((lane, column) => {
      if (lane?.hash === commit.hash) waiting.push(column)
    })

    let column: number
    let color: number
    if (waiting.length > 0) {
      column = waiting[0]
      color = lanes[column]!.color
    } else {
      // A branch tip: nothing waits for it, so it starts a new lane.
      column = freeColumn()
      color = freeColor(lanes, nextColor)
      nextColor = color + 1
    }

    // Lanes that pass the row, and lanes that end in this commit.
    lanes.forEach((lane, i) => {
      if (!lane) return
      if (lane.hash === commit.hash) {
        edges.push({ kind: 'in', from: i, to: column, color: lane.color })
      } else {
        edges.push({ kind: 'through', from: i, to: i, color: lane.color })
      }
    })
    for (const i of waiting) lanes[i] = null

    // Lanes for the parents. The first parent always keeps the commit's lane,
    // even if another lane waits for the same commit: the two lanes meet
    // there, so the main line does not move to the right after a merge.
    // A later parent joins a lane that already waits for it, or opens one.
    commit.parents.forEach((parent, n) => {
      if (n === 0) {
        lanes[column] = { hash: parent, color }
        edges.push({ kind: 'out', from: column, to: column, color })
        return
      }
      const existing = lanes.findIndex((lane) => lane?.hash === parent)
      if (existing !== -1) {
        edges.push({ kind: 'out', from: column, to: existing, color: lanes[existing]!.color })
        return
      }
      const target = freeColumn()
      const targetColor = freeColor(lanes, nextColor)
      nextColor = targetColor + 1
      lanes[target] = { hash: parent, color: targetColor }
      edges.push({ kind: 'out', from: column, to: target, color: targetColor })
    })

    // The lane of a commit without a parent in view is free again.
    while (lanes.length > 0 && lanes[lanes.length - 1] === null) lanes.pop()

    for (const edge of edges) width = Math.max(width, edge.from + 1, edge.to + 1)
    width = Math.max(width, column + 1)
    rows.push({ lane: column, color, merge: commit.parents.length > 1, edges, width })
  }

  return { rows, state: { lanes, nextColor } }
}

/** The widest row of `rows`, in columns. At least 1. */
export function maxWidth(rows: readonly GraphRow[]): number {
  let max = 1
  for (const row of rows) if (row.width > max) max = row.width
  return max
}

/** The x position of the middle of a column. */
export const columnX = (column: number, laneWidth: number): number =>
  column * laneWidth + laneWidth / 2

/**
 * The SVG path of an edge in a row of `rowHeight`. A line runs 1 px over the
 * top or bottom of the row where it goes on in the next row, so the rows show
 * no gap between them. Lines that change the column are S curves.
 */
export function edgePath(edge: GraphEdge, laneWidth: number, rowHeight: number): string {
  const from = columnX(edge.from, laneWidth)
  const to = columnX(edge.to, laneWidth)
  const mid = rowHeight / 2
  const half = rowHeight - mid
  switch (edge.kind) {
    case 'through':
      return `M${from} -1V${rowHeight + 1}`
    case 'in':
      if (from === to) return `M${from} -1V${mid}`
      return `M${from} -1V0C${from} ${mid * 0.6} ${to} ${mid * 0.4} ${to} ${mid}`
    case 'out':
      if (from === to) return `M${from} ${mid}V${rowHeight + 1}`
      return `M${from} ${mid}C${from} ${mid + half * 0.6} ${to} ${mid + half * 0.4} ${to} ${rowHeight}V${rowHeight + 1}`
  }
}
