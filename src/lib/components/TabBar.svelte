<script lang="ts">
  import { repos } from '../stores/repos.svelte'
  import { panelId } from '../tabs'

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
        {tab.name}
      </button>
      <button
        class="close"
        tabindex="-1"
        aria-label="Close {tab.name}"
        onclick={() => repos.close(tab.path)}
      >
        ×
      </button>
    </div>
  {/each}
</div>

<style>
  .tab-bar {
    display: flex;
    gap: 1px;
    overflow-x: auto;
    background: var(--color-surface);
    border-bottom: 1px solid var(--color-border);
  }

  .tab {
    display: flex;
    align-items: center;
    flex-shrink: 0;
    max-width: 220px;
    border-bottom: 2px solid transparent;
    color: var(--color-text-muted);
  }

  .tab.active {
    color: var(--color-text);
    background: var(--color-bg);
    border-bottom-color: var(--color-accent);
  }

  .tab:hover {
    color: var(--color-text);
  }

  button {
    font: inherit;
    color: inherit;
    background: none;
    border: 0;
    cursor: pointer;
  }

  [role='tab'] {
    padding: var(--space-2) var(--space-3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .close {
    margin-right: var(--space-1);
    padding: 0 var(--space-1);
    border-radius: 4px;
    line-height: 1.4;
    visibility: hidden;
  }

  .tab:hover .close,
  .tab.active .close {
    visibility: visible;
  }

  .close:hover {
    background: var(--color-border);
  }
</style>
