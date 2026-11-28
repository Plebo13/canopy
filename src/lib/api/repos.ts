import { invoke } from '@tauri-apps/api/core'

/** What `HEAD` points to (see `Head` in Rust). */
export type Head = { kind: 'branch'; name: string } | { kind: 'detached'; commit: string }

/** State of a saved repository (see `RepoStatus` in Rust). */
export type RepoStatus =
  { kind: 'ok'; head: Head } | { kind: 'missing' } | { kind: 'error'; message: string }

export interface RepoEntry {
  path: string
  name: string
  status: RepoStatus
}

/** Open tabs. `activeTab: null` means the repository manager is shown. */
export interface Session {
  openTabs: string[]
  activeTab: string | null
}

export interface ScanSummary {
  found: number
  added: number
}

export const listRepositories = () => invoke<RepoEntry[]>('list_repositories')

export const addRepository = (path: string) => invoke<RepoEntry>('add_repository', { path })

export const removeRepository = (path: string) => invoke<void>('remove_repository', { path })

export const scanForRepositories = (root: string) =>
  invoke<ScanSummary>('scan_for_repositories', { root })

export const cancelScan = () => invoke<void>('cancel_scan')

export const getSession = () => invoke<Session>('get_session')

export const setSession = (session: Session) => invoke<void>('set_session', { session })
