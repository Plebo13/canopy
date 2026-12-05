<script lang="ts">
  import { formatTime, shortHash, visibleRange } from '../history'
  import type { Commit, LogScope } from '../api/history'
  import type { GraphRow } from '../graph'
  import CommitGraph from './CommitGraph.svelte'
  import RefBadges from './RefBadges.svelte'

  /** What the list needs: the history of the repository, or of one file. */
  interface CommitSource {
    commits: Commit[]
    selected: number
    done: boolean
    loading: boolean
    error: string | null
    /** One graph row per commit. Without it, the list has no graph column. */
    graph?: readonly GraphRow[]
    /** The most columns of any loaded graph row. */
    graphWidth?: number
    loadMore(): Promise<void>
    select(index: number): void
  }

  let {
    history,
    label,
    scope,
    onscope,
    oncontextmenu,
  }: {
    history: CommitSource
    label: string
    /** Shows the choice "All branches / Current branch" when `onscope` is also set. */
    scope?: LogScope
    onscope?: (scope: LogScope) => void
    /** Opens the menu of the commit at `index`, at the given point. */
    oncontextmenu?: (index: number, x: number, y: number) => void
  } = $props()

  const ROW_HEIGHT = 26
  /** The width of one lane of the graph, in px. */
  const LANE_WIDTH = 14
  /** The graph column shows at most this many lanes. Lanes further right are cut off. */
  const MAX_LANES = 12
  /** Start loading the next page when this many rows are left below the viewport. */
  const LOAD_AHEAD = 100
  const idPrefix = `commit-${Math.random().toString(36).slice(2)}-`

  let viewport: HTMLDivElement | undefined = $state()
  let scrollTop = $state(0)
  let height = $state(0)
  let clientWidth = $state(0)
  let offsetWidth = $state(0)

  /** The scrollbar takes room from the rows. The header gives the same room back. */
  const scrollbarWidth = $derived(Math.max(0, offsetWidth - clientWidth))
  const showGraph = $derived(history.graph !== undefined)
  const laneColumns = $derived(Math.min(MAX_LANES, Math.max(1, history.graphWidth ?? 1)))
  const columns = $derived(
    `${showGraph ? `${laneColumns * LANE_WIDTH}px ` : ''}minmax(0, 1fr) 160px 64px 150px`,
  )

  const range = $derived(visibleRange(scrollTop, height, ROW_HEIGHT, history.commits.length))
  const rows = $derived(
    history.commits.slice(range.start, range.end).map((commit, i) => ({
      commit,
      index: range.start + i,
      graph: history.graph?.[range.start + i],
    })),
  )

  $effect(() => {
    if (!history.done && range.end > history.commits.length - LOAD_AHEAD) {
      void history.loadMore()
    }
  })

  /** Scrolls so that row `index` is fully visible. */
  function reveal(index: number) {
    if (!viewport) return
    const top = index * ROW_HEIGHT
    if (top < viewport.scrollTop) viewport.scrollTop = top
    else if (top + ROW_HEIGHT > viewport.scrollTop + viewport.clientHeight) {
      viewport.scrollTop = top + ROW_HEIGHT - viewport.clientHeight
    }
  }

  function selectAndReveal(index: number) {
    const last = history.commits.length - 1
    if (last < 0) return
    const target = Math.max(0, Math.min(last, index))
    history.select(target)
    reveal(target)
  }

  /** Clicks are handled here, not per row; the listbox also owns the keyboard. */
  function onClick(event: MouseEvent) {
    const row = (event.target as HTMLElement).closest<HTMLElement>('[data-index]')
    if (row) history.select(Number(row.dataset.index))
  }

  function onContextMenu(event: MouseEvent) {
    const row = (event.target as HTMLElement).closest<HTMLElement>('[data-index]')
    if (!row || !oncontextmenu) return
    event.preventDefault()
    const index = Number(row.dataset.index)
    history.select(index)
    oncontextmenu(index, event.clientX, event.clientY)
  }

  function onKeydown(event: KeyboardEvent) {
    if (
      oncontextmenu &&
      history.selected >= 0 &&
      (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey))
    ) {
      event.preventDefault()
      const rect = document.getElementById(idPrefix + history.selected)?.getBoundingClientRect()
      oncontextmenu(history.selected, rect ? rect.left + 40 : 0, rect ? rect.bottom : 0)
      return
    }
    const page = Math.max(1, Math.floor(height / ROW_HEIGHT) - 1)
    const current = history.selected
    const moves: Record<string, number> = {
      ArrowDown: current + 1,
      ArrowUp: current - 1,
      PageDown: current + page,
      PageUp: current - page,
      Home: 0,
      End: history.commits.length - 1,
    }
    if (!(event.key in moves)) return
    event.preventDefault()
    selectAndReveal(moves[event.key])
  }
