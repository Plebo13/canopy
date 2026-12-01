/** Runs the keyboard shortcuts of `shortcuts.ts` and holds the state of the help overlay. */

import { isTextEntry, shortcutFor, shortcutText, type ShortcutId } from '../shortcuts'

export const isMac = navigator.userAgent.includes('Mac')

/** Returns `false` if the shortcut does not apply now. The key then goes on to the page. */
type Handler = () => false | void

const handlers: Partial<Record<ShortcutId, Handler>> = {}

/**
 * Sets the handlers of some shortcuts. Returns a function that removes them. A
 * newer handler for the same shortcut replaces the older one, for example when
 * another tab becomes the visible one.
 */
export function registerShortcuts(register: Partial<Record<ShortcutId, Handler>>): () => void {
  const entries = Object.entries(register) as [ShortcutId, Handler][]
  for (const [id, handler] of entries) handlers[id] = handler
  return () => {
    for (const [id, handler] of entries) {
      if (handlers[id] === handler) delete handlers[id]
    }
  }
}

/** The help overlay is a dialog with this ID. Its own keys close it. */
export const HELP_DIALOG_ID = 'shortcut-help'

/** Every open dialog and menu, the help overlay too. */
const MODAL = 'dialog[open], [role="menu"], [role="alertdialog"]'

/** Call this for every key press, before the page handles it. */
export function handleKeydown(event: KeyboardEvent): void {
  const open = document.querySelectorAll(MODAL)
  const shortcut = shortcutFor(event, {
    isMac,
    textField: isTextEntry(event.target),
    modal: open.length > 0,
    helpOnly: open.length === 1 && open[0].id === HELP_DIALOG_ID,
  })
  if (!shortcut) return
  const handler = handlers[shortcut.id]
  if (!handler || handler() === false) return
  event.preventDefault()
  event.stopPropagation()
}

/** The first key combination of a shortcut as text, for tooltips. */
export function shortcutLabel(id: ShortcutId): string {
  return shortcutText(id, isMac)
}

class ShortcutHelp {
  open = $state(false)
}

export const shortcutHelp = new ShortcutHelp()
