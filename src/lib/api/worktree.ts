import { invoke } from '@tauri-apps/api/core'
import type { FileDiff } from './diff'

export type EntryState =
  | 'unmodified'
  | 'modified'
  | 'typeChanged'
  | 'added'
  | 'deleted'
  | 'renamed'
  | 'copied'
  | 'unmerged'
  | 'untracked'

export type ConflictKind =
  | 'bothDeleted'
  | 'addedByUs'
  | 'deletedByThem'
  | 'addedByThem'
  | 'deletedByUs'
  | 'bothAdded'
  | 'bothModified'

export type EntryKind =
  | { type: 'ordinary' }
  | { type: 'renamed' }
  | { type: 'copied' }
  | { type: 'unmerged'; conflict: ConflictKind }
  | { type: 'untracked' }

/** One changed file (see `StatusEntry` in Rust). */
export interface StatusEntry {
  kind: EntryKind
  path: string
  /** Exact bytes, only if the path is not valid UTF-8. */
  pathBytes?: number[]
  origPath: string | null
  origPathBytes?: number[]
  staged: EntryState
  unstaged: EntryState
  submodule: boolean
}

export interface BranchStatus {
  oid: string | null
  head: string | null
  upstream: string | null
  ahead: number | null
  behind: number | null
}

export interface Status {
  branch: BranchStatus
  entries: StatusEntry[]
  truncated: boolean
}

/** A path as the backend expects it back (see `RepoPath` in Rust). */
export interface RepoPath {
  path: string
  pathBytes?: number[]
}

export interface HunkRange {
  oldStart: number
  oldLines: number
  newStart: number
  newLines: number
}

export interface HunkSelection {
  hunk: number
  range: HunkRange
  /** Line indexes in the hunk; `null` selects the whole hunk. */
  lines: number[] | null
}

export type DiffSide = 'unstaged' | 'staged'
export type PatchAction = 'stage' | 'unstage' | 'discard'

export interface HeadInfo {
  message: string | null
  /** Remote branches that contain HEAD. */
  pushedTo: string[]
  merging: boolean
  /** A merge, cherry-pick or revert that stopped on conflicts. */
  sequence: 'merge' | 'cherryPick' | 'revert' | null
  /** The message Git prepared for the commit that ends the sequence. */
  sequenceMessage: string | null
}

export const repoPath = (entry: StatusEntry): RepoPath => ({
  path: entry.path,
  pathBytes: entry.pathBytes,
})

export const origRepoPath = (entry: StatusEntry): RepoPath | null =>
  entry.origPath === null ? null : { path: entry.origPath, pathBytes: entry.origPathBytes }

export const getStatus = (repo: string) => invoke<Status>('status', { repo })

export const worktreeDiff = (
  repo: string,
  side: DiffSide,
  path: RepoPath,
  oldPath: RepoPath | null,
  untracked: boolean,
) => invoke<FileDiff>('worktree_diff', { repo, side, path, oldPath, untracked })

export const stagePaths = (repo: string, paths: RepoPath[]) =>
  invoke<void>('stage_paths', { repo, paths })

export const unstagePaths = (repo: string, paths: RepoPath[]) =>
  invoke<void>('unstage_paths', { repo, paths })

export const discardPaths = (repo: string, tracked: RepoPath[], untracked: RepoPath[]) =>
  invoke<void>('discard_paths', { repo, tracked, untracked })

export const applySelection = (
  repo: string,
  path: RepoPath,
  untracked: boolean,
  action: PatchAction,
  selections: HunkSelection[],
) => invoke<void>('apply_selection', { repo, path, untracked, action, selections })

export const headInfo = (repo: string) => invoke<HeadInfo>('head_info', { repo })

export const commit = (repo: string, message: string, amend: boolean, opId: number | null) =>
  invoke<string>('commit', { repo, message, amend, opId })

let lastOpId = 0

/** A new ID for an operation that `cancelOperation` can stop. Unique in the app. */
export const newOpId = (): number => ++lastOpId

export const cancelOperation = (opId: number) => invoke<void>('cancel_operation', { opId })
