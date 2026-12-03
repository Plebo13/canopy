import { invoke } from '@tauri-apps/api/core'

/** Where "Open in" opens the repository or a file (see `Target` in Rust). */
export type OpenTarget = 'fileManager' | 'terminal' | 'editor' | 'defaultApp'

/**
 * Opens `repo`, or `path` in it, in another program. Each start shows in the
 * command log.
 *
 * - `fileManager`: shows the repo folder, or selects the file.
 * - `terminal`: opens a terminal in the repo folder (or the folder of `path`).
 * - `editor`: opens the repo or the file in the user's editor.
 * - `defaultApp`: opens the file with the OS default program. Programs and
 *   scripts are refused.
 *
 * `path` is relative to `repo` and must be inside it. `command` is the user's
 * setting: the editor command for `editor` (required, for example `code`), the
 * terminal command for `terminal` (optional; `null` uses the OS default). It is
 * ignored for the other targets. Quotes group an argument with spaces; there is
 * no shell.
 */
export function openIn(
  repo: string,
  target: OpenTarget,
  path: string | null = null,
  command: string | null = null,
): Promise<void> {
  return invoke('open_in', { repo, target, path, command })
}
