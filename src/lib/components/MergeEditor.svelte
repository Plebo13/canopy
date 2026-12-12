<script lang="ts">
  import type { Extension } from '@codemirror/state'
  import { untrack } from 'svelte'
  import { openModal } from '../focus'
  import { canHighlight } from '../highlight'
  import { alignLine, anchors, type Pick } from '../mergeEditor'
  import {
    createResultPane,
    createSidePane,
    lineCount,
    lineToY,
    yToLine,
    type PaneView,
    type ResultPane,
  } from '../mergeView'
  import { bindingText, SHORTCUTS, scopedShortcutFor, type ShortcutId } from '../shortcuts'
  import type { Resolution } from '../stores/resolution.svelte'
  import { isMac } from '../stores/shortcuts.svelte'
  import Icon from './Icon.svelte'
  import Splitter from './Splitter.svelte'

  let {
    resolution,
    onclose,
    language,
  }: {
    resolution: Resolution
    /** The dialog is closed. Remove the component. */
    onclose: () => void
    /**
     * Loads a CodeMirror language extension for a file (syntax highlighting,
     * issue SH-1). Without it, the panes show plain text.
     */
    language?: (path: string) => Promise<Extension | null>
  } = $props()

  const model = $derived(resolution.model)
  const conflict = $derived(model?.conflicts[resolution.active] ?? null)
  const picks = $derived(resolution.merge?.blocks[resolution.active]?.picks ?? [])
  const hasBase = $derived(model?.base != null)

  let dialog: HTMLDialogElement | undefined = $state()
  let leftHost: HTMLElement | undefined = $state()
  let baseHost: HTMLElement | undefined = $state()
  let rightHost: HTMLElement | undefined = $state()
  let resultHost: HTMLElement | undefined = $state()
  let takeButtons: Partial<Record<Pick, HTMLButtonElement>> = $state({})

  let panes = $state.raw<{
    left: PaneView
    base: PaneView | null
    right: PaneView
    result: ResultPane
  } | null>(null)

  let innerHeight = $state(800)
  let topHeight = $state(300)
  /** The result after the last save without "resolved", to show a note. */
  let savedMerge = $state.raw<unknown>(null)

  const keyText = (id: ShortcutId) => {
    const shortcut = SHORTCUTS.find((s) => s.id === id)
    return shortcut ? bindingText(shortcut.keys[0], isMac) : ''
  }

  $effect(() => {
    if (dialog && !dialog.open) openModal(dialog)
  })

  // Create the panes once. The model does not change while the editor is open.
  $effect(() => {
    if (!model || !leftHost || !rightHost || !resultHost) return
    const { left, right, base } = model
    const merge = untrack(() => resolution.merge)
    if (!merge) return
    const select = (index: number) => resolution.select(index)
    const enter = (kind: Pick) => (index: number) => {
      resolution.select(index)
      takeButtons[kind]?.focus()
    }
    const created = {
      left: createSidePane(leftHost, {
        pane: left,
        kind: 'left',
        label: 'Left: ours',
        onSelect: select,
        onEnter: enter('ours'),
      }),
      base:
        base && baseHost
          ? createSidePane(baseHost, {
              pane: base,
              kind: 'base',
              label: 'Base: common ancestor',
              onSelect: select,
              onEnter: enter('base'),
            })
          : null,
      right: createSidePane(rightHost, {
        pane: right,
        kind: 'right',
        label: 'Right: theirs',
        onSelect: select,
        onEnter: enter('theirs'),
      }),
      result: createResultPane(resultHost, {
        doc: merge.doc,
        blocks: merge.blocks,
        label: 'Result, you can edit it',
        onSelect: select,
        onEdit: (changes) => resolution.edit(changes),
      }),
    }
    const all = Object.values(created).filter((p): p is PaneView => p !== null)
    const listeners = all.map((pane) => {
      const onScroll = () => {
        if (ignored.delete(pane.view)) return
        syncFrom(pane)
      }
      pane.view.scrollDOM.addEventListener('scroll', onScroll, { passive: true })
      return () => pane.view.scrollDOM.removeEventListener('scroll', onScroll)
    })
    panes = created
    return () => {
      for (const remove of listeners) remove()
      for (const pane of all) pane.destroy()
      panes = null
    }
  })

  // A language extension for the file, when one is given (issue SH-1). It is
  // not set for a file that is too large to highlight, and it is taken away
  // when the setting is turned off.
  $effect(() => {
    const current = panes
    if (!current) return
    const m = model
    const size = Math.max(
      m?.left.text.length ?? 0,
      m?.right.text.length ?? 0,
      m?.base?.text.length ?? 0,
    )
    if (!language || !canHighlight(size)) {
      for (const pane of visible(current)) pane.setLanguage([])
      return
    }
    let cancelled = false
    void language(resolution.path.path)
      .then((ext) => {
        if (cancelled || !ext) return
        for (const pane of visible(current)) pane.setLanguage(ext)
      })
      .catch(() => {
        // Without a language the panes show plain text.
      })
    return () => {
      cancelled = true
    }
  })

  /** The panes that are on screen. */
  function visible(current: NonNullable<typeof panes>): PaneView[] {
    return [current.left, ...(current.base ? [current.base] : []), current.right, current.result]
  }

  // The scroll events that our own scrolling causes. The panes ignore them.
  const ignored = new WeakSet<PaneView['view']>()

  function scrollTo(view: PaneView['view'], y: number) {
    const el = view.scrollDOM
    const before = el.scrollTop
    el.scrollTop = Math.max(0, y)
    if (el.scrollTop !== before) ignored.add(view)
  }

  /** Scrolls the other panes so that the conflicts line up with the pane that the user scrolls. */
  function syncFrom(source: PaneView) {
    const current = panes
    if (!current) return
    const top = yToLine(source.view, source.view.scrollDOM.scrollTop)
    const from = anchors(source.ranges(), lineCount(source.view))
    for (const pane of visible(current)) {
      if (pane === source || (pane === current.base && !resolution.showBase)) continue
      const to = anchors(pane.ranges(), lineCount(pane.view))
      scrollTo(pane.view, lineToY(pane.view, alignLine(from, to, top)))
    }
  }

  /** Shows conflict `index` in every pane, a few lines from the top. */
  function reveal(current: NonNullable<typeof panes>, index: number) {
    for (const pane of visible(current)) {
      const range = pane.ranges()[index]
      if (range) scrollTo(pane.view, lineToY(pane.view, Math.max(0, range.from - 3)))
    }
  }

  // Mark the selected conflict and bring it into view.
  $effect(() => {
    const current = panes
    const index = resolution.active
    if (!current) return
    untrack(() => {
      for (const pane of visible(current)) pane.setActive(index)
      reveal(current, index)
    })
  })

  // A choice of the user changes the text of the result. If several choices
  // came before this ran, the pane takes the whole text instead of one change.
  let lastPush = 0
  $effect(() => {
    const current = panes
    const push = resolution.push
    const merge = resolution.merge
    if (!current || !push || !merge || push.id === lastPush) return
    const missed = push.id !== lastPush + 1
    lastPush = push.id
    untrack(() => {
      const change = missed
        ? { from: 0, to: current.result.text().length, insert: merge.doc }
        : push.change
      current.result.apply(change, merge.blocks)
      current.result.setActive(resolution.active)
      // The result has a new height: line up the other panes again.
      syncFrom(current.result)
    })
  })

  // The base pane starts hidden. Measure it when it shows.
  $effect(() => {
    if (resolution.showBase) panes?.base?.view.requestMeasure()
  })

  async function close() {
    if (resolution.busy) return
    if (await resolution.confirmClose()) dialog?.close()
  }

  async function save(markResolved: boolean) {
    const ok = await resolution.save(markResolved)
    if (!ok) return
    if (markResolved) dialog?.close()
    else savedMerge = resolution.merge
  }

  const resolve = () => (resolution.remaining === 0 ? save(true) : undefined)

  function onkeydown(event: KeyboardEvent) {
    const shortcut = scopedShortcutFor(event, 'merge', isMac)
    if (!shortcut) return
    event.preventDefault()
    event.stopPropagation()
    if (resolution.busy) return
    switch (shortcut.id) {
      case 'merge-previous':
        resolution.previous()
        break
      case 'merge-next':
        resolution.next()
        break
      case 'merge-take-left':
        resolution.take('ours')
        break
      case 'merge-take-right':
        resolution.take('theirs')
        break
      case 'merge-resolve':
        void resolve()
        break
    }
  }
