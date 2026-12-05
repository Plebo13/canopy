<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte'
  import type { RepoEntry } from '../api/repos'
  import { shortHash } from '../history'
  import { repoEntries } from '../openIn'
  import { headLabel } from '../repos'
  import { branchChoices, pullBadge, pushBadge } from '../navigation'
  import { bannerText, sequenceNames } from '../sequence'
  import { Branches } from '../stores/branches.svelte'
  import { RepoActions } from '../stores/repoActions.svelte'
  import { Changes } from '../stores/changes.svelte'
  import { History } from '../stores/history.svelte'
  import { Navigation } from '../stores/navigation.svelte'
  import { repos } from '../stores/repos.svelte'
  import { settings } from '../stores/settings.svelte'
  import { registerShortcuts } from '../stores/shortcuts.svelte'
  import ActivityBar from './ActivityBar.svelte'
  import ChangesView from './ChangesView.svelte'
  import ContextMenu, { type MenuItem } from './ContextMenu.svelte'
  import CommitDetailsPane from './CommitDetailsPane.svelte'
  import CommitList from './CommitList.svelte'
  import FileView from './FileView.svelte'
  import GitSetupDialog from './GitSetupDialog.svelte'
  import Sidebar from './Sidebar.svelte'
  import Splitter from './Splitter.svelte'
  import Toolbar from './Toolbar.svelte'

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

  const nav = new Navigation()

  /** Shows a commit from the file view in the repository history. */
  async function jumpTo(hash: string) {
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

  let changesView: ChangesView | undefined = $state()
  let banner: HTMLElement | undefined = $state()
  let mainPane: HTMLElement | undefined = $state()
  /** The focus was on a button of the banner. It stays set when the button loses it by `disabled`. */
  let bannerFocused = false

  // The banner goes away when the operation ends, and the button that had the focus goes with
  // it. The focus moves to the file list, or to the commit list in the history.
  $effect(() => {
    const running = sequence !== null
    untrack(() => {
      if (running || !bannerFocused) return
      bannerFocused = false
      void tick().then(() => {
        const active = document.activeElement
        if (active && active !== document.body) return
        if (nav.fileView) return
        if (nav.mode === 'changes') changesView?.focusList(changes.focused?.area ?? 'unstaged')
        else mainPane?.querySelector<HTMLElement>('[role="listbox"]')?.focus()
      })
    })
  })

  function openMenu(items: MenuItem[], x: number, y: number, label: string) {
    menu = { items, x, y, label }
  }

  function closeMenu() {
    menu = null
    closeHandler?.()
    closeHandler = null
  }

  /** The place for a menu that opens below `element`. */
  function belowElement(element: HTMLElement | undefined | null): [number, number] {
    const rect = element?.getBoundingClientRect()
    return rect ? [rect.left, rect.bottom + 2] : [0, 0]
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
    const [x, y] = belowElement(toolbar?.pushAnchor())
    void actions.push(refs, (names) => pickRemote(names, x, y))
  }

  function moreMenu(anchor: HTMLElement) {
    const [x, y] = belowElement(anchor)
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
        {
          label: 'Reload',
          action: () => {
            void branches.refresh()
            void (nav.mode === 'history' ? history.reload() : changes.refresh())
          },
          disabled: nav.mode === 'history' ? history.loading : changes.loading,
        },
        { label: 'Git setup…', action: () => setup?.show() },
      ],
      x,
      y,
      'More actions',
    )
  }

  /** The menu of the branch name: check out another local branch. */
  function branchMenu(anchor: HTMLElement) {
    const [x, y] = belowElement(anchor)
    const choices = branchChoices(refs)
    openMenu(
      choices.length === 0
        ? [{ label: 'No local branches', action: () => {}, disabled: true }]
        : choices.map(({ branch, label }) => ({
            label,
            action: () => branches.checkoutLocal(branch),
            disabled: busy || branch.current,
          })),
      x,
      y,
      'Check out a branch',
    )
  }

  /** The "Open in" menu: this repository in the file manager, a terminal or the editor. */
  function openInMenu(anchor: HTMLElement) {
    const [x, y] = belowElement(anchor)
    // Give the focus to the button: it is not always focused after a click, and the
    // menu hands the focus back to it when it closes.
    anchor.focus()
    openMenu(
      repoEntries(settings.hasEditor).map(({ label, target }) => ({
        label,
        action: () => actions.openIn(target),
      })),
      x,
      y,
      'Open in',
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
  // Pane sizes. `Splitter` loads and saves them.
  let sidebarWidth = $state(240)
  let listHeight = $state(300)
  const changeCount = $derived(changes.lists.unstaged.length + changes.lists.staged.length)
  let toolbar: Toolbar | undefined = $state()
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

  // The change count in the sidebar needs the status, also in history mode.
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
    if (nav.mode === 'history') history.selectHash(hash)
  }

  function show(next: 'history' | 'changes') {
    nav.show(next)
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
        if (nav.mode !== 'changes' || nav.fileView) return false
        void changes.stage(changes.selectedIn('unstaged'))
      },
      unstage: () => {
        if (nav.mode !== 'changes' || nav.fileView) return false
        void changes.unstage(changes.selectedIn('staged'))
      },
      commit: () => {
        if (nav.mode !== 'changes' || nav.fileView) return false
        void changes.commit()
      },
    })
  })
