/** A local avatar: initials on a colour made from the email. No network, no Gravatar. */

/** Up to two letters or digits for a name: the first of the first word and of the last word. */
export function initials(name: string): string {
  const words = name
    .trim()
    .split(/[\s._-]+/)
    .filter((word) => /[\p{L}\p{N}]/u.test(word))
  if (words.length === 0) return '?'
  const first = (word: string) => Array.from(word.replace(/^[^\p{L}\p{N}]+/u, ''))[0] ?? ''
  const letters = words.length === 1 ? [first(words[0])] : [first(words[0]), first(words.at(-1)!)]
  return letters.join('').toLocaleUpperCase()
}

/** A hue from 0 to 359 that is the same for the same text. Case does not matter. */
export function avatarHue(seed: string): number {
  let hash = 2166136261 // FNV-1a
  for (const char of seed.trim().toLowerCase()) {
    hash ^= char.codePointAt(0)!
    hash = Math.imul(hash, 16777619)
  }
  return (hash >>> 0) % 360
}

/**
 * The background colour for a hue. The lightness is low, so white text on it has a
 * contrast ratio of at least 4.5 for every hue, in the light and in the dark theme.
 */
export const avatarColor = (hue: number): string => `hsl(${hue} 45% 30%)`
