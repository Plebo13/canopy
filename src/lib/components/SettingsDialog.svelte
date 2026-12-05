<script lang="ts">
  import { openModal } from '../focus'
  import { fileManagerName } from '../openIn'
  import { settings, settingsDialog } from '../stores/settings.svelte'

  let dialog: HTMLDialogElement | undefined = $state()
  let first: HTMLInputElement | undefined = $state()

  const fileManager = fileManagerName()

  // The store opens and closes the dialog. Escape and the Close button both
  // end in `onclose`, which puts the store back in sync.
  $effect(() => {
    if (!dialog) return
    if (settingsDialog.open && !dialog.open) {
      openModal(dialog, settingsDialog.opener)
      first?.focus()
    } else if (!settingsDialog.open && dialog.open) {
      dialog.close()
    }
  })
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="settings-title"
  onclose={() => (settingsDialog.open = false)}
>
  <header>
    <h2 id="settings-title">Settings</h2>
    <button type="button" onclick={() => (settingsDialog.open = false)}>Close</button>
  </header>
  <div class="body">
    <h3>Open in</h3>
    <p class="help">
      The Open in menu and the context menu of a file start these programs. The {fileManager} and the
      default app of your system need no setting. The settings are saved at once.
    </p>

    <label class="field">
      <span>Terminal command</span>
      <input
        bind:this={first}
        bind:value={settings.terminalCommand}
        spellcheck="false"
        autocomplete="off"
        placeholder="System default"
        aria-describedby="terminal-help"
      />
    </label>
    <p id="terminal-help" class="help">
      Leave it empty to use the default terminal of your system. The terminal starts in the folder,
      so Canopy adds no argument. If your terminal needs the folder as an argument, write a dot, for
      example <code>wezterm start --cwd .</code>.
    </p>

    <label class="field">
      <span>Editor command</span>
      <input
        bind:value={settings.editorCommand}
        spellcheck="false"
        autocomplete="off"
        placeholder="For example: code"
        aria-describedby="editor-help"
      />
    </label>
    <p id="editor-help" class="help">
      The program that opens a folder or a file, for example <code>code</code> or
      <code>subl</code>. Canopy adds the path as the last argument. Leave it empty to hide the
      editor entries.
    </p>

    <p class="help">
      Write the program name or its full path, then the arguments. Quotes keep a space in one
      argument. A path that starts with <code>./</code> is not allowed. Canopy starts the program without
      a shell, so variables and pipes do not work.
    </p>
  </div>
</dialog>

<style>
  dialog {
    width: min(520px, 90vw);
    max-height: 85vh;
    padding: 0;
    color: var(--color-text);
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 25%);
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 30%);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--color-border);
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: 15px;
  }

  header button {
    padding: 2px var(--space-2);
    font: inherit;
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  .body {
    overflow: auto;
    padding: var(--space-2) var(--space-3) var(--space-3);
  }

  h3 {
    margin: var(--space-2) 0 var(--space-1);
    font-size: var(--font-size-md);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin-top: var(--space-3);
    font-size: var(--font-size-sm);
  }

  input {
    padding: var(--space-1) var(--space-2);
    font: inherit;
    font-family: var(--font-mono);
    color: var(--color-text);
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
  }

  .help {
    margin: var(--space-1) 0 0;
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  code {
    font-family: var(--font-mono);
  }
</style>
