<script lang="ts">
  import { onDestroy } from 'svelte'
  import { highlightLines } from '../highlight'
  import { formatTime, shortHash, visibleRange } from '../history'
  import { BlameView, blameRuns } from '../stores/blame.svelte'
  import { FileHistory } from '../stores/fileHistory.svelte'
  import { FileLanguage } from '../stores/language.svelte'
  import CommitList from './CommitList.svelte'
  import DiffView from './DiffView.svelte'
  import HighlightedText from './HighlightedText.svelte'

  let {
    repo,
    path,
    commit,
    tab = $bindable(),
    onjump,
    onclose,
  }: {
    repo: string
    path: string
    /** Blame at this commit; `null` blames the working tree. */
    commit: string | null
    tab: 'history' | 'blame'
    /** Shows a commit in the repository history. */
    onjump: (hash: string) => void
    onclose: () => void
  } = $props()

  const ROW_HEIGHT = 20

  // The view is keyed by path and commit in the parent, so these never change.
  // svelte-ignore state_referenced_locally
  const history = new FileHistory(repo, path)
  // svelte-ignore state_referenced_locally
  const blame = new BlameView(repo, path, commit)
  let historyLoaded = false
  let blameLoaded = false

  $effect(() => {
    if (tab === 'history' && !historyLoaded) {
      historyLoaded = true
      void history.reload()
    } else if (tab === 'blame' && !blameLoaded) {
      blameLoaded = true
      void blame.load()
    }
  })

  onDestroy(() => history.dispose())

  let viewport: HTMLDivElement | undefined = $state()
  let scrollTop = $state(0)
  let height = $state(0)
  const lines = $derived(blame.blame?.lines ?? [])
  const fileLanguage = new FileLanguage()
  $effect(() => {
    void fileLanguage.load(path)
  })
  /** The tokens of every line. The whole file is parsed once, so multi-line comments work. */
  const tokens = $derived(
    fileLanguage.language && lines.length > 0
      ? highlightLines(lines.map((l) => l.text).join('\n'), fileLanguage.language)
      : null,
  )
  const range = $derived(visibleRange(scrollTop, height, ROW_HEIGHT, lines.length))
  /** The first line of each run of one commit gets the gutter text. */
  const runStarts = $derived(new Set(blame.blame ? blameRuns(blame.blame).map((r) => r.start) : []))
  const runIndex = $derived.by(() => {
    // Alternate the background per run, so runs are easy to tell apart.
    const out: number[] = []
    let n = 0
    lines.forEach((_, i) => {
      if (i > 0 && runStarts.has(i)) n++
      out.push(n)
    })
    return out
  })

  const selectedFile = $derived(
    history.selectedCommit
      ? {
          kind: history.selectedCommit.change,
          path: history.selectedCommit.path,
          oldPath: history.selectedCommit.oldPath,
        }
      : null,
  )

  function onKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault()
      onclose()
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Escape closes the view) -->
<section class="file-view" aria-label="File {path}" onkeydown={onKeydown}>
  <header>
    <button class="back" onclick={onclose} title="Back (Escape)">← Back</button>
    <code class="path" title={path}>{path}</code>
    <div class="tabs" role="tablist" aria-label="File view">
      <button role="tab" aria-selected={tab === 'history'} onclick={() => (tab = 'history')}>
        History
      </button>
      <button role="tab" aria-selected={tab === 'blame'} onclick={() => (tab = 'blame')}>
        Blame{commit ? ` at ${shortHash(commit)}` : ''}
      </button>
    </div>
  </header>

  {#if tab === 'history'}
    {#if history.error}<p class="error" role="alert">{history.error}</p>{/if}
    <div class="split">
      <div class="list"><CommitList {history} label="History of {path}" /></div>
      <div class="diff">
        <DiffView file={selectedFile} diff={history.diff} error={history.diffError} />
      </div>
    </div>
    {#if history.selectedCommit}
      <div class="footer">
        <button onclick={() => history.selectedCommit && onjump(history.selectedCommit.hash)}>
          Show {shortHash(history.selectedCommit.hash)} in the history
        </button>
      </div>
    {/if}
  {:else}
    {#if blame.error}<p class="error" role="alert">{blame.error}</p>{/if}
    {#if blame.loading}<p class="hint">Loading blame…</p>{/if}
    {#if blame.blame?.truncated}
      <p class="hint">The file is long. Only the first {lines.length} lines are shown.</p>
    {/if}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (the region scrolls with the keyboard) -->
    <div
      class="blame"
      role="region"
      aria-label="Blame of {path}"
      tabindex="0"
      bind:this={viewport}
      bind:clientHeight={height}
      onscroll={() => (scrollTop = viewport?.scrollTop ?? 0)}
    >
      <div class="spacer" style:height="{lines.length * ROW_HEIGHT}px">
        {#each lines.slice(range.start, range.end) as line, i (range.start + i)}
          {@const index = range.start + i}
          {@const c = blame.blame?.commits[line.commit]}
          <div
            class="row"
            class:odd={runIndex[index] % 2 === 1}
            class:first={runStarts.has(index)}
            style:top="{index * ROW_HEIGHT}px"
            style:height="{ROW_HEIGHT}px"
          >
            <span class="gutter">
              {#if c && runStarts.has(index)}
                {#if c.uncommitted}
                  <span class="muted">Not committed yet</span>
                {:else}
                  <button
                    class="hash"
                    title="{c.summary} ({c.authorEmail})"
                    onclick={() => onjump(c.hash)}
                  >
                    {shortHash(c.hash)}
                  </button>
                  <span class="author">{c.authorName}</span>
                  <span class="date">{formatTime(c.authorTime)}</span>
                {/if}
              {/if}
            </span>
            <span class="no">{line.line}</span>
            <span class="text"><HighlightedText text={line.text} tokens={tokens?.[index]} /></span>
          </div>
        {/each}
      </div>
    </div>
  {/if}
</section>

<style>
  .file-view {
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3);
    border-bottom: 1px solid var(--color-border);
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  button {
    padding: 1px var(--space-2);
    font: inherit;
    font-size: var(--font-size-sm);
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  .tabs {
    display: flex;
    gap: 2px;
  }

  .tabs button[aria-selected='true'] {
    background: var(--color-selection);
  }

  .split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-rows: 2fr 3fr;
  }

  .list,
  .diff {
    min-height: 0;
  }

  .diff {
    border-top: 1px solid var(--color-border);
  }

  .footer {
    padding: var(--space-1) var(--space-3);
    border-top: 1px solid var(--color-border);
  }

  .blame {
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

  .row.odd {
    background: var(--color-surface);
  }

  .row.first {
    border-top: 1px solid var(--color-border);
  }

  .gutter {
    flex: 0 0 300px;
    display: flex;
    gap: var(--space-2);
    padding: 0 var(--space-2);
    overflow: hidden;
    font-family: var(--font-sans);
    color: var(--color-text-muted);
  }

  .gutter .hash {
    padding: 0 4px;
    font-family: var(--font-mono);
    font-size: 11px;
  }

  .author {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .no {
    flex: 0 0 48px;
    padding-right: var(--space-2);
    text-align: right;
    color: var(--color-text-muted);
  }

  .text {
    padding-right: var(--space-3);
  }

  .hint {
    padding: 0 var(--space-3);
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .error {
    padding: 0 var(--space-3);
    color: var(--color-danger);
  }

  .muted {
    color: var(--color-text-muted);
  }
</style>
