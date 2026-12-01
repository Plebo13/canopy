<script lang="ts">
  import { openModal } from '../focus'
  import { confirm } from '../stores/confirm.svelte'

  let dialog: HTMLDialogElement | undefined = $state()
  let cancelButton: HTMLButtonElement | undefined = $state()
  let acknowledged = $state(false)

  // Open and close the native dialog with the store. Cancel gets the focus,
  // so Enter never confirms a destructive action by accident.
  $effect(() => {
    if (!dialog) return
    if (confirm.pending && !dialog.open) {
      acknowledged = false
      openModal(dialog)
      cancelButton?.focus()
    } else if (!confirm.pending && dialog.open) {
      dialog.close()
    }
  })
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="confirm-title"
  aria-describedby="confirm-message"
  oncancel={(e) => {
    e.preventDefault()
    confirm.answer(false)
  }}
>
  {#if confirm.pending}
    {@const p = confirm.pending}
    <h2 id="confirm-title">{p.title}</h2>
    <p id="confirm-message">{p.message}</p>
    {#if p.items && p.items.length > 0}
      <ul class="items">
        {#each p.items.slice(0, 50) as item (item)}
          <li><code>{item}</code></li>
        {/each}
        {#if p.items.length > 50}
          <li class="muted">and {p.items.length - 50} more</li>
        {/if}
      </ul>
    {/if}
    {#if p.acknowledge}
      <label class="ack">
        <input type="checkbox" bind:checked={acknowledged} />
        {p.acknowledge}
      </label>
    {/if}
    <div class="buttons">
      <button bind:this={cancelButton} onclick={() => confirm.answer(false)}>Cancel</button>
      <button
        class="danger"
        disabled={!!p.acknowledge && !acknowledged}
        onclick={() => confirm.answer(true)}
      >
        {p.confirmLabel}
      </button>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(480px, 90vw);
    padding: var(--space-4);
    color: var(--color-text);
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 25%);
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 30%);
  }

  h2 {
    margin: 0 0 var(--space-2);
    font-size: 15px;
  }

  .items {
    max-height: 200px;
    overflow: auto;
    margin: 0 0 var(--space-3);
    padding-left: var(--space-4);
    font-size: var(--font-size-sm);
  }

  .ack {
    display: flex;
    gap: var(--space-2);
    align-items: flex-start;
    margin-bottom: var(--space-3);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }

  button {
    padding: var(--space-1) var(--space-3);
    font: inherit;
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  .danger {
    color: var(--color-on-danger);
    background: var(--color-danger);
    border-color: var(--color-danger);
  }

  .danger:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .muted {
    color: var(--color-text-muted);
  }
</style>
