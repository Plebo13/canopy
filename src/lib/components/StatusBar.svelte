<script lang="ts">
  import { commandLog } from '../stores/commandLog.svelte'
  import { gitInfo } from '../stores/git.svelte'
  import { settings, settingsDialog, THEMES, type Theme } from '../stores/settings.svelte'
  import { shortcutHelp, shortcutLabel } from '../stores/shortcuts.svelte'

  const themeLabels: Record<Theme, string> = { light: 'Light', dark: 'Dark', system: 'System' }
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
    aria-pressed={settings.syntaxHighlighting}
    title="Colour the code in diffs, blame and the merge editor"
    onclick={() => (settings.syntaxHighlighting = !settings.syntaxHighlighting)}
  >
    Syntax highlighting
  </button>
  <button
    class="toggle"
    title="Set the terminal and the editor for Open in"
    aria-haspopup="dialog"
    onclick={(event) => settingsDialog.show(event.currentTarget)}
  >
    Settings
  </button>
  <button
    class="toggle"
    aria-pressed={commandLog.open}
    title="Show or hide the command log ({shortcutLabel('command-log')})"
    onclick={() => (commandLog.open = !commandLog.open)}
  >
    Command log
  </button>
  <button
    class="toggle"
    title="Show the keyboard shortcuts ({shortcutLabel('help')})"
    onclick={() => (shortcutHelp.open = true)}
  >
    Shortcuts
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
