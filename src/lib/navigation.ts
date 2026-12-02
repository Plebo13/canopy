/** Pure helpers for the toolbar and the sidebar entries of a repository view. */

import type { LocalBranch, Refs } from './api/branches'

/** What the main area shows: the commit history or the working tree changes. */
export type ViewMode = 'history' | 'changes'

/** A count on a toolbar button, with the text a screen reader says. */
export interface Badge {
  /** The visible text, for example `3`. */
  text: string
  /** The spoken text, for example `3 commits behind origin/main`. */
  label: string
}

const plural = (n: number) => (n === 1 ? '1 commit' : `${n} commits`)

/** The local branch that `HEAD` is on. `null` when `HEAD` is detached or the refs are not loaded. */
export function currentBranch(refs: Refs | null): LocalBranch | null {
  if (refs?.head?.kind !== 'branch') return null
  const name = refs.head.name
  return refs.branches.find((b) => b.name === name) ?? null
}

/**
 * The badge of the Pull button: how far the current branch is behind its
 * upstream. `null` when it is in sync, has no upstream, or the upstream is gone.
 */
export function pullBadge(refs: Refs | null): Badge | null {
  const upstream = currentBranch(refs)?.upstream
  if (!upstream || upstream.gone || upstream.behind <= 0) return null
  return {
    text: String(upstream.behind),
    label: `${plural(upstream.behind)} behind ${upstream.name}`,
  }
}

/** The badge of the Push button: how far the current branch is ahead of its upstream. */
export function pushBadge(refs: Refs | null): Badge | null {
  const upstream = currentBranch(refs)?.upstream
  if (!upstream || upstream.gone || upstream.ahead <= 0) return null
  return {
    text: String(upstream.ahead),
    label: `${plural(upstream.ahead)} ahead of ${upstream.name}`,
  }
}

/** The text of the sidebar entry for the working tree changes. */
export function localChangesLabel(count: number): string {
  return count > 0 ? `Local Changes (${count})` : 'Local Changes'
}

/** The entry of the branch menu in the toolbar. */
export interface BranchChoice {
  branch: LocalBranch
  /** The menu text. The current branch is marked, because a menu item has no check mark. */
  label: string
}

/** The local branches for the branch menu: current branch first, the others by name. */
export function branchChoices(refs: Refs | null): BranchChoice[] {
  if (!refs) return []
  const sorted = [...refs.branches].sort((a, b) =>
    a.current === b.current ? a.name.localeCompare(b.name) : a.current ? -1 : 1,
  )
  return sorted.map((branch) => ({
    branch,
    label: branch.current ? `${branch.name} (current)` : branch.name,
  }))
}
