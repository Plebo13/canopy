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

/** `head`: the history of HEAD. `all`: branches, remote branches, tags and HEAD. */
export type LogScope = 'head' | 'all'

export const logOpen = (repo: string, scope: LogScope = 'head') =>
  invoke<number>('log_open', { repo, scope })

export const logNext = (id: number, count: number) => invoke<LogPage>('log_next', { id, count })

export const logClose = (id: number) => invoke<void>('log_close', { id })

/** A value that changes when HEAD or any ref moves. */
export const refFingerprint = (repo: string) => invoke<string>('ref_fingerprint', { repo })

export const commitDetails = (repo: string, hash: string) =>
  invoke<CommitDetails>('commit_details', { repo, hash })

export type TreeEntryKind = 'file' | 'folder' | 'link' | 'submodule'

/** One entry of a folder in a commit (see `TreeEntry` in Rust). */
export interface TreeEntry {
  /** The last part of the path. */
  name: string
  /** The path from the top of the repository, with `/` between parts. */
  path: string
  /** Exact bytes, only if the path is not valid UTF-8. Send them back. */
  pathBytes?: number[]
  kind: TreeEntryKind
  /**
   * Size in bytes for files and links. `null` for folders and submodules, and for a
   * file or link whose object is missing (for example in a partial clone).
   */
  size: number | null
}

/** One folder level of a commit (see `TreeListing` in Rust). */
export interface TreeListing {
  entries: TreeEntry[]
  /**
   * The folder has more than 50,000 entries and `entries` has only the first ones.
   * A folder with exactly 50,000 entries is not truncated.
   */
  truncated: boolean
}

/** The content of one file in a commit (see `FileBlob` in Rust). */
export interface FileBlob {
  /** `null` if the file is binary, not UTF-8, or larger than 5 MB. */
  text: string | null
  binary: boolean
  size: number
  /** The file is larger than 5 MB and was not loaded. */
  truncated: boolean
}

/**
 * Lists one folder level of `commit` (a full hash; an abbreviated hash is refused).
 * An empty `dir` is the top folder. Pass `dirBytes` from `TreeEntry.pathBytes`.
 * At most 50,000 entries come back; for a longer folder, `truncated` is set.
 */
export const treeList = (repo: string, commit: string, dir: string, dirBytes?: number[]) =>
  invoke<TreeListing>('tree_list', { repo, commit, dir, dirBytes: dirBytes ?? null })

/**
 * Reads one file of `commit` (a full hash). Pass `pathBytes` from
 * `TreeEntry.pathBytes`.
 */
export const fileAt = (repo: string, commit: string, path: string, pathBytes?: number[]) =>
  invoke<FileBlob>('file_at', { repo, commit, path, pathBytes: pathBytes ?? null })
