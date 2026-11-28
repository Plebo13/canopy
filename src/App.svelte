<script lang="ts">
  import { onMount } from 'svelte'
  import StatusBar from './lib/components/StatusBar.svelte'
  import { loadGitInfo } from './lib/stores/git.svelte'

  onMount(loadGitInfo)
</script>

<div class="shell">
  <nav class="sidebar" aria-label="Repositories">
    <h2>Repositories</h2>
    <p class="muted">No repositories yet.</p>
  </nav>

  <main class="content">
    <h1>Canopy</h1>
    <p class="muted">Open or clone a repository to get started.</p>
  </main>

  <StatusBar />
</div>

<style>
  .shell {
    height: 100vh;
    display: grid;
    grid-template-columns: 240px 1fr;
    grid-template-rows: 1fr 24px;
    grid-template-areas:
      'sidebar content'
      'status status';
  }

  .sidebar {
    grid-area: sidebar;
    padding: var(--space-3);
    background: var(--color-surface);
    border-right: 1px solid var(--color-border);
    overflow: auto;
  }

  .sidebar h2 {
    margin: 0 0 var(--space-2);
    font-size: var(--font-size-sm);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--color-text-muted);
  }

  .content {
    grid-area: content;
    padding: var(--space-4);
    overflow: auto;
  }

  .muted {
    color: var(--color-text-muted);
  }
</style>
