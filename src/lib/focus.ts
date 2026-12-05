/**
 * Remembers the element that has the focus now. The function that it returns
 * gives the focus back to that element, if it is still in the page. Dialogs and
 * menus use it, so a keyboard user returns to where they were.
 */
export function rememberFocus(opener?: Element | null): () => void {
  const element = opener ?? document.activeElement
  return () => {
    if (element instanceof HTMLElement && element !== document.body && element.isConnected) {
      element.focus()
    }
  }
}

/**
 * Opens a dialog as a modal. When the dialog closes, for whatever reason, the
 * focus goes back to the element that had it before. Pass `opener` when the
 * button that opened the dialog may not have the focus: WebKit does not focus
 * a button on a mouse click.
 */
export function openModal(dialog: HTMLDialogElement, opener?: Element | null): void {
  dialog.addEventListener('close', rememberFocus(opener), { once: true })
  dialog.showModal()
}
