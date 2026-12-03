<script lang="ts">
  import type { Resolution } from '../stores/resolution.svelte'
  import Icon from './Icon.svelte'

  let { resolution, onopen }: { resolution: Resolution; onopen: () => void } = $props()

  const file = $derived(resolution.file)
  const labels = $derived(resolution.labels)
</script>

<section class="card" aria-label="Conflict in {resolution.path.path}">
  <header>
    <Icon name="git-merge" />
    <strong class="path">{resolution.path.path}</strong>
  </header>

  {#if resolution.error}
    <pre class="error" role="alert">{resolution.error}</pre>
  {/if}

  {#if !file}
    {#if !resolution.error}<p class="hint">Loading…</p>{/if}
  {:else}
    {#if resolution.sideOnly}
      <div class="hint">
        {#if file.binary}
          <p>
            This file is binary, not UTF-8 text, or larger than 5 MB. Canopy cannot merge it line by
            line.
          </p>
        {:else if !file.hasOurs}
          <p>The current branch deleted this file. The incoming side changed it.</p>
        {:else if !file.hasTheirs}
          <p>The incoming side deleted this file. The current branch changed it.</p>
        {:else}
          <p>The file is missing in the working tree.</p>
        {/if}
        <p>Choose which side to keep.</p>
      </div>
    {:else}
      <p class="hint">
        {resolution.total === 0
          ? 'The file has no conflict markers left.'
          : `${resolution.total} ${resolution.total === 1 ? 'conflict' : 'conflicts'} in this file.`}
        Open the merge editor to choose the lines for the result.
      </p>
    {/if}

    <div class="buttons">
      {#if !resolution.sideOnly}
        <button class="primary" disabled={resolution.busy} onclick={onopen}>
          Open the merge editor
        </button>
      {/if}
      <button disabled={resolution.busy} onclick={() => resolution.takeSide('ours', labels)}>
        {file.hasOurs ? 'Use current file' : 'Keep deleted (current)'}
      </button>
      <button disabled={resolution.busy} onclick={() => resolution.takeSide('theirs', labels)}>
        {file.hasTheirs ? `Use incoming file (${labels.theirs})` : 'Delete (incoming)'}
      </button>
    </div>
  {/if}
</section>

<style>
  .card {
    height: 100%;
    min-height: 0;
    overflow: auto;
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--color-border);
  }

  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    padding: 0 var(--space-3);
  }

  button {
    padding: 2px var(--space-3);
    font: inherit;
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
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

  .hint {
    margin: 0;
    padding: var(--space-3);
    color: var(--color-text-muted);
  }

  .hint p {
    margin: 0 0 var(--space-2);
  }

  .error {
    margin: var(--space-2) var(--space-3);
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    color: var(--color-danger);
    white-space: pre-wrap;
    user-select: text;
  }
</style>
