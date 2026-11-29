import * as api from '../api/remote'
import type { GitPrompt } from '../api/remote'

/**
 * Prompts from Git and ssh, shown one at a time. An answer is sent once and
 * not kept anywhere.
 */
class Credentials {
  queue = $state.raw<GitPrompt[]>([])
  current = $derived(this.queue[0] ?? null)

  /** Listens for prompts. Call once at app start. */
  start(): () => void {
    const stops = [
      api.onPrompt((p) => (this.queue = [...this.queue, p])),
      api.onPromptClosed((id) => this.remove(id)),
    ]
    return () => stops.forEach((s) => void s.then((unlisten) => unlisten()))
  }

  /** Sends the answer, or `null` to cancel. */
  async answer(id: number, value: string | null): Promise<void> {
    this.remove(id)
    await api.answerPrompt(id, value)
  }

  /** Add a prompt by hand (for tests). */
  push(prompt: GitPrompt): void {
    this.queue = [...this.queue, prompt]
  }

  private remove(id: number): void {
    this.queue = this.queue.filter((p) => p.id !== id)
  }
}

export const credentials = new Credentials()
