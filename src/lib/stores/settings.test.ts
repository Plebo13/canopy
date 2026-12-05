import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  applyTheme,
  loadCommand,
  loadSyntaxHighlighting,
  loadTheme,
  settings,
  settingsDialog,
} from './settings.svelte'

const { setTheme, getCurrentWindow } = vi.hoisted(() => {
  const setTheme = vi.fn()
  const getCurrentWindow = vi.fn((): { setTheme: () => Promise<void> } => ({ setTheme }))
  return { setTheme, getCurrentWindow }
})

vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow }))

const KEY = 'canopy.theme'

function mockSystemDark(dark: boolean) {
  const listeners: (() => void)[] = []
  const query = {
    get matches() {
      return dark
    },
    addEventListener: (_: string, fn: () => void) => listeners.push(fn),
  }
  vi.stubGlobal('matchMedia', () => query)
  return {
    set(value: boolean) {
      dark = value
      listeners.forEach((fn) => fn())
    },
  }
}

describe('theme setting', () => {
  beforeEach(() => {
    localStorage.clear()
    delete document.documentElement.dataset.theme
    setTheme.mockReset().mockResolvedValue(undefined)
    getCurrentWindow.mockClear()
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('defaults to system', () => {
    expect(loadTheme()).toBe('system')
  })

  it('loads a saved choice', () => {
    localStorage.setItem(KEY, 'dark')
    expect(loadTheme()).toBe('dark')
    localStorage.setItem(KEY, 'light')
    expect(loadTheme()).toBe('light')
  })

  it('falls back to system for an invalid saved value', () => {
    localStorage.setItem(KEY, 'solarized')
    expect(loadTheme()).toBe('system')
  })

  it('saves the choice and applies it', () => {
    mockSystemDark(false)
    settings.theme = 'dark'
    expect(localStorage.getItem(KEY)).toBe('dark')
    expect(document.documentElement.dataset.theme).toBe('dark')
    settings.theme = 'light'
    expect(localStorage.getItem(KEY)).toBe('light')
    expect(document.documentElement.dataset.theme).toBe('light')
  })

  it('shows the OS theme for system and follows its changes', () => {
    const os = mockSystemDark(true)
    settings.theme = 'system'
    settings.startThemeSync()
    expect(document.documentElement.dataset.theme).toBe('dark')
    os.set(false)
    expect(document.documentElement.dataset.theme).toBe('light')

    settings.theme = 'dark'
    os.set(false)
    expect(document.documentElement.dataset.theme).toBe('dark')
  })

  it('applies a fixed theme without the OS query', () => {
    applyTheme('dark')
    expect(document.documentElement.dataset.theme).toBe('dark')
  })

  it('sets the native window theme for each choice', () => {
    mockSystemDark(true)
    settings.theme = 'light'
    expect(setTheme).toHaveBeenLastCalledWith('light')
    settings.theme = 'dark'
    expect(setTheme).toHaveBeenLastCalledWith('dark')
    settings.theme = 'system'
    expect(setTheme).toHaveBeenLastCalledWith(null)
    settings.theme = 'light'
    settings.theme = 'system'
    expect(setTheme).toHaveBeenLastCalledWith(null)
    expect(setTheme).toHaveBeenCalledTimes(5)
  })

  it('sets the native window theme at start', () => {
    mockSystemDark(false)
    settings.theme = 'dark'
    setTheme.mockClear()
    settings.startThemeSync()
    expect(setTheme).toHaveBeenCalledExactlyOnceWith('dark')
  })

  it('does not set the native window theme on an OS change', () => {
    const os = mockSystemDark(true)
    settings.theme = 'system'
    settings.startThemeSync()
    setTheme.mockClear()
    os.set(false)
    expect(document.documentElement.dataset.theme).toBe('light')
    expect(setTheme).not.toHaveBeenCalled()
  })

  it('ignores a rejected setTheme', () => {
    mockSystemDark(false)
    const rejected = Promise.reject(new Error('not allowed'))
    const then = vi.spyOn(rejected, 'then')
    // A plain function: vi.fn() would attach its own handler to the promise.
    getCurrentWindow.mockReturnValueOnce({ setTheme: () => rejected })
    settings.theme = 'dark'
    // A handler is attached, so the rejection is not reported as unhandled.
    expect(then).toHaveBeenCalled()
    expect(document.documentElement.dataset.theme).toBe('dark')
    expect(localStorage.getItem(KEY)).toBe('dark')
  })

  it('ignores a throwing setTheme or missing native window', () => {
    mockSystemDark(false)
    setTheme.mockImplementation(() => {
      throw new Error('no window')
    })
    settings.theme = 'dark'
    expect(document.documentElement.dataset.theme).toBe('dark')
    getCurrentWindow.mockImplementationOnce(() => {
      throw new Error('no Tauri')
    })
    settings.theme = 'light'
    expect(document.documentElement.dataset.theme).toBe('light')
    expect(localStorage.getItem(KEY)).toBe('light')
  })
})

describe('syntax highlighting setting', () => {
  const KEY = 'canopy.syntaxHighlighting'
  beforeEach(() => localStorage.clear())

  it('is on by default and when the saved value is not "off"', () => {
    expect(loadSyntaxHighlighting()).toBe(true)
    localStorage.setItem(KEY, 'on')
    expect(loadSyntaxHighlighting()).toBe(true)
    localStorage.setItem(KEY, 'garbage')
    expect(loadSyntaxHighlighting()).toBe(true)
  })

  it('loads a saved off', () => {
    localStorage.setItem(KEY, 'off')
    expect(loadSyntaxHighlighting()).toBe(false)
  })

  it('saves the choice', () => {
    settings.syntaxHighlighting = false
    expect(localStorage.getItem(KEY)).toBe('off')
    expect(loadSyntaxHighlighting()).toBe(false)
    settings.syntaxHighlighting = true
    expect(localStorage.getItem(KEY)).toBe('on')
    expect(settings.syntaxHighlighting).toBe(true)
  })

  it('keeps the choice for the session when storage fails', () => {
    const setItem = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('full')
    })
    settings.syntaxHighlighting = false
    expect(settings.syntaxHighlighting).toBe(false)
    setItem.mockRestore()
    settings.syntaxHighlighting = true
  })
})

