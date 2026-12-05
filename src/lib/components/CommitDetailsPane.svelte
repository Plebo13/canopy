<script lang="ts">
  import { untrack } from 'svelte'
  import type { FileChange } from '../api/history'
  import { fromChangeKind, type FileNode, type TreeEntry, type TreeNode } from '../fileTree'
  import { formatTime, hasSeparateCommitter, shortHash, splitMessage } from '../history'
  import { fileMenuItems, type OpenHandler } from '../openIn'
  import { tabForKey } from '../tabList'
  import type { DetailsTab, History } from '../stores/history.svelte'
  import { settings } from '../stores/settings.svelte'
  import { TreeAt } from '../stores/treeAt.svelte'
  import { TRUNCATED_NOTE } from '../treeAt'
  import Avatar from './Avatar.svelte'
  import DiffView from './DiffView.svelte'
  import FileBlobView from './FileBlobView.svelte'
  import FileTree from './FileTree.svelte'
  import RefBadges from './RefBadges.svelte'
  import Splitter from './Splitter.svelte'

  let {
    history,
    onhistory,
    onblame,
    onopenin,
  }: {
    history: History
    /** Opens the history of a file. */
    onhistory?: (path: string) => void
    /** Opens the blame of a file at the selected commit. */
    onblame?: (path: string) => void
    /** Opens a file in another program ("Open in"). It opens the file in the working tree. */
    onopenin?: OpenHandler
  } = $props()

  /** The context menu of a file in either tree. The program opens the file in the working tree. */
  const fileMenu = $derived(
    onopenin &&
      ((file: FileNode) => fileMenuItems(file.path, onopenin, { hasEditor: settings.hasEditor })),
  )

  /**
   * The menu of a file in the Changes tab. A file that the commit deleted is not in the
   * working tree, so the programs could not open it. The File Tree tab does not know the
   * working tree, so `fileMenu` keeps the entries on there.
   */
  const changesMenu = $derived(
    onopenin &&
      ((file: FileNode) =>
        fileMenuItems(file.path, onopenin, {
          hasEditor: settings.hasEditor,
          exists: file.status !== 'deleted',
        })),
  )

  /** The tabs, in order. */
  const TABS: { id: DetailsTab; label: string }[] = [
    { id: 'commit', label: 'Commit' },
    { id: 'changes', label: 'Changes' },
    { id: 'tree', label: 'File Tree' },
  ]

  const ids = `details-${Math.random().toString(36).slice(2)}-`
  const tabId = (id: DetailsTab) => `${ids}tab-${id}`
  const panelId = (id: DetailsTab) => `${ids}panel-${id}`

  const commit = $derived(history.selectedCommit)
  const details = $derived(
    history.details && history.details.hash === commit?.hash ? history.details : null,
  )
  const message = $derived(details ? splitMessage(details.message) : null)

  // Pane size. `Splitter` loads and saves it.
  let treeWidth = $state(280)

  let tablist: HTMLDivElement | undefined = $state()

  /** Arrow keys, Home and End move between the tabs and select the focused one. */
  function onTabKeydown(event: KeyboardEvent) {
    const current = TABS.findIndex((tab) => tab.id === history.detailsTab)
    const next = tabForKey(event.key, current, TABS.length)
    if (next === null) return
    event.preventDefault()
    history.detailsTab = TABS[next].id
    tablist?.querySelector<HTMLElement>(`#${CSS.escape(tabId(TABS[next].id))}`)?.focus()
  }

  const entries: TreeEntry[] = $derived(
    (details?.files ?? []).map((file) => ({
      path: file.path,
      status: fromChangeKind(file.kind),
      oldPath: file.oldPath,
    })),
  )
  const filesByPath = $derived(
    new Map<string, FileChange>((details?.files ?? []).map((file) => [file.path, file])),
  )

  // The tree selection follows the file of the diff, also when another commit is selected.
  let selected = $state<ReadonlySet<string>>(new Set())
  $effect(() => {
    const path = history.selectedPath
    untrack(() => (selected = path === null ? new Set() : new Set([path])))
  })

  /** Moving the focus to a file shows its diff. A folder does not change the diff. */
  function onfocuschange(node: TreeNode | null) {
    if (node?.kind !== 'file') return
    const file = filesByPath.get(node.id)
    if (file && file.path !== history.selectedPath) history.selectFile(file)
  }

  const openFile = (node: FileNode) => onfocuschange(node)

  // The File Tree tab: the files of the commit, loaded one folder at a time.
  const treeAt = $derived(new TreeAt(history.repo))
  // The tab loads when it is shown, and again when another commit is selected.
  $effect(() => {
    if (history.detailsTab !== 'tree' || !commit) return
    const hash = commit.hash
    untrack(() => void treeAt.show(hash))
  })

  let treeSelected = $state<ReadonlySet<string>>(new Set())
  $effect(() => {
    const path = treeAt.selectedPath
    untrack(() => (treeSelected = path === null ? new Set() : new Set([path])))
  })

  /** Moving the focus to a file shows its content. A folder does not change it. */
  function onTreeFocus(node: TreeNode | null) {
    if (node?.kind === 'file') treeAt.select(node.id)
  }
