<script lang="ts">
  import { openModal } from '../focus'
  import { formatBinding, GROUPS, SHORTCUTS } from '../shortcuts'
  import { HELP_DIALOG_ID, isMac, shortcutHelp } from '../stores/shortcuts.svelte'

  let dialog: HTMLDialogElement | undefined = $state()

  const groups = GROUPS.map((title) => ({
    title,
    shortcuts: SHORTCUTS.filter((s) => s.group === title),
  })).filter((g) => g.shortcuts.length > 0)

  // The store opens and closes the dialog. Escape and the Close button both
  // end in `onclose`, which puts the store back in sync.
  $effect(() => {
    if (!dialog) return
    if (shortcutHelp.open && !dialog.open) openModal(dialog)
    else if (!shortcutHelp.open && dialog.open) dialog.close()
  })
</script>

<dialog
  bind:this={dialog}
  id={HELP_DIALOG_ID}
  aria-labelledby="shortcut-help-title"
  onclose={() => (shortcutHelp.open = false)}
>
  <header>
    <h2 id="shortcut-help-title">Keyboard shortcuts</h2>
    <button onclick={() => (shortcutHelp.open = false)}>Close</button>
  </header>
  <div class="body">
    {#each groups as group (group.title)}
      <h3>{group.title}</h3>
      <dl>
        {#each group.shortcuts as shortcut (shortcut.id)}
          <dt>{shortcut.label}</dt>
          <dd>
            {#each shortcut.keys as binding, i (i)}
              {#if i > 0}<span class="or">or</span>{/if}
              <span class="combo">
                {#each formatBinding(binding, isMac) as key, j (j)}<kbd>{key}</kbd>{/each}
              </span>
            {/each}
          </dd>
        {/each}
      </dl>
    {/each}
    <p class="muted">
      Fetch, pull, push, stage and unstage do not run while you type in a text field. No shortcut
      runs while a dialog or a menu is open. When only this help is open, its own keys close it. In
      lists, the arrow keys move and Enter acts. Escape closes a dialog or a menu.
    </p>
  </div>
</dialog>

<style>
  dialog {
    width: min(560px, 90vw);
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
    margin: var(--space-3) 0 var(--space-1);
    font-size: var(--font-size-md);
  }

  dl {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: var(--space-1) var(--space-3);
    margin: 0;
    font-size: var(--font-size-sm);
  }

  dt,
  dd {
    margin: 0;
  }

  dd {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    justify-content: flex-end;
  }

  .combo {
    display: inline-flex;
    gap: 2px;
  }

  kbd {
    min-width: 1.6em;
    padding: 0 var(--space-1);
    font-size: var(--font-size-sm);
    text-align: center;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 4px;
  }

  .or,
  .muted {
    color: var(--color-text-muted);
  }

  .muted {
    margin: var(--space-3) 0 0;
    font-size: var(--font-size-sm);
  }
</style>
