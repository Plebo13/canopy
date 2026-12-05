<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { repoPath, type DiffSide } from '../api/worktree'
  import { languageExtension } from '../languages'
  import type { OpenHandler } from '../openIn'
  import type { Changes } from '../stores/changes.svelte'
  import { Resolution } from '../stores/resolution.svelte'
  import { settings } from '../stores/settings.svelte'
  import CommitEditor from './CommitEditor.svelte'
  import ConflictOverview from './ConflictOverview.svelte'
  import ChangesTree from './ChangesTree.svelte'
  import MergeEditor from './MergeEditor.svelte'
  import Splitter from './Splitter.svelte'
  import StagingDiff from './StagingDiff.svelte'

  let {
    changes,
    onhistory,
    onblame,
    onsetup,
    onopenin,
  }: {
    changes: Changes
    onhistory?: (path: string) => void
    onblame?: (path: string) => void
    /** Opens the Git setup, for the merge tool. */
    onsetup?: () => void
    /** Opens a file in another program ("Open in"). */
    onopenin?: OpenHandler
  } = $props()

  // Pane sizes. `Splitter` loads and saves them.
  let listWidth = $state(320)
  let unstagedHeight = $state(260)

  // A conflicted file shows the conflict overview with the two side cards instead
  // of the diff. The card is keyed by the row, so a status refresh does not
  // throw away unsaved work.
  const conflictKey = $derived(changes.focused?.conflicted ? changes.focused.key : null)
  let resolution = $state.raw<Resolution | null>(null)
  /** The merge editor is open for this file. It keeps its own state, also if the row changes. */
  let merging = $state.raw<Resolution | null>(null)
  let root: HTMLElement | undefined = $state()
  let diffPane: HTMLElement | undefined = $state()

  /**
   * Moves the keyboard focus into one file list, or into the other when that one has no
   * rows. Without rows in both, the focus goes to the Changes view itself.
   */
  export function focusList(area: DiffSide = 'unstaged') {
    const order: DiffSide[] = area === 'unstaged' ? ['unstaged', 'staged'] : ['staged', 'unstaged']
    for (const side of order) {
      const tree = root?.querySelector<HTMLElement>(
        `[data-area="${side}"] [role="tree"], [data-area="${side}"] [role="listbox"]`,
      )
      if (tree) return tree.focus()
    }
    root?.focus()
  }

  /**
   * Reads the status after a change to the file `key`. When the file has left the lists
   * of conflicts, the overview goes away with its checkbox that had the focus. The focus
   * moves to the next conflicted row, or to the file list when none is left.
   */
  async function afterChange(key: string) {
    const index = changes.lists.unstaged.findIndex((item) => item.key === key)
    await changes.refresh()
    if (changes.focused?.key === key) return
    // Do not take the focus from a place that the user chose, for example the commit message.
    const active = document.activeElement
    if (active && active !== document.body && !diffPane?.contains(active)) return
    const rows = changes.lists.unstaged
    const next =
      rows.slice(Math.max(0, index)).find((i) => i.conflicted) ?? rows.find((i) => i.conflicted)
    if (next && !changes.focused?.conflicted) changes.focusFile('unstaged', next.entry.path)
    await tick()
    focusList(changes.focused?.area ?? 'unstaged')
  }

  $effect(() => {
    const key = conflictKey
    untrack(() => {
      const item = changes.focused
      if (!key || !item) {
        resolution = null
        return
      }
      const next = new Resolution(changes.repo, repoPath(item.entry))
      next.onChanged = () => void afterChange(key)
      resolution = next
      void next.load()
    })
  })
</script>

<!-- The view takes the focus when no file list has rows. It is not a tab stop. -->
<div class="changes" tabindex="-1" bind:this={root}>
  {#if changes.error}
    <div class="error" role="alert">
      <div class="error-head">
        <strong>{changes.error.title}</strong>
        <button aria-label="Close the error" onclick={() => changes.dismissError()}>×</button>
      </div>
      {#if changes.error.hint}<p>{changes.error.hint}</p>{/if}
      <pre>{changes.error.message}</pre>
    </div>
  {/if}
  {#if changes.status?.truncated}
    <p class="notice">This repository has more changed files than Canopy can show.</p>
  {/if}
  <div class="panes">
    <div class="lists" style:width="{listWidth}px">
      <div class="list" data-area="unstaged" style:height="{unstagedHeight}px">
        <ChangesTree {changes} area="unstaged" {onopenin} />
      </div>
      <Splitter
        orientation="horizontal"
        bind:size={unstagedHeight}
        min={100}
        max={900}
        storageKey="changes-unstaged"
        label="Resize the unstaged files"
      />
      <div class="list grow" data-area="staged">
        <ChangesTree {changes} area="staged" {onopenin} />
      </div>
    </div>
    <Splitter
      bind:size={listWidth}
      min={220}
      max={640}
      storageKey="changes-lists"
      label="Resize the file lists"
    />
    <div class="work">
      <div class="diff" bind:this={diffPane}>
        {#if resolution}
          <ConflictOverview {resolution} onopen={() => (merging = resolution)} {onsetup} />
        {:else}
          <StagingDiff {changes} {onhistory} {onblame} />
        {/if}
      </div>
      <CommitEditor {changes} />
    </div>
  </div>
</div>

{#if merging}
  <MergeEditor
    resolution={merging}
    onclose={() => (merging = null)}
    language={settings.syntaxHighlighting ? languageExtension : undefined}
  />
{/if}

<style>
  .changes {
    outline: none;
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .panes {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  .lists {
    flex: none;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .list {
    flex: none;
    min-height: 0;
    overflow: hidden;
  }

  /* The staged list takes the rest. Its minimum keeps it visible in a small window. */
  .list.grow {
    flex: 1;
    min-height: 80px;
  }

  .lists > .list:first-child {
    flex: 0 1 auto;
  }

  .work {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .diff {
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  .error {
    margin: var(--space-2);
    padding: var(--space-2);
    font-size: var(--font-size-sm);
    border: 1px solid var(--color-danger);
    border-radius: 6px;
    user-select: text;
  }

  .error-head {
    display: flex;
    justify-content: space-between;
    color: var(--color-danger);
  }

  .error-head button {
    font: inherit;
    color: inherit;
    background: none;
    border: 0;
    cursor: pointer;
  }

  .error p {
    margin: var(--space-1) 0;
  }

  .error pre {
    max-height: 180px;
    overflow: auto;
    margin: 0;
    padding: var(--space-1);
    font-family: var(--font-mono);
    white-space: pre-wrap;
    background: var(--color-surface);
    border-radius: 4px;
  }

  .notice {
    margin: var(--space-2) var(--space-3) 0;
    font-size: var(--font-size-sm);
    color: var(--color-ref-tag);
  }
</style>
