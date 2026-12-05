import { listen, type UnlistenFn } from '@tauri-apps/api/event'

/** How a Git process ended (see `Outcome` in Rust). */
export type Outcome = 'ok' | 'failed' | 'stopped' | 'notStarted'

/**
 * One Git process, or one program that "Open in" started, with secrets masked
 * (see `CommandRecord` in Rust).
 */
export interface CommandRecord {
  id: number
  /** Milliseconds since the Unix epoch. */
  startedAtMs: number
  durationMs: number
  /** Set only for programs that are not Git, for example a terminal. */
  program?: string
  cwd: string | null
  /** The arguments after `git`, or after `program` if it is set. */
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
