<script lang="ts">
  import { open as openDialog } from '@tauri-apps/plugin-dialog'
  import { countLabel, isParent, parentIndex, rowCommit, trackInfo, type Row } from '../branches'
  import { formatTime } from '../history'
  import { localChangesLabel, type ViewMode } from '../navigation'
  import { worktreeEntries } from '../openIn'
  import { normalizeSlashes } from '../repos'
  import type { Branches } from '../stores/branches.svelte'
  import type { RepoActions } from '../stores/repoActions.svelte'
  import { settings } from '../stores/settings.svelte'
  import { shortcutLabel } from '../stores/shortcuts.svelte'
  import ContextMenu, { type MenuItem } from './ContextMenu.svelte'
  import Icon from './Icon.svelte'

  let {
    branches,
    actions,
    repo,
    name,
    mode,
    changeCount,
    onshow,
    onshowcommit,
  }: {
    branches: Branches
    actions: RepoActions
    /** The path of this tab's repository (a worktree path is compared to it). */
    repo: string
    /** The repository name, shown at the top. */
    name: string
    /** The view that the main area shows. */
    mode: ViewMode
    /** Files with local changes (unstaged and staged). */
    changeCount: number
    /** Called when "Local Changes" or "All Commits" is chosen. */
    onshow: (mode: ViewMode) => void
    /** Called when a row is selected, with the commit it points to. */
    onshowcommit: (hash: string) => void
  } = $props()

  const ICON_SIZE = 14
  /** Deeper rows keep the indent of this level: a very long name must not push rows out of view. */
  const MAX_INDENT_LEVEL = 12

  const idPrefix = `ref-${Math.random().toString(36).slice(2)}-`
  const rowId = (key: string) => idPrefix + encodeURIComponent(key)

  let tree: HTMLDivElement | undefined = $state()
  let filterInput: HTMLInputElement | undefined = $state()
  let menu = $state.raw<{ items: MenuItem[]; x: number; y: number; label: string } | null>(null)

  const rows = $derived(branches.rows)
  const head = $derived(branches.refs?.head ?? null)
  const busy = $derived(branches.busyLabel !== null || actions.busy)
  const currentName = $derived(head?.kind === 'branch' ? head.name : null)
  const focusedIndex = $derived(rows.findIndex((r) => r.key === branches.focusedKey))

  function select(index: number) {
    const row = rows[index]
    if (!row) return
    branches.focus(row.key)
    const commit = rowCommit(row)
    if (commit) onshowcommit(commit)
    document.getElementById(rowId(row.key))?.scrollIntoView({ block: 'nearest' })
  }

  function rowAt(event: Event): number {
    const el = (event.target as HTMLElement).closest<HTMLElement>('[data-index]')
    return el ? Number(el.dataset.index) : -1
  }

  function onClick(event: MouseEvent) {
    const index = rowAt(event)
    if (index === -1) return
    const row = rows[index]
    if (isParent(row) && (event.target as HTMLElement).closest('.twisty')) branches.toggle(row)
    select(index)
  }

  function onDblClick(event: MouseEvent) {
    const index = rowAt(event)
    if (index !== -1 && !busy) primary(rows[index])
  }

  /** Enter and double-click: check out a ref, apply a stash, open a worktree. */
  function primary(row: Row) {
    if (row.kind === 'stash') void actions.applyStash(row.stash, false)
    else if (row.kind === 'worktree') actions.onOpenRepository?.(row.worktree.path)
    else void branches.checkout(row)
  }

  /** Asks for the parent folder of a new worktree. */
  async function worktreeFolder(): Promise<string | null> {
    const folder = await openDialog({ directory: true, title: 'Folder for the new worktree' })
    return typeof folder === 'string' ? folder : null
  }

  function mergeItems(refname: string, label: string): MenuItem[] {
    if (!currentName) return []
    return [
      {
        label: `Merge into ${currentName}`,
        action: () => actions.merge(refname, label, false, currentName),
        disabled: busy,
      },
      {
        label: `Merge into ${currentName} (merge commit)`,
        action: () => actions.merge(refname, label, true, currentName),
        disabled: busy,
      },
    ]
  }

  /** HEAD as the start of a new branch: the current branch, or the commit. */
  function headStart(): { ref: string; label: string } {
    if (currentName) return { ref: `refs/heads/${currentName}`, label: currentName }
    const commit = branches.refs?.headCommit ?? ''
    return { ref: commit, label: commit.slice(0, 7) }
  }

  const isThisRepo = (path: string) => normalizeSlashes(path) === normalizeSlashes(repo)

  function onContextMenu(event: MouseEvent) {
    const index = rowAt(event)
    if (index === -1) return
    event.preventDefault()
    select(index)
    openMenu(rows[index], event.clientX, event.clientY)
  }

  function openMenu(row: Row, x: number, y: number) {
    const items = menuItems(row)
    if (items.length > 0) menu = { items, x, y, label: `Actions for ${rowName(row)}` }
  }

  function closeMenu() {
    menu = null
    tree?.focus()
  }

  function menuItems(row: Row): MenuItem[] {
    switch (row.kind) {
      case 'branch': {
        const b = row.branch
        return [
          {
            label: 'Check out',
            action: () => branches.checkoutLocal(b),
            disabled: b.current || busy,
          },
          ...(b.current ? [] : mergeItems(b.refname, b.name)),
          {
            label: 'New branch from here…',
            action: () => branches.create({ ref: b.refname, label: b.name }),
          },
          {
            label: 'Open in a new worktree…',
            action: async () => actions.addWorktreeForBranch(b.name, await worktreeFolder()),
            disabled: b.current || busy,
          },
          { label: 'Rename…', action: () => branches.rename(b), disabled: busy },
          {
            label: 'Delete…',
            action: () => branches.delete(b),
            disabled: b.current || busy,
            danger: true,
          },
        ]
      }
      case 'remoteBranch': {
        const b = row.branch
        return [
          {
            label: 'Check out as local branch',
            action: () => branches.checkoutRemote(b),
            disabled: busy,
          },
          ...mergeItems(b.refname, b.shortName),
          {
            label: 'New branch from here…',
            action: () => branches.create({ ref: b.refname, label: b.shortName }),
          },
        ]
      }
      case 'tag': {
        const t = row.tag
        return [
          { label: 'Check out (detached)', action: () => branches.checkoutTag(t), disabled: busy },
          {
            label: 'New branch from here…',
            action: () => branches.create({ ref: t.refname, label: t.name }),
          },
        ]
      }
      case 'stash': {
        const st = row.stash
        return [
          { label: 'Apply', action: () => actions.applyStash(st, false), disabled: busy },
          {
            label: 'Pop (apply and drop)',
            action: () => actions.applyStash(st, true),
            disabled: busy,
          },
          { label: 'Drop…', action: () => actions.dropStash(st), disabled: busy, danger: true },
        ]
      }
      case 'worktree': {
        const w = row.worktree
        return [
          {
            label: 'Open in a tab',
            action: () => actions.onOpenRepository?.(w.path),
            disabled: isThisRepo(w.path),
          },
          // A missing folder or a bare repository has no files to show.
          ...worktreeEntries(settings.hasEditor).map(({ label, target }) => ({
            label,
            action: () => actions.openIn(target, null, w.path),
            disabled: w.prunable !== null || w.bare,
          })),
          {
            label: 'Remove…',
            action: () => actions.removeWorktree(w),
            disabled: w.main || isThisRepo(w.path) || busy,
            danger: true,
          },
        ]
      }
      case 'section':
        if (row.id === 'branches') {
          return [
            { label: 'New branch…', action: () => branches.create(), disabled: busy },
            {
              label: 'New worktree with a new branch…',
              action: async () => actions.addWorktree(headStart(), await worktreeFolder()),
              disabled: busy || !branches.refs?.headCommit,
            },
          ]
        }
        if (row.id === 'stashes') {
          return [{ label: 'Stash changes…', action: () => actions.stash(), disabled: busy }]
        }
        if (row.id === 'worktrees') {
          return [
            {
              label: 'New worktree with a new branch…',
              action: async () => actions.addWorktree(headStart(), await worktreeFolder()),
              disabled: busy || !branches.refs?.headCommit,
            },
            {
              label: 'Prune missing worktrees',
              action: () => actions.pruneWorktrees(),
              disabled: busy,
            },
          ]
        }
        return []
      default:
        return []
    }
  }

  function rowName(row: Row): string {
    switch (row.kind) {
      case 'section':
        return row.label
      case 'folder':
        return row.path
      case 'branch':
      case 'remoteBranch':
        return row.branch.name
      case 'remote':
        return row.remote.name
      case 'tag':
        return row.tag.name
      case 'stash':
        return `stash@{${row.stash.index}}`
      case 'worktree':
        return row.worktree.path
      case 'more':
        return `${row.hidden} more`
    }
  }

  function onKeydown(event: KeyboardEvent) {
    if (rows.length === 0) return
    const index = focusedIndex === -1 ? 0 : focusedIndex
    const row = rows[index]
    switch (event.key) {
      case 'ArrowDown':
      case 'ArrowUp':
        event.preventDefault()
        select(Math.max(0, Math.min(rows.length - 1, index + (event.key === 'ArrowDown' ? 1 : -1))))
        break
      case 'Home':
      case 'End':
        event.preventDefault()
        select(event.key === 'Home' ? 0 : rows.length - 1)
        break
      case 'ArrowRight':
        event.preventDefault()
        if (isParent(row) && !branches.isOpen(row)) branches.toggle(row)
        else if (isParent(row)) select(index + 1)
        break
      case 'ArrowLeft':
        event.preventDefault()
        // With a filter, everything is open and stays so: Left moves to the parent, as on a leaf.
        if (isParent(row) && branches.isOpen(row) && !branches.filtering) branches.toggle(row)
        else if (parentIndex(rows, index) !== -1) select(parentIndex(rows, index))
        break
      case 'Enter':
        event.preventDefault()
        if (!busy) primary(row)
        break
      case 'F2':
        if (row.kind === 'branch') {
          event.preventDefault()
          void branches.rename(row.branch)
        }
        break
      case 'Delete':
      case 'Backspace':
        if (row.kind === 'branch' && !row.branch.current) {
          event.preventDefault()
          void branches.delete(row.branch)
        } else if (row.kind === 'stash') {
          event.preventDefault()
          void actions.dropStash(row.stash)
        } else if (
          row.kind === 'worktree' &&
          !row.worktree.main &&
          !isThisRepo(row.worktree.path)
        ) {
          event.preventDefault()
          void actions.removeWorktree(row.worktree)
        }
        break
      case 'ContextMenu':
        event.preventDefault()
        openAtRow(row)
        break
      case 'F10':
        if (event.shiftKey) {
          event.preventDefault()
          openAtRow(row)
        }
        break
    }
  }

  function openAtRow(row: Row) {
    const rect = document.getElementById(rowId(row.key))?.getBoundingClientRect()
    openMenu(row, rect ? rect.left + 24 : 0, rect ? rect.bottom : 0)
  }

  function onTreeFocus() {
    if (focusedIndex === -1 && rows.length > 0) branches.focus(rows[0].key)
  }

  function onFilterKeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowDown') {
      event.preventDefault()
      tree?.focus()
      const first = rows.findIndex((r) => !isParent(r) && r.kind !== 'more')
      if (first !== -1) select(first)
    } else if (event.key === 'Escape' && branches.filter) {
      event.preventDefault()
      branches.filter = ''
    }
  }

  /** Focuses the filter field (Cmd/Ctrl+Shift+F in the repository view). */
  export function focusFilter() {
    filterInput?.focus()
    filterInput?.select()
  }

  /** Remote URLs to show: the fetch URL, and the push URL if it differs. */
  function urlLines(fetch: string[], push: string[]): string[] {
    const lines = fetch.map((u) => u)
    for (const u of push) if (!fetch.includes(u)) lines.push(`push: ${u}`)
    return lines
  }
