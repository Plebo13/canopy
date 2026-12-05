<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import { SvelteMap } from 'svelte/reactivity'
  import { stateLabel } from '../changes'
  import {
    buildTree,
    fileKey,
    filesUnder,
    findByPrefix,
    flattenList,
    flattenTree,
    hasLazyFolders,
    isFocusable,
    parentIndex,
    selectionState,
    selectRows,
    STATUS_ICONS,
    STATUS_TONES,
    type FileNode,
    type FolderNode,
    type SelectMode,
    type TreeEntry,
    type TreeNode,
    type TreeRow,
  } from '../fileTree'
  import { visibleRange } from '../history'
  import ContextMenu, { type MenuItem } from './ContextMenu.svelte'
  import Icon from './Icon.svelte'

  let {
    entries,
    label,
    mode = $bindable('tree'),
    selected = $bindable(new Set<string>()),
    defaultExpanded = true,
    showModeToggle = true,
    empty = 'No files.',
    truncatedNote = 'This folder shows only some of its entries.',
    focusId = null,
    rowActions,
    menuItems,
    onexpand,
    ontoggle,
    onopen,
    onfocuschange,
    ondelete,
  }: {
    /** The files, and the folders that load later. Replace the array to change the tree. */
    entries: readonly TreeEntry[]
    /** Accessible name of the tree. */
    label: string
    /** `tree` shows folders. `list` shows all files with their paths. */
    mode?: 'tree' | 'list'
    /** The ids (`entry.path`) of the selected files. A selected folder adds all its files. */
    selected?: ReadonlySet<string>
    /** Whether folders that are loaded start expanded. Folders that load later start collapsed. */
    defaultExpanded?: boolean
    /** Show the tree/list toggle. It is hidden when a folder loads later. */
    showModeToggle?: boolean
    /** Text for a tree without files. */
    empty?: string
    /** Text of the note under a folder entry that has `truncated` set. */
    truncatedNote?: string
    /**
     * The id of a file that the caller wants focused, for example after a refresh. The tree
     * moves its focus there when this value changes. It does not change the selection.
     */
    focusId?: string | null
    /** Buttons at the end of a file or folder row. They show on hover and on the focused row. */
    rowActions?: Snippet<[TreeNode]>
    /**
     * The entries of the context menu of a file. The menu opens on right click, on the
     * Menu key and on Shift+F10. A file without entries has no menu.
     */
    menuItems?: (file: FileNode) => MenuItem[]
    /** A folder that is not loaded was expanded. Load its children, then update `entries`. */
    onexpand?: (folderPath: string) => void
    /** The user opened or closed a folder. For callers that keep the open folders. */
    ontoggle?: (folderPath: string, expanded: boolean) => void
    /** Enter or double click on a file. */
    onopen?: (file: FileNode) => void
    /** The focused row changed. `null` when there is none. */
    onfocuschange?: (node: TreeNode | null) => void
    /**
     * Delete or Backspace while the tree itself has the keyboard focus. It gets the focused
     * row, never a row that the caller showed earlier. A button inside the tree, such as a
     * row action, does not trigger it. The caller must confirm a destructive action.
     */
    ondelete?: (node: TreeNode) => void
  } = $props()

  /** Row height in pixels. It matches `--row-height`; the virtual list needs the number. */
  const ROW_HEIGHT = 24
  const idPrefix = `tree-${Math.random().toString(36).slice(2)}-`
  /** The id of the hidden text that describes a folder with a `truncated` note. */
  const noteId = idPrefix + 'truncated'
  const isMac = navigator.userAgent.includes('Mac')

  let viewport: HTMLDivElement | undefined = $state()
  let scrollTop = $state(0)
  let height = $state(0)
  let menu = $state.raw<{ items: MenuItem[]; x: number; y: number; label: string } | null>(null)
  let focusKey: string | null = $state(null)
  let anchorKey: string | null = $state(null)
  /** Folders the user opened or closed. Other folders follow `defaultExpanded`. */
  const toggled = new SvelteMap<string, boolean>()

  const root = $derived(buildTree(entries))
  const lazy = $derived(hasLazyFolders(entries))
  const effectiveMode = $derived(mode === 'list' && !lazy ? 'list' : 'tree')

  const isExpanded = (folder: FolderNode) =>
    toggled.get(folder.path) ?? (folder.loaded ? defaultExpanded : false)

  const rows: TreeRow[] = $derived.by(() => {
    if (effectiveMode === 'tree') return flattenTree(root, isExpanded)
    const files = flattenList(root)
    return files.map((node, i) => ({
      kind: 'file',
      key: fileKey(node.id),
      node,
      depth: 0,
      pos: { index: i + 1, size: files.length },
    }))
  })
  const indexByKey = $derived(new Map(rows.map((row, i) => [row.key, i])))
  const focusedIndex = $derived(focusKey ? (indexByKey.get(focusKey) ?? -1) : -1)
  const range = $derived(visibleRange(scrollTop, height, ROW_HEIGHT, rows.length))
  const visible = $derived(
    rows.slice(range.start, range.end).map((row, i) => ({ row, index: range.start + i })),
  )
  /** The message of the first folder that failed to load, in full. */
  const loadError = $derived(rows.find((r) => r.kind === 'error')?.folder.error ?? null)

  // Selected files that left the tree (after a refresh) are no longer selected.
  $effect(() => {
    if (selected.size === 0) return
    const ids = new Set(filesUnder(root))
    if ([...selected].some((id) => !ids.has(id))) {
      selected = new Set([...selected].filter((id) => ids.has(id)))
    }
  })

  // Only `focusId` is tracked: the tree keeps its own focus while the caller's value stays.
  $effect(() => {
    const id = focusId
    if (id === null) return
    untrack(() => {
      const key = fileKey(id)
      const index = indexByKey.get(key)
      if (index === undefined || focusKey === key) return
      focusKey = key
      anchorKey = key
      reveal(index)
    })
  })

  function setExpanded(folder: FolderNode, expanded: boolean) {
    toggled.set(folder.path, expanded)
    ontoggle?.(folder.path, expanded)
    if (expanded && !folder.loaded) onexpand?.(folder.path)
  }

  function rowState(row: TreeRow): 'all' | 'some' | 'none' {
    if (!isFocusable(row) || selected.size === 0) return 'none'
    return row.kind === 'file'
      ? selected.has(row.node.id)
        ? 'all'
        : 'none'
      : selectionState(row.node, selected)
  }

  /** Scrolls so that row `index` is fully visible. */
  function reveal(index: number) {
    if (!viewport) return
    const top = index * ROW_HEIGHT
    if (top < viewport.scrollTop) viewport.scrollTop = top
    else if (top + ROW_HEIGHT > viewport.scrollTop + viewport.clientHeight) {
      viewport.scrollTop = top + ROW_HEIGHT - viewport.clientHeight
    }
  }

  /** Moves the focus to row `index` and changes the selection as `how` says. */
  function moveTo(index: number, how: SelectMode | 'none') {
    const row = rows[index]
    if (!row || !isFocusable(row)) return
    const anchor = anchorKey ? (indexByKey.get(anchorKey) ?? index) : index
    if (how !== 'none') selected = selectRows(rows, selected, index, how, anchor)
    if (how !== 'range') anchorKey = row.key
    if (focusKey !== row.key) {
      focusKey = row.key
      onfocuschange?.(row.node)
    }
    reveal(index)
  }

  /** The nearest focusable row from `index` in direction `step`; stays when there is none. */
  function focusable(index: number, step: 1 | -1): number {
    for (let i = index; i >= 0 && i < rows.length; i += step) {
      if (isFocusable(rows[i])) return i
    }
    return focusedIndex
  }

  function onClick(event: MouseEvent) {
    const el = (event.target as HTMLElement).closest<HTMLElement>('[data-index]')
    if (!el) return
    const index = Number(el.dataset.index)
    const row = rows[index]
    if (!row) return
    if (row.kind === 'error' && (event.target as HTMLElement).closest('button')) {
      onexpand?.(row.folder.path)
      return
    }
    if (!isFocusable(row)) return
    viewport?.focus()
    if ((event.target as HTMLElement).closest('.chevron') && row.kind === 'folder') {
      moveTo(index, 'none')
      setExpanded(row.node, !row.expanded)
      return
    }
    const toggle = isMac ? event.metaKey : event.ctrlKey
    moveTo(index, event.shiftKey ? 'range' : toggle ? 'toggle' : 'single')
  }

  function onDblClick(event: MouseEvent) {
    const el = (event.target as HTMLElement).closest<HTMLElement>('[data-index]')
    const row = el ? rows[Number(el.dataset.index)] : undefined
    if (!row || !isFocusable(row)) return
    if (row.kind === 'folder') setExpanded(row.node, !row.expanded)
    else onopen?.(row.node)
  }

  /** Opens the context menu of a file row at the place `x`, `y`. */
  function openMenu(index: number, x: number, y: number): boolean {
    const row = rows[index]
    if (!menuItems || row?.kind !== 'file') return false
    const items = menuItems(row.node)
    if (items.length === 0) return false
    menu = { items, x, y, label: `Actions for ${row.node.path}` }
    return true
  }

  function onContextMenu(event: MouseEvent) {
    const el = (event.target as HTMLElement).closest<HTMLElement>('[data-index]')
    if (!el) return
    const index = Number(el.dataset.index)
    // The menu takes the focus from here, and gives it back to the tree.
    viewport?.focus()
    const row = rows[index]
    // A right click inside a selection keeps it. Outside, it selects the file, as a click does.
    if (row?.kind === 'file' && menuItems)
      moveTo(index, selected.has(row.node.id) ? 'none' : 'single')
    if (openMenu(index, event.clientX, event.clientY)) event.preventDefault()
  }

  function closeMenu() {
    menu = null
  }

  let typed = ''
  let typedTimer: ReturnType<typeof setTimeout> | undefined

  function onKeydown(event: KeyboardEvent) {
    if (rows.length === 0) return
    const mod = isMac ? event.metaKey : event.ctrlKey
    const row = rows[focusedIndex]
    const page = Math.max(1, Math.floor(height / ROW_HEIGHT) - 1)
    const here = Math.max(0, focusedIndex)
    // Arrows select as they move. Shift extends the selection; the platform key only moves.
    const how: SelectMode | 'none' = event.shiftKey ? 'range' : mod ? 'none' : 'single'
    const go = (index: number, step: 1 | -1) => {
      event.preventDefault()
      moveTo(focusable(Math.max(0, Math.min(rows.length - 1, index)), step), how)
    }

    // The Menu key and Shift+F10 open the menu of the focused file.
    if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
      const rect = document.getElementById(idPrefix + focusedIndex)?.getBoundingClientRect()
      if (openMenu(focusedIndex, rect ? rect.left + 40 : 0, rect ? rect.bottom : 0)) {
        event.preventDefault()
      }
      return
    }

    switch (event.key) {
      case 'ArrowDown':
        return go(focusedIndex < 0 ? 0 : here + 1, 1)
      case 'ArrowUp':
        return go(focusedIndex < 0 ? 0 : here - 1, -1)
      case 'PageDown':
        return go(here + page, -1)
      case 'PageUp':
        return go(here - page, 1)
      case 'Home':
        return go(0, 1)
      case 'End':
        return go(rows.length - 1, -1)
      case 'ArrowRight':
        if (effectiveMode !== 'tree' || !row || row.kind !== 'folder') return
        event.preventDefault()
        if (!row.expanded) setExpanded(row.node, true)
        else if (row.node.error) onexpand?.(row.node.path)
        else if (
          rows[here + 1] &&
          isFocusable(rows[here + 1]) &&
          rows[here + 1].depth > row.depth
        ) {
          moveTo(here + 1, how)
        }
        return
      case 'ArrowLeft': {
        if (effectiveMode !== 'tree' || !row) return
        event.preventDefault()
        if (row.kind === 'folder' && row.expanded) setExpanded(row.node, false)
        else {
          const parent = parentIndex(rows, here)
          if (parent >= 0) moveTo(parent, how)
        }
        return
      }
      case 'Enter':
        if (!row || !isFocusable(row)) return
        event.preventDefault()
        if (row.kind === 'file') onopen?.(row.node)
        else setExpanded(row.node, !row.expanded)
        return
      case ' ':
        if (!row) return
        event.preventDefault()
        moveTo(here, 'toggle')
        return
      case 'Delete':
      case 'Backspace':
        // Only the tree itself counts. A button in a row has its own meaning for the key.
        if (!ondelete || event.target !== event.currentTarget || !row || !isFocusable(row)) return
        event.preventDefault()
        ondelete(row.node)
        return
      case 'a':
      case 'A':
        if (!mod) break
        event.preventDefault()
        selected = new Set(filesUnder(root))
        return
    }

    // Type-ahead: letters jump to the next row whose name starts with them.
    if (event.key.length === 1 && !mod && !event.altKey && event.key !== ' ') {
      typed += event.key
      clearTimeout(typedTimer)
      typedTimer = setTimeout(() => (typed = ''), 600)
      // Repeating one letter cycles through the rows that start with it.
      const same = typed.split('').every((c) => c === typed[0])
      const found = findByPrefix(rows, same ? here : here - 1, same ? typed[0] : typed)
      if (found >= 0) {
        event.preventDefault()
        moveTo(found, 'single')
      }
    }
  }

  function onFocus() {
    if (focusedIndex < 0) moveTo(focusable(0, 1), 'none')
  }

  function dirOf(path: string) {
    const i = path.lastIndexOf('/')
    return i === -1 ? '' : path.slice(0, i + 1)
  }

  const tooltip = (node: FileNode) => (node.oldPath ? `${node.oldPath} → ${node.path}` : node.path)
