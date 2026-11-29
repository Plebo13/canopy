<script lang="ts">
  import { gitInfo } from '../stores/git.svelte'
</script>

<footer class="status-bar" aria-live="polite">
  {#if gitInfo.error}
    <span class="error">Git not available: {gitInfo.error}</span>
  {:else if gitInfo.info}
    <span class:error={!gitInfo.info.supported}>{gitInfo.info.versionText}</span>
  {:else}
    <span>Detecting Git…</span>
  {/if}
</footer>

<style>
  .status-bar {
    grid-area: status;
    padding: 0 var(--space-3);
    display: flex;
    align-items: center;
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
    background: var(--color-surface);
    border-top: 1px solid var(--color-border);
  }

  .error {
    color: var(--color-danger);
  }
</style>