</script>

<section class="details" aria-label="Commit details">
  {#if !commit}
    <p class="muted empty">Select a commit to see its details.</p>
  {:else}
    <header class="head">
      <Avatar name={commit.authorName} email={commit.authorEmail} size={36} />
      <div class="head-text">
        <div class="subject-line">
          <h2 dir="auto" title={message?.subject ?? commit.subject}>
            {message?.subject ?? commit.subject}
          </h2>
          {#if commit.refs.length > 0}
            <div class="refs"><RefBadges refs={commit.refs} /></div>
          {/if}
        </div>
        <p class="meta">
          <span class="author" dir="auto" title="{commit.authorName} <{commit.authorEmail}>">
            {commit.authorName}
          </span>
          <code title={commit.hash}>{shortHash(commit.hash)}</code>
          <time datetime={new Date(commit.authorTime * 1000).toISOString()}>
            {formatTime(commit.authorTime)}
          </time>
        </p>
      </div>
    </header>

    <div class="tabs" role="tablist" aria-label="Commit details" bind:this={tablist}>
      {#each TABS as tab (tab.id)}
        {@const active = history.detailsTab === tab.id}
        <button
          type="button"
          role="tab"
          id={tabId(tab.id)}
          aria-selected={active}
          aria-controls={panelId(tab.id)}
          tabindex={active ? 0 : -1}
          onclick={() => (history.detailsTab = tab.id)}
          onkeydown={onTabKeydown}
        >
          {tab.label}
        </button>
      {/each}
    </div>

    <div
      class="panel commit-tab"
      role="tabpanel"
      id={panelId('commit')}
      aria-labelledby={tabId('commit')}
      tabindex="0"
      hidden={history.detailsTab !== 'commit'}
    >
      <dl>
        <dt>Commit</dt>
        <dd><code class="selectable">{commit.hash}</code></dd>
        <dt>Author</dt>
        <dd dir="auto">
          {commit.authorName} &lt;{commit.authorEmail}&gt; · {formatTime(commit.authorTime)}
        </dd>
        {#if hasSeparateCommitter(commit)}
          <dt>Committer</dt>
          <dd>
            {commit.committerName} &lt;{commit.committerEmail}&gt; · {formatTime(commit.commitTime)}
          </dd>
        {/if}
        {#if commit.parents.length > 0}
          <dt>{commit.parents.length > 1 ? 'Parents' : 'Parent'}</dt>
          <dd class="parents">
            {#each commit.parents as parent (parent)}
              <button
                type="button"
                class="link"
                title="Select parent commit {parent}"
                onclick={() => history.selectHash(parent)}
              >
                <code>{shortHash(parent)}</code>
              </button>
            {/each}
          </dd>
        {/if}
      </dl>

      {#if history.detailsError}
        <p class="error" role="alert">{history.detailsError}</p>
      {:else if !details}
        <p class="muted">Loading…</p>
      {:else}
        <pre class="message selectable" dir="auto">{details.message.trimEnd()}</pre>
      {/if}
    </div>

    <div
      class="panel changes-tab"
      role="tabpanel"
      id={panelId('changes')}
      aria-labelledby={tabId('changes')}
      hidden={history.detailsTab !== 'changes'}
    >
      <div class="tree-pane" style:width="{treeWidth}px">
        {#if history.detailsError}
          <p class="error" role="alert">{history.detailsError}</p>
        {:else if !details}
          <p class="muted note">Loading…</p>
        {:else}
          <div class="tree">
            <FileTree
              {entries}
              label="Files changed in {shortHash(commit.hash)}"
              bind:selected
              focusId={history.selectedPath}
              empty="This commit changes no files."
              menuItems={changesMenu}
              {onfocuschange}
              onopen={openFile}
            />
          </div>
          <p class="summary muted">
            {details.files.length}{details.filesTruncated ? '+' : ''}
            {details.files.length === 1 ? 'file' : 'files'} changed{commit.parents.length > 1
              ? ' (compared to the first parent)'
              : ''}
            {#if details.filesTruncated}
              <br />Only the first {details.files.length} files are shown.
            {/if}
          </p>
        {/if}
      </div>
      <Splitter
        bind:size={treeWidth}
        min={160}
        max={640}
        storageKey="details-tree"
        label="Resize the file tree"
      />
      <div class="diff">
        <DiffView
          file={history.selectedFile}
          diff={history.diff}
          error={history.diffError}
          {onhistory}
          {onblame}
        />
      </div>
    </div>

    <div
      class="panel changes-tab"
      role="tabpanel"
      id={panelId('tree')}
      aria-labelledby={tabId('tree')}
      hidden={history.detailsTab !== 'tree'}
    >
      <div class="tree-pane" style:width="{treeWidth}px">
        {#if treeAt.error}
          <div class="error note" role="alert">
            <p>{treeAt.error}</p>
            <button type="button" onclick={() => void treeAt.show(commit.hash)}>Retry</button>
          </div>
        {:else if treeAt.entries.length === 0 && treeAt.loading}
          <p class="muted note">Loading…</p>
        {:else}
          <div class="tree" aria-busy={treeAt.loading}>
            <FileTree
              entries={treeAt.entries}
              label="Files of {shortHash(commit.hash)}"
              bind:selected={treeSelected}
              defaultExpanded={false}
              focusId={treeAt.selectedPath}
              empty="This commit has no files."
              truncatedNote={TRUNCATED_NOTE}
              menuItems={fileMenu}
              onexpand={(dir) => void treeAt.loadFolder(dir)}
              ontoggle={(dir, expanded) => treeAt.setExpanded(dir, expanded)}
              onfocuschange={onTreeFocus}
              onopen={(node) => treeAt.select(node.id)}
            />
          </div>
        {/if}
      </div>
      <Splitter
        bind:size={treeWidth}
        min={160}
        max={640}
        storageKey="details-tree"
        label="Resize the file tree"
      />
      <div class="diff">
        <FileBlobView
          path={treeAt.selectedPath}
          entry={treeAt.selectedEntry}
          blob={treeAt.blob}
          loading={treeAt.blobLoading}
          error={treeAt.blobError}
          vanished={treeAt.vanished}
          {onhistory}
          {onblame}
          onretry={() => treeAt.retryBlob()}
        />
      </div>
    </div>
  {/if}
</section>

<style>
  .details {
    height: 100%;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .empty {
    padding: var(--space-3) var(--space-4);
  }

  .head {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-4);
  }

  .head-text {
    flex: 1;
    min-width: 0;
  }

  .subject-line {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  h2 {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 15px;
  }

  .refs {
    flex: none;
    display: flex;
    gap: var(--space-1);
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--space-3);
    margin: 2px 0 0;
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  .author {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-text);
  }

  .tabs {
    flex: none;
    display: flex;
    gap: var(--space-1);
    padding: 0 var(--space-3);
    border-bottom: 1px solid var(--color-border);
  }

  .tabs button {
    padding: var(--space-1) var(--space-3);
    font: inherit;
    font-size: var(--font-size-md);
    color: var(--color-text-muted);
    background: none;
    border: 0;
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
    cursor: pointer;
  }

  .tabs button:hover {
    color: var(--color-text);
  }

  .tabs button[aria-selected='true'] {
    color: var(--color-text);
    font-weight: 600;
    border-bottom-color: var(--color-focus);
  }

  .tabs button:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: -2px;
    border-radius: 4px;
  }

  .panel {
    flex: 1;
    min-height: 0;
  }

  .panel[hidden] {
    display: none;
  }

  .commit-tab {
    overflow: auto;
    padding: var(--space-3) var(--space-4);
  }

  .changes-tab {
    display: flex;
  }

  .tree-pane {
    flex: none;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .tree {
    flex: 1;
    min-height: 0;
  }

  .summary {
    flex: none;
    margin: 0;
    padding: var(--space-1) var(--space-3);
    font-size: var(--font-size-sm);
    border-top: 1px solid var(--color-border);
  }

  .note,
  .tree-pane > .error {
    padding: var(--space-3);
  }

  .tree-pane > .error p {
    margin: 0 0 var(--space-2);
  }

  .tree-pane > .error button {
    padding: 1px var(--space-2);
    font: inherit;
    color: var(--color-text);
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  .tree-pane > .error button:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 1px;
  }

  .diff {
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 2px var(--space-3);
    margin: 0 0 var(--space-3);
    font-size: var(--font-size-sm);
  }

  dt {
    color: var(--color-text-muted);
  }

  dd {
    margin: 0;
  }

  .parents {
    display: flex;
    gap: var(--space-2);
  }

  .link {
    padding: 0;
    font: inherit;
    color: var(--color-focus);
    background: none;
    border: 0;
    cursor: pointer;
  }

  .link:hover {
    text-decoration: underline;
  }

  .link:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 1px;
  }

  .message {
    margin: 0;
    font-family: inherit;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .selectable {
    user-select: text;
  }

  .muted {
    color: var(--color-text-muted);
  }

  .error {
    color: var(--color-danger);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
