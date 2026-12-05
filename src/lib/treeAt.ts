/**
 * Pure helpers for the File Tree tab: turn the folder listings of a commit into
 * the entries of the shared `FileTree`, and prepare the text of a file for display.
 */

import type { TreeEntry as CommitEntry } from './api/history'
import type { TreeEntry } from './fileTree'

/** The parent folders of a path, from the top: `a/b/c.txt` gives `a` and `a/b`. */
export function ancestors(path: string | null): string[] {
  if (!path) return []
  const parts = path.split('/')
  parts.pop()
  return parts.map((_, i) => parts.slice(0, i + 1).join('/'))
}

/** The number of folders above a path. The top folder (`''`) has depth 0. */
export const depthOf = (dir: string) => (dir === '' ? 0 : dir.split('/').length)

/** The note for a folder that Git listed only in part (see `TreeListing.truncated`). */
export const TRUNCATED_NOTE = 'Only the first 50,000 entries are shown.'

/**
 * The entries for `FileTree`. `lists` has the loaded folders by path. A folder that is
 * not in `lists` stays unloaded and loads when the user opens it. `errors` has the full
 * message of a failed load by folder path. `truncated` has the paths of the folders that
 * are cut (`''` is the top folder). Links and submodules show as files.
 */
export function toTreeEntries(
  lists: ReadonlyMap<string, readonly CommitEntry[]>,
  errors: ReadonlyMap<string, string>,
  truncated: ReadonlySet<string> = new Set(),
): TreeEntry[] {
  const out: TreeEntry[] = []
  // The top folder has no entry in a list, so it gets its own.
  if (truncated.has('') && lists.has('')) out.push({ path: '', folder: true, truncated: true })
  for (const list of lists.values()) {
    for (const entry of list) {
      if (entry.kind === 'folder') {
        out.push({
          path: entry.path,
          folder: true,
          loaded: lists.has(entry.path),
          error: errors.get(entry.path) ?? null,
          ...(lists.has(entry.path) && truncated.has(entry.path) ? { truncated: true } : {}),
        })
      } else {
        out.push({ path: entry.path })
      }
    }
  }
  // A folder that failed to load is not in `lists`, but its entry is in its parent list.
  return out
}

/** A size for people: `512 B`, `1.5 KB`, `3.2 MB`. */
export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit++
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`
}

/**
 * The lines of a file. A final line break does not start a new line. A trailing `\r`
 * of a CRLF line stays in the text; the view does not show it.
 */
export function contentLines(text: string): string[] {
  if (text === '') return []
  const lines = text.split('\n')
  if (lines[lines.length - 1] === '') lines.pop()
  return lines
}
