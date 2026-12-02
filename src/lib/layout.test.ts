import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  clampSize,
  KEY_STEP,
  KEY_STEP_LARGE,
  loadSize,
  paneKey,
  saveSize,
  sizeForDrag,
  sizeForKey,
} from './layout'

const limits = { min: 180, max: 480 }

beforeEach(() => localStorage.clear())

describe('clampSize', () => {
  it('keeps a size inside the limits', () => {
    expect(clampSize(300, limits)).toBe(300)
    expect(clampSize(180, limits)).toBe(180)
    expect(clampSize(480, limits)).toBe(480)
  })

  it('raises a size below the minimum and lowers a size above the maximum', () => {
    expect(clampSize(10, limits)).toBe(180)
    expect(clampSize(-50, limits)).toBe(180)
    expect(clampSize(9000, limits)).toBe(480)
  })

  it('rounds to whole pixels', () => {
    expect(clampSize(300.6, limits)).toBe(301)
  })

  it('uses the fallback (clamped) for a value that is not a number', () => {
    expect(clampSize(NaN, limits, 250)).toBe(250)
    expect(clampSize(Infinity, limits, 250)).toBe(250)
    expect(clampSize(NaN, limits, 5000)).toBe(480)
    expect(clampSize(NaN, limits)).toBe(180)
  })

  it('lets the minimum win when the maximum is below it', () => {
    expect(clampSize(300, { min: 200, max: 100 })).toBe(200)
  })
})

describe('loadSize', () => {
  it('returns the default when nothing is saved', () => {
    expect(loadSize('sidebar', limits, 240)).toBe(240)
  })

  it('clamps the default', () => {
    expect(loadSize('sidebar', limits, 10)).toBe(180)
    expect(loadSize('sidebar', limits, 10_000)).toBe(480)
  })

  it('returns a saved size', () => {
    saveSize('sidebar', 320)
    expect(loadSize('sidebar', limits, 240)).toBe(320)
  })

  it('saves one size per pane key', () => {
    saveSize('sidebar', 320)
    saveSize('details', 400)
    expect(loadSize('sidebar', limits, 240)).toBe(320)
    expect(loadSize('details', limits, 240)).toBe(400)
    expect(loadSize('other', limits, 240)).toBe(240)
  })

  it('clamps a saved size that is outside the limits', () => {
    saveSize('sidebar', 50)
    expect(loadSize('sidebar', limits, 240)).toBe(180)
    saveSize('sidebar', 5000)
    expect(loadSize('sidebar', limits, 240)).toBe(480)
  })

  it.each(['', ' ', 'wide', 'NaN', 'Infinity', '-5', '12px', '1e3', '{"a":1}', 'null'])(
    'returns the default for the invalid saved value %j',
    (value) => {
      localStorage.setItem(paneKey('sidebar'), value)
      expect(loadSize('sidebar', limits, 240)).toBe(240)
    },
  )

  it('returns the default when storage cannot be read', () => {
    const spy = vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('blocked')
    })
    expect(loadSize('sidebar', limits, 240)).toBe(240)
    spy.mockRestore()
  })
})

describe('saveSize', () => {
  it('writes a rounded whole number under the pane key', () => {
    saveSize('sidebar', 300.4)
    expect(localStorage.getItem(paneKey('sidebar'))).toBe('300')
  })

  it('does not throw when storage is full', () => {
    const spy = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('quota')
    })
    expect(() => saveSize('sidebar', 300)).not.toThrow()
    spy.mockRestore()
  })
})

describe('sizeForKey', () => {
  const left = { orientation: 'vertical', edge: 'end' } as const
  const right = { orientation: 'vertical', edge: 'start' } as const
  const top = { orientation: 'horizontal', edge: 'end' } as const

  it('grows a left pane with ArrowRight and shrinks it with ArrowLeft', () => {
    expect(sizeForKey('ArrowRight', 300, limits, left)).toBe(300 + KEY_STEP)
    expect(sizeForKey('ArrowLeft', 300, limits, left)).toBe(300 - KEY_STEP)
  })

  it('moves the splitter, so a right pane shrinks with ArrowRight', () => {
    expect(sizeForKey('ArrowRight', 300, limits, right)).toBe(300 - KEY_STEP)
    expect(sizeForKey('ArrowLeft', 300, limits, right)).toBe(300 + KEY_STEP)
  })

  it('uses the vertical arrows for a horizontal splitter only', () => {
    expect(sizeForKey('ArrowDown', 300, limits, top)).toBe(300 + KEY_STEP)
    expect(sizeForKey('ArrowUp', 300, limits, top)).toBe(300 - KEY_STEP)
    expect(sizeForKey('ArrowRight', 300, limits, top)).toBeNull()
    expect(sizeForKey('ArrowDown', 300, limits, left)).toBeNull()
  })

  it('takes a large step with the large option', () => {
    expect(sizeForKey('ArrowRight', 300, limits, { ...left, large: true })).toBe(
      300 + KEY_STEP_LARGE,
    )
  })

  it('stops at the limits', () => {
    expect(sizeForKey('ArrowLeft', 185, limits, left)).toBe(180)
    expect(sizeForKey('ArrowRight', 475, limits, left)).toBe(480)
  })

  it('jumps to the limits with Home and End', () => {
    expect(sizeForKey('Home', 300, limits, left)).toBe(180)
    expect(sizeForKey('End', 300, limits, left)).toBe(480)
  })

  it('ignores other keys', () => {
    expect(sizeForKey('a', 300, limits, left)).toBeNull()
    expect(sizeForKey('Tab', 300, limits, left)).toBeNull()
  })
})

describe('sizeForDrag', () => {
  it('adds the move to a pane at the start and clamps it', () => {
    expect(sizeForDrag(300, 40, limits, 'end')).toBe(340)
    expect(sizeForDrag(300, -500, limits, 'end')).toBe(180)
    expect(sizeForDrag(300, 500, limits, 'end')).toBe(480)
  })

  it('reverses the move for a pane at the end of the layout', () => {
    expect(sizeForDrag(300, 40, limits, 'start')).toBe(260)
    expect(sizeForDrag(300, -40, limits, 'start')).toBe(340)
  })
})
