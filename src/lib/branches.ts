import type { LocalBranch, Refs, Remote, RemoteBranch, Tag, Upstream } from './api/branches'
import type { StashEntry, Worktree } from './api/operations'

export type SectionId = 'branches' | 'remotes' | 'tags' | 'stashes' | 'worktrees'

/**
 * One row of the sidebar tree. `level` is the tree depth, starting at 1. A branch name with
 * `/` in it adds one level per folder. `label` is the last part of the name, the part that
 * shows inside the folders.
 */
export type Row =
  | { kind: 'section'; key: string; level: 1; id: SectionId; label: string; count: number }
  | { kind: 'folder'; key: string; level: number; path: string; name: string; count: number }
  | { kind: 'branch'; key: string; level: number; branch: LocalBranch; label: string }
  | { kind: 'remote'; key: string; level: 2; remote: Remote }
  | { kind: 'remoteBranch'; key: string; level: number; branch: RemoteBranch; label: string }
  | { kind: 'tag'; key: string; level: 2; tag: Tag }
  | { kind: 'stash'; key: string; level: 2; stash: StashEntry }
  | { kind: 'worktree'; key: string; level: 2; worktree: Worktree }
  /** Rows left out because the list is long. */
  | { kind: 'more'; key: string; level: number; hidden: number }

/** Rows that can be collapsed. */
export type ParentRow = Extract<Row, { kind: 'section' | 'remote' | 'folder' }>

/** Rows per list at most. The filter finds the rest. */
export const MAX_ROWS_PER_LIST = 500

/** Lists that start collapsed. */
export const DEFAULT_COLLAPSED = ['section:tags']

const COLLAPSED_PREFIX = 'canopy.sidebar.collapsed.'

/** Saved keys per repository at most: a stale key must not grow the list without end. */
const MAX_SAVED_KEYS = 1000

/**
 * The saved collapsed lists and folders of a repository. Missing, invalid or unreadable
 * values give the default.
 */
export function loadCollapsed(repo: string): ReadonlySet<string> {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(COLLAPSED_PREFIX + repo) ?? 'null')
    if (Array.isArray(saved) && saved.every((key) => typeof key === 'string')) {
      // The newest keys are last. When there are too many, the oldest go.
      return new Set(saved.slice(-MAX_SAVED_KEYS))
    }
  } catch {
    // Not saved, not valid JSON or storage is blocked.
  }
  return new Set(DEFAULT_COLLAPSED)
}

/**
 * Saves the collapsed lists and folders. Storage errors are ignored: the state just does not persist.
 *
 * `folders` are the keys of the folders that exist now (see `folderKeys`). A saved folder key that
 * is not in it belongs to a folder that is gone, and is dropped. If more than the limit are left,
 * the newest are kept.
 */
export function saveCollapsed(
  repo: string,
  collapsed: ReadonlySet<string>,
  folders?: ReadonlySet<string>,
): void {
  const keys = [...collapsed]
    .filter((key) => !folders || !key.startsWith('folder:') || folders.has(key))
    .slice(-MAX_SAVED_KEYS)
  try {
    localStorage.setItem(COLLAPSED_PREFIX + repo, JSON.stringify(keys))
  } catch {
    // Storage is full or blocked.
  }
}

/** The keys of all folders of the sidebar, also of the folders inside a closed folder. */
export function folderKeys(refs: Refs): Set<string> {
  const rows = buildRows(refs, '', new Set(), NO_EXTRAS, Infinity)
  return new Set(rows.flatMap((row) => (row.kind === 'folder' ? [row.key] : [])))
}

/** Stash entries and worktrees, read next to the refs. */
export interface Extras {
  stashes: StashEntry[]
  worktrees: Worktree[]
}

const NO_EXTRAS: Extras = { stashes: [], worktrees: [] }

const COUNT_UNITS: Record<SectionId, [string, string]> = {
  branches: ['branch', 'branches'],
  remotes: ['remote', 'remotes'],
  tags: ['tag', 'tags'],
  stashes: ['stash', 'stashes'],
  worktrees: ['worktree', 'worktrees'],
}

/**
 * The count of a section or folder row as words, for a screen reader: `3 branches`. The number
 * alone would be read after the name, as in "renovate 3". A folder holds branches.
 */
export function countLabel(row: Extract<Row, { kind: 'section' | 'folder' }>): string {
  const [one, many] = COUNT_UNITS[row.kind === 'section' ? row.id : 'branches']
  return `${row.count} ${row.count === 1 ? one : many}`
}

