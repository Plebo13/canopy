<script lang="ts">
  import type { DiffLine } from '../api/diff'
  import type { PatchAction } from '../api/worktree'
  import { lineKey } from '../changes'
  import { hunkHeader } from '../diff'
  import { highlightDiff } from '../highlight'
  import type { Changes } from '../stores/changes.svelte'
  import { FileLanguage } from '../stores/language.svelte'
  import HighlightedText from './HighlightedText.svelte'

  let {
    changes,
    onhistory,
    onblame,
  }: {
    changes: Changes
    /** Opens the history of the file. */
    onhistory?: (path: string) => void
    /** Opens the blame of the file in the working tree. */
    onblame?: (path: string) => void
  } = $props()

  const item = $derived(changes.focused)
  const diff = $derived(changes.diff)
  const fileLanguage = new FileLanguage()
  $effect(() => {
    void fileLanguage.load(item?.entry.path ?? null)
  })
  const tokens = $derived(
    diff && !diff.binary ? highlightDiff(diff.hunks, fileLanguage.language) : null,
  )
  const staged = $derived(item?.area === 'staged')
  /** Hunk and line actions need a diff that the backend can rebuild exactly. */
  const partsDisabledReason = $derived.by(() => {
    if (!item || !diff) return null
    if (diff.truncated) return 'This diff is too long for line staging. Stage the whole file.'
    if (staged && item.entry.origPath)
      return 'This file was renamed. Unstage the whole file to change it.'
    return null
  })
  const canDiscard = $derived(!staged && !item?.untracked)
  const selectedCount = $derived(changes.selectedLines.size)
  let body: HTMLDivElement | undefined = $state()

  const sign = (line: DiffLine) =>
    line.kind === 'added' ? '+' : line.kind === 'removed' ? '-' : ' '

  function onLineClick(event: MouseEvent, hunk: number, line: number, kind: DiffLine['kind']) {
    if (kind === 'context' || partsDisabledReason) return
    changes.toggleLine({ hunk, line }, event.shiftKey)
  }

  function primaryAction(): PatchAction {
    return staged ? 'unstage' : 'stage'
  }

  /** Applies to the selected lines, or else to the hunk of the cursor. */
  function applyFromKeyboard(action: PatchAction) {
    if (selectedCount > 0) void changes.applyLines(action)
    else if (changes.cursor) void changes.applyHunk(changes.cursor.hunk, action)
  }

  function onKeydown(event: KeyboardEvent) {
    if (!diff || partsDisabledReason) return
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      changes.moveCursor(event.key === 'ArrowDown' ? 1 : -1, event.shiftKey)
      // Wait for the DOM to show the new cursor, then keep it in view.
      queueMicrotask(() =>
        body?.querySelector('[data-cursor="true"]')?.scrollIntoView({ block: 'nearest' }),
      )
    } else if (event.key === ' ' && changes.cursor) {
      event.preventDefault()
      changes.toggleLine(changes.cursor)
    } else if (event.key === 'Enter') {
      event.preventDefault()
      applyFromKeyboard(primaryAction())
    } else if ((event.key === 'Delete' || event.key === 'Backspace') && canDiscard) {
      event.preventDefault()
      applyFromKeyboard('discard')
    } else if (event.key === 'Escape') {
      changes.clearLineSelection()
    }
  }
</script>

