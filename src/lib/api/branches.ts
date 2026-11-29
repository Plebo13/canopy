import { invoke } from '@tauri-apps/api/core'
import type { Head } from './repos'

/** The branch a local branch tracks (see `Upstream` in Rust). */
export interface Upstream {
  /** Short name, for example `origin/main`. */
  name: string
  refname: string
  /** The upstream branch no longer exists. */
  gone: boolean
  ahead: number
  behind: number
}

export interface LocalBranch {
  name: string
  refname: string
  commit: string
  current: boolean
  upstream: Upstream | null
}

export interface RemoteBranch {
  /** Name on the remote, for example `feature/x`. */
  name: string
  /** For example `origin/feature/x`. */
  shortName: string
  refname: string
  commit: string
}

export interface Remote {
  name: string
  /** Masked URLs. */
  fetchUrls: string[]
  pushUrls: string[]
  branches: RemoteBranch[]
}

export interface Tag {
  name: string
  refname: string
  /** The commit, also for annotated tags. */
  commit: string
  annotated: boolean
}

export interface Refs {
  head: Head | null
  headCommit: string | null
  branches: LocalBranch[]
  remotes: Remote[]
  tags: Tag[]
}

export const getRefs = (repo: string) => invoke<Refs>('refs', { repo })

export const checkoutBranch = (repo: string, name: string, opId: number) =>
  invoke<void>('checkout_branch', { repo, name, opId })

export const checkoutRemoteBranch = (
  repo: string,
  remoteRef: string,
  local: string,
  opId: number,
) => invoke<void>('checkout_remote_branch', { repo, remoteRef, local, opId })

export const checkoutDetached = (repo: string, commit: string, opId: number) =>
  invoke<void>('checkout_detached', { repo, commit, opId })

/** `start` is a commit hash or a full ref name. */
export const createBranch = (
  repo: string,
  name: string,
  start: string,
  checkout: boolean,
  opId: number,
) => invoke<void>('create_branch', { repo, name, start, checkout, opId })

export const renameBranch = (repo: string, old: string, name: string) =>
  invoke<void>('rename_branch', { repo, old, new: name })

/** Without `force`, an unmerged branch fails with the code `notMerged`. */
export const deleteBranch = (repo: string, name: string, force: boolean) =>
  invoke<void>('delete_branch', { repo, name, force })