</script>

<svelte:window
  onfocus={onWindowFocus}
  onfocusin={(event) => {
    // Any focus outside the banner ends its claim on the focus.
    bannerFocused = banner?.contains(event.target as Node) ?? false
  }}
/>

<section class="repo" aria-label={entry.name}>
  {#if entry.status.kind === 'ok'}
    <Toolbar
      bind:this={toolbar}
      name={entry.name}
      path={entry.path}
      branch={headLabel(entry.status.head)}
      detached={entry.status.head.kind === 'detached'}
      pull={pullBadge(refs)}
      push={pushBadge(refs)}
      {busy}
      canBranch={!!refs?.headCommit}
      onfetch={() => actions.fetch()}
      onpull={() => actions.pull()}
      onpush={onPush}
      onstash={() => actions.stash()}
      onbranch={() => branches.create()}
      onmore={moreMenu}
      onbranchmenu={branchMenu}
      onopenin={openInMenu}
    />
  {:else}
    <header>
      <h1>{entry.name}</h1>
      <span class="path" title={entry.path}>{entry.path}</span>
    </header>
  {/if}

  {#if entry.status.kind === 'ok'}
    <ActivityBar {actions} />
    {#if sequence}
      <div class="sequence" role="status" bind:this={banner}>
        <span>
          {bannerText(sequence, conflicted, changes.sequenceSides, currentBranch)}
        </span>
        {#if conflicted > 0 && nav.mode !== 'changes'}
          <button class="reload" onclick={() => show('changes')}>Show conflicts</button>
        {/if}
        <button
          class="reload"
          disabled={busy || conflicted > 0}
          title={conflicted > 0 ? 'Fix the conflicts first.' : undefined}
          onclick={() => actions.continueSequence(sequence)}
        >
          Continue {sequenceNames[sequence]}
        </button>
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
      <div class="side" style:width="{sidebarWidth}px">
        <Sidebar
          bind:this={sidebar}
          {branches}
          {actions}
          repo={entry.path}
          name={entry.name}
          mode={nav.mode}
          {changeCount}
          onshow={show}
          onshowcommit={showCommit}
        />
      </div>
      <Splitter
        bind:size={sidebarWidth}
        min={180}
        max={480}
        storageKey="sidebar"
        label="Resize the sidebar"
      />
      <div class="main" bind:this={mainPane}>
        {#if nav.fileView}
          {#key `${nav.fileView.path}\0${nav.fileView.commit}`}
            <FileView
              repo={entry.path}
              path={nav.fileView.path}
              commit={nav.fileView.commit}
              bind:tab={nav.fileView.tab}
              onjump={jumpTo}
              onclose={() => nav.closeFile()}
            />
          {/key}
        {:else if nav.mode === 'changes'}
          <div class="changes-mode">
            <ChangesView
              bind:this={changesView}
              {changes}
              onhistory={(path) => nav.openFile(path, 'history', null)}
              onblame={(path) => nav.openFile(path, 'blame', null)}
              onsetup={() => setup?.show()}
              onopenin={(target, path) => actions.openIn(target, path)}
            />
          </div>
        {:else}
          {#if history.error}
            <p class="warning" role="alert">{history.error}</p>
          {/if}
          <div class="split">
            <div class="list" style:height="{listHeight}px">
              <CommitList
                {history}
                label="History of {entry.name}"
                scope={history.scope}
                onscope={(scope) => void history.setScope(scope)}
                oncontextmenu={commitMenu}
              />
            </div>
            <Splitter
              orientation="horizontal"
              bind:size={listHeight}
              min={120}
              max={800}
              storageKey="history-list"
              label="Resize the commit list"
            />
            <div class="details">
              <CommitDetailsPane
                {history}
                onopenin={(target, path) => actions.openIn(target, path)}
                onhistory={(path) => nav.openFile(path, 'history', null)}
                onblame={(path) =>
                  nav.openFile(path, 'blame', history.selectedCommit?.hash ?? null)}
              />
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

  .reload:disabled {
    opacity: 0.5;
    cursor: not-allowed;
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

  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  .side {
    flex: none;
    min-height: 0;
    min-width: 0;
  }

  .main {
    flex: 1;
    min-height: 0;
    min-width: 0;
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
    display: flex;
    flex-direction: column;
  }

  /* The size comes from the splitter. The limit keeps room for the pane below in a small window. */
  .list {
    flex: none;
    min-height: 0;
    max-height: calc(100% - 120px);
  }

  .details {
    flex: 1;
    min-height: 0;
    min-width: 0;
  }

  .warning {
    margin: var(--space-3);
    color: var(--color-danger);
  }
</style>
