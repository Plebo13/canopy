<script lang="ts">
  import { commandLog } from '../stores/commandLog.svelte'
  import { gitInfo } from '../stores/git.svelte'
  import { settings, THEMES, type Theme } from '../stores/settings.svelte'

  const themeLabels: Record<Theme, string> = { light: 'Light', dark: 'Dark', system: 'System' }

  const shortcut = navigator.userAgent.includes('Mac') ? '⇧⌘L' : 'Ctrl+Shift+L'
</script>

<footer class="status-bar" aria-live="polite">
  {#if gitInfo.error}
    <span class="error">Git not available: {gitInfo.error}</span>
  {:else if gitInfo.info}
    <span class:error={!gitInfo.info.supported}>{gitInfo.info.versionText}</span>
  {:else}
    <span>Detecting Git…</span>
  {/if}
  <div class="theme" role="group" aria-label="Theme">
    {#each THEMES as theme (theme)}
      <button
        class="toggle"
        aria-pressed={settings.theme === theme}
        onclick={() => (settings.theme = theme)}
      >
        {themeLabels[theme]}
      </button>
    {/each}
  </div>
  <button
    class="toggle"
    aria-pressed={commandLog.open}
    title="Show or hide the command log ({shortcut})"
    onclick={() => (commandLog.open = !commandLog.open)}
  >
    Command log
  </button>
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

  .theme {
    display: flex;
    margin-left: auto;
    margin-right: var(--space-2);
  }

  .toggle {
    padding: 0 var(--space-2);
    font: inherit;
    color: inherit;
    background: none;
    border: 1px solid transparent;
    border-radius: 4px;
    cursor: pointer;
  }

  .toggle:hover,
  .toggle[aria-pressed='true'] {
    border-color: var(--color-border);
    color: var(--color-text);
  }

  .error {
    color: var(--color-danger);
  }
</style>
