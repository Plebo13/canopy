/** User preferences that are kept in local storage. */

import { getCurrentWindow } from '@tauri-apps/api/window'

export type DiffMode = 'inline' | 'split'

export type Theme = 'light' | 'dark' | 'system'

export const THEMES: readonly Theme[] = ['light', 'dark', 'system']

const DIFF_MODE_KEY = 'canopy.diffMode'
const SYNTAX_HIGHLIGHTING_KEY = 'canopy.syntaxHighlighting'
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
}

export const settings = new Settings()
