<script lang="ts">
  import type { DiffSide } from '../api/worktree'
  import { stateLabel, stateLetter, type ChangeItem } from '../changes'
  import type { Changes } from '../stores/changes.svelte'

  let { changes, area }: { changes: Changes; area: DiffSide } = $props()

  /** Rows rendered at most; actions on the whole list still include all files. */
  const MAX_ROWS = 2000
  const idPrefix = `change-${Math.random().toString(36).slice(2)}-`

  const items = $derived(area === 'staged' ? changes.lists.staged : changes.lists.unstaged)
  const shown = $derived(items.slice(0, MAX_ROWS))
  const title = $derived(area === 'staged' ? 'Staged' : 'Unstaged')
  const focusedHere = $derived(changes.focused?.area === area ? changes.focused : null)
  const isMac = navigator.userAgent.includes('Mac')

  let list: HTMLUListElement | undefined = $state()

  function split(path: string) {
    const i = path.lastIndexOf('/')
    return i === -1
      ? { dir: '', name: path }
      : { dir: path.slice(0, i + 1), name: path.slice(i + 1) }
  }

  /** Clicks are handled here, not per row; the listbox also owns the keyboard. */
  function onClick(event: MouseEvent) {
    const row = (event.target as HTMLElement).closest<HTMLElement>('[data-key]')
    if (!row?.dataset.key) return
    const toggle = isMac ? event.metaKey : event.ctrlKey
    changes.selectRow(row.dataset.key, event.shiftKey ? 'range' : toggle ? 'toggle' : 'single')
  }

  /** Actions apply to the selected rows of this list, or to the focused row. */
  function targets(): ChangeItem[] {
    const selected = changes.selectedIn(area)
    return selected.length > 0 ? selected : focusedHere ? [focusedHere] : []
  }

  function primary(items: ChangeItem[]) {
    if (area === 'staged') void changes.unstage(items)
    else void changes.stage(items)
  }

  function onKeydown(event: KeyboardEvent) {
    if (items.length === 0) return
    const index = focusedHere ? items.indexOf(focusedHere) : -1
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      const step = event.key === 'ArrowDown' ? 1 : -1
      const next = items[Math.max(0, Math.min(items.length - 1, index + step))]
      changes.selectRow(next.key, event.shiftKey ? 'range' : 'single')
      document.getElementById(idPrefix + next.key)?.scrollIntoView({ block: 'nearest' })
    } else if (event.key === 'Home' || event.key === 'End') {
      event.preventDefault()
      const next = event.key === 'Home' ? items[0] : items[items.length - 1]
      changes.selectRow(next.key)
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault()
      primary(targets())
    } else if ((event.key === 'Delete' || event.key === 'Backspace') && area === 'unstaged') {
      event.preventDefault()
      void changes.discard(targets())
    }
  }

  function onFocus() {
    if (!focusedHere && items.length > 0) changes.selectRow(items[0].key)
  }
</script>

<section class="file-list" aria-labelledby="{idPrefix}title">
  <header>
    <h3 id="{idPrefix}title">{title} <span class="count">{items.length}</span></h3>
    {#if items.length > 0}
      <button disabled={changes.busy} onclick={() => primary(items)}>
        {area === 'staged' ? 'Unstage all' : 'Stage all'}
      </button>
    {/if}
  </header>
  {#if items.length === 0}
    <p class="empty">{area === 'staged' ? 'No staged changes.' : 'No unstaged changes.'}</p>
  {:else}
    <ul
      bind:this={list}
      role="listbox"
      aria-label="{title} files"
      aria-multiselectable="true"
      aria-activedescendant={focusedHere ? idPrefix + focusedHere.key : undefined}
      tabindex="0"
      onkeydown={onKeydown}
      onfocus={onFocus}
      onclick={onClick}
    >
      {#each shown as item (item.key)}
        {@const parts = split(item.entry.path)}
        {@const selected = changes.selectedKeys.has(item.key)}
        <li
          id={idPrefix + item.key}
          data-key={item.key}
          role="option"
          aria-selected={selected}
          class:selected
          class:focused={focusedHere?.key === item.key}
          title={item.entry.origPath
            ? `${item.entry.origPath} → ${item.entry.path}`
            : item.entry.path}
        >
          <span class="state {item.state}" aria-label={stateLabel(item.state)}>
            {stateLetter(item.state)}
          </span>
          <span class="path"><span class="dir">{parts.dir}</span>{parts.name}</span>
          <span class="actions">
            {#if area === 'unstaged' && !item.conflicted}
              <button
                tabindex="-1"
                aria-label="Discard {item.entry.path}"
                title="Discard"
                disabled={changes.busy}
                onclick={(e) => {
                  e.stopPropagation()
                  void changes.discard([item])
                }}
              >
                ↺
              </button>
            {/if}
            <button
              tabindex="-1"
              aria-label="{area === 'staged' ? 'Unstage' : 'Stage'} {item.entry.path}"
              title={area === 'staged' ? 'Unstage' : item.conflicted ? 'Mark as resolved' : 'Stage'}
              disabled={changes.busy}
              onclick={(e) => {
                e.stopPropagation()
                primary([item])
              }}
            >
              {area === 'staged' ? '−' : '+'}
            </button>
          </span>
        </li>
      {/each}
      {#if items.length > MAX_ROWS}
        <li class="more" role="presentation">
          {items.length - MAX_ROWS} more files are not shown. “{area === 'staged'
            ? 'Unstage all'
            : 'Stage all'}” includes them.
        </li>
      {/if}
    </ul>
  {/if}
</section>

<style>
  .file-list {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-1) var(--space-3);
    background: var(--color-surface);
    border-bottom: 1px solid var(--color-border);
  }

  h3 {
    margin: 0;
    font-size: var(--font-size-sm);
    font-weight: 600;
  }

  .count {
    color: var(--color-text-muted);
    font-weight: normal;
  }

  button {
    font: inherit;
    font-size: var(--font-size-sm);
    color: inherit;
    background: none;
    border: 1px solid transparent;
    border-radius: 4px;
    cursor: pointer;
  }

  header button:hover,
  .actions button:hover {
    border-color: var(--color-border);
    background: var(--color-bg);
  }

  ul {
    flex: 1;
    min-height: 0;
    overflow: auto;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--font-size-sm);
  }

  ul:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: -2px;
  }

  li[role='option'] {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 1px var(--space-3);
    cursor: default;
    white-space: nowrap;
  }

  li.selected {
    background: var(--color-selection);
  }

  ul:focus li.focused {
    box-shadow: inset 2px 0 0 var(--color-focus);
  }

  .state {
    width: 1.2em;
    font-family: var(--font-mono);
    font-weight: 600;
    text-align: center;
  }

  .state.added,
  .state.untracked {
    color: var(--color-ref-branch);
  }

  .state.deleted,
  .state.unmerged {
    color: var(--color-danger);
  }

  .state.modified,
  .state.renamed,
  .state.typeChanged {
    color: var(--color-ref-tag);
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    direction: rtl;
    text-align: left;
  }

  .dir {
    color: var(--color-text-muted);
  }

  .actions {
    display: flex;
    gap: 2px;
    visibility: hidden;
  }

  li:hover .actions,
  li.focused .actions {
    visibility: visible;
  }

  .actions button {
    width: 1.6em;
    padding: 0;
  }

  .empty,
  .more {
    margin: 0;
    padding: var(--space-2) var(--space-3);
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }
</style>
