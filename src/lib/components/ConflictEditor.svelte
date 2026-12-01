<script lang="ts">
  import { parseConflicts, type Choice, type Segment } from '../conflicts'
  import type { Resolution } from '../stores/resolution.svelte'

  let { resolution }: { resolution: Resolution } = $props()

  /** Unchanged text longer than this is folded to its first and last lines. */
  const FOLD_AFTER = 12
  const CONTEXT = 3

  const file = $derived(resolution.file)
  /** The name of the incoming side, from the markers Git wrote. */
  const theirsName = $derived.by(() => {
    const first = parseConflicts(file?.working ?? '').find((s) => s.kind === 'conflict')
    return (first?.kind === 'conflict' && first.theirsLabel) || 'incoming'
  })
  const labels = $derived({ ours: 'current', theirs: 'incoming' })
  /** Only a whole side can be taken: binary, or one side deleted the file. */
  const sideOnly = $derived(
    !!file && (file.binary || !file.hasOurs || !file.hasTheirs || file.working === null),
  )

  const choices: { choice: Choice; label: string }[] = [
    { choice: 'ours', label: 'Use current' },
    { choice: 'theirs', label: 'Use incoming' },
    { choice: 'oursThenTheirs', label: 'Both, current first' },
    { choice: 'theirsThenOurs', label: 'Both, incoming first' },
  ]

  /** The position of `segment` among the conflicts (not counting text parts). */
  function conflictIndex(segment: Segment): number {
    let n = 0
    for (const s of resolution.segments) {
      if (s === segment) return n
      if (s.kind === 'conflict') n++
    }
    return -1
  }

  function folded(lines: string[]): { head: string[]; hidden: number; tail: string[] } {
    if (lines.length <= FOLD_AFTER) return { head: lines, hidden: 0, tail: [] }
    return {
      head: lines.slice(0, CONTEXT),
      hidden: lines.length - 2 * CONTEXT,
      tail: lines.slice(-CONTEXT),
    }
  }
</script>

