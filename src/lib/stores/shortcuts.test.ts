import { afterEach, describe, expect, it, vi } from 'vitest'
import { handleKeydown, isMac, registerShortcuts } from './shortcuts.svelte'

/** A Cmd/Ctrl key press, as the window sees it. */
function press(key: string, { target = document.body, shift = false } = {}) {
  const event = new KeyboardEvent('keydown', {
    key,
    metaKey: isMac,
    ctrlKey: !isMac,
    shiftKey: shift,
    bubbles: true,
    cancelable: true,
  })
  // After the dispatch, `event.target` stays set, as it is for the window listener.
  target.dispatchEvent(event)
  handleKeydown(event)
  return event
}

afterEach(() => {
  document.body.innerHTML = ''
})

describe('handleKeydown', () => {
  it('runs the handler and keeps the page from seeing the key', () => {
    const run = vi.fn()
    const stop = registerShortcuts({ 'open-repository': run })
    const event = press('o')
    stop()
    expect(run).toHaveBeenCalledOnce()
    expect(event.defaultPrevented).toBe(true)
  })

  it('lets the key through when the handler says it does not apply', () => {
    const stop = registerShortcuts({ commit: () => false })
    const event = press('Enter')
    stop()
    expect(event.defaultPrevented).toBe(false)
  })

  it('lets the key through when nothing handles the shortcut', () => {
    expect(press('o').defaultPrevented).toBe(false)
  })

  it('uses the newest handler, and the old one cannot remove it', () => {
    const first = vi.fn()
    const second = vi.fn()
    const stopFirst = registerShortcuts({ 'new-tab': first })
    const stopSecond = registerShortcuts({ 'new-tab': second })
    stopFirst()
    press('t')
    stopSecond()
    press('t')
    expect(first).not.toHaveBeenCalled()
    expect(second).toHaveBeenCalledOnce()
  })

  it('runs nothing while a menu is open', () => {
    document.body.innerHTML = '<ul role="menu"></ul>'
    const run = vi.fn()
    const stop = registerShortcuts({ 'open-repository': run })
    press('o')
    stop()
    expect(run).not.toHaveBeenCalled()
  })

  it('runs only the help keys while only the help overlay is open', () => {
    document.body.innerHTML = '<dialog id="shortcut-help" open></dialog>'
    const open = vi.fn()
    const push = vi.fn()
    const help = vi.fn()
    const stop = registerShortcuts({ 'open-repository': open, push, help })
    press('o')
    press('P', { shift: true })
    const event = press('/')
    stop()
    expect(open).not.toHaveBeenCalled()
    expect(push).not.toHaveBeenCalled()
    expect(help).toHaveBeenCalledOnce()
    expect(event.defaultPrevented).toBe(true)
  })

  it('does not open the help over another dialog', () => {
    document.body.innerHTML = '<dialog open></dialog>'
    const help = vi.fn()
    const stop = registerShortcuts({ help })
    press('/')
    handleKeydown(new KeyboardEvent('keydown', { key: '?', shiftKey: true }))
    stop()
    expect(help).not.toHaveBeenCalled()
  })

  it('runs nothing while the help is open with another dialog', () => {
    document.body.innerHTML = '<dialog id="shortcut-help" open></dialog><dialog open></dialog>'
    const help = vi.fn()
    const stop = registerShortcuts({ help })
    press('/')
    stop()
    expect(help).not.toHaveBeenCalled()
  })

  it('opens the help when nothing else is open', () => {
    const help = vi.fn()
    const stop = registerShortcuts({ help })
    press('/')
    handleKeydown(new KeyboardEvent('keydown', { key: '?', shiftKey: true }))
    stop()
    expect(help).toHaveBeenCalledTimes(2)
  })

  it('runs commit but not fetch while a text field has the focus', () => {
    document.body.innerHTML = '<textarea></textarea>'
    const field = document.querySelector('textarea')!
    const fetch = vi.fn()
    const commit = vi.fn()
    const stop = registerShortcuts({ fetch, commit })
    press('F', { target: field, shift: true })
    press('Enter', { target: field })
    stop()
    expect(fetch).not.toHaveBeenCalled()
    expect(commit).toHaveBeenCalledOnce()
  })
})
