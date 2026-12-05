<script lang="ts">
  import type { FileBlob, TreeEntry } from '../api/history'
  import { highlightLines } from '../highlight'
  import { visibleRange } from '../history'
  import { FileLanguage } from '../stores/language.svelte'
  import { contentLines, formatSize } from '../treeAt'
  import HighlightedText from './HighlightedText.svelte'
  import Icon from './Icon.svelte'

  let {
    path,
    entry,
    blob,
    loading,
    error,
    vanished = null,
    onhistory,
    onblame,
    onretry,
  }: {
    /** The selected file, or `null` for none. */
    path: string | null
    entry: TreeEntry | null
    blob: FileBlob | null
    loading: boolean
    /** The full message of a failed load. */
    error: string | null
    /** The path of a file that the shown commit does not have. */
    vanished?: string | null
    /** Opens the history of the file. */
    onhistory?: (path: string) => void
    /** Opens the blame of the file at the shown commit. */
    onblame?: (path: string) => void
    onretry?: () => void
  } = $props()

  /** Row height in pixels. It matches `.row` below; the virtual list needs the number. */
  const ROW_HEIGHT = 20

  let viewport: HTMLDivElement | undefined = $state()
  let scrollTop = $state(0)
  let height = $state(0)
  /** The result of the last "Copy path". A screen reader hears it from the live region. */
  let copyResult = $state<'copied' | 'failed' | null>(null)
  const copyFailed = $derived(copyResult === 'failed')

  const lines = $derived(blob?.text != null ? contentLines(blob.text) : [])
  const fileLanguage = new FileLanguage()
  $effect(() => {
    void fileLanguage.load(path)
  })
  /** The tokens of every line. The whole file is parsed once, so multi-line comments work. */
  const tokens = $derived(
    fileLanguage.language && lines.length > 0
      ? highlightLines(lines.join('\n'), fileLanguage.language)
      : null,
  )
  const range = $derived(visibleRange(scrollTop, height, ROW_HEIGHT, lines.length))
  /** The width of the line numbers, in digits. */
  const digits = $derived(String(Math.max(1, lines.length)).length)

  // A new file starts at the top.
  $effect(() => {
    void path
    void blob
    if (viewport) viewport.scrollTop = 0
    scrollTop = 0
  })

  // Another file: the result of the last copy is not true for it.
  $effect(() => {
    void path
    copyResult = null
  })

  async function copyPath() {
    if (!path) return
    const copying = path
    // Empty the live region first, so the same text is read again on a second click. The
    // write starts at once: the browser wants it in the click.
    copyResult = null
    let result: 'copied' | 'failed' = 'copied'
    try {
      await navigator.clipboard.writeText(copying)
    } catch {
      // The clipboard can be unavailable. The path stays visible and can be selected.
      result = 'failed'
    }
    if (copying === path) copyResult = result
  }

  const sizeText = $derived(
    blob ? formatSize(blob.size) : entry?.size != null ? formatSize(entry.size) : null,
  )
</script>

<section class="blob" aria-label="File content">
  {#if !path}
    <p class="hint" role={vanished ? 'status' : undefined}>
      {#if vanished}
        <code>{vanished}</code> does not exist in this commit. Select a file.
      {:else}
        Select a file to see its content.
      {/if}
    </p>
  {:else}
    <header>
      <span class="path selectable" title={path}>{path}</span>
      {#if sizeText}<span class="size muted">{sizeText}</span>{/if}
      <span class="visually-hidden" role="status">
        {copyResult === 'copied'
          ? 'The path was copied.'
          : copyResult === 'failed'
            ? 'The path was not copied. The clipboard is not available.'
            : ''}
      </span>
      <button
        type="button"
        class="icon-button"
        aria-label="Copy the path {path}"
        title={copyFailed ? 'The clipboard is not available' : 'Copy path'}
        onclick={copyPath}
      >
        <Icon name={copyFailed ? 'circle-alert' : 'copy'} size={14} />
      </button>
      {#if onhistory}
        <button
          type="button"
          class="icon-button"
          aria-label="Show the history of {path}"
          title="History"
          onclick={() => onhistory(path)}
        >
          <Icon name="history" size={14} />
        </button>
      {/if}
      {#if onblame && entry?.kind !== 'submodule'}
        <button
          type="button"
          class="icon-button"
          aria-label="Show the blame of {path} at this commit"
          title="Blame at this commit"
          onclick={() => onblame(path)}
        >
          <Icon name="user-search" size={14} />
        </button>
      {/if}
    </header>

    {#if error}
      <div class="hint error" role="alert">
        <p>{error}</p>
        {#if onretry}<button type="button" onclick={onretry}>Retry</button>{/if}
      </div>
    {:else if entry?.kind === 'submodule'}
      <p class="hint">This is a submodule. Its files are in another repository.</p>
    {:else if loading || !blob}
      <p class="hint">Loading…</p>
    {:else if blob.truncated}
      <p class="hint">The file is too large to show ({formatSize(blob.size)}).</p>
    {:else if blob.text === null}
      <p class="hint">
        {blob.binary ? 'Binary file' : 'The file is not valid UTF-8 text'} ({formatSize(
          blob.size,
        )}). No text to show.
      </p>
    {:else if lines.length === 0}
      <p class="hint">The file is empty.</p>
    {:else}
      {#if entry?.kind === 'link'}
        <p class="note muted">Symbolic link. The text below is the target path.</p>
      {/if}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (the region scrolls with the keyboard) -->
      <div
        class="code"
        role="region"
        aria-label="Content of {path}"
        tabindex="0"
        bind:this={viewport}
        bind:clientHeight={height}
        onscroll={() => (scrollTop = viewport?.scrollTop ?? 0)}
      >
        <div class="spacer" style:height="{lines.length * ROW_HEIGHT}px">
          {#each lines.slice(range.start, range.end) as line, i (range.start + i)}
            {@const index = range.start + i}
            <div class="row" style:top="{index * ROW_HEIGHT}px" style:height="{ROW_HEIGHT}px">
              <span class="no" style:width="{digits + 1}ch" aria-hidden="true">{index + 1}</span>
              <span class="text selectable">
                <HighlightedText text={line.replace(/\r$/, '')} tokens={tokens?.[index]} />
              </span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  {/if}
</section>

<style>
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .blob {
    height: 100%;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  header {
    flex: none;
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
  }

  .size {
    flex: none;
  }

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

  .icon-button:focus-visible,
  .code:focus-visible,
  .error button:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 1px;
  }

  .code {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: auto;
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
  }

  .spacer {
    position: relative;
    min-width: 100%;
  }

  .row {
    position: absolute;
    left: 0;
    right: 0;
    display: flex;
    align-items: center;
    white-space: pre;
  }

  .no {
    flex: none;
    padding-right: var(--space-2);
    text-align: right;
    color: var(--color-text-muted);
    user-select: none;
  }

  .text {
    padding-right: var(--space-3);
  }

  .hint {
    margin: 0;
    padding: var(--space-3);
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .hint.error {
    color: var(--color-danger);
  }

  .hint.error p {
    margin: 0 0 var(--space-2);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .error button {
    padding: 1px var(--space-2);
    font: inherit;
    color: var(--color-text);
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  .note {
    flex: none;
    margin: 0;
    padding: var(--space-1) var(--space-3);
    font-size: var(--font-size-sm);
  }

  .selectable {
    user-select: text;
  }

  .muted {
    color: var(--color-text-muted);
  }
</style>
