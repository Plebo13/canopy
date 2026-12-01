<script lang="ts">
  import { open as openDialog } from '@tauri-apps/plugin-dialog'
  import { errorCode, errorMessage } from '../api/git'
  import { cloneRepository } from '../api/remote'
  import { openModal } from '../focus'
  import { cancelOperation, newOpId } from '../api/worktree'
  import { errorHint } from '../changes'
  import { cloneFolderName } from '../repos'
  import { watchProgress } from '../progress'
  import { repos } from '../stores/repos.svelte'

  let dialog: HTMLDialogElement | undefined = $state()
  let url = $state('')
  let parent = $state<string | null>(null)
  let name = $state('')
  let nameEdited = false
  let running = $state<number | null>(null)
  let line = $state<string | null>(null)
  let error = $state<{ message: string; hint: string | null } | null>(null)

  const separator = navigator.userAgent.includes('Windows') ? '\\' : '/'
  const target = $derived(
    parent && name.trim() ? `${parent.replace(/[\\/]$/, '')}${separator}${name.trim()}` : null,
  )

  $effect(() => {
    // Follow the URL until the user changes the name.
    if (!nameEdited) name = cloneFolderName(url)
  })

  export function show() {
    url = ''
    name = ''
    nameEdited = false
    error = null
    line = null
    if (dialog) openModal(dialog)
  }

  async function chooseFolder() {
    const folder = await openDialog({ directory: true, title: 'Clone into folder' })
    if (typeof folder === 'string') parent = folder
  }

  async function onSubmit(event: SubmitEvent) {
    event.preventDefault()
    if (!target || running !== null) return
    const opId = newOpId()
    running = opId
    error = null
    line = null
    const stop = watchProgress(opId, (l) => (line = l))
    try {
      const entry = await cloneRepository(url.trim(), target, opId)
      dialog?.close()
      repos.addEntry(entry)
    } catch (err) {
      if (errorCode(err) !== 'cancelled') {
        const message = errorMessage(err)
        error = { message, hint: errorHint(message) }
      }
    } finally {
      stop()
      running = null
    }
  }

  function onCancel(event: Event) {
    event.preventDefault()
    if (running !== null) void cancelOperation(running)
    else dialog?.close()
  }
</script>

<dialog bind:this={dialog} aria-labelledby="clone-title" oncancel={onCancel}>
  <form onsubmit={onSubmit}>
    <h2 id="clone-title">Clone a repository</h2>
    <label class="field">
      <span>URL or path</span>
      <input
        bind:value={url}
        placeholder="https://… or git@…:…"
        spellcheck="false"
        autocomplete="off"
        disabled={running !== null}
      />
    </label>
    <div class="field">
      <span id="clone-parent">Folder</span>
      <div class="row">
        <code aria-labelledby="clone-parent">{parent ?? 'No folder chosen'}</code>
        <button type="button" onclick={chooseFolder} disabled={running !== null}>Choose…</button>
      </div>
    </div>
    <label class="field">
      <span>Name of the new folder</span>
      <input
        bind:value={name}
        oninput={() => (nameEdited = true)}
        spellcheck="false"
        disabled={running !== null}
      />
    </label>
    {#if target}<p class="muted">Clones into <code>{target}</code></p>{/if}

    {#if running !== null}
      <p class="progress" role="status">{line ?? 'Starting…'}</p>
    {/if}
    {#if error}
      <div class="error" role="alert">
        {#if error.hint}<p>{error.hint}</p>{/if}
        <pre>{error.message}</pre>
      </div>
    {/if}

    <div class="buttons">
      <button type="button" onclick={onCancel}>Cancel</button>
      <button class="primary" type="submit" disabled={!url.trim() || !target || running !== null}>
        Clone
      </button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(560px, 92vw);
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
    margin: 0 0 var(--space-3);
    font-size: 15px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin-bottom: var(--space-3);
    font-size: var(--font-size-sm);
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .row code {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  input {
    padding: var(--space-1) var(--space-2);
    font: inherit;
    font-family: var(--font-mono);
    color: inherit;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
  }

  .muted,
  .progress {
    margin: 0 0 var(--space-3);
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  .progress {
    font-family: var(--font-mono);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .error {
    margin-bottom: var(--space-3);
    color: var(--color-danger);
    font-size: var(--font-size-sm);
  }

  .error p {
    margin: 0 0 var(--space-1);
  }

  .error pre {
    margin: 0;
    max-height: 160px;
    overflow: auto;
    white-space: pre-wrap;
    font-family: var(--font-mono);
    font-size: 11px;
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