</script>

<svelte:window bind:innerHeight />

<!-- The dialog takes the keys of the merge editor before the panes see them (Alt+Arrow moves by word there). -->
<dialog
  bind:this={dialog}
  class="merge"
  aria-labelledby="merge-title"
  oncancel={(e) => {
    e.preventDefault()
    void close()
  }}
  onclose={() => onclose()}
  onkeydowncapture={onkeydown}
>
  <header>
    <h2 id="merge-title">
      <Icon name="git-merge" />
      <span class="path" title={resolution.path.path}>{resolution.path.path}</span>
    </h2>
    <div class="nav" role="group" aria-label="Conflicts">
      <button
        aria-label="Previous conflict ({keyText('merge-previous')})"
        title="Previous conflict ({keyText('merge-previous')})"
        disabled={resolution.active <= 0}
        onclick={() => resolution.previous()}
      >
        <Icon name="chevron-up" />
      </button>
      <span class="counter" aria-live="polite">
        {#if resolution.total > 0}
          <strong>{resolution.active + 1}/{resolution.total}</strong>
          <span class="muted">
            {resolution.remaining === 0 ? 'all resolved' : `${resolution.remaining} open`}
          </span>
        {:else}
          <span class="muted">No conflicts in the text</span>
        {/if}
      </span>
      <button
        aria-label="Next conflict ({keyText('merge-next')})"
        title="Next conflict ({keyText('merge-next')})"
        disabled={resolution.active >= resolution.total - 1}
        onclick={() => resolution.next()}
      >
        <Icon name="chevron-down" />
      </button>
    </div>
    {#if hasBase}
      <label class="toggle">
        <input type="checkbox" bind:checked={resolution.showBase} />
        Show base
      </label>
    {/if}
  </header>

  {#if resolution.error}
    <pre class="error" role="alert">{resolution.error}</pre>
  {/if}

  {#if conflict}
    <div class="actions" role="group" aria-label="Conflict {resolution.active + 1}">
      <span class="muted">Conflict {resolution.active + 1}:</span>
      <button
        bind:this={takeButtons.ours}
        class="take"
        aria-pressed={picks.includes('ours')}
        title="Take the left side ({keyText('merge-take-left')}). Take both to add the second side."
        onclick={() => resolution.take('ours')}
      >
        <Icon name="panel-left" /> Take left
      </button>
      <button
        bind:this={takeButtons.theirs}
        class="take"
        aria-pressed={picks.includes('theirs')}
        title="Take the right side ({keyText(
          'merge-take-right',
        )}). Take both to add the second side."
        onclick={() => resolution.take('theirs')}
      >
        <Icon name="panel-right" /> Take right
      </button>
      {#if conflict.base !== null}
        <button
          bind:this={takeButtons.base}
          class="take"
          aria-pressed={picks.includes('base')}
          onclick={() => resolution.take('base')}
        >
          <Icon name="rectangle-vertical" /> Take base
        </button>
      {/if}
      <button disabled={picks.length === 0} onclick={() => resolution.undo()}>
        Undo the choice
      </button>
      <span class="muted order">
        {#if picks.length === 0}
          Open. Take a side, or both.
        {:else}
          Result: {picks.join(', then ')}
        {/if}
      </span>
    </div>
  {/if}

  <div class="top" style:height="{topHeight}px">
    <section class="pane" aria-labelledby="merge-left">
      <h3 id="merge-left">
        Left: ours <span class="muted">{resolution.labels.ours}</span>
      </h3>
      <div class="host" bind:this={leftHost}></div>
    </section>
    <section class="pane" class:hidden={!resolution.showBase} aria-labelledby="merge-base">
      <h3 id="merge-base">
        Base <span class="muted">{model?.conflicts[0]?.baseLabel || 'common ancestor'}</span>
      </h3>
      <div class="host" bind:this={baseHost}></div>
    </section>
    <section class="pane" aria-labelledby="merge-right">
      <h3 id="merge-right">
        Right: theirs <span class="muted">{resolution.labels.theirs}</span>
      </h3>
      <div class="host" bind:this={rightHost}></div>
    </section>
  </div>
  <Splitter
    bind:size={topHeight}
    min={100}
    max={Math.max(100, innerHeight - 260)}
    storageKey="merge-editor-top"
    label="Resize the top panes"
    orientation="horizontal"
  />
  <section class="pane result" aria-labelledby="merge-result">
    <h3 id="merge-result">
      Result
      <span class="muted">
        {resolution.remaining === 0
          ? 'You can edit the text.'
          : 'You can edit the text. Open conflicts (red) are read-only.'}
      </span>
    </h3>
    <div class="host" bind:this={resultHost}></div>
  </section>

  <footer>
    <div class="group">
      <button
        disabled={resolution.busy || !resolution.hasChanges()}
        title="Take back every choice and edit"
        onclick={() => resolution.startOver()}
      >
        Start over
      </button>
      <button
        disabled={resolution.busy}
        title="Save the text to the file. The file is not staged."
        onclick={() => save(false)}
      >
        Save without resolving
      </button>
      {#if savedMerge === resolution.merge}
        <span class="muted" role="status">Saved. The file is not marked as resolved.</span>
      {/if}
    </div>
    <div class="group">
      <button disabled={resolution.busy} onclick={() => close()}>Cancel</button>
      {#if resolution.remaining > 0}
        <button disabled={resolution.busy} onclick={() => save(true)}> Stage with markers… </button>
      {/if}
      <button
        class="primary"
        disabled={resolution.busy || resolution.remaining > 0}
        title={resolution.remaining > 0
          ? `${resolution.remaining} ${resolution.remaining === 1 ? 'conflict is' : 'conflicts are'} open`
          : `Save and mark the file as resolved (${keyText('merge-resolve')})`}
        onclick={() => save(true)}
      >
        {resolution.busy ? 'Saving…' : 'Resolve'}
      </button>
    </div>
  </footer>
</dialog>

<style>
  dialog.merge {
    width: 100vw;
    height: 100vh;
    max-width: none;
    max-height: none;
    margin: 0;
    padding: 0;
    color: var(--color-text);
    background: var(--color-bg);
    border: 0;
  }

  dialog.merge[open] {
    display: flex;
    flex-direction: column;
  }

  dialog.merge::backdrop {
    background: rgb(0 0 0 / 40%);
  }

  header,
  .actions,
  footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2) var(--space-3);
    padding: var(--space-2) var(--space-3);
    background: var(--color-surface);
  }

  header {
    border-bottom: 1px solid var(--color-border);
  }

  h2 {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: 14px;
  }

  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .nav {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .counter {
    min-width: 9em;
    text-align: center;
  }

  .toggle {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }

  .actions {
    border-bottom: 1px solid var(--color-border);
    background: var(--color-bg);
  }

  .order {
    margin-left: auto;
  }

  .top {
    flex: none;
    display: flex;
    min-height: 0;
  }

  .pane {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .pane + .pane {
    border-left: 1px solid var(--color-border);
  }

  .pane.hidden {
    display: none;
  }

  .result {
    flex: 1;
  }

  h3 {
    margin: 0;
    padding: 2px var(--space-3);
    font-size: 12px;
    font-weight: 600;
    background: var(--color-surface);
    border-bottom: 1px solid var(--color-border);
  }

  .host {
    flex: 1;
    min-height: 0;
    min-width: 0;
  }

  footer {
    justify-content: space-between;
    border-top: 1px solid var(--color-border);
  }

  .group {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  button {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    padding: 2px var(--space-3);
    font: inherit;
    color: inherit;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  button:hover:not(:disabled) {
    background: var(--color-hover);
  }

  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  button[aria-pressed='true'] {
    background: var(--color-selection);
    border-color: var(--color-focus);
    font-weight: 600;
  }

  /* The arrow of "Take" points to the result below. */
  .take :global(svg) {
    color: var(--color-accent);
  }

  .primary {
    color: var(--color-on-accent);
    background: var(--color-accent);
    border-color: var(--color-accent);
  }

  .primary:hover:not(:disabled) {
    background: var(--color-accent);
    filter: brightness(1.1);
  }

  .error {
    max-height: 30vh;
    overflow: auto;
    margin: 0;
    padding: var(--space-2) var(--space-3);
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    color: var(--color-danger);
    white-space: pre-wrap;
    background: var(--color-bg);
    border-bottom: 1px solid var(--color-danger);
    user-select: text;
  }

  .muted {
    font-size: var(--font-size-sm);
    font-weight: 400;
    color: var(--color-text-muted);
  }
</style>
