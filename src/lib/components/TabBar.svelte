<script lang="ts">
  import { repos } from '../stores/repos.svelte'
  import { panelId } from '../tabs'
  import Icon from './Icon.svelte'

  let bar: HTMLDivElement | undefined = $state()

  const tabs = $derived(
    repos.tabs.open.map((path) => ({ path, name: repos.entry(path)?.name ?? path })),
  )

  function select(path: string | null) {
    if (path === null) repos.showManager()
    else repos.open(path)
  }

  /** Arrow keys move between tabs; Delete closes the focused repository tab. */
  function onKeydown(event: KeyboardEvent) {
    const items = Array.from(bar?.querySelectorAll<HTMLButtonElement>('[role="tab"]') ?? [])
    const index = items.indexOf(document.activeElement as HTMLButtonElement)
    if (index === -1) return
    let next: number | null = null
    if (event.key === 'ArrowRight') next = (index + 1) % items.length
    else if (event.key === 'ArrowLeft') next = (index - 1 + items.length) % items.length
    else if (event.key === 'Home') next = 0
    else if (event.key === 'End') next = items.length - 1
    else if ((event.key === 'Delete' || event.key === 'Backspace') && index > 0) {
      event.preventDefault()
      repos.close(tabs[index - 1].path)
      return
    }
    if (next === null) return
    event.preventDefault()
    items[next].focus()
    items[next].click()
  }
</script>

<div
  class="tab-bar"
  role="tablist"
  aria-label="Open repositories"
  bind:this={bar}
  tabindex="-1"
  onkeydown={onKeydown}
>
  <div class="tab" class:active={repos.tabs.active === null}>
    <button
      role="tab"
      aria-selected={repos.tabs.active === null}
      aria-controls={panelId(null)}
      tabindex={repos.tabs.active === null ? 0 : -1}
      onclick={() => select(null)}
    >
      <Icon name="folder" />
      Repositories
    </button>
  </div>
  {#each tabs as tab (tab.path)}
    {@const active = repos.tabs.active === tab.path}
    <div class="tab" class:active title={tab.path}>
      <button
        role="tab"
        aria-selected={active}
        aria-controls={panelId(tab.path)}
        tabindex={active ? 0 : -1}
        onclick={() => select(tab.path)}
      >
        <Icon name="git-branch" />
        <span class="tab-name">{tab.name}</span>
      </button>
      <button
        class="close"
        tabindex="-1"
        aria-label="Close {tab.name}"
        onclick={() => repos.close(tab.path)}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  {/each}
</div>

<style>
  .tab-bar {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    padding: var(--space-1) var(--space-2) 0;
    overflow-x: auto;
    background: var(--color-surface);
    border-bottom: 1px solid var(--color-border);
  }

  .tab {
    display: flex;
    align-items: center;
    flex-shrink: 0;
    max-width: 220px;
    margin-bottom: -1px;
    color: var(--color-text-muted);
    border: 1px solid transparent;
    border-bottom: 0;
    border-radius: 8px 8px 0 0;
  }

  .tab:hover {
    color: var(--color-text);
    background: var(--color-hover);
  }

  /* The active tab joins the toolbar below it. */
  .tab.active {
    color: var(--color-text);
    background: var(--color-bg);
    border-color: var(--color-border);
    box-shadow: inset 0 2px 0 var(--color-accent);
  }

  button {
    font: inherit;
    color: inherit;
    background: none;
    border: 0;
    cursor: pointer;
  }

  [role='tab'] {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    padding: var(--space-2) var(--space-3);
    white-space: nowrap;
  }

  .tab-name {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .close {
    display: flex;
    margin-right: var(--space-2);
    padding: 2px;
    border-radius: 4px;
    visibility: hidden;
  }

  .tab:hover .close,
  .tab.active .close,
  .close:focus-visible {
    visibility: visible;
  }

  .close:hover {
    background: var(--color-border);
  }
</style>
