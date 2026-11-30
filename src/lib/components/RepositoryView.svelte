<script lang="ts">
  import { onDestroy } from 'svelte'
  import type { RepoEntry } from '../api/repos'
  import { shortHash } from '../history'
  import { headLabel, shortenPath } from '../repos'
  import { Branches } from '../stores/branches.svelte'
  import { RepoActions } from '../stores/repoActions.svelte'
  import { Changes } from '../stores/changes.svelte'
  import { History } from '../stores/history.svelte'
  import { repos } from '../stores/repos.svelte'
  import { registerShortcuts, shortcutLabel } from '../stores/shortcuts.svelte'
  import ActivityBar from './ActivityBar.svelte'
  import ChangesView from './ChangesView.svelte'
  import ContextMenu, { type MenuItem } from './ContextMenu.svelte'
  import CommitDetailsPane from './CommitDetailsPane.svelte'
  import CommitList from './CommitList.svelte'
  import DiffView from './DiffView.svelte'
  import FileView from './FileView.svelte'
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
  // svelte-ignore state_referenced_locally
  const actions = new RepoActions(entry.path)
  /** After any change: HEAD, refs, files and the header can be different. */
  function reloadAll() {
    void history.checkForChanges()
    void changes.refresh()
    void branches.refresh()
    void repos.refresh()
  }
  branches.onChanged = reloadAll
  actions.onChanged = reloadAll
  actions.onConflicts = () => show('changes')
  actions.onOpenRepository = (path) => void repos.addAndOpen(path)

  /** The file whose history or blame is shown instead of the main view. */
  let fileView = $state<{ path: string; commit: string | null; tab: 'history' | 'blame' } | null>(
    null,
  )

  function openFile(path: string, tab: 'history' | 'blame', commit: string | null) {
    fileView = { path, commit, tab }
  }

  /** Shows a commit from the file view in the repository history. */
  async function jumpTo(hash: string) {
    fileView = null
    show('history')
    if (!(await history.reveal(hash))) {
      actions.notice = `Commit ${shortHash(hash)} is not in the history of the current branch.`
    }
  }

  let menu = $state.raw<{ items: MenuItem[]; x: number; y: number; label: string } | null>(null)
  let closeHandler: (() => void) | null = null
  const refs = $derived(branches.refs)
  const busy = $derived(actions.busy || branches.busyLabel !== null)
  const sequence = $derived(changes.head?.sequence ?? null)
  const conflicted = $derived(changes.lists.unstaged.filter((i) => i.conflicted).length)
  const currentBranch = $derived(refs?.head?.kind === 'branch' ? refs.head.name : null)
  const sequenceNames = { merge: 'merge', cherryPick: 'cherry-pick', revert: 'revert' } as const

  function openMenu(items: MenuItem[], x: number, y: number, label: string) {
    menu = { items, x, y, label }
  }

  function closeMenu() {
    menu = null
    closeHandler?.()
    closeHandler = null
  }

  function below(event: MouseEvent): [number, number] {
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect()
    return [rect.left, rect.bottom + 2]
  }

  /** Lets the user pick a remote from a menu. Resolves `null` if the menu closes. */
  function pickRemote(names: string[], x: number, y: number): Promise<string | null> {
    return new Promise((resolve) => {
      let done = false
      const finish = (value: string | null) => {
        if (!done) {
          done = true
          resolve(value)
        }
      }
      openMenu(
        names.map((name) => ({ label: `Push to ${name}`, action: () => finish(name) })),
        x,
        y,
        'Push to which remote?',
      )
      // The menu closes before the chosen item runs, so wait one tick.
      closeHandler = () => queueMicrotask(() => finish(null))
    })
  }

  /** Pushes. With more than one remote, the menu to pick one opens below the Push button. */
  function onPush() {
    const rect = pushButton?.getBoundingClientRect()
    const [x, y] = rect ? [rect.left, rect.bottom + 2] : [0, 0]
    void actions.push(refs, (names) => pickRemote(names, x, y))
  }

  function moreMenu(event: MouseEvent) {
    const [x, y] = below(event)
    const remotes = refs?.remotes.filter((r) => r.fetchUrls.length > 0) ?? []
    openMenu(
      [
        ...remotes.map((r) => ({
          label: `Fetch from ${r.name}`,
          action: () => actions.fetch(r.name),
          disabled: busy,
        })),
        {
          label: 'Force push (with lease)…',
          action: () => actions.forcePush(refs),
          disabled: busy || !currentBranch,
          danger: true,
        },
        { label: 'Stash changes…', action: () => actions.stash(), disabled: busy },
      ],
      x,
      y,
      'More remote actions',
    )
  }

  /** The menu of a commit in the history. */
  function commitMenu(index: number, x: number, y: number) {
    const commit = history.commits[index]
    if (!commit) return
    const short = shortHash(commit.hash)
    const isHead = commit.hash === refs?.headCommit
    const target = currentBranch ?? 'HEAD'
    const resets = (['soft', 'mixed', 'hard'] as const).map((mode) => ({
      label: `Reset ${target} to here (${mode})…`,
      action: () => actions.reset(commit.hash, mode, target),
      disabled: busy || isHead,
      danger: mode === 'hard',
    }))
    openMenu(
      [
        {
          label: 'Check out this commit (detached)',
          action: () => branches.checkoutCommit(commit.hash),
          disabled: busy || isHead,
        },
        {
          label: 'New branch here…',
          action: () => branches.create({ ref: commit.hash, label: short }),
          disabled: busy,
        },
        {
          label: `Cherry-pick onto ${target}`,
          action: () => actions.cherryPick(commit.hash),
          disabled: busy || isHead,
        },
        { label: 'Revert this commit', action: () => actions.revert(commit.hash), disabled: busy },
        ...resets,
        {
          label: 'Copy commit hash',
          action: () => void navigator.clipboard.writeText(commit.hash),
        },
      ],
      x,
      y,
      `Actions for commit ${short}`,
    )
  }
  let loaded = false
  let changesLoaded = false
  let mode = $state<'history' | 'changes'>('history')
  const changeCount = $derived(changes.lists.unstaged.length + changes.lists.staged.length)
  let pushButton: HTMLButtonElement | undefined = $state()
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
    fileView = null
    mode = next
    if (next === 'changes') void changes.refresh()
    else void history.checkForChanges()
  }

  /** The shortcuts of this repository. Only the tab that is shown has them. */
  $effect(() => {
    if (!visible || entry.status.kind !== 'ok') return
    return registerShortcuts({
      history: () => show('history'),
      changes: () => show('changes'),
      filter: () => sidebar?.focusFilter(),
      fetch: () => {
        if (!busy) void actions.fetch()
      },
      pull: () => {
        if (!busy) void actions.pull()
      },
      push: () => {
        if (!busy) onPush()
      },
      // These act on the Changes view only, so the key stays free elsewhere.
      stage: () => {
        if (mode !== 'changes' || fileView) return false
        void changes.stage(changes.selectedIn('unstaged'))
      },
      unstage: () => {
        if (mode !== 'changes' || fileView) return false
        void changes.unstage(changes.selectedIn('staged'))
      },
      commit: () => {
        if (mode !== 'changes' || fileView) return false
        void changes.commit()
      },
    })
  })
