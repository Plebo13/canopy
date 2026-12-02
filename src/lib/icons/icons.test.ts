import { describe, expect, it } from 'vitest'
import { ICON_NAMES, ICONS, iconFiles, svgInner } from '.'

describe('icon set', () => {
  it('has one file for each name and no other files', () => {
    expect([...iconFiles].sort()).toEqual([...ICON_NAMES].sort())
  })

  it('lists each name once', () => {
    expect(new Set(ICON_NAMES).size).toBe(ICON_NAMES.length)
  })

  it('has a drawing for each icon, without the svg wrapper or a comment', () => {
    for (const name of ICON_NAMES) {
      expect(ICONS[name], name).toMatch(/^<(path|circle|rect|line|polyline|polygon|ellipse)/)
      expect(ICONS[name], name).not.toContain('<svg')
      expect(ICONS[name], name).not.toContain('<!--')
    }
  })
})

describe('svgInner', () => {
  it('returns the content of the svg element', () => {
    expect(svgInner('<!-- c --><svg a="1">\n  <path d="M0 0" />\n</svg>')).toBe('<path d="M0 0" />')
  })

  it('returns an empty string for text that is not an svg', () => {
    expect(svgInner('')).toBe('')
    expect(svgInner('hello')).toBe('')
  })
})
