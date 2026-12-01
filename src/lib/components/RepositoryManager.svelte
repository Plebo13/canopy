<script lang="ts">
  import { headLabel, matchesFilter, shortenPath } from '../repos'
  import { repos } from '../stores/repos.svelte'
  import CloneDialog from './CloneDialog.svelte'

  let filter = $state('')
  let cloneDialog: CloneDialog | undefined = $state()
  let list: HTMLUListElement | undefined = $state()

  const visible = $derived(repos.sorted.filter((entry) => matchesFilter(entry, filter)))

  function rowButtons(): HTMLButtonElement[] {
    return Array.from(list?.querySelectorAll<HTMLButtonElement>('button.open:enabled') ?? [])
  }

  function onFilterKeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowDown') {
      event.preventDefault()
      rowButtons()[0]?.focus()
    } else if (event.key === 'Enter') {
      rowButtons()[0]?.click()
    } else if (event.key === 'Escape') {
      filter = ''
    }
  }

  function onListKeydown(event: KeyboardEvent) {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
    const items = rowButtons()
    const index = items.indexOf(document.activeElement as HTMLButtonElement)
    if (index === -1) return
    event.preventDefault()
    const next = event.key === 'ArrowDown' ? index + 1 : index - 1
    items[Math.max(0, Math.min(items.length - 1, next))]?.focus()
  }
</script>

<CloneDialog bind:this={cloneDialog} />

<section class="manager" aria-labelledby="manager-title">
  <header>
    <h1 id="manager-title">Repositories</h1>
    <div class="actions">
      <button class="primary" onclick={() => repos.addWithDialog()}>Open Repository…</button>
      <button onclick={() => cloneDialog?.show()}>Clone…</button>
      <button onclick={() => repos.initWithDialog()}>New Repository…</button>
      {#if repos.scanning}
        <span class="muted" role="status">Scanning…</span>
        <button onclick={() => repos.cancelScan()}>Cancel</button>
      {:else}
        <button onclick={() => repos.scanWithDialog()}>Scan Folder…</button>
      {/if}
    </div>
  </header>

  {#if repos.error}
    <div class="message error" role="alert">
      <span>{repos.error}</span>
      <button aria-label="Dismiss" onclick={() => repos.clearMessages()}>×</button>
    </div>
  {:else if repos.notice}
    <div class="message" role="status">
      <span>{repos.notice}</span>
      <button aria-label="Dismiss" onclick={() => repos.clearMessages()}>×</button>
    </div>
  {/if}

  {#if repos.loading}
    <p class="muted">Loading…</p>
  {:else if repos.entries.length === 0}
    <div class="empty">
      <p>No repositories yet.</p>
      <p class="muted">
        Open a repository folder, or scan a folder such as your projects folder to add all
        repositories in it.
      </p>
    </div>
  {:else}
    <input
      class="filter"
      type="search"
      placeholder="Filter repositories"
      aria-label="Filter repositories"
      bind:value={filter}
      onkeydown={onFilterKeydown}
    />

    {#if visible.length === 0}
      <p class="muted">No repository matches “{filter}”.</p>
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <ul class="list" bind:this={list} onkeydown={onListKeydown}>
        {#each visible as entry (entry.path)}
          {@const status = entry.status}
          <li class:missing={status.kind === 'missing'}>
            <button
              class="open"
              disabled={status.kind === 'missing'}
              onclick={() => repos.open(entry.path)}
            >
              <span class="name">{entry.name}</span>
              <span class="path">{shortenPath(entry.path, repos.home)}</span>
            </button>
            <span class="head">
              {#if status.kind === 'ok'}
                <span class="badge" title="Current branch">{headLabel(status.head)}</span>
              {:else if status.kind === 'missing'}
                <span class="badge warning">Folder not found</span>
              {:else}
                <span class="badge warning" title={status.message}>Git error</span>
              {/if}
            </span>
            <button
              class="remove"
              aria-label="Remove {entry.name} from the list"
              title="Remove from the list (the folder is not deleted)"
              onclick={() => repos.remove(entry.path)}
            >
              ×
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</section>

<style>
  .manager {
    max-width: 880px;
    margin: 0 auto;
    padding: var(--space-4);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    margin-bottom: var(--space-3);
  }

  h1 {
    margin: 0;
    font-size: 18px;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  button {
    font: inherit;
    color: inherit;
    cursor: pointer;
  }

  .actions button {
    padding: var(--space-1) var(--space-3);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    background: var(--color-surface);
  }

  .actions button.primary {
    color: var(--color-on-accent);
    background: var(--color-accent);
    border-color: transparent;
  }

  .message {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    background: var(--color-surface);
  }

  .message.error {
    color: var(--color-danger);
    border-color: currentColor;
  }

  .message button {
    border: 0;
    background: none;
  }

  .filter {
    width: 100%;
    margin-bottom: var(--space-2);
    padding: var(--space-2);
    font: inherit;
    color: inherit;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
  }

  .list {
    margin: 0;
    padding: 0;
    list-style: none;
    border: 1px solid var(--color-border);
    border-radius: 6px;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding-right: var(--space-2);
  }

  li + li {
    border-top: 1px solid var(--color-border);
  }

  li:hover {
    background: var(--color-surface);
  }

  .open {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: var(--space-2) var(--space-3);
    text-align: left;
    background: none;
    border: 0;
  }

  .open:disabled {
    cursor: default;
  }

  .missing .name,
  .missing .path {
    opacity: 0.6;
  }

  .name {
    font-weight: 600;
  }

  .path {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  .badge {
    display: inline-block;
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 1px var(--space-2);
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    border: 1px solid var(--color-border);
    border-radius: 10px;
  }

  .badge.warning {
    font-family: var(--font-sans);
    color: var(--color-danger);
  }

  .remove {
    padding: 0 var(--space-1);
    color: var(--color-text-muted);
    background: none;
    border: 0;
    border-radius: 4px;
    opacity: 0;
  }

  li:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }

  .remove:hover {
    background: var(--color-border);
  }

  .empty {
    padding: var(--space-4) 0;
  }

  .muted {
    color: var(--color-text-muted);
  }
</style>
