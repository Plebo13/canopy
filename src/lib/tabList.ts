/** Keyboard handling for a row of tabs (WAI-ARIA tabs pattern, with automatic activation). */

/**
 * The index of the tab to select after `key`, or `null` if the key does not move.
 * Arrow keys wrap around. Home and End go to the first and the last tab.
 */
export function tabForKey(key: string, current: number, count: number): number | null {
  if (count <= 0) return null
  switch (key) {
    case 'ArrowRight':
      return (current + 1) % count
    case 'ArrowLeft':
      return (current - 1 + count) % count
    case 'Home':
      return 0
    case 'End':
      return count - 1
    default:
      return null
  }
}