<section class="staging-diff" aria-label="Diff of the selected file">
  {#if !item}
    <p class="hint">Select a file to see its changes.</p>
  {:else}
    <header>
      <span class="path" title={item.entry.path}>
        {#if item.entry.origPath}<span class="muted">{item.entry.origPath} → </span>{/if}{item.entry
          .path}
      </span>
      <span class="side">{staged ? 'Staged' : item.untracked ? 'New file' : 'Unstaged'}</span>
      {#if onhistory && !item.untracked}
        <button onclick={() => onhistory(item.entry.path)}>History</button>
      {/if}
      {#if onblame && !item.untracked && item.state !== 'deleted'}
        <button onclick={() => onblame(item.entry.path)}>Blame</button>
      {/if}
      {#if selectedCount > 0}
        <span class="selection">
          {selectedCount} selected
          <button disabled={changes.busy} onclick={() => changes.applyLines(primaryAction())}>
            {staged ? 'Unstage lines' : 'Stage lines'}
          </button>
          {#if canDiscard}
            <button
              class="danger"
              disabled={changes.busy}
              onclick={() => changes.applyLines('discard')}
            >
              Discard lines
            </button>
          {/if}
          <button onclick={() => changes.clearLineSelection()}>Clear</button>
        </span>
      {/if}
    </header>

    <!-- The diff is a focusable scroll area that also offers keyboard shortcuts for staging. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      bind:this={body}
      class="body"
      tabindex="0"
      role="region"
      aria-label="Changes in {item.entry
        .path}. Arrow keys move between changed lines, Space selects, Enter {staged
        ? 'unstages'
        : 'stages'}."
      onkeydown={onKeydown}
    >
      {#if item.conflicted}
        <p class="hint">
          This file has conflicts. Resolve them in your editor, then stage the file to mark it as
          resolved.
        </p>
      {:else if changes.diffError}
        <p class="hint error" role="alert">{changes.diffError}</p>
      {:else if !diff}
        <p class="hint">Loading…</p>
      {:else if diff.binary}
        <p class="hint">Binary file. No text diff to show. Stage or discard the whole file.</p>
      {:else if diff.hunks.length === 0}
        <p class="hint">No content changes (for example, only the file mode changed).</p>
      {:else}
        {#if partsDisabledReason}
          <p class="note">{partsDisabledReason}</p>
        {/if}
        <div class="code">
          {#each diff.hunks as hunk, h (h)}
            <div class="hunk">
              <div class="hunk-header">
                <span class="hunk-title">{hunkHeader(hunk)} {hunk.section}</span>
                {#if !partsDisabledReason}
                  <span class="hunk-actions">
                    {#if canDiscard}
                      <button
                        class="danger"
                        disabled={changes.busy}
                        onclick={() => changes.applyHunk(h, 'discard')}
                      >
                        Discard hunk
                      </button>
                    {/if}
                    <button
                      disabled={changes.busy}
                      onclick={() => changes.applyHunk(h, primaryAction())}
                    >
                      {staged ? 'Unstage hunk' : 'Stage hunk'}
                    </button>
                  </span>
                {/if}
              </div>
              {#each hunk.lines as line, i (i)}
                {@const selected = changes.selectedLines.has(lineKey(h, i))}
                {@const cursor = changes.cursor?.hunk === h && changes.cursor?.line === i}
                <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                <div
                  class="row {line.kind}"
                  class:selectable={line.kind !== 'context' && !partsDisabledReason}
                  class:selected
                  data-cursor={cursor}
                  onclick={(e) => onLineClick(e, h, i, line.kind)}
                >
                  <span class="mark" aria-hidden="true">{selected ? '●' : ''}</span>
                  <span class="no">{line.oldLine ?? ''}</span>
                  <span class="no">{line.newLine ?? ''}</span>
                  <span class="text">
                    <span class="sign">{sign(line)}</span><HighlightedText
                      text={line.text}
                      tokens={tokens?.[h][i]}
                    />{#if line.noNewline}<span class="eof" title="No newline at end of file">
                        ⏎̸
                      </span>{/if}
                  </span>
                </div>
              {/each}
            </div>
          {/each}
          {#if diff.truncated}
            <p class="hint">The diff is cut here. It has more lines than Canopy shows.</p>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .staging-diff {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-1) var(--space-3);
    min-height: 30px;
    border-bottom: 1px solid var(--color-border);
    font-size: var(--font-size-sm);
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono);
  }

  .side,
  .muted {
    color: var(--color-text-muted);
  }

  .selection {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }

  button {
    padding: 0 var(--space-2);
    font: inherit;
    font-size: var(--font-size-sm);
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 4px;
    cursor: pointer;
  }

  button.danger {
    color: var(--color-danger);
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .body:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: -2px;
  }

  .code {
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    line-height: 1.5;
    min-width: max-content;
  }

  .hunk-header {
    position: sticky;
    top: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 2px var(--space-3);
    color: var(--color-text-muted);
    background: var(--color-surface);
    border-top: 1px solid var(--color-border);
    border-bottom: 1px solid var(--color-border);
  }

  .hunk-title {
    flex: 1;
  }

  .hunk-actions {
    display: flex;
    gap: var(--space-1);
    font-family: var(--font-sans);
  }

  .row {
    display: grid;
    grid-template-columns: 1.4em 4em 4em 1fr;
  }

  .row.added {
    background: var(--color-diff-added);
  }

  .row.removed {
    background: var(--color-diff-removed);
  }

  .row.selectable {
    cursor: pointer;
  }

  .row.selected {
    box-shadow: inset 3px 0 0 var(--color-accent);
    filter: saturate(1.8);
  }

  .row[data-cursor='true'] {
    outline: 1px dashed var(--color-focus);
    outline-offset: -1px;
  }

  .mark {
    color: var(--color-accent);
    text-align: center;
  }

  .no {
    padding-right: var(--space-2);
    text-align: right;
    color: var(--color-text-muted);
    user-select: none;
  }

  .text {
    white-space: pre;
    padding-right: var(--space-3);
  }

  .sign {
    display: inline-block;
    width: 1.2em;
    color: var(--color-text-muted);
    user-select: none;
  }

  .eof {
    margin-left: var(--space-1);
    color: var(--color-text-muted);
  }

  .hint,
  .note {
    margin: var(--space-3);
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .note {
    margin: var(--space-2) var(--space-3);
  }

  .error {
    color: var(--color-danger);
  }
</style>
