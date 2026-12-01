<script lang="ts">
  import { openModal } from '../focus'
  import { prompt } from '../stores/prompt.svelte'

  let dialog: HTMLDialogElement | undefined = $state()
  let input: HTMLInputElement | undefined = $state()
  let value = $state('')
  let option = $state(false)

  $effect(() => {
    if (!dialog) return
    if (prompt.pending && !dialog.open) {
      value = prompt.pending.value
      option = prompt.pending.option?.checked ?? false
      openModal(dialog)
      input?.focus()
      input?.select()
    } else if (!prompt.pending && dialog.open) {
      dialog.close()
    }
  })

  function onSubmit(event: SubmitEvent) {
    event.preventDefault()
    void prompt.submit(value, option)
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="prompt-title"
  oncancel={(e) => {
    e.preventDefault()
    prompt.cancel()
  }}
>
  {#if prompt.pending}
    {@const p = prompt.pending}
    <form onsubmit={onSubmit}>
      <h2 id="prompt-title">{p.title}</h2>
      {#if p.message}<p>{p.message}</p>{/if}
      <label class="field">
        <span>{p.label}</span>
        <input
          bind:this={input}
          bind:value
          spellcheck="false"
          autocomplete="off"
          aria-invalid={prompt.error !== null}
          aria-describedby={prompt.error ? 'prompt-error' : undefined}
        />
      </label>
      {#if prompt.error}
        <p id="prompt-error" class="error" role="alert">{prompt.error}</p>
      {/if}
      {#if p.option}
        <label class="option">
          <input type="checkbox" bind:checked={option} />
          {p.option.label}
        </label>
      {/if}
      <div class="buttons">
        <button type="button" disabled={prompt.running} onclick={() => prompt.cancel()}>
          Cancel
        </button>
        <button
          class="primary"
          type="submit"
          disabled={prompt.running || (!p.allowEmpty && value.trim() === '')}
        >
          {p.confirmLabel}
        </button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  dialog {
    width: min(440px, 90vw);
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

  p {
    margin: 0 0 var(--space-3);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin-bottom: var(--space-3);
    font-size: var(--font-size-sm);
  }

  input:not([type]) {
    padding: var(--space-1) var(--space-2);
    font: inherit;
    font-family: var(--font-mono);
    color: inherit;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
  }

  input[aria-invalid='true'] {
    border-color: var(--color-danger);
  }

  .error {
    color: var(--color-danger);
    font-size: var(--font-size-sm);
    white-space: pre-wrap;
  }

  .option {
    display: flex;
    gap: var(--space-2);
    align-items: center;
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

  .primary {
    color: var(--color-on-accent);
    background: var(--color-accent);
    border-color: var(--color-accent);
  }

  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
</style>
