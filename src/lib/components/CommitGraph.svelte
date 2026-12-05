<script lang="ts">
  import { columnX, edgePath, LANE_COLORS, type GraphRow } from '../graph'

  let {
    row,
    laneWidth,
    rowHeight,
    columns,
  }: {
    row: GraphRow
    /** The width of one column in px. */
    laneWidth: number
    rowHeight: number
    /** The columns the graph column shows. Lanes to the right of it are cut off. */
    columns: number
  } = $props()

  const stroke = (color: number) => `var(--lane-${(color % LANE_COLORS) + 1})`
  const x = $derived(columnX(row.lane, laneWidth))
</script>

<!-- The graph repeats what the parents of the commit say. It is only for the eyes. -->
<svg
  class="graph"
  width={columns * laneWidth}
  height={rowHeight}
  viewBox="0 0 {columns * laneWidth} {rowHeight}"
  aria-hidden="true"
  focusable="false"
>
  {#each row.edges as edge, i (i)}
    <path d={edgePath(edge, laneWidth, rowHeight)} stroke={stroke(edge.color)} />
  {/each}
  {#if row.merge}
    <circle class="merge" cx={x} cy={rowHeight / 2} r="4" stroke={stroke(row.color)} />
  {:else}
    <circle class="commit" cx={x} cy={rowHeight / 2} r="4" fill={stroke(row.color)} />
  {/if}
</svg>

<style>
  .graph {
    display: block;
    overflow: hidden;
    flex-shrink: 0;
  }

  path {
    fill: none;
    stroke-width: 2;
    stroke-linecap: round;
  }

  .commit {
    stroke: var(--color-bg);
    stroke-width: 1;
  }

  /* A merge is a ring, so it differs from a normal commit without colour. */
  .merge {
    fill: var(--color-bg);
    stroke-width: 2;
  }
</style>
