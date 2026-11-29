<script lang="ts">
  import { onDestroy } from 'svelte'
  import type { RepoEntry } from '../api/repos'
  import { headLabel, shortenPath } from '../repos'
  import { Branches } from '../stores/branches.svelte'
  import { Changes } from '../stores/changes.svelte'
  import { History } from '../stores/history.svelte'
  import { repos } from '../stores/repos.svelte'
  import ChangesView from './ChangesView.svelte'
  import CommitDetailsPane from './CommitDetailsPane.svelte'
  import CommitList from './CommitList.svelte'
  import DiffView from './DiffView.svelte'
  import GitSetupDialog from './GitSetupDialog.svelte'
  import Sidebar from './Sidebar.svelte'

  let { entry, visible }: { entry: RepoEntry; visible: boolean } = $props()

  // One history per view. The view is keyed by path in App, so `entry.path`
  // never changes for this instance.
  // svelte-ignore state_referenced_locally
  const history = new History(entry.path)
  // svelte-ignore state_referenced_locally
  const changes = new Changes(entry.path)
  // svelte-ignore state_referenced_locally
  const branches = new Branches(entry.path)
  changes.onHeadChanged = () => {
    void history.checkForChanges()
    void branches.refresh()
  }
  // A checkout or branch change can move HEAD, change files and the header.
  branches.onChanged = () => {
    void history.checkForChanges()
    void changes.refresh()
    void repos.refresh()
  }
  let loaded = false
  let changesLoaded = false
  let mode = $state<'history' | 'changes'>('history')
  const changeCount = $derived(changes.lists.unstaged.length + changes.lists.staged.length)
  const isMac = navigator.userAgent.includes('Mac')
  let setup: GitSetupDialog | undefined = $state()
  let sidebar: Sidebar | undefined = $state()

  // Load when the tab is first shown; afterwards reload only if HEAD moved.
  $effect(() => {
    if (!visible || entry.status.kind !== 'ok') return
    if (!loaded) {
      loaded = true
      void history.reload()
    } else {
      void history.checkForChanges()
    }
  })

  // The change count in the switch needs the status, also in history mode.
  $effect(() => {
    if (!visible || entry.status.kind !== 'ok') return
    if (!changesLoaded) {
      changesLoaded = true
      void changes.refresh()
      void branches.refresh()
    }
  })

  onDestroy(() => history.dispose())

  function onWindowFocus() {
    if (!visible) return
    if (loaded) void history.checkForChanges()
    if (changesLoaded) {
      void changes.refresh()
      void branches.refresh()
    }
  }

  /** A row in the sidebar shows its commit in the history, if it is loaded. */
  function showCommit(hash: string) {
    if (mode === 'history') history.selectHash(hash)
  }

  function show(next: 'history' | 'changes') {
    mode = next
    if (next === 'changes') void changes.refresh()
    else void history.checkForChanges()
  }

  /**
   * Cmd/Ctrl+1 shows the history, Cmd/Ctrl+2 the changes, Cmd/Ctrl+Shift+F
   * moves to the branch filter.
   */
  function onKeydown(event: KeyboardEvent) {
    if (!visible || entry.status.kind !== 'ok') return
    const mod = isMac ? event.metaKey : event.ctrlKey
    if (!mod || event.altKey) return
    if (event.shiftKey) {
      if (event.key.toLowerCase() === 'f') {
        event.preventDefault()
        sidebar?.focusFilter()
      }
      return
    }
    if (event.key === '1' || event.key === '2') {
      event.preventDefault()
      show(event.key === '1' ? 'history' : 'changes')
    }
  }
</script>

<svelte:window onfocus={onWindowFocus} onkeydown={onKeydown} />

