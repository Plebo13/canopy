import { listen, type UnlistenFn } from '@tauri-apps/api/event'

/** How a Git process ended (see `Outcome` in Rust). */
export type Outcome = 'ok' | 'failed' | 'stopped' | 'notStarted'

/** One Git process, with secrets masked (see `CommandRecord` in Rust). */
export interface CommandRecord {
  id: number
  /** Milliseconds since the Unix epoch. */
  startedAtMs: number
  durationMs: number
  cwd: string | null
  /** The arguments after `git`. */
  args: string[]
  /** Part of an operation that changes a repository. */
  mutation: boolean
  outcome: Outcome
  exitCode: number | null
  stderr: string
}

/** Calls `handler` for every Git process the backend starts. */
export function onGitCommand(handler: (record: CommandRecord) => void): Promise<UnlistenFn> {
  return listen<CommandRecord>('git-command', (event) => handler(event.payload))
}
