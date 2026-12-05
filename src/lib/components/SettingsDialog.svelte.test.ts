import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { settings, settingsDialog } from '../stores/settings.svelte'
import SettingsDialog from './SettingsDialog.svelte'

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined

beforeEach(() => {
  localStorage.clear()
  settings.terminalCommand = ''
  settings.editorCommand = ''
  // jsdom has no modal dialog.
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '')
  }
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open')
    this.dispatchEvent(new Event('close'))
  }
  target = document.body.appendChild(document.createElement('div'))
  component = mount(SettingsDialog, { target })
  flushSync()
})

afterEach(() => {
  if (component) unmount(component)
  component = undefined
  settingsDialog.open = false
  target.remove()
})

const input = (name: string) =>
  [...target.querySelectorAll('label')]
    .find((l) => l.textContent?.includes(name))!
    .querySelector('input')!

describe('SettingsDialog', () => {
  it('opens from the store and closes with the Close button', () => {
    const dialog = target.querySelector('dialog')!
    expect(dialog.open).toBe(false)
    settingsDialog.open = true
    flushSync()
    expect(dialog.open).toBe(true)
    expect(dialog.getAttribute('aria-labelledby')).toBe('settings-title')
    ;[...target.querySelectorAll('button')].find((b) => b.textContent === 'Close')!.click()
    flushSync()
    expect(dialog.open).toBe(false)
    expect(settingsDialog.open).toBe(false)
  })

  it('has labelled fields with a help text for the terminal and the editor', () => {
    for (const name of ['Terminal command', 'Editor command']) {
      const field = input(name)
      const help = document.getElementById(field.getAttribute('aria-describedby')!)
      expect(help?.textContent?.length, name).toBeGreaterThan(20)
    }
  })

  it('saves what the user types', () => {
    const editor = input('Editor command')
    editor.value = 'code --reuse-window'
    editor.dispatchEvent(new Event('input', { bubbles: true }))
    flushSync()
    expect(settings.editorCommand).toBe('code --reuse-window')
    expect(localStorage.getItem('canopy.editorCommand')).toBe('code --reuse-window')
    expect(settings.hasEditor).toBe(true)
  })

  it('shows the saved commands', () => {
    settings.terminalCommand = 'kitty'
    flushSync()
    expect(input('Terminal command').value).toBe('kitty')
  })
})

describe('SettingsDialog focus', () => {
  it('gives the focus back to the Settings button, also when a click did not focus it', async () => {
    const { default: StatusBar } = await import('./StatusBar.svelte')
    const bar = mount(StatusBar, { target })
    flushSync()
    const button = [...target.querySelectorAll('button')].find(
      (b) => b.textContent?.trim() === 'Settings',
    )!
    // WebKit on macOS does not focus a button on a mouse click. `click()` does the same here.
    expect(document.activeElement).toBe(document.body)
    button.click()
    flushSync()
    expect(target.querySelector('dialog')!.open).toBe(true)
    ;[...target.querySelectorAll('button')].find((b) => b.textContent === 'Close')!.click()
    flushSync()
    expect(target.querySelector('dialog')!.open).toBe(false)
    expect(document.activeElement).toBe(button)
    unmount(bar)
  })
})
