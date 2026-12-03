import { describe, expect, it } from 'vitest'
import { commandLine, folderName, prependCapped, quoteArg, timeOfDay } from './commandLog'

describe('quoteArg', () => {
  it('leaves simple arguments alone', () => {
    expect(quoteArg('--porcelain=v2')).toBe('--porcelain=v2')
    expect(quoteArg('src/a.txt')).toBe('src/a.txt')
  })

  it('quotes spaces, shell characters and quotes', () => {
    expect(quoteArg('a b')).toBe("'a b'")
    expect(quoteArg('x; rm -rf /')).toBe("'x; rm -rf /'")
    expect(quoteArg("it's")).toBe("'it'\\''s'")
    expect(quoteArg('')).toBe("''")
  })
})

describe('commandLine', () => {
  it('prefixes git', () => {
    expect(commandLine(['commit', '-m', 'Fix bug'])).toBe("git commit -m 'Fix bug'")
  })

  it('uses the program of a non-Git entry', () => {
    expect(commandLine(['-a', 'Terminal', '/a b'], '/usr/bin/open')).toBe(
      "/usr/bin/open -a Terminal '/a b'",
    )
    expect(commandLine(['x'], 'C:\\Program Files\\ed.exe')).toBe("'C:\\Program Files\\ed.exe' x")
  })
})

describe('prependCapped', () => {
  it('keeps the newest items', () => {
    expect(prependCapped([2, 1], 3, 2)).toEqual([3, 2])
    expect(prependCapped([], 1, 2)).toEqual([1])
  })
})

describe('folderName', () => {
  it('works with both separators', () => {
    expect(folderName('/home/ana/canopy')).toBe('canopy')
    expect(folderName('C:\\Users\\ana\\canopy\\')).toBe('canopy')
  })
})

describe('timeOfDay', () => {
  it('pads to two digits', () => {
    const ms = new Date(2026, 0, 1, 9, 5, 3).getTime()
    expect(timeOfDay(ms)).toBe('09:05:03')
  })
})