<section class="editor" aria-label="Resolve the conflict in {resolution.path.path}">
  <header>
    <div class="title">
      <strong>{resolution.path.path}</strong>
      {#if file && !sideOnly}
        <span class="muted">
          {resolution.remaining === 0
            ? 'All conflicts are resolved. Save and mark the file as resolved.'
            : `${resolution.remaining} ${resolution.remaining === 1 ? 'conflict' : 'conflicts'} left`}
        </span>
      {/if}
    </div>
    {#if file}
      <div class="buttons">
        <button disabled={resolution.busy} onclick={() => resolution.takeSide('ours', labels)}>
          {file.hasOurs ? 'Use current file' : 'Keep deleted (current)'}
        </button>
        <button disabled={resolution.busy} onclick={() => resolution.takeSide('theirs', labels)}>
          {file.hasTheirs ? `Use incoming file (${theirsName})` : 'Delete (incoming)'}
        </button>
        {#if !sideOnly}
          <button
            aria-pressed={resolution.editing}
            onclick={() => (resolution.editing = !resolution.editing)}
          >
            {resolution.editing ? 'Show conflicts' : 'Edit by hand'}
          </button>
          <button
            disabled={!resolution.changed || resolution.busy}
            onclick={() => resolution.revert()}
          >
            Start over
          </button>
          <button disabled={resolution.busy} onclick={() => resolution.save(false)}>Save</button>
          <button class="primary" disabled={resolution.busy} onclick={() => resolution.save(true)}>
            Save and mark resolved
          </button>
        {/if}
      </div>
    {/if}
  </header>

  {#if resolution.error}
    <p class="error" role="alert">{resolution.error}</p>
  {/if}

  {#if !file}
    {#if !resolution.error}<p class="hint">Loading…</p>{/if}
  {:else if sideOnly}
    <div class="hint">
      {#if file.binary}
        <p>
          This file is binary, not UTF-8 text, or very large. Canopy cannot merge it line by line.
        </p>
      {:else if !file.hasOurs}
        <p>The current branch deleted this file. The incoming side changed it.</p>
      {:else if !file.hasTheirs}
        <p>The incoming side deleted this file. The current branch changed it.</p>
      {:else}
        <p>The file is missing in the working tree.</p>
      {/if}
      <p>Choose which side to keep with the buttons above.</p>
    </div>
  {:else if resolution.editing}
    <textarea
      class="text"
      bind:value={resolution.text}
      spellcheck="false"
      aria-label="Text of {resolution.path.path}"></textarea>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (the region scrolls with the keyboard) -->
    <div class="body" tabindex="0" role="region" aria-label="Result">
      {#each resolution.segments as segment, s (s)}
        {#if segment.kind === 'text'}
          {@const f = folded(segment.lines)}
          {#each f.head as line, i (i)}<div class="line">{line}</div>{/each}
          {#if f.hidden > 0}<div class="fold">{f.hidden} unchanged lines</div>{/if}
          {#each f.tail as line, i (i)}<div class="line">{line}</div>{/each}
        {:else}
          {@const index = conflictIndex(segment)}
          <div class="conflict" role="group" aria-label="Conflict {index + 1}">
            <div class="sides" class:three={segment.base !== null}>
              <div class="side ours">
                <div class="side-head">Current ({segment.oursLabel || 'HEAD'})</div>
                {#each segment.ours as line, i (i)}<div class="line">{line}</div>{/each}
                {#if segment.ours.length === 0}<div class="line muted">(no lines)</div>{/if}
              </div>
              {#if segment.base !== null}
                <div class="side base">
                  <div class="side-head">Base ({segment.baseLabel || 'common ancestor'})</div>
                  {#each segment.base as line, i (i)}<div class="line">{line}</div>{/each}
                </div>
              {/if}
              <div class="side theirs">
                <div class="side-head">Incoming ({segment.theirsLabel || 'theirs'})</div>
                {#each segment.theirs as line, i (i)}<div class="line">{line}</div>{/each}
                {#if segment.theirs.length === 0}<div class="line muted">(no lines)</div>{/if}
              </div>
            </div>
            <div class="choices">
              {#each choices as c (c.choice)}
                <button onclick={() => resolution.choose(index, c.choice)}>{c.label}</button>
              {/each}
              {#if segment.base !== null}
                <button onclick={() => resolution.choose(index, 'base')}>Use base</button>
              {/if}
            </div>
          </div>
        {/if}
      {/each}
    </div>
  {/if}

  {#if file && !file.binary}
    <details class="versions">
      <summary>Full versions: base, current and incoming</summary>
      <div class="three">
        {#each [['Base', file.base], ['Current', file.ours], ['Incoming', file.theirs]] as [name, text] (name)}
          <div class="version">
            <div class="side-head">{name}</div>
            <pre>{text ?? '(file does not exist on this side)'}</pre>
          </div>
        {/each}
      </div>
    </details>
  {/if}
</section>

<style>
  .editor {
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--color-border);
  }

  .title {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .buttons,
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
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

  button[aria-pressed='true'] {
    background: var(--color-selection);
  }

  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .primary {
    color: var(--color-on-accent);
    background: var(--color-accent);
    border-color: var(--color-accent);
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: var(--space-2) 0;
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
  }

  .line {
    min-height: 1.4em;
    padding: 0 var(--space-3);
    white-space: pre;
  }

  .fold {
    padding: 0 var(--space-3);
    color: var(--color-text-muted);
    font-style: italic;
  }

  .conflict {
    margin: var(--space-2) var(--space-3);
    border: 1px solid var(--color-ref-tag);
    border-radius: 6px;
    overflow: hidden;
  }

  .sides {
    display: grid;
    grid-template-columns: 1fr 1fr;
  }

  .sides.three {
    grid-template-columns: 1fr 1fr 1fr;
  }

  .side {
    min-width: 0;
    overflow-x: auto;
    padding-bottom: var(--space-1);
  }

  .side + .side {
    border-left: 1px solid var(--color-border);
  }

  .side .line {
    padding: 0 var(--space-2);
  }

  .ours {
    background: var(--color-diff-added);
  }

  .theirs {
    background: var(--color-diff-removed);
  }

  .side-head {
    padding: 2px var(--space-2);
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 600;
    color: var(--color-text-muted);
    background: var(--color-surface);
  }

  .choices {
    padding: var(--space-1) var(--space-2);
    border-top: 1px solid var(--color-border);
    background: var(--color-bg);
  }

  .text {
    flex: 1;
    min-height: 0;
    margin: var(--space-2) var(--space-3);
    padding: var(--space-2);
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    color: inherit;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    resize: none;
    white-space: pre;
  }

  .versions {
    max-height: 40%;
    overflow: auto;
    border-top: 1px solid var(--color-border);
    font-size: var(--font-size-sm);
  }

  .versions summary {
    padding: var(--space-1) var(--space-3);
    cursor: pointer;
  }

  .three {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
  }

  .version {
    min-width: 0;
  }

  .version pre {
    margin: 0;
    padding: var(--space-2);
    overflow: auto;
    font-family: var(--font-mono);
    font-size: 11px;
  }

  .hint {
    padding: var(--space-3);
    color: var(--color-text-muted);
  }

  .hint p {
    margin: 0 0 var(--space-2);
  }

  .error {
    margin: var(--space-2) var(--space-3);
    color: var(--color-danger);
    white-space: pre-wrap;
  }

  .muted {
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }
</style>
