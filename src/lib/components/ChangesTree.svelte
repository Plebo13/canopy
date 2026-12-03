<script lang="ts">
  import type { DiffSide } from '../api/worktree'
  import type { ChangeItem } from '../changes'
  import {
    filesUnder,
    fromEntryState,
    type FileNode,
    type TreeEntry,
    type TreeNode,
  } from '../fileTree'
  import { fileMenuItems, type OpenHandler } from '../openIn'
  import type { Changes } from '../stores/changes.svelte'
  import { settings } from '../stores/settings.svelte'
  import FileTree from './FileTree.svelte'

  let {
    changes,
    area,
    onopenin,
  }: {
    changes: Changes
    area: DiffSide
    /** Opens a file in another program ("Open in"). Without it, the files have no menu. */
    onopenin?: OpenHandler
  } = $props()

  /** Files given to the tree at most; "Stage all" and "Unstage all" still include all files. */
  const MAX_ROWS = 2000
  const idPrefix = `changes-tree-${Math.random().toString(36).slice(2)}-`

  const staged = $derived(area === 'staged')
  const title = $derived(staged ? 'Staged' : 'Unstaged')
  const items = $derived(staged ? changes.lists.staged : changes.lists.unstaged)
  const shown = $derived(items.slice(0, MAX_ROWS))
  const entries: TreeEntry[] = $derived(
    shown.map((item) => ({
      path: item.entry.path,
      status: fromEntryState(item.state),
      oldPath: item.entry.origPath,
    })),
  )
  const byId = $derived(new Map(shown.map((item) => [item.entry.path, item])))
  const selected = $derived(changes.selectedIdsIn(area))
  const focusId = $derived(changes.focused?.area === area ? changes.focused.entry.path : null)
  let mode: 'tree' | 'list' = $state('tree')

  /** The rows of this list that a file or folder node stands for. */
  function itemsOf(node: TreeNode): ChangeItem[] {
    return filesUnder(node).flatMap((id) => byId.get(id) ?? [])
  }

  /** Actions apply to the selected rows of this list, or to the focused row. */
  function targets(): ChangeItem[] {
    const chosen = changes.selectedIn(area)
    if (chosen.length > 0) return chosen
    return changes.focused?.area === area ? [changes.focused] : []
  }

  function primary(rows: ChangeItem[]) {
    if (staged) void changes.unstage(rows)
    else void changes.stage(rows)
  }

  function discard(rows: ChangeItem[]) {
    void changes.discard(rows)
  }

  /** Enter on a file stages or unstages the selected files. */
  function onopen(file: FileNode) {
    const chosen = changes.selectedIn(area)
    const row = byId.get(file.id)
    primary(chosen.length > 0 ? chosen : row ? [row] : [])
  }

  /** The tree owns the arrow keys, Enter and Space. Delete discards, as before. */
  function onkeydown(event: KeyboardEvent) {
    if (staged || (event.key !== 'Delete' && event.key !== 'Backspace')) return
    event.preventDefault()
    discard(targets())
  }

  const primaryLabel = $derived(staged ? 'Unstage' : 'Stage')
</script>

<section class="changes-tree" aria-labelledby="{idPrefix}title">
  <header>
    <h3 id="{idPrefix}title">{title} <span class="count">{items.length}</span></h3>
    <span class="buttons">
      {#if selected.size > 0}
        <button
          type="button"
          disabled={changes.busy}
          title="{primaryLabel} the selected files"
          onclick={() => primary(changes.selectedIn(area))}
        >
          {primaryLabel} selected
        </button>
      {/if}
      {#if items.length > 0}
        <button type="button" disabled={changes.busy} onclick={() => primary(items)}>
          {primaryLabel} all
        </button>
      {/if}
    </span>
  </header>
  <!-- The tree handles its own keys. This handler adds Delete for discard. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="tree" {onkeydown}>
    <FileTree
      {entries}
      label="{title} files"
      bind:mode
      bind:selected={() => selected, (ids) => changes.setSelection(area, ids)}
      {focusId}
      empty={staged ? 'No staged changes.' : 'No unstaged changes.'}
      {onopen}
      menuItems={onopenin &&
        ((file) =>
          fileMenuItems(file.path, onopenin, {
            hasEditor: settings.hasEditor,
            // A deleted file is not in the working tree.
            exists: file.status !== 'deleted',
          }))}
      onfocuschange={(node) => {
        if (node?.kind === 'file') changes.focusFile(area, node.id)
      }}
    >
      {#snippet rowActions(node)}
        {@const rows = itemsOf(node)}
        {@const what = node.kind === 'folder' ? `the files in ${node.path}` : node.path}
        {#if !staged && rows.some((row) => !row.conflicted)}
          <button
            type="button"
            tabindex="-1"
            aria-label="Discard {what}"
            title="Discard"
            disabled={changes.busy}
            onclick={() => discard(rows)}
          >
            ↺
          </button>
        {/if}
        <button
          type="button"
          tabindex="-1"
          aria-label="{primaryLabel} {what}"
          title={!staged && rows.length === 1 && rows[0].conflicted
            ? 'Mark as resolved'
            : primaryLabel}
          disabled={changes.busy}
          onclick={() => primary(rows)}
        >
          {staged ? '−' : '+'}
        </button>
      {/snippet}
    </FileTree>
  </div>
  {#if items.length > MAX_ROWS}
    <p class="more">
      {items.length - MAX_ROWS} more files are not shown. “{primaryLabel} all” includes them.
    </p>
  {/if}
</section>

<style>
  .changes-tree {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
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

  .buttons {
    display: flex;
    gap: var(--space-1);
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

  header button {
    padding: 1px var(--space-2);
    border-color: var(--color-border);
  }

  button:hover:not(:disabled) {
    background: var(--color-bg);
    border-color: var(--color-border);
  }

  button:disabled {
    opacity: 0.5;
    cursor: default;
  }

  button:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 1px;
  }

  .tree {
    flex: 1;
    min-height: 0;
  }

  .tree :global(.row-actions button) {
    width: 1.6em;
    padding: 0;
  }

  .more {
    margin: 0;
    padding: var(--space-2) var(--space-3);
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
    border-top: 1px solid var(--color-border);
  }
</style>
