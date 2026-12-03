import { invoke } from '@tauri-apps/api/core'
import type { ChangeKind, Commit } from './history'
import type { ApplyOutcome, Sequence } from './operations'
import type { RepoPath } from './worktree'

/** A commit in the history of one file (see `FileCommit` in Rust). */
export interface FileCommit extends Commit {
  /** The path of the file in this commit. */
  path: string
  /** The path before, if this commit renamed or copied the file. */
  oldPath: string | null
  change: ChangeKind
}

export interface FileLogPage {
  commits: FileCommit[]
  done: boolean
}

export interface BlameCommit {
  hash: string
  authorName: string
  authorEmail: string
  authorTime: number
  summary: string
  uncommitted: boolean
  filename: string
}

export interface BlameLine {
  /** Index into `Blame.commits`. */
  commit: number
  line: number
  origLine: number
  text: string
}

export interface Blame {
  commits: BlameCommit[]
  lines: BlameLine[]
  truncated: boolean
}

/** The versions of a conflicted file. Text uses LF line ends. */
export interface ConflictFile {
  base: string | null
  ours: string | null
  theirs: string | null
  working: string | null
  hasBase: boolean
  hasOurs: boolean
  hasTheirs: boolean
  binary: boolean
  crlf: boolean
}

export type Side = 'ours' | 'theirs'

/** The last commit on one side that changed the conflicted file. */
export interface SideCommit {
  hash: string
  subject: string
  author: string
  /** Author time, Unix time in seconds. */
  time: number
}

/** One side of a conflicted file (see `ConflictSide` in Rust). */
export interface ConflictSide {
  /**
   * Branch names, or the short hash if no branch points at the side. A ref
   * name can contain `,`, so the names are not joined.
   */
  label: string[]
  change: 'modified' | 'added' | 'deleted'
  lastCommit: SideCommit | null
}

export interface ConflictSides {
  operation: Sequence
  /** The current branch, `HEAD`. */
  ours: ConflictSide
  /** The commit that is merged, cherry-picked or reverted. */
  theirs: ConflictSide
}

export const fileLogOpen = (repo: string, path: string) =>
  invoke<number>('file_log_open', { repo, path })

export const fileLogNext = (id: number, count: number) =>
  invoke<FileLogPage>('file_log_next', { id, count })

export const fileLogClose = (id: number) => invoke<void>('file_log_close', { id })

/** `commit: null` blames the file in the working tree. */
export const blame = (repo: string, path: string, commit: string | null) =>
  invoke<Blame>('blame', { repo, path, commit })

export const conflictFile = (repo: string, path: RepoPath) =>
  invoke<ConflictFile>('conflict_file', { repo, path })

export const conflictSides = (repo: string, path: RepoPath) =>
  invoke<ConflictSides>('conflict_sides', { repo, path })

export const saveResolution = (
  repo: string,
  path: RepoPath,
  text: string,
  crlf: boolean,
  markResolved: boolean,
) => invoke<void>('save_resolution', { repo, path, text, crlf, markResolved })

export const resolveSide = (repo: string, path: RepoPath, side: Side) =>
  invoke<void>('resolve_side', { repo, path, side })

export const continueSequence = (repo: string, sequence: string, opId: number) =>
  invoke<void>('continue_sequence', { repo, sequence, opId })

/**
 * Opens the user's merge tool (`git mergetool`) on one conflicted file and
 * waits until it closes. Without `merge.tool`, fails with the code
 * `mergeToolNotConfigured`.
 */
export const openMergeTool = (repo: string, path: RepoPath, opId: number) =>
  invoke<ApplyOutcome>('open_merge_tool', { repo, path, opId })
