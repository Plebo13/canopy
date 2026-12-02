import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { paneKey } from '../layout'
import Splitter from './Splitter.svelte'

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined

/** Mount a splitter with a bound size. `state.size` follows the splitter. */
function setup(extra: Record<string, unknown> = {}, initial = 240) {
  const state = $state({ size: initial })
  component = mount(Splitter, {
    target,
    props: {
      get size() {
        return state.size
      },
      set size(value: number) {
        state.size = value
      },
      min: 160,
      max: 400,
      storageKey: 'sidebar',
      label: 'Resize the sidebar',
      ...extra,
    },
  })
  flushSync()
  return { state, bar: target.querySelector<HTMLElement>('[role="separator"]')! }
}

const press = (bar: HTMLElement, key: string, init: KeyboardEventInit = {}) => {
  bar.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init }))
  flushSync()
}

beforeEach(() => {
  localStorage.clear()
  target = document.body.appendChild(document.createElement('div'))
})

afterEach(() => {
  if (component) unmount(component)
  component = undefined
  target.remove()
})

describe('Splitter', () => {
  it('is a focusable separator with a name and value range', () => {
    const { bar } = setup()
    expect(bar.tabIndex).toBe(0)
    expect(bar.getAttribute('aria-label')).toBe('Resize the sidebar')
    expect(bar.getAttribute('aria-orientation')).toBe('vertical')
    expect(bar.getAttribute('aria-valuenow')).toBe('240')
    expect(bar.getAttribute('aria-valuemin')).toBe('160')
    expect(bar.getAttribute('aria-valuemax')).toBe('400')
  })

  it('starts with the saved size', () => {
    localStorage.setItem(paneKey('sidebar'), '300')
    const { state, bar } = setup()
    expect(state.size).toBe(300)
    expect(bar.getAttribute('aria-valuenow')).toBe('300')
  })

  it('ignores an invalid saved size', () => {
    localStorage.setItem(paneKey('sidebar'), 'wide')
    expect(setup().state.size).toBe(240)
  })

  it('moves with the arrow keys, updates aria-valuenow and saves the size', () => {
    const { state, bar } = setup()
    press(bar, 'ArrowRight')
    expect(state.size).toBe(256)
    expect(bar.getAttribute('aria-valuenow')).toBe('256')
    expect(localStorage.getItem(paneKey('sidebar'))).toBe('256')
    press(bar, 'ArrowLeft', { shiftKey: true })
    expect(state.size).toBe(192)
  })

  it('stops at the limits', () => {
    const { state, bar } = setup()
    press(bar, 'End')
    expect(state.size).toBe(400)
    press(bar, 'ArrowRight')
    expect(state.size).toBe(400)
    press(bar, 'Home')
    expect(state.size).toBe(160)
  })

  it('does not handle keys with Ctrl, Alt or Meta, or other keys', () => {
    const { state, bar } = setup()
    press(bar, 'ArrowRight', { ctrlKey: true })
    press(bar, 'ArrowRight', { altKey: true })
    press(bar, 'ArrowRight', { metaKey: true })
    press(bar, 'a')
    expect(state.size).toBe(240)
  })

  it('uses the up and down arrows when it is horizontal', () => {
    const { state, bar } = setup({ orientation: 'horizontal' })
    expect(bar.getAttribute('aria-orientation')).toBe('horizontal')
    press(bar, 'ArrowRight')
    expect(state.size).toBe(240)
    press(bar, 'ArrowDown')
    expect(state.size).toBe(256)
  })

  it('resets to the first size on double click', () => {
    const { state, bar } = setup()
    press(bar, 'End')
    bar.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))
    flushSync()
    expect(state.size).toBe(240)
    expect(localStorage.getItem(paneKey('sidebar'))).toBe('240')
  })
})
