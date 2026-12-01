<script lang="ts">
  import { subjectHint } from '../changes'
  import type { Changes } from '../stores/changes.svelte'

  let { changes }: { changes: Changes } = $props()

  const hint = $derived(subjectHint(changes.subject))
  const isMac = navigator.userAgent.includes('Mac')
  const shortcut = isMac ? '⌘↩' : 'Ctrl+Enter'
  const stagedCount = $derived(changes.lists.staged.length)
  const idPrefix = `commit-${Math.random().toString(36).slice(2)}-`

  function onKeydown(event: KeyboardEvent) {
    const mod = isMac ? event.metaKey : event.ctrlKey
    if (mod && event.key === 'Enter') {
      event.preventDefault()
      void changes.commit()
    }
  }
</script>

<form
  class="commit-editor"
  aria-label="Commit"
  onsubmit={(e) => {
    e.preventDefault()
    void changes.commit()
  }}
>
  {#if changes.head?.merging}
    <p class="notice">A merge is in progress. This commit completes it.</p>
  {/if}
  <label class="visually-hidden" for="{idPrefix}subject">Subject</label>
  <input
    id="{idPrefix}subject"
    class="subject"
    placeholder="Subject"
    autocomplete="off"
    spellcheck="true"
    bind:value={changes.subject}
    onkeydown={onKeydown}
    aria-describedby="{idPrefix}hint"
  />
  <span id="{idPrefix}hint" class="length {hint.level}">{hint.text}</span>
  <label class="visually-hidden" for="{idPrefix}body">Description</label>
  <textarea
    id="{idPrefix}body"
    class="body"
    placeholder="Description (optional)"
    rows="4"
    spellcheck="true"
    bind:value={changes.body}></textarea>

  <div class="row">
    <label class="amend">
      <input
        type="checkbox"
        checked={changes.amend}
        disabled={!changes.head?.message}
        onchange={(e) => changes.setAmend(e.currentTarget.checked)}
      />
      Amend last commit
    </label>
    {#if changes.committing}
      <button type="button" onclick={() => changes.cancelCommit()}>Cancel</button>
      <span class="muted" aria-live="polite">Committing…</span>
    {:else}
      <button
        type="submit"
        class="primary"
        disabled={!changes.canCommit}
        title="Commit ({shortcut})"
      >
        {changes.amend
          ? 'Amend'
          : stagedCount === 1
            ? 'Commit 1 file'
            : `Commit ${stagedCount} files`}
      </button>
    {/if}
  </div>
  {#if changes.amend && changes.head && changes.head.pushedTo.length > 0}
    <p class="warning" role="note">
      This commit is already on {changes.head.pushedTo.join(', ')}. Amending it changes history that
      others may have. You then need a force push.
    </p>
  {/if}
</form>

<style>
  .commit-editor {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-3);
    border-top: 1px solid var(--color-border);
    font-size: var(--font-size-sm);
  }

  input.subject,
  textarea {
    width: 100%;
    padding: var(--space-1) var(--space-2);
    font: inherit;
    font-size: var(--font-size-md);
    color: inherit;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 4px;
  }

  textarea {
    resize: vertical;
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
  }

  input.subject:focus,
  textarea:focus {
    outline: 2px solid var(--color-focus);
    outline-offset: -1px;
  }

  .length {
    align-self: flex-end;
    color: var(--color-text-muted);
  }

  .length.long {
    color: var(--color-ref-tag);
  }

  .length.tooLong {
    color: var(--color-danger);
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .amend {
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--space-1);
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

  button.primary {
    color: var(--color-on-accent);
    background: var(--color-accent);
    border-color: var(--color-accent);
  }

  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .warning {
    margin: 0;
    color: var(--color-danger);
  }

  .notice {
    margin: 0;
    color: var(--color-ref-tag);
  }

  .muted {
    color: var(--color-text-muted);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
