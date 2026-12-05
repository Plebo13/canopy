import { describe, expect, it } from 'vitest'
import {
  columnX,
  edgePath,
  emptyGraph,
  layoutPage,
  LANE_COLORS,
  maxWidth,
  type GraphCommit,
  type GraphEdge,
  type GraphRow,
} from './graph'

const c = (hash: string, ...parents: string[]): GraphCommit => ({ hash, parents })

const layout = (commits: GraphCommit[]) => layoutPage(emptyGraph, commits).rows

/** The edges of a row as short text, easy to compare: `in 0>0`, `out 0>1`, `through 2`. */
const describeEdges = (edges: GraphEdge[]) =>
  edges.map((e) => (e.kind === 'through' ? `through ${e.from}` : `${e.kind} ${e.from}>${e.to}`))

const lanes = (rows: GraphRow[]) => rows.map((r) => r.lane)

describe('layoutPage', () => {
  it('gives an empty page no rows and keeps the state', () => {
    const { rows, state } = layoutPage(emptyGraph, [])
    expect(rows).toEqual([])
    expect(state).toEqual(emptyGraph)
  })

  it('keeps a linear history in one lane', () => {
    const rows = layout([c('C', 'B'), c('B', 'A'), c('A')])

    expect(lanes(rows)).toEqual([0, 0, 0])
    expect(new Set(rows.map((r) => r.color)).size).toBe(1)
    expect(rows.every((r) => !r.merge && r.width === 1)).toBe(true)
    expect(describeEdges(rows[0].edges)).toEqual(['out 0>0'])
    expect(describeEdges(rows[1].edges)).toEqual(['in 0>0', 'out 0>0'])
    // A root commit has no edge to the bottom.
    expect(describeEdges(rows[2].edges)).toEqual(['in 0>0'])
  })

  it('opens a lane for the second parent of a merge and closes it at the fork', () => {
    //  M  merge of F into main
    //  |\
    //  | F  feature
    //  B /
    //  |/
    //  A
    const rows = layout([c('M', 'B', 'F'), c('F', 'A'), c('B', 'A'), c('A')])

    expect(rows[0].merge).toBe(true)
    expect(describeEdges(rows[0].edges)).toEqual(['out 0>0', 'out 0>1'])
    expect(lanes(rows)).toEqual([0, 1, 0, 0])
    expect(describeEdges(rows[1].edges)).toEqual(['through 0', 'in 1>1', 'out 1>1'])
    // Both lanes wait for A. They meet in A, in the leftmost lane.
    expect(describeEdges(rows[2].edges)).toEqual(['in 0>0', 'through 1', 'out 0>0'])
    expect(describeEdges(rows[3].edges)).toEqual(['in 0>0', 'in 1>0'])
    expect(rows[3].lane).toBe(0)
  })

  it('colours the merged branch differently from the main line', () => {
    const rows = layout([c('M', 'B', 'F'), c('F', 'A'), c('B', 'A'), c('A')])

    expect(rows[0].edges[0].color).toBe(rows[0].color)
    expect(rows[0].edges[1].color).not.toBe(rows[0].color)
    // The lane of F keeps its colour down to the fork edge.
    expect(rows[1].color).toBe(rows[0].edges[1].color)
    expect(rows[3].edges[1].color).toBe(rows[1].color)
  })

  it('draws an octopus merge with one out edge per parent', () => {
    const rows = layout([
      c('O', 'P1', 'P2', 'P3', 'P4'),
      c('P4', 'R'),
      c('P3', 'R'),
      c('P2', 'R'),
      c('P1', 'R'),
      c('R'),
    ])

    expect(rows[0].merge).toBe(true)
    expect(describeEdges(rows[0].edges)).toEqual(['out 0>0', 'out 0>1', 'out 0>2', 'out 0>3'])
    expect(rows[0].width).toBe(4)
    expect(lanes(rows)).toEqual([0, 3, 2, 1, 0, 0])
    // The four lanes meet again at R.
    expect(describeEdges(rows[5].edges)).toEqual(['in 0>0', 'in 1>0', 'in 2>0', 'in 3>0'])
  })

  it('lets all lanes that wait for one commit end in it', () => {
    // Three branch tips on the same base.
    const rows = layout([c('X', 'A'), c('Y', 'A'), c('Z', 'A'), c('A')])

    expect(lanes(rows)).toEqual([0, 1, 2, 0])
    expect(describeEdges(rows[3].edges)).toEqual(['in 0>0', 'in 1>0', 'in 2>0'])
    expect(rows[3].width).toBe(3)
  })

  it('frees the lane of a branch that ends and reuses the column', () => {
    // Tip T1 is a root commit, so its lane ends. The next tip takes column 1 again.
    const rows = layout([c('M', 'B', 'T1'), c('T1'), c('T2', 'B'), c('B')])

    expect(lanes(rows)).toEqual([0, 1, 1, 0])
    // After T1 (a root commit) the lane is free. Nothing runs down from T1.
    expect(describeEdges(rows[1].edges)).toEqual(['through 0', 'in 1>1'])
    expect(describeEdges(rows[2].edges)).toEqual(['through 0', 'out 1>1'])
  })

  it('does not widen the graph after the last side lane has closed', () => {
    const rows = layout([c('M', 'B', 'F'), c('F', 'B'), c('B', 'A'), c('A')])

    expect(rows[2].width).toBe(2)
    expect(rows[3].width).toBe(1)
    expect(maxWidth(rows)).toBe(2)
  })

  it('shows a parent that is not in the list as a lane that goes on', () => {
    // A shallow clone: the parent is never listed.
    const { rows, state } = layoutPage(emptyGraph, [c('B', 'A')])

    expect(describeEdges(rows[0].edges)).toEqual(['out 0>0'])
    expect(state.lanes[0]?.hash).toBe('A')
  })

  it('uses every lane colour once before it repeats one that is in use', () => {
    const tips = Array.from({ length: LANE_COLORS + 1 }, (_, i) => c(`T${i}`, 'A'))
    const rows = layout([...tips, c('A')])

    const colors = rows.slice(0, LANE_COLORS).map((r) => r.color)
    expect(new Set(colors).size).toBe(LANE_COLORS)
    expect(rows[LANE_COLORS].color).toBeGreaterThanOrEqual(0)
    expect(rows[LANE_COLORS].color).toBeLessThan(LANE_COLORS)
  })

  it('does not change the state it was given', () => {
    const first = layoutPage(emptyGraph, [c('M', 'B', 'F')])
    const snapshot = JSON.stringify(first.state)

    layoutPage(first.state, [c('F', 'A'), c('B', 'A')])

    expect(JSON.stringify(first.state)).toBe(snapshot)
  })
})

