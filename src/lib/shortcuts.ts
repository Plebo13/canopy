/**
 * The keyboard shortcuts of Canopy. This list is the only place that defines
 * them. The key handling and the help overlay both read it, so a shortcut
 * cannot be in one and missing from the other.
 */

export type ShortcutId =
  | 'open-repository'
  | 'new-tab'
  | 'close-tab'
  | 'next-tab'
  | 'previous-tab'
  | 'history'
  | 'changes'
  | 'filter'
  | 'fetch'
  | 'pull'
  | 'push'
  | 'stage'
  | 'unstage'
  | 'commit'
  | 'command-log'
  | 'help'
  | 'merge-previous'
  | 'merge-next'
  | 'merge-take-left'
  | 'merge-take-right'
  | 'merge-resolve'

export type ShortcutGroup =
  'Repositories and tabs' | 'View' | 'Remote' | 'Changes' | 'Merge editor' | 'Help'

/** The order of the groups in the help overlay. */
export const GROUPS: readonly ShortcutGroup[] = [
  'Repositories and tabs',
  'View',
  'Remote',
  'Changes',
  'Merge editor',
  'Help',
]

/**
 * One key combination. `mod` is Cmd on macOS and Ctrl on other systems. `ctrl`
 * is always the Ctrl key. `key` is a `KeyboardEvent.key` value.
 */
export interface Binding {
  key: string
  mod?: boolean
  ctrl?: boolean
  shift?: boolean
  alt?: boolean
}

export interface Shortcut {
  id: ShortcutId
  label: string
  group: ShortcutGroup
  /** Any of these combinations runs the shortcut. */
  keys: readonly Binding[]
  /**
   * Also runs while a text field has the focus. This holds only for
   * combinations with Cmd, Ctrl or Alt. A bare key such as `?` types a
   * character there, so it never runs.
   */
  inTextField?: boolean
  /** On macOS the app menu owns this combination, so the page never sees it. */
  menuOnMac?: boolean
  /**
   * The shortcut belongs to one dialog, which reads the keys itself with
   * `scopedShortcutFor`. The app never runs it, so it can share a key with an
   * app shortcut.
   */
  scope?: 'merge'
}

export const SHORTCUTS: readonly Shortcut[] = [
  {
    id: 'open-repository',
    label: 'Open a repository',
    group: 'Repositories and tabs',
    keys: [{ key: 'o', mod: true }],
    inTextField: true,
  },
  {
    id: 'new-tab',
    label: 'New tab (the list of repositories)',
    group: 'Repositories and tabs',
    keys: [{ key: 't', mod: true }],
    inTextField: true,
  },
  {
    id: 'close-tab',
    label: 'Close the tab',
    group: 'Repositories and tabs',
    keys: [{ key: 'w', mod: true }],
    inTextField: true,
    menuOnMac: true,
  },
  {
    id: 'next-tab',
    label: 'Next tab',
    group: 'Repositories and tabs',
    keys: [
      { key: 'Tab', ctrl: true },
      { key: 'ArrowRight', mod: true, alt: true },
    ],
    inTextField: true,
  },
  {
    id: 'previous-tab',
    label: 'Previous tab',
    group: 'Repositories and tabs',
    keys: [
      { key: 'Tab', ctrl: true, shift: true },
      { key: 'ArrowLeft', mod: true, alt: true },
    ],
    inTextField: true,
  },
  {
    id: 'history',
    label: 'Show the history',
    group: 'View',
    keys: [{ key: '1', mod: true }],
    inTextField: true,
  },
  {
    id: 'changes',
    label: 'Show the changes',
    group: 'View',
    keys: [{ key: '2', mod: true }],
    inTextField: true,
  },
  {
    id: 'filter',
    label: 'Go to the branch filter',
    group: 'View',
    keys: [{ key: 'f', mod: true }],
    inTextField: true,
  },
  {
    id: 'command-log',
    label: 'Show or hide the command log',
    group: 'View',
    keys: [{ key: 'l', mod: true, shift: true }],
    inTextField: true,
  },
  {
    id: 'fetch',
    label: 'Fetch from all remotes',
    group: 'Remote',
    keys: [{ key: 'f', mod: true, shift: true }],
  },
  {
    id: 'pull',
    label: 'Pull into the current branch',
    group: 'Remote',
    keys: [{ key: 'd', mod: true, shift: true }],
  },
  {
    id: 'push',
    label: 'Push the current branch',
    group: 'Remote',
    keys: [{ key: 'p', mod: true, shift: true }],
  },
  {
    id: 'stage',
    label: 'Stage the selected files',
    group: 'Changes',
    keys: [{ key: 's', mod: true, shift: true }],
  },
  {
    id: 'unstage',
    label: 'Unstage the selected files',
    group: 'Changes',
    keys: [{ key: 'u', mod: true, shift: true }],
  },
  {
    id: 'commit',
    label: 'Commit the staged files',
    group: 'Changes',
    keys: [{ key: 'Enter', mod: true }],
    inTextField: true,
  },
  {
    id: 'merge-previous',
    label: 'Go to the previous conflict',
    group: 'Merge editor',
    keys: [{ key: 'ArrowUp', alt: true }],
    inTextField: true,
    scope: 'merge',
  },
  {
    id: 'merge-next',
    label: 'Go to the next conflict',
    group: 'Merge editor',
    keys: [{ key: 'ArrowDown', alt: true }],
    inTextField: true,
    scope: 'merge',
  },
  {
    id: 'merge-take-left',
    label: 'Take the left side (ours) of the conflict',
    group: 'Merge editor',
    keys: [{ key: 'ArrowLeft', alt: true }],
    inTextField: true,
    scope: 'merge',
  },
  {
    id: 'merge-take-right',
    label: 'Take the right side (theirs) of the conflict',
    group: 'Merge editor',
    keys: [{ key: 'ArrowRight', alt: true }],
    inTextField: true,
    scope: 'merge',
  },
  {
    id: 'merge-resolve',
    label: 'Resolve: save the file and mark it as resolved',
    group: 'Merge editor',
    keys: [{ key: 'Enter', mod: true }],
    inTextField: true,
    scope: 'merge',
  },
  {
    id: 'help',
    label: 'Show the keyboard shortcuts',
    group: 'Help',
    keys: [{ key: '?' }, { key: '/', mod: true }],
    inTextField: true,
  },
]