</script>

<svelte:window onfocus={onWindowFocus} />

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
          title="History ({shortcutLabel('history')})"
          onclick={() => show('history')}
        >
          History
        </button>
        <button
          aria-pressed={mode === 'changes'}
          title="Changes ({shortcutLabel('changes')})"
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
      <div class="remote-actions" role="group" aria-label="Remote">
        <button
          class="reload"
          disabled={busy}
          onclick={() => actions.fetch()}
          title="Fetch from all remotes ({shortcutLabel('fetch')})"
        >
          Fetch
        </button>
        <button
          class="reload"
          disabled={busy}
          onclick={() => actions.pull()}
          title="Pull into the current branch ({shortcutLabel('pull')})"
        >
          Pull
        </button>
        <button
          bind:this={pushButton}
          class="reload"
          disabled={busy}
          onclick={onPush}
          title="Push the current branch ({shortcutLabel('push')})"
        >
          Push
        </button>
        <button
          class="reload"
          aria-label="More remote actions"
          aria-haspopup="menu"
          onclick={moreMenu}
        >
          ▾
        </button>
      </div>
      <button class="reload" onclick={() => setup?.show()}>Git setup</button>
    {/if}
  </header>

  {#if entry.status.kind === 'ok'}
    <ActivityBar {actions} />
    {#if sequence}
      <div class="sequence" role="status">
        <span>
          {#if conflicted > 0}
            The {sequenceNames[sequence]} stopped on conflicts in {conflicted === 1
              ? '1 file'
              : `${conflicted} files`}. Resolve them in Changes, or abort the {sequenceNames[
              sequence
            ]}.
          {:else}
            All conflicts are resolved. Continue commits with Git's message. To change the message,
            commit from Changes.
          {/if}
        </span>
        {#if conflicted > 0}
          <button class="reload" onclick={() => show('changes')}>Show conflicts</button>
        {:else}
          <button class="reload" disabled={busy} onclick={() => actions.continueSequence(sequence)}>
            Continue {sequenceNames[sequence]}
          </button>
        {/if}
        <button class="reload" disabled={busy} onclick={() => actions.abort(sequence)}>
          Abort {sequenceNames[sequence]}
        </button>
      </div>
    {/if}
  {/if}

  {#if entry.status.kind === 'ok'}
    <GitSetupDialog bind:this={setup} repo={entry.path} name={entry.name} />
  {/if}

  {#if entry.status.kind === 'missing'}
    <p class="warning">The folder no longer exists. It may have been moved or deleted.</p>
  {:else if entry.status.kind === 'error'}
    <p class="warning">{entry.status.message}</p>
  {:else}
    <div class="body">
      <div class="side">
        <Sidebar
          bind:this={sidebar}
          {branches}
          {actions}
          repo={entry.path}
          onshowcommit={showCommit}
        />
      </div>
      <div class="main">
        {#if fileView}
          {#key `${fileView.path}\0${fileView.commit}`}
            <FileView
              repo={entry.path}
              path={fileView.path}
              commit={fileView.commit}
              bind:tab={fileView.tab}
              onjump={jumpTo}
              onclose={() => (fileView = null)}
            />
          {/key}
        {:else if mode === 'changes'}
          <div class="changes-mode">
            <ChangesView
              {changes}
              onhistory={(path) => openFile(path, 'history', null)}
              onblame={(path) => openFile(path, 'blame', null)}
            />
          </div>
        {:else}
          {#if history.error}
            <p class="warning" role="alert">{history.error}</p>
          {/if}
          <div class="split">
            <div class="list">
              <CommitList {history} label="History of {entry.name}" oncontextmenu={commitMenu} />
            </div>
            <div class="pane">
              <div class="details"><CommitDetailsPane {history} /></div>
              <div class="diff">
                <DiffView
                  file={history.selectedFile}
                  diff={history.diff}
                  error={history.diffError}
                  onhistory={(path) => openFile(path, 'history', null)}
                  onblame={(path) => openFile(path, 'blame', history.selectedCommit?.hash ?? null)}
                />
              </div>
            </div>
          </div>
        {/if}
      </div>
    </div>
  {/if}
  {#if menu}
    <ContextMenu items={menu.items} x={menu.x} y={menu.y} label={menu.label} onclose={closeMenu} />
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

  .remote-actions {
    display: flex;
    gap: 2px;
  }

  .sequence {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3);
    font-size: var(--font-size-sm);
    background: var(--color-surface);
    border-bottom: 1px solid var(--color-border);
    border-left: 3px solid var(--color-ref-tag);
  }

  .sequence span {
    flex: 1;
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