describe('Open in settings', () => {
  const TERMINAL = 'canopy.terminalCommand'
  const EDITOR = 'canopy.editorCommand'

  beforeEach(() => {
    localStorage.clear()
    settings.terminalCommand = ''
    settings.editorCommand = ''
  })

  it('has no command by default', () => {
    expect(loadCommand(TERMINAL)).toBe('')
    expect(loadCommand(EDITOR)).toBe('')
    expect(settings.terminalCommand).toBe('')
    expect(settings.editorCommand).toBe('')
    expect(settings.hasEditor).toBe(false)
  })

  it('saves the commands as typed', () => {
    settings.terminalCommand = 'wezterm start --cwd .'
    settings.editorCommand = 'code --reuse-window '
    expect(localStorage.getItem(TERMINAL)).toBe('wezterm start --cwd .')
    // A space at the end is kept, so the user can type on.
    expect(localStorage.getItem(EDITOR)).toBe('code --reuse-window ')
    expect(settings.editorCommand).toBe('code --reuse-window ')
  })

  it('loads the saved commands', () => {
    localStorage.setItem(TERMINAL, 'kitty')
    localStorage.setItem(EDITOR, 'subl')
    expect(loadCommand(TERMINAL)).toBe('kitty')
    expect(loadCommand(EDITOR)).toBe('subl')
  })

  it('shows the editor entries only when an editor command is set', () => {
    settings.editorCommand = 'code'
    expect(settings.hasEditor).toBe(true)
    settings.editorCommand = ''
    expect(settings.hasEditor).toBe(false)
    // Spaces alone are no command.
    settings.editorCommand = '   '
    expect(settings.hasEditor).toBe(false)
    expect(localStorage.getItem(EDITOR)).toBeNull()
  })

  it('removes the saved value when the command is emptied', () => {
    settings.terminalCommand = 'kitty'
    settings.terminalCommand = ''
    expect(localStorage.getItem(TERMINAL)).toBeNull()
  })

  it('keeps the commands for the session when storage fails', () => {
    const setItem = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('full')
    })
    settings.editorCommand = 'code'
    expect(settings.editorCommand).toBe('code')
    expect(settings.hasEditor).toBe(true)
    setItem.mockRestore()
    const getItem = vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('denied')
    })
    expect(loadCommand(EDITOR)).toBe('')
    getItem.mockRestore()
  })

  it('has a dialog state that starts closed', () => {
    expect(settingsDialog.open).toBe(false)
  })
})
