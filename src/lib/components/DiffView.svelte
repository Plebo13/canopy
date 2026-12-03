<script lang="ts">
  import type { DiffLine, FileDiff } from '../api/diff'
  import type { FileChange } from '../api/history'
  import { hunkHeader, toSplitRows } from '../diff'
  import { highlightDiff } from '../highlight'
  import { FileLanguage } from '../stores/language.svelte'
  import { settings } from '../stores/settings.svelte'
  import HighlightedText from './HighlightedText.svelte'
  import Icon from './Icon.svelte'

  let {
    file,
    diff,
    error,
    onhistory,
    onblame,
  }: {
    file: FileChange | null
    diff: FileDiff | null
    error: string | null
    /** Opens the history of the file, if set. */
    onhistory?: (path: string) => void
    /** Opens the blame of the file, if set. */
    onblame?: (path: string) => void
  } = $props()

  const fileLanguage = new FileLanguage()
  $effect(() => {
    void fileLanguage.load(file?.path ?? null)
  })
  const tokens = $derived(
    diff && !diff.binary ? highlightDiff(diff.hunks, fileLanguage.language) : null,
  )

  const sign = (line: DiffLine) =>
    line.kind === 'added' ? '+' : line.kind === 'removed' ? '-' : ' '
</script>

<section class="diff-view" aria-label="File diff">
  {#if !file}
    <p class="hint">Select a file to see its changes.</p>
  {:else}
    <header>
      <span class="path" title={file.path}>
        {#if file.oldPath}<span class="muted">{file.oldPath} → </span>{/if}{file.path}
      </span>
      {#if onhistory}
        <button
          type="button"
          class="icon-button"
          aria-label="Show the history of {file.path}"
          title="History"
          onclick={() => onhistory(file.path)}
        >
          <Icon name="history" size={14} />
        </button>
      {/if}
      {#if onblame && file.kind !== 'deleted'}
        <button
          type="button"
          class="icon-button"
          aria-label="Show the blame of {file.path}"
          title="Blame"
          onclick={() => onblame(file.path)}
        >
          <Icon name="user-search" size={14} />
        </button>
      {/if}
      <div class="mode" role="group" aria-label="Diff layout">
        <button
          type="button"
          class="icon-button"
          aria-label="Inline"
          title="Inline"
          aria-pressed={settings.diffMode === 'inline'}
          onclick={() => (settings.diffMode = 'inline')}
        >
          <Icon name="rows-2" size={14} />
        </button>
        <button
          type="button"
          class="icon-button"
          aria-label="Side by side"
          title="Side by side"
          aria-pressed={settings.diffMode === 'split'}
          onclick={() => (settings.diffMode = 'split')}
        >
          <Icon name="columns-2" size={14} />
        </button>
      </div>
    </header>

    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="body" tabindex="0" role="region" aria-label="Changes in {file.path}">
      {#if error}
        <p class="hint error" role="alert">{error}</p>
      {:else if !diff}
        <p class="hint">Loading…</p>
      {:else if diff.binary}
        <p class="hint">Binary file. No text diff to show.</p>
      {:else if diff.hunks.length === 0}
        <p class="hint">No content changes (for example, only the file mode changed).</p>
      {:else}
        <div class="code {settings.diffMode}">
          {#each diff.hunks as hunk, h (h)}
            <div class="hunk">
              <div class="hunk-header">{hunkHeader(hunk)} {hunk.section}</div>
              {#if settings.diffMode === 'inline'}
                {#each hunk.lines as line, i (i)}
                  <div class="row {line.kind}">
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
              {:else}
                {#each toSplitRows(hunk) as row, i (i)}
                  <div class="row split-row">
                    {#if row.left}
                      <span class="no {row.left.kind}">{row.left.oldLine}</span>
                      <span class="text {row.left.kind}">
                        <HighlightedText
                          text={row.left.text}
                          tokens={row.leftIndex === null ? null : tokens?.[h][row.leftIndex]}
                        />
                      </span>
                    {:else}
                      <span class="no empty"></span><span class="text empty"></span>
                    {/if}
                    {#if row.right}
                      <span class="no {row.right.kind}">{row.right.newLine}</span>
                      <span class="text {row.right.kind}">
                        <HighlightedText
                          text={row.right.text}
                          tokens={row.rightIndex === null ? null : tokens?.[h][row.rightIndex]}
                        />
                      </span>
                    {:else}
                      <span class="no empty"></span><span class="text empty"></span>
                    {/if}
                  </div>
                {/each}
              {/if}
            </div>
          {/each}
          {#if diff.truncated}
            <p class="hint">The diff is too large. Only the first part is shown.</p>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .icon-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 26px;
    height: 24px;
    padding: 0 var(--space-1);
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  .icon-button:hover {
    background: var(--color-hover);
  }

  .icon-button:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 1px;
  }

  .diff-view {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3);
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

  .mode {
    display: flex;
  }

  .mode .icon-button:first-child {
    border-radius: 6px 0 0 6px;
  }

  .mode .icon-button:last-child {
    border-left: 0;
    border-radius: 0 6px 6px 0;
  }

  .mode .icon-button[aria-pressed='true'] {
    color: var(--color-bg);
    background: var(--color-text-muted);
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    outline-offset: -2px;
  }

  .code {
    min-width: max-content;
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    line-height: 18px;
    tab-size: 4;
  }

  .code.split {
    min-width: 0;
  }

  .hunk {
    content-visibility: auto;
  }

  .hunk-header {
    padding: 2px var(--space-3);
    color: var(--color-text-muted);
    background: var(--color-surface);
    border-block: 1px solid var(--color-border);
    white-space: pre;
  }

  .row {
    display: grid;
    grid-template-columns: 5ch 5ch 1fr;
  }

  .split-row {
    grid-template-columns: 5ch minmax(0, 1fr) 5ch minmax(0, 1fr);
  }

  .no {
    padding-right: var(--space-1);
    text-align: right;
    color: var(--color-text-muted);
    user-select: none;
  }

  .text {
    padding-right: var(--space-3);
    white-space: pre;
  }

  .split .text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .split-row .no:nth-child(3) {
    border-left: 1px solid var(--color-border);
  }

  .sign {
    display: inline-block;
    width: 2ch;
    color: var(--color-text-muted);
    user-select: none;
  }

  .added,
  .row.added .text {
    background: var(--color-diff-added);
  }

  .removed,
  .row.removed .text {
    background: var(--color-diff-removed);
  }

  .row.added .no {
    background: var(--color-diff-added-gutter);
  }

  .row.removed .no {
    background: var(--color-diff-removed-gutter);
  }

  .empty {
    background: var(--color-surface);
  }

  .eof {
    margin-left: var(--space-1);
    color: var(--color-danger);
  }

  .hint {
    padding: var(--space-3);
    color: var(--color-text-muted);
    font-family: var(--font-sans);
  }

  .error {
    color: var(--color-danger);
  }

  .muted {
    color: var(--color-text-muted);
  }
</style>
