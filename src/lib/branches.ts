import type { LocalBranch, Refs, Remote, RemoteBranch, Tag, Upstream } from './api/branches'
import type { StashEntry, Worktree } from './api/operations'

export type SectionId = 'branches' | 'remotes' | 'tags' | 'stashes' | 'worktrees'

/** One row of the sidebar tree. `level` is the tree depth, starting at 1. */
export type Row =
  | { kind: 'section'; key: string; level: 1; id: SectionId; label: string; count: number }
  | { kind: 'branch'; key: string; level: 2; branch: LocalBranch }
  | { kind: 'remote'; key: string; level: 2; remote: Remote }
  | { kind: 'remoteBranch'; key: string; level: 3; branch: RemoteBranch }
  | { kind: 'tag'; key: string; level: 2; tag: Tag }
  | { kind: 'stash'; key: string; level: 2; stash: StashEntry }
  | { kind: 'worktree'; key: string; level: 2; worktree: Worktree }
  /** Rows left out because the list is long. */
  | { kind: 'more'; key: string; level: 2 | 3; hidden: number }

/** Rows that can be collapsed. */
export type ParentRow = Extract<Row, { kind: 'section' | 'remote' }>

/** Rows per list at most. The filter finds the rest. */
export const MAX_ROWS_PER_LIST = 500

/** Lists that start collapsed. */
export const DEFAULT_COLLAPSED = ['section:tags']

/** Stash entries and worktrees, read next to the refs. */
export interface Extras {
  stashes: StashEntry[]
  worktrees: Worktree[]
}

const NO_EXTRAS: Extras = { stashes: [], worktrees: [] }

export const isParent = (row: Row): row is ParentRow =>
  row.kind === 'section' || row.kind === 'remote'

/**
 * Builds the sidebar rows. With a filter, only matching names show (case is
 * ignored), and every list is open.
 */
export function buildRows(
  refs: Refs,
  filter: string,
  collapsed: ReadonlySet<string>,
  extras: Extras = NO_EXTRAS,
  max = MAX_ROWS_PER_LIST,
): Row[] {
  const query = filter.trim().toLowerCase()
  const matches = (name: string) => query === '' || name.toLowerCase().includes(query)
  const open = (key: string) => query !== '' || !collapsed.has(key)
  const rows: Row[] = []

  const capped = <T>(items: T[], level: 2 | 3, key: string, toRow: (item: T) => Row) => {
    for (const item of items.slice(0, max)) rows.push(toRow(item))
    if (items.length > max)
      rows.push({ kind: 'more', key: `more:${key}`, level, hidden: items.length - max })
  }

  const branches = refs.branches.filter((b) => matches(b.name))
  rows.push(section('branches', 'Branches', branches.length))
  if (open('section:branches')) {
    capped(branches, 2, 'branches', (branch) => ({
      kind: 'branch',
      key: `branch:${branch.refname}`,
      level: 2,
      branch,
    }))
  }

  const remotes = refs.remotes
    .map((remote) => ({
      remote,
      branches: matches(remote.name)
        ? remote.branches
        : remote.branches.filter((b) => matches(b.name)),
    }))
    .filter(({ remote, branches }) => query === '' || branches.length > 0 || matches(remote.name))
  rows.push(section('remotes', 'Remotes', remotes.length))
  if (open('section:remotes')) {
    for (const { remote, branches } of remotes) {
      const key = `remote:${remote.name}`
      rows.push({ kind: 'remote', key, level: 2, remote })
      if (open(key)) {
        capped(branches, 3, key, (branch) => ({
          kind: 'remoteBranch',
          key: `rref:${branch.refname}`,
          level: 3,
          branch,
        }))
      }
    }
  }

  const tags = refs.tags.filter((t) => matches(t.name))
  rows.push(section('tags', 'Tags', tags.length))
  if (open('section:tags')) {
    capped(tags, 2, 'tags', (tag) => ({ kind: 'tag', key: `tag:${tag.refname}`, level: 2, tag }))
  }

  const stashes = extras.stashes.filter((s) => matches(s.message))
  rows.push(section('stashes', 'Stashes', stashes.length))
  if (open('section:stashes')) {
    capped(stashes, 2, 'stashes', (stash) => ({
      kind: 'stash',
      key: `stash:${stash.commit}`,
      level: 2,
      stash,
    }))
  }

  // Only the main worktree: the list says nothing new, so it is left out.
  if (extras.worktrees.length > 1) {
    const trees = extras.worktrees.filter((w) => matches(w.path) || matches(w.branch ?? ''))
    rows.push(section('worktrees', 'Worktrees', trees.length))
    if (open('section:worktrees')) {
      capped(trees, 2, 'worktrees', (worktree) => ({
        kind: 'worktree',
        key: `worktree:${worktree.path}`,
        level: 2,
        worktree,
      }))
    }
  }
  return rows
}

function section(id: SectionId, label: string, count: number): Row {
  return { kind: 'section', key: `section:${id}`, level: 1, id, label, count }
}

/** The index of the row's parent (for the Left key), or -1 for a top row. */
export function parentIndex(rows: Row[], index: number): number {
  const level = rows[index]?.level ?? 1
  for (let i = index - 1; i >= 0; i--) {
    if (rows[i].level < level) return i
  }
  return -1
}

/** Short text and a spoken label for ahead/behind, or `null` when in sync. */
export function trackInfo(upstream: Upstream | null): { text: string; label: string } | null {
  if (!upstream) return null
  if (upstream.gone) {
    return { text: 'gone', label: `The upstream ${upstream.name} no longer exists` }
  }
  const parts: string[] = []
  const labels: string[] = []
  if (upstream.ahead > 0) {
    parts.push(`↑${upstream.ahead}`)
    labels.push(`${upstream.ahead} ahead of`)
  }
  if (upstream.behind > 0) {
    parts.push(`↓${upstream.behind}`)
    labels.push(`${upstream.behind} behind`)
  }
  if (parts.length === 0) return null
  return { text: parts.join(' '), label: `${labels.join(' and ')} ${upstream.name}` }
}

/** What a checkout of a remote branch does. */
export type RemoteCheckout =
  /** A local branch already tracks it: check that one out. */
  | { kind: 'local'; name: string }
  /** No local branch has the name: create one that tracks it. */
  | { kind: 'create'; name: string }
  /** A local branch with the name tracks something else: ask for a name. */
  | { kind: 'ask'; name: string }

export function remoteCheckout(refs: Refs, branch: RemoteBranch): RemoteCheckout {
  const tracking = refs.branches.find((b) => b.upstream?.refname === branch.refname)
  if (tracking) return { kind: 'local', name: tracking.name }
  const taken = refs.branches.some((b) => b.name === branch.name)
  return { kind: taken ? 'ask' : 'create', name: branch.name }
}

/** The commit a row points to, if it has one. */
export function rowCommit(row: Row): string | null {
  switch (row.kind) {
    case 'branch':
    case 'remoteBranch':
      return row.branch.commit
    case 'tag':
      return row.tag.commit
    case 'worktree':
      return row.worktree.head
    default:
      return null
  }
}
