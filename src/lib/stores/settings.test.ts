import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { applyTheme, loadTheme, settings } from './settings.svelte'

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
})
