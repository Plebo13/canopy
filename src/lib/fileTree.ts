/**
 * Pure helpers for the file tree: build the tree from flat paths, list the visible rows
 * and compute selections. The `FileTree` component renders what these functions return.
 */

import type { ChangeKind } from './api/history'
import type { EntryState } from './api/worktree'
import type { IconName } from './icons'

/** The change of a file, for the status badge. Files without a change have no status. */
export type TreeStatus = Exclude<EntryState, 'unmodified'>

/** One input line: a file, or a folder whose children may load later. */
export interface TreeEntry {
  /** Full path from the repository root. `/` and `\` both separate folders. */
  path: string
  status?: TreeStatus
  /** The old path of a renamed or copied file. */
  oldPath?: string | null
  /** A folder entry. Needed only for folders that load later or are empty. */
  folder?: boolean
  /** For a folder entry: false while the children are not loaded yet. Default: true. */
  loaded?: boolean
  /** For a folder entry: the message of a failed load, shown in the tree. */
  error?: string | null
  /**
   * For a folder entry: the folder has more entries than the list shows. The tree adds a
   * note after the last child. A folder entry with the path `''` stands for the top folder.
   */
  truncated?: boolean
}

export interface FileNode {
  kind: 'file'
  /** The last segment of the path. */
  name: string
  /** Normalized path (always `/`). Folder keys use the same form. */
  path: string
  /** The path as the caller gave it. Selections use this. */
  id: string
  status: TreeStatus | undefined
  oldPath: string | null
  entry: TreeEntry
}

export interface FolderNode {
  kind: 'folder'
  name: string
  /** Normalized path. The root has the path ''. */
  path: string
  children: TreeNode[]
  /** False until the children arrive. The tree then shows a loading row. */
  loaded: boolean
  error: string | null
  /** The children are only the first part of the folder. */
  truncated: boolean
}

export type TreeNode = FileNode | FolderNode

/** Splits a path at `/` and `\`, without empty segments (`a//b/`, a leading `/`). */
export function splitPath(path: string): string[] {
  return path.split(/[\\/]+/).filter((segment) => segment !== '')
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })

/** Natural order, with plain string order as the tie breaker so the result is stable. */
const byName = (a: TreeNode, b: TreeNode) =>
  collator.compare(a.name, b.name) || (a.name < b.name ? -1 : a.name > b.name ? 1 : 0)

/** Folders first, then files. */
function sortNode(folder: FolderNode) {
  const folders = folder.children.filter((c) => c.kind === 'folder').sort(byName)
  const files = folder.children.filter((c) => c.kind === 'file').sort(byName)
  folder.children = [...folders, ...files]
  for (const child of folders) sortNode(child as FolderNode)
}

/**
 * Builds the tree. Folders come before files, each group in natural order. A file keeps its
 * status. Folders in the input stay unloaded until `loaded` is not false. Entries without
 * a path are ignored.
 */
export function buildTree(entries: readonly TreeEntry[]): FolderNode {
  const root: FolderNode = {
    kind: 'folder',
    name: '',
    path: '',
    children: [],
    loaded: true,
    error: null,
    truncated: false,
  }
  // One map for all folders, so a lookup costs one step and not one per level.
  const folders = new Map<string, FolderNode>([['', root]])

  const folderAt = (segments: string[]): FolderNode => {
    let parent = root
    let key = ''
    for (const name of segments) {
      key = key === '' ? name : `${key}/${name}`
      let folder = folders.get(key)
      if (!folder) {
        folder = {
          kind: 'folder',
          name,
          path: key,
          children: [],
          loaded: true,
          error: null,
          truncated: false,
        }
        folders.set(key, folder)
        parent.children.push(folder)
      }
      parent = folder
    }
    return parent
  }

  for (const entry of entries) {
    const segments = splitPath(entry.path)
    if (segments.length === 0) {
      // Only the top folder has no name. Other entries without a path are ignored.
      if (entry.folder) root.truncated = entry.truncated === true
      continue
    }
    if (entry.folder) {
      const folder = folderAt(segments)
      folder.loaded = entry.loaded !== false
      folder.error = entry.error ?? null
      folder.truncated = entry.truncated === true
      continue
    }
    const name = segments[segments.length - 1]
    const parent = folderAt(segments.slice(0, -1))
    parent.children.push({
      kind: 'file',
      name,
      path: segments.join('/'),
      id: entry.path,
      status: entry.status,
      oldPath: entry.oldPath ?? null,
      entry,
    })
  }
  sortNode(root)
  return root
}

