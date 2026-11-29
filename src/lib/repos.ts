import type { Head, RepoEntry } from './api/repos'

/** Replaces the home folder at the start of `path` with `~`. */
export function shortenPath(path: string, home: string | null): string {
  if (!home) return path
  const base = home.replace(/[\\/]+$/, '')
  if (path === base) return '~'
  const next = path.charAt(base.length)
  if (path.startsWith(base) && (next === '/' || next === '\\')) {
    return '~' + path.slice(base.length)
  }
  return path
}

/** Sorts entries by name (case-insensitive), then by path. */
export function sortEntries(entries: readonly RepoEntry[]): RepoEntry[] {
  return [...entries].sort(
    (a, b) =>
      a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }) ||
      a.path.localeCompare(b.path),
  )
}

/** True if the entry name or path contains every word of `filter`. */
export function matchesFilter(entry: RepoEntry, filter: string): boolean {
  const words = filter.toLowerCase().split(/\s+/).filter(Boolean)
  const text = `${entry.name} ${entry.path}`.toLowerCase()
  return words.every((word) => text.includes(word))
}

/** Short text for the current branch, for example `main` or `detached at 1a2b3c4`. */
export function headLabel(head: Head): string {
  return head.kind === 'branch' ? head.name : `detached at ${head.commit}`
}

/** A path for comparison: forward slashes, no slash at the end. */
export function normalizeSlashes(path: string): string {
  return path.replace(/\\/g, '/').replace(/\/+$/, '')
}

/**
 * The folder name `git clone` would use for `url`: the last path part
 * without `.git`. For example `https://host/team/app.git` gives `app`.
 */
export function cloneFolderName(url: string): string {
  const trimmed = url
    .trim()
    .replace(/[\\/]+$/, '')
    .replace(/\.git$/, '')
  const last = trimmed.split(/[\\/:]/).pop() ?? ''
  return last.replace(/\.git$/, '')
}
