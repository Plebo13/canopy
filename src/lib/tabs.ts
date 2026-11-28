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
