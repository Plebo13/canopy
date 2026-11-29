<script lang="ts">
  import type { RepoActions } from '../stores/repoActions.svelte'

  let { actions }: { actions: RepoActions } = $props()
</script>

{#if actions.running}
  <div class="bar" role="status" aria-live="polite">
    <span class="spinner" aria-hidden="true"></span>
    <span class="label">{actions.running.label}…</span>
    {#if actions.running.line}<span class="line">{actions.running.line}</span>{/if}
    <button onclick={() => actions.cancel()}>Cancel</button>
  </div>
  {#if actions.stalled}
    <div class="bar warn" role="alert">
      <span class="label">
        Git is waiting for input that Canopy cannot show, for example a prompt in a terminal.
      </span>
      <button onclick={() => actions.cancel()}>Cancel</button>
      <button onclick={() => actions.keepWaiting()}>Keep waiting</button>
    </div>
  {/if}
{:else if actions.error}
  <div class="bar error" role="alert">
    <div class="body">
      <strong>{actions.error.title}</strong>
      {#if actions.error.hint}<p>{actions.error.hint}</p>{/if}
      <pre>{actions.error.message}</pre>
    </div>
    <button aria-label="Dismiss" onclick={() => actions.dismiss()}>×</button>
  </div>
{:else if actions.notice}
  <div class="bar" role="status">
    <span class="label">{actions.notice}</span>
    <button aria-label="Dismiss" onclick={() => actions.dismiss()}>×</button>
  </div>
{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3);
    font-size: var(--font-size-sm);
    background: var(--color-surface);
    border-bottom: 1px solid var(--color-border);
  }

  .warn {
    border-left: 3px solid var(--color-ref-tag);
  }

  .error {
    align-items: flex-start;
    border-left: 3px solid var(--color-danger);
  }

  .error strong {
    color: var(--color-danger);
  }

  .body {
    flex: 1;
    min-width: 0;
  }

  .body p {
    margin: var(--space-1) 0;
  }

  pre {
    margin: var(--space-1) 0 0;
    max-height: 140px;
    overflow: auto;
    white-space: pre-wrap;
    font-family: var(--font-mono);
    font-size: 11px;
  }

  .label {
    flex-shrink: 0;
  }

  .warn .label {
    flex: 1;
  }

  .line {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono);
    color: var(--color-text-muted);
  }

  button {
    padding: 1px var(--space-2);
    font: inherit;
    color: inherit;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  .spinner {
    width: 10px;
    height: 10px;
    border: 2px solid var(--color-border);
    border-top-color: var(--color-accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation: none;
    }
  }
</style>
