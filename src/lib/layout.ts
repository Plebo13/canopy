/** Pane sizes: clamping and saving. Pure helpers, used by `Splitter.svelte`. */

export interface SizeLimits {
  min: number
  max: number
}

const KEY_PREFIX = 'canopy.pane.'

/** The localStorage key of a pane. */
export const paneKey = (key: string): string => KEY_PREFIX + key

/**
 * Round `size` and keep it between `min` and `max`. A value that is not a finite
 * number gives `fallback` (also clamped). If `max` is below `min`, `min` wins.
 */
export function clampSize(size: number, { min, max }: SizeLimits, fallback = min): number {
  const value = Number.isFinite(size) ? size : fallback
  const upper = Math.max(min, max)
  return Math.min(upper, Math.max(min, Math.round(value)))
}

/** Read the saved size of a pane. Missing, invalid or unreadable values give `fallback`. */
export function loadSize(key: string, limits: SizeLimits, fallback: number): number {
  try {
    const saved = localStorage.getItem(paneKey(key))
    // Number('') is 0 and Number(null) is 0: check the text first.
    if (saved === null || !/^\d+(\.\d+)?$/.test(saved.trim())) return clampSize(fallback, limits)
    return clampSize(Number(saved), limits, fallback)
  } catch {
    return clampSize(fallback, limits)
  }
}

/** Save the size of a pane. Storage errors are ignored: the size just does not persist. */
export function saveSize(key: string, size: number): void {
  try {
    localStorage.setItem(paneKey(key), String(Math.round(size)))
  } catch {
    // Storage is full or blocked.
  }
}

/** Step sizes for the keyboard: arrow keys move a small step, with Shift a large one. */
export const KEY_STEP = 16
export const KEY_STEP_LARGE = 64

/**
 * The new size after a key press, or `null` if the key does not move the splitter.
 * `edge` is the side of the pane that the splitter is on: `end` for a pane that is
 * left of (or above) the splitter, `start` for a pane that is right of (or below) it.
 * `orientation` is the direction of the pane layout: `vertical` splits left from right.
 */
export function sizeForKey(
  key: string,
  size: number,
  limits: SizeLimits,
  options: { orientation: 'vertical' | 'horizontal'; edge: 'start' | 'end'; large?: boolean },
): number | null {
  const step = options.large ? KEY_STEP_LARGE : KEY_STEP
  // Positive: the splitter moves right or down.
  const growsWithPositive = options.edge === 'end' ? 1 : -1
  let delta: number
  switch (key) {
    case 'Home':
      return limits.min
    case 'End':
      return limits.max
    case 'ArrowRight':
      if (options.orientation !== 'vertical') return null
      delta = step
      break
    case 'ArrowLeft':
      if (options.orientation !== 'vertical') return null
      delta = -step
      break
    case 'ArrowDown':
      if (options.orientation !== 'horizontal') return null
      delta = step
      break
    case 'ArrowUp':
      if (options.orientation !== 'horizontal') return null
      delta = -step
      break
    default:
      return null
  }
  return clampSize(size + delta * growsWithPositive, limits)
}

/** The size after a pointer drag: `start` is the size at pointer down, `delta` the move in pixels. */
export function sizeForDrag(
  start: number,
  delta: number,
  limits: SizeLimits,
  edge: 'start' | 'end',
): number {
  return clampSize(start + (edge === 'end' ? delta : -delta), limits)
}
