/** User preferences that are kept in local storage. */

import { getCurrentWindow } from '@tauri-apps/api/window'

export type DiffMode = 'inline' | 'split'

export type Theme = 'light' | 'dark' | 'system'

export const THEMES: readonly Theme[] = ['light', 'dark', 'system']

const DIFF_MODE_KEY = 'canopy.diffMode'
const SYNTAX_HIGHLIGHTING_KEY = 'canopy.syntaxHighlighting'
const TERMINAL_COMMAND_KEY = 'canopy.terminalCommand'
const EDITOR_COMMAND_KEY = 'canopy.editorCommand'
// index.html reads this key too, to set the theme before the first paint.
const THEME_KEY = 'canopy.theme'
const DARK_QUERY = '(prefers-color-scheme: dark)'

function loadDiffMode(): DiffMode {
  try {
    return localStorage.getItem(DIFF_MODE_KEY) === 'split' ? 'split' : 'inline'
  } catch {
    return 'inline'
  }
}

/** Read the saved syntax highlighting choice. It is on unless it was turned off. */
export function loadSyntaxHighlighting(): boolean {
  try {
    return localStorage.getItem(SYNTAX_HIGHLIGHTING_KEY) !== 'off'
  } catch {
    return true
  }
}

/** Read a saved command. Missing or unreadable values give an empty text. */
export function loadCommand(key: typeof TERMINAL_COMMAND_KEY | typeof EDITOR_COMMAND_KEY): string {
  try {
    return localStorage.getItem(key) ?? ''
  } catch {
    return ''
  }
}

/** Read the saved theme. Missing, invalid or unreadable values give `system`. */
export function loadTheme(): Theme {
  try {
    const saved = localStorage.getItem(THEME_KEY)
    return THEMES.find((theme) => theme === saved) ?? 'system'
  } catch {
    return 'system'
  }
}

/** Set `data-theme` on the root element to the theme that is shown: light or dark. */
export function applyTheme(theme: Theme): void {
  const dark =
    theme === 'system' ? window.matchMedia?.(DARK_QUERY).matches === true : theme === 'dark'
  document.documentElement.dataset.theme = dark ? 'dark' : 'light'
}

/**
 * Set the theme of the native window (title bar). `system` hands control back
 * to the OS. Outside a Tauri window (tests, browser preview) this does nothing.
 */
export function applyWindowTheme(theme: Theme): void {
  try {
    getCurrentWindow()
      .setTheme(theme === 'system' ? null : theme)
      .catch(() => {})
  } catch {
    // No native window here.
  }
}

class Settings {
  #theme = $state<Theme>(loadTheme())
  #diffMode = $state<DiffMode>(loadDiffMode())
  #syntaxHighlighting = $state(loadSyntaxHighlighting())
  #terminalCommand = $state(loadCommand(TERMINAL_COMMAND_KEY))
  #editorCommand = $state(loadCommand(EDITOR_COMMAND_KEY))

  get theme(): Theme {
    return this.#theme
  }

  set theme(theme: Theme) {
    this.#theme = theme
    applyTheme(theme)
    applyWindowTheme(theme)
    try {
      localStorage.setItem(THEME_KEY, theme)
    } catch {
      // Storage can be unavailable; the setting then lasts for this session.
    }
  }

  /** Apply the theme now and follow OS theme changes while it is `system`. */
  startThemeSync(): void {
    applyTheme(this.#theme)
    applyWindowTheme(this.#theme)
    window.matchMedia?.(DARK_QUERY).addEventListener('change', () => {
      if (this.#theme === 'system') applyTheme('system')
    })
  }

  get diffMode(): DiffMode {
    return this.#diffMode
  }

  set diffMode(mode: DiffMode) {
    this.#diffMode = mode
    try {
      localStorage.setItem(DIFF_MODE_KEY, mode)
    } catch {
      // Storage can be unavailable; the setting then lasts for this session.
    }
  }

  /** Colour the code in diffs, blame and the merge editor. On by default. */
  get syntaxHighlighting(): boolean {
    return this.#syntaxHighlighting
  }

  set syntaxHighlighting(on: boolean) {
    this.#syntaxHighlighting = on
    try {
      localStorage.setItem(SYNTAX_HIGHLIGHTING_KEY, on ? 'on' : 'off')
    } catch {
      // Storage can be unavailable; the setting then lasts for this session.
    }
  }

  /**
   * The program that "Open in" uses for a terminal, with its arguments. Empty
   * means the OS default. The text is kept as typed; `commandFor` in `openIn.ts` trims it.
   */
  get terminalCommand(): string {
    return this.#terminalCommand
  }

  set terminalCommand(command: string) {
    this.#terminalCommand = command
    saveText(TERMINAL_COMMAND_KEY, command)
  }

  /** The program that "Open in" uses for the editor, for example `code`. Empty means none. */
  get editorCommand(): string {
    return this.#editorCommand
  }

  set editorCommand(command: string) {
    this.#editorCommand = command
    saveText(EDITOR_COMMAND_KEY, command)
  }

  /** The "Editor" entries of "Open in" show only when an editor command is set. */
  get hasEditor(): boolean {
    return this.#editorCommand.trim() !== ''
  }
}

function saveText(key: string, value: string): void {
  try {
    if (value.trim() === '') localStorage.removeItem(key)
    else localStorage.setItem(key, value)
  } catch {
    // Storage can be unavailable; the setting then lasts for this session.
  }
}

export const settings = new Settings()

/** Whether the settings dialog is open. The dialog and the status bar button share it. */
class SettingsDialog {
  open = $state(false)
  /** The button that opened the dialog. The focus goes back to it when the dialog closes. */
  opener: HTMLElement | null = null

  show(opener: HTMLElement | null = null): void {
    this.opener = opener
    this.open = true
  }
}

export const settingsDialog = new SettingsDialog()
