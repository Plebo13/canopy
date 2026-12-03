import { describe, expect, it } from 'vitest'
import { Navigation } from './navigation.svelte'

describe('Navigation', () => {
  it('starts on the history without a file view', () => {
    const nav = new Navigation()
    expect(nav.mode).toBe('history')
    expect(nav.fileView).toBeNull()
  })

  it('switches between history and changes', () => {
    const nav = new Navigation()
    nav.show('changes')
    expect(nav.mode).toBe('changes')
    nav.show('history')
    expect(nav.mode).toBe('history')
  })

  it('opens a file and keeps the mode', () => {
    const nav = new Navigation()
    nav.show('changes')
    nav.openFile('src/a.ts', 'blame', 'abc')
    expect(nav.fileView).toEqual({ path: 'src/a.ts', commit: 'abc', tab: 'blame' })
    expect(nav.mode).toBe('changes')
  })

  it('closes the file and returns to the mode it was opened from', () => {
    const nav = new Navigation()
    nav.show('changes')
    nav.openFile('a', 'history', null)
    nav.closeFile()
    expect(nav.fileView).toBeNull()
    expect(nav.mode).toBe('changes')
  })

  it('closes the file when a sidebar entry is chosen, also the one that is already active', () => {
    const nav = new Navigation()
    nav.openFile('a', 'history', null)
    nav.show('history')
    expect(nav.fileView).toBeNull()
    expect(nav.mode).toBe('history')
  })

  it('replaces the file view when another file opens', () => {
    const nav = new Navigation()
    nav.openFile('a', 'history', null)
    nav.openFile('b', 'blame', 'c1')
    expect(nav.fileView).toEqual({ path: 'b', commit: 'c1', tab: 'blame' })
  })
})
