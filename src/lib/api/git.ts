import { invoke } from '@tauri-apps/api/core'

/** Error shape returned by Tauri commands (see `CommandError` in Rust). */
export interface CommandError {
  message: string
}

/** Returns a readable message for any error thrown by `invoke`. */
export function errorMessage(err: unknown): string {
  if (typeof err === 'object' && err !== null && 'message' in err) {
    return String((err as CommandError).message)
  }
  return String(err)
}

export interface GitVersion {
  major: number
  minor: number
  patch: number
}

/** What the backend knows about the Git it starts (see `GitInfo` in Rust). */
export interface GitInfo {
  /** Full output of `git --version`. */
  versionText: string
  version: GitVersion | null
  /** Where Git was found on `PATH`. */
  path: string | null
  /** The oldest supported version, for example `2.34.0`. */
  minimum: string
  supported: boolean
}

/** Returns the installed Git version and whether Canopy supports it. */
export function gitInfo(): Promise<GitInfo> {
  return invoke<GitInfo>('git_info')
}
