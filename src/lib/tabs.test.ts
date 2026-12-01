import { describe, expect, it } from 'vitest'
import { closeActiveTab, closeTab, cycleTab, openTab } from './tabs'

describe('openTab', () => {
  it('adds a new tab at the end and selects it', () => {
    expect(openTab({ open: ['a'], active: null }, 'b')).toEqual({ open: ['a', 'b'], active: 'b' })
  })

  it('selects an existing tab without a duplicate', () => {
    expect(openTab({ open: ['a', 'b'], active: 'b' }, 'a')).toEqual({
      open: ['a', 'b'],
      active: 'a',
    })
  })
})

describe('closeTab', () => {
  it('selects the tab to the right of the closed active tab', () => {
    expect(closeTab({ open: ['a', 'b', 'c'], active: 'b' }, 'b')).toEqual({
      open: ['a', 'c'],
      active: 'c',
    })
  })

  it('selects the tab to the left when the last tab closes', () => {
    expect(closeTab({ open: ['a', 'b'], active: 'b' }, 'b')).toEqual({ open: ['a'], active: 'a' })
  })

  it('shows the manager when no tab is left', () => {
    expect(closeTab({ open: ['a'], active: 'a' }, 'a')).toEqual({ open: [], active: null })
  })

  it('keeps the active tab when another tab closes', () => {
    expect(closeTab({ open: ['a', 'b'], active: 'a' }, 'b')).toEqual({ open: ['a'], active: 'a' })
  })
})

describe('closeActiveTab', () => {
  it('closes the active tab and selects the tab to its right', () => {
    expect(closeActiveTab({ open: ['a', 'b', 'c'], active: 'b' })).toEqual({
      open: ['a', 'c'],
      active: 'c',
    })
  })

  it('selects the tab to the left when the last tab closes', () => {
    expect(closeActiveTab({ open: ['a', 'b'], active: 'b' })).toEqual({
      open: ['a'],
      active: 'a',
    })
  })

  it('shows the manager when the only tab closes', () => {
    expect(closeActiveTab({ open: ['a'], active: 'a' })).toEqual({ open: [], active: null })
  })

  it('does nothing while the manager is shown', () => {
    const tabs = { open: ['a', 'b'], active: null }
    expect(closeActiveTab(tabs)).toBe(tabs)
  })

  it('does nothing without open tabs', () => {
    const tabs = { open: [], active: null }
    expect(closeActiveTab(tabs)).toBe(tabs)
  })
})

describe('cycleTab', () => {
  const tabs = { open: ['a', 'b'], active: 'a' }

  it('moves to the next and the previous tab', () => {
    expect(cycleTab(tabs, 1).active).toBe('b')
    expect(cycleTab({ ...tabs, active: 'b' }, -1).active).toBe('a')
  })

  it('counts the repository manager as the first tab', () => {
    expect(cycleTab({ ...tabs, active: null }, 1).active).toBe('a')
    expect(cycleTab(tabs, -1).active).toBeNull()
  })

  it('wraps around at both ends', () => {
    expect(cycleTab({ ...tabs, active: 'b' }, 1).active).toBeNull()
    expect(cycleTab({ ...tabs, active: null }, -1).active).toBe('b')
  })

  it('does nothing without open tabs', () => {
    const none = { open: [], active: null }
    expect(cycleTab(none, 1)).toBe(none)
  })
})