/** The part of a `KeyboardEvent` that the matching reads. */
export interface KeyInput {
  key: string
  metaKey: boolean
  ctrlKey: boolean
  shiftKey: boolean
  altKey: boolean
  repeat?: boolean
  isComposing?: boolean
}

/**
 * Letters and digits depend on Shift. Symbols such as `?` and `/` do not:
 * keyboard layouts reach them with different Shift states.
 */
function shiftMatters(key: string): boolean {
  return key.length > 1 || /[a-z0-9]/i.test(key)
}

/** Does the key event press this combination? Extra modifiers do not match. */
export function matchesBinding(event: KeyInput, binding: Binding, isMac: boolean): boolean {
  const wantCtrl = binding.ctrl === true || (binding.mod === true && !isMac)
  const wantMeta = binding.mod === true && isMac
  if (event.ctrlKey !== wantCtrl || event.metaKey !== wantMeta) return false
  if (event.altKey !== (binding.alt === true)) return false
  if (shiftMatters(binding.key) && event.shiftKey !== (binding.shift === true)) return false
  return event.key.toLowerCase() === binding.key.toLowerCase()
}

/** What the key handling needs to know about the page. */
export interface KeyContext {
  isMac: boolean
  /** A text field has the focus. */
  textField: boolean
  /** A dialog or a menu is open. The help overlay counts as a dialog. */
  modal: boolean
  /** The help overlay is the only dialog or menu that is open. */
  helpOnly?: boolean
}

/**
 * The shortcut that a key event runs, or `null`. Shortcuts do not run while a
 * dialog or menu is open. The only exception is the help: its own keys close
 * it when it is the only one open. Shortcuts do not run in a text field unless
 * the shortcut is meant for it.
 */
export function shortcutFor(event: KeyInput, context: KeyContext): Shortcut | null {
  if (event.repeat || event.isComposing) return null
  const shortcut = SHORTCUTS.find(
    (s) => !s.scope && s.keys.some((b) => matchesBinding(event, b, context.isMac)),
  )
  if (!shortcut) return null
  const typesCharacter = !event.metaKey && !event.ctrlKey && !event.altKey
  if (shortcut.menuOnMac && context.isMac) return null
  // The help opens only when nothing else is open. The same keys close it again.
  if (context.modal && !(context.helpOnly && shortcut.id === 'help')) return null
  if (context.textField && (typesCharacter || !shortcut.inTextField)) return null
  return shortcut
}

/**
 * The shortcut of a dialog that a key event runs, or `null`. The dialog calls
 * this for its own keys. They work in its text fields, too.
 */
export function scopedShortcutFor(
  event: KeyInput,
  scope: NonNullable<Shortcut['scope']>,
  isMac: boolean,
): Shortcut | null {
  if (event.isComposing) return null
  return (
    SHORTCUTS.find(
      (s) => s.scope === scope && s.keys.some((b) => matchesBinding(event, b, isMac)),
    ) ?? null
  )
}

const NON_TEXT_INPUTS: Record<string, true> = {
  button: true,
  checkbox: true,
  color: true,
  file: true,
  image: true,
  radio: true,
  range: true,
  reset: true,
  submit: true,
}

/** Is this a field where the user types? */
export function isTextEntry(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true
  if (target instanceof HTMLInputElement) return !(target.type in NON_TEXT_INPUTS)
  return target.closest('[contenteditable=""], [contenteditable="true"]') !== null
}

const MAC_KEYS: Record<string, string> = {
  Enter: '↩',
  Tab: '⇥',
  ArrowLeft: '←',
  ArrowRight: '→',
  ArrowUp: '↑',
  ArrowDown: '↓',
}

const OTHER_KEYS: Record<string, string> = {
  ArrowLeft: '←',
  ArrowRight: '→',
  ArrowUp: '↑',
  ArrowDown: '↓',
}

/** The names of the keys of one combination, in the order they are pressed. */
export function formatBinding(binding: Binding, isMac: boolean): string[] {
  const key = (isMac ? MAC_KEYS : OTHER_KEYS)[binding.key] ?? binding.key
  const name = key.length === 1 ? key.toUpperCase() : key
  const parts: string[] = []
  if (isMac) {
    if (binding.ctrl) parts.push('⌃')
    if (binding.alt) parts.push('⌥')
    if (binding.shift) parts.push('⇧')
    if (binding.mod) parts.push('⌘')
  } else {
    if (binding.ctrl || binding.mod) parts.push('Ctrl')
    if (binding.alt) parts.push('Alt')
    if (binding.shift) parts.push('Shift')
  }
  parts.push(name)
  return parts
}

/** One combination as text, for example `⇧⌘L` or `Ctrl+Shift+L`. */
export function bindingText(binding: Binding, isMac: boolean): string {
  return formatBinding(binding, isMac).join(isMac ? '' : '+')
}

/** The first combination of a shortcut as text, for tooltips. */
export function shortcutText(id: ShortcutId, isMac: boolean): string {
  const shortcut = SHORTCUTS.find((s) => s.id === id)
  return shortcut ? bindingText(shortcut.keys[0], isMac) : ''
}