export const isParent = (row: Row): row is ParentRow =>
  row.kind === 'section' || row.kind === 'remote' || row.kind === 'folder'

/** The part of the name that shows for a row, and the folders above it. */
function splitName(name: string): { folders: string[]; label: string } {
  const parts = name.split('/')
  // Git does not allow an empty part. If one shows up anyway, keep the name whole.
  if (parts.some((part) => part === '')) return { folders: [], label: name }
  return { folders: parts.slice(0, -1), label: parts[parts.length - 1] }
}

/** A folder of the tree that is being built. */
interface Dir {
  name: string
  path: string
  /** A `Map`, not an object: a branch can be called `constructor` or `__proto__`. */
  dirs: Map<string, Dir>
  leaves: { item: unknown; label: string }[]
  /** Branches in this folder and below. */
  count: number
}

const newDir = (name: string, path: string): Dir => ({
  name,
  path,
  dirs: new Map(),
  leaves: [],
  count: 0,
})

/**
 * Groups branch names into folders at every `/`. Folders come first, then the branches of
 * that folder, each in the order of the input. A branch and a folder can have the same name
 * (`a` and `a/b`): they are different rows with different keys.
 *
 * `scope` keeps the keys of two lists apart. It cannot contain a `:` that a path could
 * continue: Git does not allow `:` in ref names.
 */
function groupRows<T>(
  items: readonly T[],
  nameOf: (item: T) => string,
  scope: string,
  baseLevel: number,
  isOpen: (key: string) => boolean,
  toRow: (item: T, label: string, level: number) => Row,
): Row[] {
  const root = newDir('', '')
  for (const item of items) {
    const { folders, label } = splitName(nameOf(item))
    let dir = root
    let path = ''
    for (const name of folders) {
      path = path === '' ? name : `${path}/${name}`
      let next = dir.dirs.get(name)
      if (!next) {
        next = newDir(name, path)
        dir.dirs.set(name, next)
      }
      next.count++
      dir = next
    }
    dir.leaves.push({ item, label })
  }

  const rows: Row[] = []
  const emit = (dir: Dir, level: number) => {
    for (const child of dir.dirs.values()) {
      const key = `folder:${scope}:${child.path}`
      rows.push({
        kind: 'folder',
        key,
        level,
        path: child.path,
        name: child.name,
        count: child.count,
      })
      if (isOpen(key)) emit(child, level + 1)
    }
    for (const { item, label } of dir.leaves) rows.push(toRow(item as T, label, level))
  }
  emit(root, baseLevel)
  return rows
}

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

  const more = (hidden: number, level: number, key: string) => {
    if (hidden > 0) rows.push({ kind: 'more', key: `more:${key}`, level, hidden })
  }

  const capped = <T>(items: T[], level: 2 | 3, key: string, toRow: (item: T) => Row) => {
    for (const item of items.slice(0, max)) rows.push(toRow(item))
    more(items.length - max, level, key)
  }

  const branches = refs.branches.filter((b) => matches(b.name))
  rows.push(section('branches', 'Branches', branches.length))
  if (open('section:branches')) {
    rows.push(
      ...groupRows(
        branches.slice(0, max),
        (branch) => branch.name,
        'branches',
        2,
        open,
        (branch, label, level) => ({
          kind: 'branch',
          key: `branch:${branch.refname}`,
          level,
          branch,
          label,
        }),
      ),
    )
    more(branches.length - max, 2, 'branches')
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
        rows.push(
          ...groupRows(
            branches.slice(0, max),
            (branch) => branch.name,
            key,
            3,
            open,
            (branch, label, level) => ({
              kind: 'remoteBranch',
              key: `rref:${branch.refname}`,
              level,
              branch,
              label,
            }),
          ),
        )
        more(branches.length - max, 3, key)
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

/**
 * Short text and a spoken label for ahead/behind, or `null` when in sync. The text is
 * `1↓ 2↑`: commits to pull (behind), then commits to push (ahead).
 */
export function trackInfo(upstream: Upstream | null): { text: string; label: string } | null {
  if (!upstream) return null
  if (upstream.gone) {
    return { text: 'gone', label: `The upstream ${upstream.name} no longer exists` }
  }
  const { ahead, behind, name } = upstream
  if (ahead > 0 && behind > 0) {
    return {
      text: `${behind}↓ ${ahead}↑`,
      label: `${behind} behind and ${ahead} ahead of ${name}`,
    }
  }
  if (behind > 0) return { text: `${behind}↓`, label: `${behind} behind ${name}` }
  if (ahead > 0) return { text: `${ahead}↑`, label: `${ahead} ahead of ${name}` }
  return null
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
