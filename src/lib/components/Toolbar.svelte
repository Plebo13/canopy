<script lang="ts">
  import type { Badge } from '../navigation'
  import { shortcutLabel } from '../stores/shortcuts.svelte'
  import type { IconName } from '../icons'
  import Icon from './Icon.svelte'

  let {
    name,
    path,
    branch,
    detached,
    pull,
    push,
    busy,
    canBranch,
    onfetch,
    onpull,
    onpush,
    onstash,
    onbranch,
    onmore,
    onbranchmenu,
    onopenin,
  }: {
    /** The repository name, shown in the center. */
    name: string
    /** The full path, shown as a tooltip on the name. */
    path: string
    /** The current branch, or the text for a detached HEAD. */
    branch: string
    detached: boolean
    pull: Badge | null
    push: Badge | null
    /** A change is running: the actions that change the repository are off. */
    busy: boolean
    /** A new branch can start here (the repository has a commit). */
    canBranch: boolean
    onfetch: () => void
    onpull: () => void
    onpush: () => void
    onstash: () => void
    /** The Branch button: create a new branch. */
    onbranch: () => void
    /** The More button. The menu opens below the element. */
    onmore: (anchor: HTMLElement) => void
    /** The branch name in the center. The menu opens below the element. */
    onbranchmenu: (anchor: HTMLElement) => void
    /** The Open in button. The menu opens below the element. */
    onopenin: (anchor: HTMLElement) => void
  } = $props()

  let pushButton: HTMLButtonElement | undefined = $state()

  /** The Push button, so the remote menu can open below it. */
  export function pushAnchor(): HTMLElement | undefined {
    return pushButton
  }
</script>

{#snippet button(
  icon: IconName,
  label: string,
  title: string,
  click: () => void,
  disabled: boolean,
  badge: Badge | null,
)}
  <button class="tool" {title} {disabled} onclick={click}>
    <span class="glyph">
      <Icon name={icon} size={20} />
      {#if badge}<span class="badge" aria-hidden="true">{badge.text}</span>{/if}
    </span>
    <span class="label">{label}</span>
    {#if badge}<span class="sr-only">, {badge.label}</span>{/if}
  </button>
{/snippet}

<div class="toolbar">
  <div class="group" role="group" aria-label="Remote actions">
    {@render button(
      'refresh-cw',
      'Fetch',
      `Fetch from all remotes (${shortcutLabel('fetch')})`,
      onfetch,
      busy,
      null,
    )}
    {@render button(
      'arrow-down-to-line',
      'Pull',
      `Pull into the current branch (${shortcutLabel('pull')})`,
      onpull,
      busy,
      pull,
    )}
    <!-- Push is a separate element: the remote menu opens below it. -->
    <button
      bind:this={pushButton}
      class="tool"
      title="Push the current branch ({shortcutLabel('push')})"
      disabled={busy}
      onclick={onpush}
    >
      <span class="glyph">
        <Icon name="arrow-up-from-line" size={20} />
        {#if push}<span class="badge" aria-hidden="true">{push.text}</span>{/if}
      </span>
      <span class="label">Push</span>
      {#if push}<span class="sr-only">, {push.label}</span>{/if}
    </button>
  </div>

  <div class="group" role="group" aria-label="Local actions">
    {@render button('archive', 'Stash', 'Stash the local changes', onstash, busy, null)}
    {@render button(
      'git-branch',
      'Branch',
      'Create a new branch',
      onbranch,
      busy || !canBranch,
      null,
    )}
  </div>

  <div class="center">
    <h1 class="name" title={path}>{name}</h1>
    <button
      class="branch"
      class:detached
      title="Current branch. Choose another branch to check it out."
      aria-haspopup="menu"
      onclick={(event) => onbranchmenu(event.currentTarget as HTMLElement)}
    >
      <Icon name="git-branch" size={14} />
      <span class="branch-name">{branch}</span>
      <Icon name="chevron-down" size={14} />
    </button>
  </div>

  <div class="group right" role="group" aria-label="More actions">
    <button
      class="tool"
      title="Open the repository in the file manager, a terminal or the editor"
      aria-haspopup="menu"
      onclick={(event) => onopenin(event.currentTarget as HTMLElement)}
    >
      <span class="glyph"><Icon name="external-link" size={20} /></span>
      <span class="label">Open in</span>
    </button>
    <button
      class="tool"
      title="More actions"
      aria-haspopup="menu"
      onclick={(event) => onmore(event.currentTarget as HTMLElement)}
    >
      <span class="glyph"><Icon name="ellipsis" size={20} /></span>
      <span class="label">More</span>
    </button>
  </div>
</div>

<style>
  .toolbar {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-height: var(--toolbar-height);
    padding: 0 var(--space-3);
    background: var(--color-surface);
    border-bottom: 1px solid var(--color-border);
  }

  .group {
    display: flex;
    gap: 2px;
  }

  /* The center takes the free space, so the name stays in the middle of the window. */
  .center {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
  }

  .name {
    margin: 0;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14px;
    font-weight: 600;
  }

  .branch {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    max-width: 100%;
    padding: 1px var(--space-2);
    font: inherit;
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
    background: none;
    border: 1px solid transparent;
    border-radius: 6px;
    cursor: pointer;
  }

  .branch:hover {
    color: var(--color-text);
    background: var(--color-hover);
    border-color: var(--color-border);
  }

  .branch.detached {
    color: var(--color-ref-tag);
  }

  .branch-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono);
  }

  .tool {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    min-width: var(--toolbar-button-width);
    height: var(--toolbar-button-height);
    padding: 0 var(--space-2);
    font: inherit;
    font-size: 11px;
    color: var(--color-text);
    background: none;
    border: 1px solid transparent;
    border-radius: 6px;
    cursor: pointer;
  }

  .tool:hover:not(:disabled) {
    background: var(--color-hover);
    border-color: var(--color-border);
  }

  .tool:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .glyph {
    position: relative;
    display: inline-flex;
  }

  .badge {
    position: absolute;
    top: -6px;
    left: 100%;
    margin-left: -6px;
    min-width: 16px;
    padding: 0 4px;
    font-size: 10px;
    font-weight: 600;
    line-height: 16px;
    text-align: center;
    font-variant-numeric: tabular-nums;
    color: var(--color-on-accent);
    background: var(--color-accent);
    border-radius: 8px;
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