describe('layoutPage across pages', () => {
  const history = [
    c('M2', 'M1', 'G'),
    c('G', 'H'),
    c('M1', 'B', 'F'),
    c('H', 'B'),
    c('F', 'A'),
    c('B', 'A'),
    c('A'),
  ]

  /** Lays out `history` in pages of the given sizes, with the state carried over. */
  function inPages(commits: GraphCommit[], size: number): GraphRow[] {
    let state = emptyGraph
    const rows: GraphRow[] = []
    for (let i = 0; i < commits.length; i += size) {
      const page = layoutPage(state, commits.slice(i, i + size))
      rows.push(...page.rows)
      state = page.state
    }
    return rows
  }

  it('gives the same rows for every page size', () => {
    const whole = layout(history)

    for (let size = 1; size <= history.length; size++) {
      expect(inPages(history, size), `page size ${size}`).toEqual(whole)
    }
  })

  it('continues a merge when the page ends right after the merge commit', () => {
    const first = layoutPage(emptyGraph, [history[0]])
    // The merge commit opened a second lane. The page ends here.
    expect(first.state.lanes.map((l) => l?.hash)).toEqual(['M1', 'G'])

    const second = layoutPage(first.state, history.slice(1, 3))

    // G sits in lane 1, where the merge left its second parent.
    expect(second.rows[0].lane).toBe(1)
    expect(describeEdges(second.rows[0].edges)).toEqual(['through 0', 'in 1>1', 'out 1>1'])
    // M1 sits in lane 0 and G's lane goes on beside it.
    expect(second.rows[1].lane).toBe(0)
    expect(describeEdges(second.rows[1].edges)).toContain('through 1')
  })

  it('keeps lane colours from page to page', () => {
    const first = layoutPage(emptyGraph, [history[0]])
    const second = layoutPage(first.state, [history[1]])

    expect(second.rows[0].color).toBe(first.rows[0].edges[1].color)
  })

  it('ends a branch inside a page', () => {
    // The side branch starts and ends within the second page.
    const commits = [c('M', 'B', 'F'), c('X', 'B'), c('F', 'B'), c('B', 'A'), c('A')]
    const rows = inPages(commits, 2)

    expect(rows).toEqual(layout(commits))
    expect(rows[3].width).toBe(3)
    expect(rows[4].width).toBe(1)
  })
})

describe('maxWidth', () => {
  it('is at least 1', () => {
    expect(maxWidth([])).toBe(1)
  })
})

describe('edgePath', () => {
  const edge = (kind: GraphEdge['kind'], from: number, to: number): GraphEdge => ({
    kind,
    from,
    to,
    color: 0,
  })

  it('puts the middle of column 0 half a lane from the left', () => {
    expect(columnX(0, 14)).toBe(7)
    expect(columnX(2, 14)).toBe(35)
  })

  it('draws a lane that passes the row from above the top to below the bottom', () => {
    expect(edgePath(edge('through', 1, 1), 14, 26)).toBe('M21 -1V27')
  })

  it('draws straight lines to and from the dot in the same column', () => {
    expect(edgePath(edge('in', 0, 0), 14, 26)).toBe('M7 -1V13')
    expect(edgePath(edge('out', 0, 0), 14, 26)).toBe('M7 13V27')
  })

  it('draws a curve when the column changes', () => {
    const merge = edgePath(edge('out', 0, 2), 14, 26)
    expect(merge.startsWith('M7 13C')).toBe(true)
    expect(merge.endsWith('35 26V27')).toBe(true)
    const fork = edgePath(edge('in', 2, 0), 14, 26)
    expect(fork.startsWith('M35 -1V0C')).toBe(true)
    expect(fork.endsWith('7 13')).toBe(true)
  })
})
