import { describe, expect, it } from 'vitest'
import { avatarColor, avatarHue, initials } from './avatar'

describe('initials', () => {
  it('uses the first letter of the first and the last word', () => {
    expect(initials('Ada Lovelace')).toBe('AL')
    expect(initials('Grace Brewster Murray Hopper')).toBe('GH')
  })

  it('uses one letter for one word', () => {
    expect(initials('ada')).toBe('A')
  })

  it('splits at dots, dashes and underscores', () => {
    expect(initials('ada.lovelace')).toBe('AL')
    expect(initials('jean-luc_picard')).toBe('JP')
  })

  it('ignores extra spaces and symbols', () => {
    expect(initials('  Ada   Lovelace  ')).toBe('AL')
    expect(initials('"Ada" (Lovelace)')).toBe('AL')
  })

  it('works for letters that are not ASCII, also outside the BMP', () => {
    expect(initials('émile zola')).toBe('ÉZ')
    expect(initials('李 小龍')).toBe('李小')
    expect(initials('𝒜da')).toBe('𝒜')
  })

  it('gives a question mark when there is no letter', () => {
    expect(initials('')).toBe('?')
    expect(initials('  ')).toBe('?')
    expect(initials('<>')).toBe('?')
  })
})

describe('avatarHue', () => {
  it('is the same for the same text and ignores case and spaces at the ends', () => {
    expect(avatarHue('Ada@Example.com')).toBe(avatarHue(' ada@example.com '))
  })

  it('stays between 0 and 359', () => {
    for (const seed of ['', 'a', 'ada@example.com', '李@例.com', 'x'.repeat(1000)]) {
      const hue = avatarHue(seed)
      expect(Number.isInteger(hue)).toBe(true)
      expect(hue).toBeGreaterThanOrEqual(0)
      expect(hue).toBeLessThan(360)
    }
  })

  it('gives different hues to different people', () => {
    const hues = new Set(['a@x.org', 'b@x.org', 'c@x.org', 'd@x.org'].map(avatarHue))
    expect(hues.size).toBeGreaterThan(1)
  })
})

describe('avatarColor', () => {
  it('makes an hsl colour from the hue', () => {
    expect(avatarColor(200)).toBe('hsl(200 45% 30%)')
  })

  it('keeps white text readable for every hue (contrast at least 4.5)', () => {
    const luminance = (r: number, g: number, b: number) => {
      const lin = (c: number) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
      return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    }
    const rgb = (h: number, s: number, l: number): [number, number, number] => {
      const k = (n: number) => (n + h / 30) % 12
      const a = s * Math.min(l, 1 - l)
      const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)))
      return [f(0), f(8), f(4)]
    }
    for (let hue = 0; hue < 360; hue++) {
      const [r, g, b] = rgb(hue, 0.45, 0.3)
      expect(1.05 / (luminance(r, g, b) + 0.05), `hue ${hue}`).toBeGreaterThanOrEqual(4.5)
    }
  })
})
