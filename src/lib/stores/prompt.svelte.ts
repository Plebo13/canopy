/** One dialog that asks for a name, for example for a new branch. */

export interface PromptOptions {
  title: string
  message?: string
  label: string
  value: string
  confirmLabel: string
  /** The confirm button works with an empty field. */
  allowEmpty?: boolean
  /** An optional check box, for example "Check out the new branch". */
  option?: { label: string; checked: boolean }
  /**
   * Runs the action. Returns an error message to keep the dialog open and
   * show it, or `null` when done.
   */
  submit: (value: string, option: boolean) => Promise<string | null>
}

interface Pending extends PromptOptions {
  resolve: (done: boolean) => void
}

class Prompt {
  pending = $state.raw<Pending | null>(null)
  error = $state<string | null>(null)
  running = $state(false)

  /** Shows the dialog. Resolves `true` when `submit` succeeded, `false` on cancel. */
  ask(options: PromptOptions): Promise<boolean> {
    this.pending?.resolve(false)
    this.error = null
    this.running = false
    return new Promise((resolve) => {
      this.pending = { ...options, resolve }
    })
  }

  async submit(value: string, option: boolean): Promise<void> {
    const pending = this.pending
    if (!pending || this.running) return
    this.running = true
    this.error = null
    try {
      const error = await pending.submit(value, option)
      if (this.pending !== pending) return
      if (error === null) {
        this.pending = null
        pending.resolve(true)
      } else {
        this.error = error
      }
    } finally {
      this.running = false
    }
  }

  cancel(): void {
    if (this.running) return
    const pending = this.pending
    this.pending = null
    pending?.resolve(false)
  }
}

export const prompt = new Prompt()