/**
 * The entries after the children of a lazy folder arrived. The folder becomes loaded and
 * its error is cleared. `children` use full paths. Pure: the input is not changed.
 */
export function withChildren(
  entries: readonly TreeEntry[],
  folderPath: string,
  children: readonly TreeEntry[],
): TreeEntry[] {
  const key = splitPath(folderPath).join('/')
  let found = false
  const next = entries.map((entry) => {
    if (entry.folder && splitPath(entry.path).join('/') === key) {
      found = true
      return { ...entry, loaded: true, error: null }
    }
    return entry
  })
  if (!found) next.push({ path: key, folder: true, loaded: true })
  return [...next, ...children]
}

/** The entries after a folder failed to load. The folder stays unloaded and shows `message`. */
export function withLoadError(
  entries: readonly TreeEntry[],
  folderPath: string,
  message: string,
): TreeEntry[] {
  const key = splitPath(folderPath).join('/')
  return entries.map((entry) =>
    entry.folder && splitPath(entry.path).join('/') === key
      ? { ...entry, loaded: false, error: message }
      : entry,
  )
}

/** True if some folder is not loaded yet. The list mode cannot show those. */
export const hasLazyFolders = (entries: readonly TreeEntry[]) =>
  entries.some((entry) => entry.folder && entry.loaded === false)

/** One visible row of the tree. */
export type TreeRow =
  | { kind: 'folder'; key: string; node: FolderNode; depth: number; expanded: boolean; pos: Pos }
  | { kind: 'file'; key: string; node: FileNode; depth: number; pos: Pos }
  | { kind: 'loading'; key: string; folder: FolderNode; depth: number }
  | { kind: 'error'; key: string; folder: FolderNode; depth: number }
  | { kind: 'truncated'; key: string; folder: FolderNode; depth: number }

/** Position among the siblings, for `aria-posinset` and `aria-setsize`. */
export interface Pos {
  index: number
  size: number
}

export type FocusableRow = Extract<TreeRow, { kind: 'folder' | 'file' }>
export const isFocusable = (row: TreeRow): row is FocusableRow =>
  row.kind === 'folder' || row.kind === 'file'

export const folderKey = (path: string) => `d:${path}`
export const fileKey = (id: string) => `f:${id}`

/**
 * The rows to show, in order. A folder is expanded when `isExpanded` says so. An expanded
 * folder that is not loaded gets a loading row (or an error row after a failed load). A
 * truncated folder gets a note row after its last child, also the top folder.
 */
export function flattenTree(
  root: FolderNode,
  isExpanded: (folder: FolderNode) => boolean,
): TreeRow[] {
  const rows: TreeRow[] = []
  const visit = (folder: FolderNode, depth: number) => {
    const size = folder.children.length
    folder.children.forEach((child, index) => {
      const pos = { index: index + 1, size }
      if (child.kind === 'file') {
        rows.push({ kind: 'file', key: fileKey(child.id), node: child, depth, pos })
        return
      }
      const expanded = isExpanded(child)
      rows.push({ kind: 'folder', key: folderKey(child.path), node: child, depth, expanded, pos })
      if (!expanded) return
      if (!child.loaded) {
        rows.push(
          child.error
            ? { kind: 'error', key: `e:${child.path}`, folder: child, depth: depth + 1 }
            : { kind: 'loading', key: `l:${child.path}`, folder: child, depth: depth + 1 },
        )
      } else {
        visit(child, depth + 1)
      }
    })
    if (folder.truncated) {
      rows.push({ kind: 'truncated', key: `t:${folder.path}`, folder, depth })
    }
  }
  visit(root, 0)
  return rows
}

/** The files of a list mode: every file, sorted by path, with the folder part first. */
export function flattenList(root: FolderNode): FileNode[] {
  const files: FileNode[] = []
  const visit = (folder: FolderNode) => {
    for (const child of folder.children) {
      if (child.kind === 'file') files.push(child)
      else visit(child)
    }
  }
  visit(root)
  return files.sort((a, b) => collator.compare(a.path, b.path) || (a.path < b.path ? -1 : 1))
}

