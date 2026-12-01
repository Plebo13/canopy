/** Tab state. `active: null` means the repository manager tab. */
export interface Tabs {
  open: string[]
  active: string | null
}

/** Opens `path` in a tab (or selects its tab) and makes it active. */
export function openTab(tabs: Tabs, path: string): Tabs {
  const open = tabs.open.includes(path) ? tabs.open : [...tabs.open, path]
  return { open, active: path }
}

/**
 * Closes the tab for `path`. If it was active, the tab to its right becomes
 * active, else the one to its left, else the repository manager.
 */
export function closeTab(tabs: Tabs, path: string): Tabs {
  const index = tabs.open.indexOf(path)
  if (index === -1) return tabs
  const open = tabs.open.filter((p) => p !== path)
  if (tabs.active !== path) return { open, active: tabs.active }
  return { open, active: open[index] ?? open[index - 1] ?? null }
}

/**
 * Closes the active tab, as the tab bar's close button does. The repository
 * manager (`active: null`) is not a closable tab: `tabs` is returned unchanged.
 */
export function closeActiveTab(tabs: Tabs): Tabs {
  return tabs.active === null ? tabs : closeTab(tabs, tabs.active)
}

/**
 * Moves the selection to the next (`1`) or previous (`-1`) tab. The repository
 * manager is the first tab. The selection wraps around at both ends.
 */
export function cycleTab(tabs: Tabs, step: 1 | -1): Tabs {
  if (tabs.open.length === 0) return tabs
  const order = [null, ...tabs.open]
  const index = order.indexOf(tabs.active)
  return { ...tabs, active: order[(index + step + order.length) % order.length] }
}

/** DOM ID of the tab panel for `path` (`null` = repository manager). */
export function panelId(path: string | null): string {
  if (path === null) return 'panel-manager'
  // Paths can contain any character; encode them into a valid ID.
  return 'panel-' + Array.from(new TextEncoder().encode(path), (b) => b.toString(16)).join('')
}
