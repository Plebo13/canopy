/** Helpers for the "Open in" menus. The program starts in the backend (`api/open.ts`). */

import type { OpenTarget } from './api/open'
import type { MenuItem } from './components/ContextMenu.svelte'

/** The name of the OS file manager, for the menu labels. */
export function fileManagerName(userAgent: string = navigator.userAgent): string {
  if (userAgent.includes('Mac')) return 'Finder'
  if (userAgent.includes('Windows')) return 'Explorer'
  return 'File manager'
}

/** The user's commands, as saved in the settings. */
export interface OpenCommands {
  terminalCommand: string
  editorCommand: string
}

/**
 * The command that goes with a target: the editor command for `editor`, the
 * terminal command for `terminal`. An empty terminal command is `null`, so the
 * backend uses the OS default. The other targets take no command.
 */
export function commandFor(target: OpenTarget, commands: OpenCommands): string | null {
  const text =
    target === 'editor'
      ? commands.editorCommand
      : target === 'terminal'
        ? commands.terminalCommand
        : ''
  const trimmed = text.trim()
  return trimmed === '' ? null : trimmed
}

/** What a menu entry needs: a label and the target it opens. */
export interface OpenEntry {
  label: string
  target: OpenTarget
}

/**
 * The entries of the toolbar menu, for the whole repository. "Editor" is only
 * there when an editor command is set.
 */
export function repoEntries(hasEditor: boolean, userAgent?: string): OpenEntry[] {
  return [
    { label: fileManagerName(userAgent), target: 'fileManager' },
    { label: 'Terminal', target: 'terminal' },
    ...(hasEditor ? [{ label: 'Editor', target: 'editor' as const }] : []),
  ]
}

/**
 * The entries of the menu of a file. "Open in editor" is only there when an
 * editor command is set.
 */
export function fileEntries(hasEditor: boolean, userAgent?: string): OpenEntry[] {
  return [
    { label: `Show in ${fileManagerName(userAgent)}`, target: 'fileManager' },
    ...(hasEditor ? [{ label: 'Open in editor', target: 'editor' as const }] : []),
    { label: 'Open with default app', target: 'defaultApp' },
  ]
}

/** The entries of the menu of a worktree: its folder in the file manager, a terminal, the editor. */
export function worktreeEntries(hasEditor: boolean, userAgent?: string): OpenEntry[] {
  return [
    { label: `Show in ${fileManagerName(userAgent)}`, target: 'fileManager' },
    { label: 'Open in terminal', target: 'terminal' },
    ...(hasEditor ? [{ label: 'Open in editor', target: 'editor' as const }] : []),
  ]
}

/** Starts an "Open in" target. `path` is relative to the repository; `null` is the repository itself. */
export type OpenHandler = (target: OpenTarget, path: string | null) => void

/**
 * The context menu entries of a file. `exists` is false for a file that is not
 * in the working tree (a deleted file): the program could not open it.
 */
export function fileMenuItems(
  path: string,
  open: OpenHandler,
  options: { hasEditor: boolean; exists?: boolean; userAgent?: string },
): MenuItem[] {
  return fileEntries(options.hasEditor, options.userAgent).map(({ label, target }) => ({
    label,
    action: () => open(target, path),
    disabled: options.exists === false,
  }))
}