</script>

<div class="list" style:--columns={columns}>
  {#if scope && onscope}
    <div class="scope" role="group" aria-label="Branches shown in the history">
      <button type="button" aria-pressed={scope === 'all'} onclick={() => onscope('all')}>
        All branches
      </button>
      <button type="button" aria-pressed={scope === 'head'} onclick={() => onscope('head')}>
        Current branch
      </button>
    </div>
  {/if}
  <!-- The column names are for the eyes. The list below has the same order. -->
  <div class="header" aria-hidden="true" style:padding-right="{scrollbarWidth}px">
    <div class="columns">
      {#if showGraph}<span></span>{/if}
      <span>Subject</span>
      <span>Author</span>
      <span>Hash</span>
      <span>Date</span>
    </div>
  </div>
  <div
    class="viewport"
    role="listbox"
    tabindex="0"
    aria-label={label}
    aria-activedescendant={history.selected >= 0 ? idPrefix + history.selected : undefined}
    bind:this={viewport}
    bind:clientHeight={height}
    bind:clientWidth
    bind:offsetWidth
    onscroll={() => (scrollTop = viewport?.scrollTop ?? 0)}
    onclick={onClick}
    onkeydown={onKeydown}
    oncontextmenu={onContextMenu}
  >
    <div class="spacer" style:height="{history.commits.length * ROW_HEIGHT}px">
      {#each rows as { commit, index, graph } (commit.hash)}
        <div
          id={idPrefix + index}
          class="row"
          class:selected={index === history.selected}
          role="option"
          aria-selected={index === history.selected}
          tabindex="-1"
          style:top="{index * ROW_HEIGHT}px"
          style:height="{ROW_HEIGHT}px"
          data-index={index}
        >
          {#if showGraph}
            <span class="lanes">
              {#if graph}
                <CommitGraph
                  row={graph}
                  laneWidth={LANE_WIDTH}
                  rowHeight={ROW_HEIGHT}
                  columns={laneColumns}
                />
              {/if}
            </span>
          {/if}
          <span class="subject">
            <RefBadges refs={commit.refs} />
            <span class="text">{commit.subject}</span>
          </span>
          <span class="author" title={commit.authorEmail}>{commit.authorName}</span>
          <span class="hash">{shortHash(commit.hash)}</span>
          <span class="date">{formatTime(commit.authorTime)}</span>
        </div>
      {/each}
    </div>
    {#if history.loading && history.commits.length === 0}
      <p class="hint">Loading history…</p>
    {:else if history.done && history.commits.length === 0 && !history.error}
      <p class="hint">No commits yet.</p>
    {/if}
  </div>
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .scope {
    display: flex;
    flex-shrink: 0;
    gap: var(--space-1);
    padding: var(--space-1) var(--space-3);
    border-bottom: 1px solid var(--color-border);
  }

  .scope button {
    padding: 2px var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    color: var(--color-text-muted);
    background: transparent;
    font-size: var(--font-size-sm);
  }

  .scope button:hover {
    color: var(--color-text);
    background: var(--color-surface);
  }

  .scope button[aria-pressed='true'] {
    color: var(--color-bg);
    border-color: var(--color-text-muted);
    background: var(--color-text-muted);
  }

  .header {
    flex-shrink: 0;
    border-bottom: 1px solid var(--color-border);
    color: var(--color-text-muted);
    background: var(--color-surface);
    font-size: var(--font-size-sm);
    user-select: none;
  }

  .columns {
    display: grid;
    grid-template-columns: var(--columns);
    align-items: center;
    gap: var(--space-3);
    height: 24px;
    padding: 0 var(--space-3);
  }

  .viewport {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    outline-offset: -2px;
  }

  .spacer {
    position: relative;
  }

  .row {
    position: absolute;
    left: 0;
    right: 0;
    display: grid;
    grid-template-columns: var(--columns);
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    cursor: default;
  }

  .row:hover {
    background: var(--color-surface);
  }

  .row.selected {
    background: var(--color-selection);
  }

  .viewport:focus-visible .row.selected {
    box-shadow: inset 2px 0 0 var(--color-focus);
  }

  .lanes {
    display: flex;
    align-items: center;
    height: 100%;
    margin-left: calc(-1 * var(--space-3));
    padding-left: var(--space-1);
  }

  .subject {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    min-width: 0;
  }

  .text,
  .author {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .author,
  .date,
  .hash {
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .date {
    white-space: nowrap;
  }

  .hash {
    font-family: var(--font-mono);
  }

  .hint {
    padding: var(--space-3);
    color: var(--color-text-muted);
  }
</style>
