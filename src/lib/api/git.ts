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

/** Returns the installed Git version, for example `git version 2.47.0`. */
export function gitVersion(): Promise<string> {
  return invoke<string>('git_version')
}
