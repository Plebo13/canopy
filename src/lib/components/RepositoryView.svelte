<script lang="ts">
  import type { RepoEntry } from '../api/repos'
  import { headLabel, shortenPath } from '../repos'
  import { repos } from '../stores/repos.svelte'

  let { entry }: { entry: RepoEntry } = $props()
</script>

<section class="repo" aria-labelledby="repo-title">
  <h1 id="repo-title">{entry.name}</h1>
  <p class="path" title={entry.path}>{shortenPath(entry.path, repos.home)}</p>

  {#if entry.status.kind === 'ok'}
    <p>On <code>{headLabel(entry.status.head)}</code></p>
    <p class="muted">History, changes and diffs will appear here.</p>
  {:else if entry.status.kind === 'missing'}
    <p class="warning">The folder no longer exists. It may have been moved or deleted.</p>
  {:else}
    <p class="warning">{entry.status.message}</p>
  {/if}
</section>

<style>
  .repo {
    padding: var(--space-4);
  }

  h1 {
    margin: 0;
    font-size: 18px;
  }

  .path {
    margin-top: var(--space-1);
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  .muted {
    color: var(--color-text-muted);
  }

  .warning {
    color: var(--color-danger);
  }
</style>