/** The ids of all loaded files in a node. A file gives its own id. */
export function filesUnder(node: TreeNode): string[] {
  if (node.kind === 'file') return [node.id]
  const ids: string[] = []
  const visit = (folder: FolderNode) => {
    for (const child of folder.children) {
      if (child.kind === 'file') ids.push(child.id)
      else visit(child)
    }
  }
  visit(node)
  return ids
}

/** Whether all, some or none of the files of a folder are selected. */
export function selectionState(
  node: TreeNode,
  selected: ReadonlySet<string>,
): 'all' | 'some' | 'none' {
  const ids = filesUnder(node)
  const count = ids.filter((id) => selected.has(id)).length
  if (count === 0) return 'none'
  return count === ids.length ? 'all' : 'some'
}

export type SelectMode = 'single' | 'toggle' | 'range'

/**
 * The selection after a click or key on row `index`. A folder stands for all files in it.
 * `anchor` is the row where a range starts. Rows that are not files or folders count for
 * nothing. Pure: returns a new set.
 */
export function selectRows(
  rows: readonly TreeRow[],
  selected: ReadonlySet<string>,
  index: number,
  mode: SelectMode,
  anchor: number,
): Set<string> {
  const idsOf = (row: TreeRow | undefined) => (row && isFocusable(row) ? filesUnder(row.node) : [])
  if (mode === 'single') return new Set(idsOf(rows[index]))
  if (mode === 'toggle') {
    const ids = idsOf(rows[index])
    const next = new Set(selected)
    const allIn = ids.length > 0 && ids.every((id) => next.has(id))
    for (const id of ids) {
      if (allIn) next.delete(id)
      else next.add(id)
    }
    return next
  }
  const [from, to] = anchor <= index ? [anchor, index] : [index, anchor]
  const next = new Set<string>()
  for (let i = Math.max(0, from); i <= Math.min(rows.length - 1, to); i++) {
    for (const id of idsOf(rows[i])) next.add(id)
  }
  return next
}

/** Index of the row of the parent folder of row `index`, or -1 at the top level. */
export function parentIndex(rows: readonly TreeRow[], index: number): number {
  const depth = rows[index]?.depth ?? 0
  for (let i = index - 1; i >= 0; i--) {
    if (rows[i].kind === 'folder' && rows[i].depth < depth) return i
  }
  return -1
}

/** The first focusable row after `from` whose name starts with `text` (type-ahead). Wraps around. */
export function findByPrefix(rows: readonly TreeRow[], from: number, text: string): number {
  const prefix = text.toLowerCase()
  const n = rows.length
  for (let step = 1; step <= n; step++) {
    const i = (from + step) % n
    const row = rows[i]
    if (isFocusable(row) && row.node.name.toLowerCase().startsWith(prefix)) return i
  }
  return -1
}

/** The icon of the status badge. The shape tells the status, so colour is never the only cue. */
export const STATUS_ICONS: Record<TreeStatus, IconName> = {
  added: 'file-plus',
  modified: 'file-pen',
  typeChanged: 'file-pen',
  deleted: 'file-minus',
  renamed: 'arrow-right',
  copied: 'file-plus',
  unmerged: 'triangle-alert',
  untracked: 'file-question',
}

/** The colour group of a status. It names the `--color-status-*` tokens. */
export type StatusTone = 'added' | 'modified' | 'deleted' | 'renamed' | 'conflicted' | 'untracked'

export const STATUS_TONES: Record<TreeStatus, StatusTone> = {
  added: 'added',
  copied: 'added',
  modified: 'modified',
  typeChanged: 'modified',
  deleted: 'deleted',
  renamed: 'renamed',
  unmerged: 'conflicted',
  untracked: 'untracked',
}

/** The status of a file in a working tree status entry. `unmodified` gives no status. */
export function fromEntryState(state: EntryState): TreeStatus | undefined {
  return state === 'unmodified' ? undefined : state
}

/** The status of a file in a commit. `other` gives no status. */
export function fromChangeKind(kind: ChangeKind): TreeStatus | undefined {
  return kind === 'other' ? undefined : kind
}
