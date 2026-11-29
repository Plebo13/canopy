/** One confirmation dialog for the whole app. Destructive actions must use it. */

export interface ConfirmOptions {
  title: string
  message: string
  /** Things that will be lost, for example file paths. */
  items?: string[]
  confirmLabel: string
  /** If set, the user must check this box before the confirm button works. */
  acknowledge?: string
}

interface Pending extends ConfirmOptions {
  resolve: (ok: boolean) => void
}

class Confirm {
  pending = $state.raw<Pending | null>(null)

  /** Shows the dialog. Resolves `true` only if the user confirms. */
  ask(options: ConfirmOptions): Promise<boolean> {
    this.pending?.resolve(false)
    return new Promise((resolve) => {
      this.pending = { ...options, resolve }
    })
  }

  answer(ok: boolean): void {
    const pending = this.pending
    this.pending = null
    pending?.resolve(ok)
  }
}

export const confirm = new Confirm()
