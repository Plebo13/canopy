/**
 * Remembers the element that has the focus now. The function that it returns
 * gives the focus back to that element, if it is still in the page. Dialogs and
 * menus use it, so a keyboard user returns to where they were.
 */
export function rememberFocus(): () => void {
  const element = document.activeElement
  return () => {
    if (element instanceof HTMLElement && element !== document.body && element.isConnected) {
      element.focus()
    }
  }
}

/**
 * Opens a dialog as a modal. When the dialog closes, for whatever reason, the
 * focus goes back to the element that had it before.
 */
export function openModal(dialog: HTMLDialogElement): void {
  dialog.addEventListener('close', rememberFocus(), { once: true })
  dialog.showModal()
}
