<script lang="ts">
  import { openModal } from '../focus'
  import { credentials } from '../stores/credentials.svelte'

  let dialog: HTMLDialogElement | undefined = $state()
  let input: HTMLInputElement | undefined = $state()
  let cancelButton: HTMLButtonElement | undefined = $state()
  let value = $state('')
  let shownId: number | null = null

  const current = $derived(credentials.current)
  const folder = $derived(current ? (current.repo.split(/[\\/]/).filter(Boolean).pop() ?? '') : '')

  // Show the dialog for each new prompt. The field starts empty every time.
  $effect(() => {
    if (!dialog) return
    if (current && current.id !== shownId) {
      shownId = current.id
      value = ''
      if (!dialog.open) openModal(dialog)
      // A host-key question gets Cancel as the focused default.
      queueMicrotask(() => (current.kind === 'confirm' ? cancelButton : input)?.focus())
    } else if (!current && dialog.open) {
      shownId = null
      dialog.close()
    }
  })

  function send(answer: string | null) {
    if (!current) return
    const id = current.id
    value = ''
    void credentials.answer(id, answer)
  }

  function onSubmit(event: SubmitEvent) {
    event.preventDefault()
    send(current?.kind === 'confirm' ? 'yes' : value)
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="credential-title"
  aria-describedby="credential-text"
  oncancel={(e) => {
    e.preventDefault()
    send(null)
  }}
>
  {#if current}
    <form onsubmit={onSubmit}>
      <h2 id="credential-title">
        {current.kind === 'confirm' ? 'Confirm the connection' : 'Git asks for input'}
      </h2>
      <p class="context">{current.operation} · {folder}</p>
      <pre id="credential-text">{current.text}</pre>
      {#if current.kind === 'confirm'}
        <p class="warn">
          Accept only if you know that this is the right server. Compare the fingerprint with the
          one your host shows. Canopy never accepts a host key without you.
        </p>
      {:else}
        <input
          bind:this={input}
          bind:value
          type={current.kind === 'secret' ? 'password' : 'text'}
          aria-labelledby="credential-text"
          autocomplete="off"
          spellcheck="false"
        />
        <p class="muted">
          Canopy passes the answer to Git once and does not save it. Your credential helper may save
          it.
        </p>
      {/if}
      <div class="buttons">
        <button bind:this={cancelButton} type="button" onclick={() => send(null)}>Cancel</button>
        <button class="primary" type="submit">
          {current.kind === 'confirm' ? 'Accept and connect' : 'Send'}
        </button>
      </div>
      {#if credentials.queue.length > 1}
        <p class="muted">{credentials.queue.length - 1} more waiting.</p>
      {/if}
    </form>
  {/if}
</dialog>

<style>
  dialog {
    width: min(520px, 92vw);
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
    margin: 0 0 var(--space-1);
    font-size: 15px;
  }

  .context,
  .muted {
    margin: 0 0 var(--space-2);
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  pre {
    margin: 0 0 var(--space-3);
    padding: var(--space-2);
    max-height: 200px;
    overflow: auto;
    white-space: pre-wrap;
    word-break: break-word;
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    background: var(--color-surface);
    border-radius: 6px;
  }

  .warn {
    margin: 0 0 var(--space-3);
    font-size: var(--font-size-sm);
  }

  input {
    width: 100%;
    margin-bottom: var(--space-2);
    padding: var(--space-1) var(--space-2);
    font: inherit;
    color: inherit;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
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
</style>
