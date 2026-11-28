import { describe, expect, it } from 'vitest'
import { closeTab, openTab } from './tabs'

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
