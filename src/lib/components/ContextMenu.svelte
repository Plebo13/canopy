<script lang="ts" module>
  export interface MenuItem {
    label: string
    action: () => void
    disabled?: boolean
    danger?: boolean
  }
</script>

<script lang="ts">
  import { onMount } from 'svelte'
  import { rememberFocus } from '../focus'

  let {
    items,
    x,
    y,
    label,
    onclose,
  }: { items: MenuItem[]; x: number; y: number; label: string; onclose: () => void } = $props()

  let menu: HTMLUListElement | undefined = $state()
  let active = $state(0)
  let left = $state(0)
  let top = $state(0)
  // The menu opens from the element that has the focus now.
  const restoreFocus = rememberFocus()

  onMount(() => {
    // Keep the menu inside the window.
    const rect = menu?.getBoundingClientRect()
    left = Math.max(0, Math.min(x, window.innerWidth - (rect?.width ?? 0) - 4))
    top = Math.max(0, Math.min(y, window.innerHeight - (rect?.height ?? 0) - 4))
    active = items.findIndex((i) => !i.disabled)
    menu?.focus()
  })

  function move(step: 1 | -1) {
    for (let n = 1; n <= items.length; n++) {
      const i = (active + step * n + items.length) % items.length
      if (!items[i].disabled) {
        active = i
        return
      }
    }
  }

  /** Closes the menu and gives the focus back to the element that had it before. */
  function dismiss() {
    onclose()
    restoreFocus()
  }

  function choose(item: MenuItem) {
    if (item.disabled) return
    dismiss()
    item.action()
  }

  function onKeydown(event: KeyboardEvent) {
    // The menu can sit inside a component with its own keys (Delete in the changes list).
    // While the menu has the focus, those keys must not reach it.
    event.stopPropagation()
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      move(event.key === 'ArrowDown' ? 1 : -1)
    } else if (event.key === 'Home' || event.key === 'End') {
      event.preventDefault()
      const enabled = items.flatMap((item, i) => (item.disabled ? [] : [i]))
      active = (event.key === 'Home' ? enabled[0] : enabled[enabled.length - 1]) ?? active
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault()
      if (items[active]) choose(items[active])
    } else if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault()
      dismiss()
    }
  }
</script>

<!-- A click outside closes the menu. -->
<div
  class="backdrop"
  role="presentation"
  onpointerdown={dismiss}
  oncontextmenu={(e) => {
    e.preventDefault()
    dismiss()
  }}
></div>
<ul
  bind:this={menu}
  class="menu"
  role="menu"
  aria-label={label}
  tabindex="-1"
  aria-activedescendant={active >= 0 ? `menu-item-${active}` : undefined}
  style:left="{left}px"
  style:top="{top}px"
  onkeydown={onKeydown}
>
  {#each items as item, i (item.label)}
    <!-- svelte-ignore a11y_click_events_have_key_events (the menu handles the keyboard) -->
    <li
      id="menu-item-{i}"
      role="menuitem"
      aria-disabled={item.disabled ?? false}
      class:active={i === active}
      class:danger={item.danger}
      onpointerenter={() => !item.disabled && (active = i)}
      onclick={() => choose(item)}
    >
      {item.label}
    </li>
  {/each}
</ul>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 20;
  }

  .menu {
    position: fixed;
    z-index: 21;
    min-width: 180px;
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    margin: 0;
    padding: var(--space-1) 0;
    list-style: none;
    font-size: var(--font-size-md);
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    box-shadow: 0 4px 16px rgb(0 0 0 / 20%);
  }

  .menu:focus {
    outline: none;
  }

  li {
    padding: var(--space-1) var(--space-3);
    cursor: default;
  }

  li.active {
    background: var(--color-selection);
  }

  li.danger {
    color: var(--color-danger);
  }

  li[aria-disabled='true'] {
    color: var(--color-text-muted);
    opacity: 0.6;
  }
</style>