<section class="repo" aria-labelledby="repo-title-{entry.name}">
  <header>
    <h1 id="repo-title-{entry.name}">{entry.name}</h1>
    {#if entry.status.kind === 'ok'}
      <code class="branch" title="Current branch">{headLabel(entry.status.head)}</code>
    {/if}
    {#if entry.status.kind === 'ok'}
      <div class="modes" role="group" aria-label="View">
        <button
          aria-pressed={mode === 'history'}
          title="History ({isMac ? '⌘1' : 'Ctrl+1'})"
          onclick={() => show('history')}
        >
          History
        </button>
        <button
          aria-pressed={mode === 'changes'}
          title="Changes ({isMac ? '⌘2' : 'Ctrl+2'})"
          onclick={() => show('changes')}
        >
          Changes{#if changeCount > 0}<span class="badge">{changeCount}</span>{/if}
        </button>
      </div>
    {/if}
    <span class="path" title={entry.path}>{shortenPath(entry.path, repos.home)}</span>
    {#if entry.status.kind === 'ok'}
      <button
        class="reload"
        onclick={() => {
          void branches.refresh()
          void (mode === 'history' ? history.reload() : changes.refresh())
        }}
        disabled={mode === 'history' ? history.loading : changes.loading}
      >
        Reload
      </button>
      <button class="reload" onclick={() => setup?.show()}>Git setup</button>
    {/if}
  </header>

  {#if entry.status.kind === 'ok'}
    <GitSetupDialog bind:this={setup} repo={entry.path} name={entry.name} />
  {/if}

  {#if entry.status.kind === 'missing'}
    <p class="warning">The folder no longer exists. It may have been moved or deleted.</p>
  {:else if entry.status.kind === 'error'}
    <p class="warning">{entry.status.message}</p>
  {:else}
    <div class="body">
      <div class="side"><Sidebar bind:this={sidebar} {branches} onshowcommit={showCommit} /></div>
      <div class="main">
        {#if mode === 'changes'}
          <div class="changes-mode"><ChangesView {changes} /></div>
        {:else}
          {#if history.error}
            <p class="warning" role="alert">{history.error}</p>
          {/if}
          <div class="split">
            <div class="list"><CommitList {history} label="History of {entry.name}" /></div>
            <div class="pane">
              <div class="details"><CommitDetailsPane {history} /></div>
              <div class="diff">
                <DiffView
                  file={history.selectedFile}
                  diff={history.diff}
                  error={history.diffError}
                />
              </div>
            </div>
          </div>
        {/if}
      </div>
    </div>
  {/if}
</section>

<style>
  .repo {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  header {
    display: flex;
    align-items: baseline;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--color-border);
  }

  h1 {
    margin: 0;
    font-size: 15px;
  }

  .branch {
    font-size: var(--font-size-sm);
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  .reload {
    padding: 2px var(--space-2);
    font: inherit;
    font-size: var(--font-size-sm);
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  .modes {
    display: flex;
    align-self: center;
    border: 1px solid var(--color-border);
    border-radius: 6px;
    overflow: hidden;
  }

  .modes button {
    padding: 1px var(--space-3);
    font: inherit;
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
    background: var(--color-bg);
    border: 0;
    cursor: pointer;
  }

  .modes button[aria-pressed='true'] {
    color: var(--color-text);
    background: var(--color-selection);
  }

  .badge {
    margin-left: var(--space-1);
    padding: 0 5px;
    font-size: 11px;
    color: var(--color-text);
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 8px;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(180px, 240px) 1fr;
  }

  .side,
  .main {
    min-height: 0;
    min-width: 0;
  }

  .main {
    display: flex;
    flex-direction: column;
  }

  .changes-mode {
    flex: 1;
    min-height: 0;
  }

  .split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-rows: 2fr 3fr;
  }

  .list {
    min-height: 0;
  }

  .pane {
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(260px, 2fr) 5fr;
    border-top: 1px solid var(--color-border);
  }

  .details,
  .diff {
    min-height: 0;
    min-width: 0;
  }

  .diff {
    border-left: 1px solid var(--color-border);
  }

  .warning {
    margin: var(--space-3);
    color: var(--color-danger);
  }
</style>
