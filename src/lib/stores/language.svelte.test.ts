import { beforeEach, describe, expect, it, vi } from 'vitest'
import { FileLanguage } from './language.svelte'
import { settings } from './settings.svelte'

vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ setTheme: vi.fn() }) }))

describe('FileLanguage', () => {
  beforeEach(() => {
    settings.syntaxHighlighting = true
  })

  it('loads the language of a file', async () => {
    const file = new FileLanguage()
    expect(file.language).toBeNull()
    await file.load('src/main.rs')
    expect(file.language?.name).toBe('rust')
  })

  it('has no language for an unknown file or no path', async () => {
    const file = new FileLanguage()
    await file.load('src/main.rs')
    await file.load('notes.txt')
    expect(file.language).toBeNull()
    await file.load('src/main.rs')
    await file.load(null)
    expect(file.language).toBeNull()
  })

  it('has no language when the setting is off', async () => {
    const file = new FileLanguage()
    settings.syntaxHighlighting = false
    await file.load('src/main.rs')
    expect(file.language).toBeNull()
    settings.syntaxHighlighting = true
    await file.load('src/main.rs')
    expect(file.language?.name).toBe('rust')
  })

  it('does not keep the language of the previous file while the next one loads', async () => {
    const file = new FileLanguage()
    await file.load('a.rs')
    const next = file.load('b.go')
    expect(file.language).toBeNull()
    await next
    expect(file.language?.name).toBe('go')
  })

  it('ignores a load that was replaced by a newer one', async () => {
    const file = new FileLanguage()
    const first = file.load('a.rs')
    const second = file.load('b.go')
    await Promise.all([first, second])
    expect(file.language?.name).toBe('go')
  })
})
