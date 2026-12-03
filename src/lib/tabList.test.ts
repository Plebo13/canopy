import { describe, expect, it } from 'vitest'
import { tabForKey } from './tabList'

describe('tabForKey', () => {
  it('moves right and left', () => {
    expect(tabForKey('ArrowRight', 0, 3)).toBe(1)
    expect(tabForKey('ArrowLeft', 2, 3)).toBe(1)
  })

  it('wraps around at the ends', () => {
    expect(tabForKey('ArrowRight', 2, 3)).toBe(0)
    expect(tabForKey('ArrowLeft', 0, 3)).toBe(2)
  })

  it('goes to the first and the last tab', () => {
    expect(tabForKey('Home', 2, 3)).toBe(0)
    expect(tabForKey('End', 0, 3)).toBe(2)
  })

  it('ignores other keys and an empty list', () => {
    expect(tabForKey('ArrowDown', 0, 3)).toBeNull()
    expect(tabForKey('a', 0, 3)).toBeNull()
    expect(tabForKey('ArrowRight', 0, 0)).toBeNull()
  })

  it('stays on one tab when there is only one', () => {
    expect(tabForKey('ArrowRight', 0, 1)).toBe(0)
    expect(tabForKey('ArrowLeft', 0, 1)).toBe(0)
  })
})