</script>

<nav class="sidebar" aria-label="Repository navigation">
  <div class="head">
    <div class="repo-name" title={repo}>{name}</div>
    <ul class="entries">
      <li>
        <button
          class="entry"
          aria-current={mode === 'changes' ? 'page' : undefined}
          title="Local Changes ({shortcutLabel('changes')})"
          onclick={() => onshow('changes')}
        >
          <Icon name="file-pen" />
          <span class="entry-label">{localChangesLabel(changeCount)}</span>
        </button>
      </li>
      <li>
        <button
          class="entry"
          aria-current={mode === 'history' ? 'page' : undefined}
          title="All Commits ({shortcutLabel('history')})"
          onclick={() => onshow('history')}
        >
          <Icon name="git-commit-horizontal" />
          <span class="entry-label">All Commits</span>
        </button>
      </li>
    </ul>
  </div>

  <div class="top">
    <input
      bind:this={filterInput}
      bind:value={branches.filter}
      type="search"
      placeholder="Filter"
      aria-label="Filter branches, remotes and tags"
      spellcheck="false"
      onkeydown={onFilterKeydown}
    />
    <button
      class="icon"
      title="New branch"
      aria-label="New branch"
      disabled={busy || !branches.refs?.headCommit}
      onclick={() => branches.create()}
    >
      +
    </button>
  </div>

  {#if head?.kind === 'detached'}
    <div class="notice" role="status">
      <p>
        <strong>HEAD is detached</strong> at <code>{head.commit}</code>. New commits are on no
        branch.
      </p>
      <button onclick={() => branches.create()} disabled={busy}>Create a branch here</button>
    </div>
  {/if}

  {#if branches.busyLabel}
    <div class="busy" role="status">
      <span>{branches.busyLabel}…</span>
      <button onclick={() => branches.cancel()}>Cancel</button>
    </div>
  {/if}

  {#if branches.error}
    <div class="error" role="alert">
      <div class="error-head">
        <strong>{branches.error.title}</strong>
        <button class="icon" aria-label="Dismiss" onclick={() => branches.dismissError()}>×</button>
      </div>
      <pre>{branches.error.message}</pre>
    </div>
  {/if}

  <!-- One focus stop for the whole tree; arrow keys move the active row. -->
  <div
    bind:this={tree}
    class="tree"
    role="tree"
    aria-label="Branches, remotes and tags"
    aria-busy={busy}
    tabindex="0"
    aria-activedescendant={branches.focused ? rowId(branches.focused.key) : undefined}
    onkeydown={onKeydown}
    onfocus={onTreeFocus}
    onclick={onClick}
    ondblclick={onDblClick}
    oncontextmenu={onContextMenu}
  >
    {#each rows as row, index (row.key)}
      <div
        id={rowId(row.key)}
        class="row {row.kind}"
        class:focused={row.key === branches.focusedKey}
        role="treeitem"
        aria-level={row.level}
        aria-selected={row.key === branches.focusedKey}
        aria-expanded={isParent(row) ? branches.isOpen(row) : undefined}
        data-index={index}
        style:padding-left="{(Math.min(row.level, MAX_INDENT_LEVEL) - 1) * 14 + 6}px"
      >
        <!-- Rows without children keep the space, so the icons line up. -->
        <span class="twisty" aria-hidden="true">
          {#if isParent(row)}{branches.isOpen(row) ? '▾' : '▸'}{/if}
        </span>
        {#if row.kind === 'section'}
          <span class="name">{row.label}</span>
          <span class="count" aria-hidden="true">{row.count}</span>
          <span class="sr-only">{countLabel(row)}</span>
        {:else if row.kind === 'folder'}
          <span class="row-icon" aria-hidden="true">
            <Icon name={branches.isOpen(row) ? 'folder-open' : 'folder'} size={ICON_SIZE} />
          </span>
          <span class="name" title={row.path}>{row.name}</span>
          <span class="count" aria-hidden="true">{row.count}</span>
          <span class="sr-only">{countLabel(row)}</span>
        {:else if row.kind === 'branch'}
          {@const track = trackInfo(row.branch.upstream)}
          <span class="row-icon" class:current={row.branch.current} aria-hidden="true">
            <Icon name="git-branch" size={ICON_SIZE} />
          </span>
          <span class="name" class:current={row.branch.current} title={row.branch.name}>
            {row.label}
          </span>
          {#if row.branch.current}<span class="sr-only">(current branch)</span>{/if}
          {#if track}
            <span class="track" class:gone={row.branch.upstream?.gone} title={track.label}>
              <span aria-hidden="true">{track.text}</span>
              <span class="sr-only">{track.label}</span>
            </span>
          {/if}
        {:else if row.kind === 'remote'}
          <span class="row-icon" aria-hidden="true"><Icon name="cloud" size={ICON_SIZE} /></span>
          <span class="remote-info">
            <span class="name">{row.remote.name}</span>
            {#each urlLines(row.remote.fetchUrls, row.remote.pushUrls) as url (url)}
              <span class="url" title={url}>{url}</span>
            {/each}
          </span>
        {:else if row.kind === 'remoteBranch'}
          <span class="row-icon" aria-hidden="true">
            <Icon name="git-branch" size={ICON_SIZE} />
          </span>
          <span class="name" title={row.branch.shortName}>{row.label}</span>
        {:else if row.kind === 'tag'}
          <span class="row-icon" aria-hidden="true"><Icon name="tag" size={ICON_SIZE} /></span>
          <span
            class="name"
            title={row.tag.annotated ? `${row.tag.name} (annotated)` : row.tag.name}
          >
            {row.tag.name}
          </span>
        {:else if row.kind === 'stash'}
          <span class="row-icon" aria-hidden="true"><Icon name="archive" size={ICON_SIZE} /></span>
          <span class="name" title={row.stash.message}>{row.stash.message}</span>
          <span class="count">{formatTime(row.stash.time)}</span>
        {:else if row.kind === 'worktree'}
          <span class="row-icon" aria-hidden="true">
            <Icon name="folder-tree" size={ICON_SIZE} />
          </span>
          <span class="remote-info">
            <span class="name" class:current={isThisRepo(row.worktree.path)}>
              {row.worktree.branch ?? `detached at ${row.worktree.head?.slice(0, 7) ?? '?'}`}
            </span>
            <span class="url" title={row.worktree.path}>
              {row.worktree.path}{row.worktree.main ? ' (main)' : ''}{row.worktree.prunable
                ? ' (missing)'
                : ''}{row.worktree.locked !== null ? ' (locked)' : ''}
            </span>
          </span>
        {:else if row.kind === 'more'}
          <span class="muted">{row.hidden} more. Use the filter to find them.</span>
        {/if}
      </div>
    {/each}
    {#if !branches.refs && branches.loading}
      <p class="muted pad">Loading…</p>
    {/if}
  </div>
</nav>

{#if menu}
  <ContextMenu items={menu.items} x={menu.x} y={menu.y} label={menu.label} onclose={closeMenu} />
{/if}

<style>
  .sidebar {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--color-surface);
    border-right: 1px solid var(--color-border);
    font-size: var(--font-size-md);
  }

  .head {
    padding: var(--space-2);
    border-bottom: 1px solid var(--color-border);
  }

  .repo-name {
    margin-bottom: var(--space-1);
    padding: 0 var(--space-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14px;
    font-weight: 600;
  }

  .entries {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .sidebar .entry {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    min-height: var(--row-height);
    padding: 2px var(--space-2);
    font-size: var(--font-size-md);
    text-align: left;
    background: none;
    border: 0;
    border-radius: 6px;
  }

  .sidebar .entry:hover {
    background: var(--color-hover);
  }

  .sidebar .entry[aria-current='page'] {
    font-weight: 600;
    background: var(--color-selection);
  }

  .entry-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .top {
    display: flex;
    gap: var(--space-1);
    padding: var(--space-2);
  }

  input {
    flex: 1;
    min-width: 0;
    padding: 2px var(--space-2);
    font: inherit;
    color: inherit;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
  }

  button {
    padding: 1px var(--space-2);
    font: inherit;
    font-size: var(--font-size-sm);
    color: inherit;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .icon {
    min-width: 26px;
  }

  .notice,
  .busy,
  .error {
    margin: 0 var(--space-2) var(--space-2);
    padding: var(--space-2);
    font-size: var(--font-size-sm);
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
  }

  .notice p {
    margin: 0 0 var(--space-2);
  }

  .busy {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .error {
    border-color: var(--color-danger);
  }

  .error-head {
    display: flex;
    justify-content: space-between;
    color: var(--color-danger);
  }

  .error pre {
    margin: var(--space-1) 0 0;
    max-height: 160px;
    overflow: auto;
    white-space: pre-wrap;
    font-family: var(--font-mono);
    font-size: 11px;
  }

  .tree {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding-bottom: var(--space-2);
  }

  .tree:focus-visible {
    outline-offset: -2px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    min-height: 22px;
    padding-right: var(--space-2);
    cursor: default;
    user-select: none;
  }

  .row.focused {
    background: var(--color-selection);
  }

  .tree:not(:focus) .row.focused {
    background: color-mix(in srgb, var(--color-selection) 60%, transparent);
  }

  .row.section {
    margin-top: var(--space-2);
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--color-text-muted);
  }

  .twisty {
    width: 12px;
    text-align: center;
    font-size: 10px;
  }

  .row-icon {
    display: inline-flex;
    flex: none;
    color: var(--color-text-muted);
  }

  .row-icon.current {
    color: var(--color-accent);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name.current {
    font-weight: 600;
  }

  .remote-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    padding: 2px 0;
  }

  .url {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
    color: var(--color-text-muted);
  }

  .count,
  .track {
    font-size: 11px;
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .track.gone {
    color: var(--color-danger);
  }

  .muted {
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .pad {
    padding: 0 var(--space-3);
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
</style>
