import { onGitCommand, type CommandRecord } from '../api/commandLog'
import { prependCapped } from '../commandLog'

/** At most this many commands are kept, in memory only. */
export const MAX_LOG_ENTRIES = 1000

const OPEN_KEY = 'canopy.commandLog.open'

/** The command log: every Git process the backend started, newest first. */
class CommandLog {
  entries = $state.raw<CommandRecord[]>([])
  changesOnly = $state(false)
  #open = $state(loadOpen())

  visible = $derived(this.changesOnly ? this.entries.filter((e) => e.mutation) : this.entries)

  get open(): boolean {
    return this.#open
  }

  set open(value: boolean) {
    this.#open = value
    try {
      localStorage.setItem(OPEN_KEY, value ? '1' : '0')
    } catch {
      // Storage can be unavailable; the setting then lasts for this session.
    }
  }

  /** Starts listening for commands. Returns a function that stops it. */
  async start(): Promise<() => void> {
    return onGitCommand((record) => this.add(record))
  }

  add(record: CommandRecord): void {
    this.entries = prependCapped(this.entries, record, MAX_LOG_ENTRIES)
  }

  clear(): void {
    this.entries = []
  }
}

function loadOpen(): boolean {
  try {
    return localStorage.getItem(OPEN_KEY) === '1'
  } catch {
    return false
  }
}

export const commandLog = new CommandLog()
