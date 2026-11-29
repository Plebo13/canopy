import { invoke } from '@tauri-apps/api/core'

export type ApplyOutcome = 'done' | 'conflicts'
export type ResetMode = 'soft' | 'mixed' | 'hard'
export type Sequence = 'merge' | 'cherryPick' | 'revert'

export interface ResetPreview {
  /** Commits on HEAD that are not on the target. */
  commitsLeft: number
  /** Tracked files with uncommitted changes. A hard reset loses them. */
  changedFiles: string[]
  filesTruncated: boolean
}

export interface StashEntry {
  index: number
  commit: string
  /** Unix time in seconds. */
  time: number
  message: string
}

export interface Worktree {
  path: string
  main: boolean
  head: string | null
  branch: string | null
  bare: boolean
  locked: string | null
  prunable: string | null
}

/** `refname` is a full ref name or a commit hash. */
export const merge = (repo: string, refname: string, noFf: boolean, opId: number) =>
  invoke<ApplyOutcome>('merge', { repo, refname, noFf, opId })

export const cherryPick = (repo: string, commit: string, opId: number) =>
  invoke<ApplyOutcome>('cherry_pick', { repo, commit, opId })

export const revert = (repo: string, commit: string, opId: number) =>
  invoke<ApplyOutcome>('revert', { repo, commit, opId })

export const abortSequence = (repo: string, sequence: Sequence) =>
  invoke<void>('abort_sequence', { repo, sequence })

export const resetPreview = (repo: string, commit: string) =>
  invoke<ResetPreview>('reset_preview', { repo, commit })

export const reset = (repo: string, commit: string, mode: ResetMode) =>
  invoke<void>('reset', { repo, commit, mode })

export const stashList = (repo: string) => invoke<StashEntry[]>('stash_list', { repo })

/** Resolves `false` if there was nothing to stash. */
export const stashPush = (repo: string, message: string | null, includeUntracked: boolean) =>
  invoke<boolean>('stash_push', { repo, message, includeUntracked })

export const stashApply = (repo: string, entry: StashEntry, pop: boolean) =>
  invoke<ApplyOutcome>('stash_apply', { repo, index: entry.index, commit: entry.commit, pop })

export const stashDrop = (repo: string, entry: StashEntry) =>
  invoke<void>('stash_drop', { repo, index: entry.index, commit: entry.commit })

export const listWorktrees = (repo: string) => invoke<Worktree[]>('worktrees', { repo })

export const addWorktree = (
  repo: string,
  path: string,
  branch: { existing: string } | { name: string; start: string },
) =>
  invoke<string>('add_worktree', {
    repo,
    path,
    branch: 'existing' in branch ? branch.existing : null,
    newBranch: 'name' in branch ? branch.name : null,
    start: 'start' in branch ? branch.start : null,
  })

/** Without `force`, a worktree with changes fails with the code `worktreeDirty`. */
export const removeWorktree = (repo: string, path: string, force: boolean) =>
  invoke<void>('remove_worktree', { repo, path, force })

export const pruneWorktrees = (repo: string) => invoke<void>('prune_worktrees', { repo })