</script>

<div class="file-tree">
  {#if showModeToggle && !lazy}
    <div class="modes" role="group" aria-label="Show files as">
      <button
        type="button"
        class:active={effectiveMode === 'tree'}
        aria-pressed={effectiveMode === 'tree'}
        title="Tree"
        onclick={() => (mode = 'tree')}
      >
        <Icon name="folder-tree" size={14} />
        <span>Tree</span>
      </button>
      <button
        type="button"
        class:active={effectiveMode === 'list'}
        aria-pressed={effectiveMode === 'list'}
        title="List"
        onclick={() => (mode = 'list')}
      >
        <Icon name="list" size={14} />
        <span>List</span>
      </button>
    </div>
  {/if}

  {#if rows.length === 0}
    <p class="empty">{empty}</p>
  {:else}
    {#if root.truncated || entries.some((entry) => entry.truncated)}
      <span id={noteId} class="visually-hidden">{truncatedNote}</span>
    {/if}
    <!-- The role is `tree` or `listbox`, both interactive. Svelte cannot see this for a dynamic role. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      class="viewport"
      role={effectiveMode === 'tree' ? 'tree' : 'listbox'}
      tabindex="0"
      aria-label={label}
      aria-multiselectable="true"
      aria-describedby={root.truncated ? noteId : undefined}
      aria-activedescendant={focusedIndex >= 0 ? idPrefix + focusedIndex : undefined}
      bind:this={viewport}
      bind:clientHeight={height}
      onscroll={() => (scrollTop = viewport?.scrollTop ?? 0)}
      onclick={onClick}
      ondblclick={onDblClick}
      oncontextmenu={onContextMenu}
      onkeydown={onKeydown}
      onfocus={onFocus}
    >
      <div class="spacer" style:height="{rows.length * ROW_HEIGHT}px">
        {#each visible as { row, index } (row.key)}
          {#if row.kind === 'loading'}
            <div
              class="row note"
              role="none"
              data-index={index}
              style:top="{index * ROW_HEIGHT}px"
              style:height="{ROW_HEIGHT}px"
              style:padding-inline-start="calc(var(--space-2) + {row.depth} * var(--row-indent) + 16px)"
            >
              <span class="spinner" aria-hidden="true"></span>
              <span>Loading…</span>
            </div>
          {:else if row.kind === 'error'}
            <div
              class="row note error"
              role="none"
              data-index={index}
              style:top="{index * ROW_HEIGHT}px"
              style:height="{ROW_HEIGHT}px"
              style:padding-inline-start="calc(var(--space-2) + {row.depth} * var(--row-indent) + 16px)"
            >
              <Icon name="circle-alert" size={14} />
              <span class="message" title={row.folder.error}>{row.folder.error}</span>
              <button type="button" tabindex="-1">Retry</button>
            </div>
          {:else if row.kind === 'truncated'}
            <!-- The folder row (or the tree) has this text as its description. -->
            <div
              class="row note truncated"
              aria-hidden="true"
              data-index={index}
              style:top="{index * ROW_HEIGHT}px"
              style:height="{ROW_HEIGHT}px"
              style:padding-inline-start="calc(var(--space-2) + {row.depth} * var(--row-indent) + 16px)"
            >
              <Icon name="circle-alert" size={14} />
              <span class="message" title={truncatedNote}>{truncatedNote}</span>
            </div>
          {:else}
            {@const state = rowState(row)}
            {@const node = row.node}
            <div
              id={idPrefix + index}
              class="row"
              class:selected={state === 'all'}
              class:partial={state === 'some'}
              class:focused={index === focusedIndex}
              role={effectiveMode === 'tree' ? 'treeitem' : 'option'}
              aria-selected={state === 'all'}
              aria-level={effectiveMode === 'tree' ? row.depth + 1 : undefined}
              aria-posinset={row.pos.index}
              aria-setsize={row.pos.size}
              aria-expanded={row.kind === 'folder' ? row.expanded : undefined}
              aria-describedby={row.kind === 'folder' && row.node.truncated ? noteId : undefined}
              aria-busy={row.kind === 'folder' &&
              row.expanded &&
              !row.node.loaded &&
              !row.node.error
                ? true
                : undefined}
              data-index={index}
              style:top="{index * ROW_HEIGHT}px"
              style:height="{ROW_HEIGHT}px"
              style:padding-inline-start="calc(var(--space-2) + {row.depth} * var(--row-indent))"
              title={row.kind === 'file' ? tooltip(row.node) : undefined}
            >
              {#if row.kind === 'folder'}
                <span class="chevron">
                  <Icon name={row.expanded ? 'chevron-down' : 'chevron-right'} size={14} />
                </span>
                <span class="kind">
                  <Icon name={row.expanded ? 'folder-open' : 'folder'} size={16} />
                </span>
                <span class="name">{node.name}</span>
              {:else}
                <span class="chevron"></span>
                <span class="kind"><Icon name="file" size={16} /></span>
                <span class="name">
                  {#if effectiveMode === 'list'}<span class="dir">
                      {dirOf(row.node.path)}
                    </span>{/if}{node.name}
                  {#if row.node.oldPath}<span class="dir"> ← {row.node.oldPath}</span>{/if}
                </span>
                {#if row.node.status}
                  {@const status = row.node.status}
                  <span class="badge {STATUS_TONES[status]}" title={stateLabel(status)}>
                    <Icon name={STATUS_ICONS[status]} size={12} label={stateLabel(status)} />
                  </span>
                {/if}
              {/if}
              {#if rowActions}
                <!-- The buttons have their own click handlers; the row must not see these clicks. -->
                <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                <span
                  class="row-actions"
                  onclick={(e) => e.stopPropagation()}
                  ondblclick={(e) => e.stopPropagation()}
                >
                  {@render rowActions(node)}
                </span>
              {/if}
            </div>
          {/if}
        {/each}
      </div>
    </div>
    {#if loadError}
      <pre class="load-error" role="alert">{loadError}</pre>
    {/if}
  {/if}
  {#if menu}
    <ContextMenu items={menu.items} x={menu.x} y={menu.y} label={menu.label} onclose={closeMenu} />
  {/if}
</div>

<style>
  .file-tree {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }

  .modes {
    display: flex;
    gap: 2px;
    padding: var(--space-1) var(--space-2);
    border-bottom: 1px solid var(--color-border);
  }

  .modes button {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    font: inherit;
    font-size: var(--font-size-sm);
    color: inherit;
    background: none;
    border: 1px solid transparent;
    border-radius: 4px;
    cursor: pointer;
  }

  .modes button:hover {
    border-color: var(--color-border);
  }

  .modes button.active {
    background: var(--color-selection);
  }

  .viewport {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: auto;
    font-size: var(--font-size-sm);
  }

  .viewport:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: -2px;
  }

  .spacer {
    position: relative;
    min-width: max-content;
  }

  .row {
    position: absolute;
    inset-inline: 0;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding-inline-end: var(--space-2);
    white-space: nowrap;
    cursor: default;
    user-select: none;
  }

  .row.partial {
    background: var(--color-selection-inactive);
  }

  .row.selected {
    background: var(--color-selection-inactive);
  }

  .viewport:focus .row.selected {
    background: var(--color-selection);
  }

  .viewport:focus .row.focused {
    box-shadow: inset 2px 0 0 var(--color-focus);
  }

  .chevron {
    display: inline-flex;
    width: 16px;
    flex: none;
    color: var(--color-text-muted);
  }

  .kind {
    display: inline-flex;
    flex: none;
    color: var(--color-text-muted);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dir {
    color: var(--color-text-muted);
  }

  .row-actions {
    display: flex;
    flex: none;
    gap: 2px;
    visibility: hidden;
  }

  .row:hover .row-actions,
  .row.focused .row-actions {
    visibility: visible;
  }

  .badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 20px;
    height: 18px;
    border-radius: 4px;
  }

  .badge.added {
    color: var(--color-status-added);
    background: var(--color-status-added-bg);
  }

  .badge.modified {
    color: var(--color-status-modified);
    background: var(--color-status-modified-bg);
  }

  .badge.deleted {
    color: var(--color-status-deleted);
    background: var(--color-status-deleted-bg);
  }

  .badge.renamed {
    color: var(--color-status-renamed);
    background: var(--color-status-renamed-bg);
  }

  .badge.conflicted {
    color: var(--color-status-conflicted);
    background: var(--color-status-conflicted-bg);
  }

  .badge.untracked {
    color: var(--color-status-untracked);
    background: var(--color-status-untracked-bg);
  }

  .note {
    color: var(--color-text-muted);
  }

  .note.error {
    color: var(--color-danger);
  }

  .note .message {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .note button {
    font: inherit;
    font-size: var(--font-size-sm);
    color: inherit;
    background: none;
    border: 1px solid var(--color-border);
    border-radius: 4px;
    cursor: pointer;
  }

  .spinner {
    width: 12px;
    height: 12px;
    border: 2px solid var(--color-border);
    border-top-color: var(--color-accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation: none;
    }
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .empty {
    margin: 0;
    padding: var(--space-2) var(--space-3);
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  .load-error {
    margin: 0;
    max-height: 30%;
    overflow: auto;
    padding: var(--space-2) var(--space-3);
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    color: var(--color-danger);
    white-space: pre-wrap;
    border-top: 1px solid var(--color-border);
  }
</style>
