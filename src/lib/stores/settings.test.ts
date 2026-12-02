import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { applyTheme, loadSyntaxHighlighting, loadTheme, settings } from './settings.svelte'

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
