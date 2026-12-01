import { invoke } from '@tauri-apps/api/core'

export type RefKind = 'head' | 'branch' | 'remote' | 'tag' | 'other'

export interface RefLabel {
  kind: RefKind
  name: string
  /** True for the branch that HEAD points to, and for a detached HEAD. */
  current: boolean
}

export interface Commit {
  hash: string
  parents: string[]
  authorName: string
  authorEmail: string
  /** Unix time in seconds. */
  authorTime: number
  committerName: string
  committerEmail: string
  /** Unix time in seconds. */
  commitTime: number
  subject: string
  refs: RefLabel[]
}

export interface LogPage {
  commits: Commit[]
  done: boolean
}

export type ChangeKind =
  'added' | 'modified' | 'deleted' | 'renamed' | 'copied' | 'typeChanged' | 'other'

export interface FileChange {
  kind: ChangeKind
  path: string
  oldPath: string | null
}

export interface CommitDetails {
  hash: string
  parents: string[]
  message: string
  files: FileChange[]
  filesTruncated: boolean
}

/** `head`: the history of HEAD. `all`: the history of all refs, without the stash. */
export type LogScope = 'head' | 'all'

export const logOpen = (repo: string, scope: LogScope = 'head') =>
  invoke<number>('log_open', { repo, scope })

export const logNext = (id: number, count: number) => invoke<LogPage>('log_next', { id, count })

export const logClose = (id: number) => invoke<void>('log_close', { id })

/** A value that changes when HEAD or any ref moves. */
export const refFingerprint = (repo: string) => invoke<string>('ref_fingerprint', { repo })

export const commitDetails = (repo: string, hash: string) =>
  invoke<CommitDetails>('commit_details', { repo, hash })
