/// <reference types="node" />
import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'

const css = readFileSync('src/styles/global.css', 'utf8') // Vitest runs in the repository root.

type Tokens = Record<string, string>

/** The colour tokens (`--name: #rrggbb`) of one rule block. */
function colours(block: string): Tokens {
  return Object.fromEntries(
    [...block.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6})\s*;/gi)].map((m) => [m[1], m[2]]),
  )
}

const darkStart = css.indexOf(":root[data-theme='dark']")
const light = colours(css.slice(css.indexOf(':root {'), darkStart))
const dark = { ...light, ...colours(css.slice(darkStart, css.indexOf('*,'))) }

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
  const lin = (c: number) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/** WCAG contrast ratio of two colours. */
function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

const AA = 4.5
const grounds = ['color-bg', 'color-surface', 'color-hover', 'color-selection']
const textual = [
  'color-text',
  'color-text-muted',
  'color-accent',
  'color-danger',
  'color-ref-branch',
  'color-ref-remote',
  'color-ref-tag',
]
const status = ['added', 'modified', 'deleted', 'renamed', 'conflicted', 'untracked']
const lanes = Array.from({ length: 8 }, (_, i) => `lane-${i + 1}`)

describe.each([
  ['light', light],
  ['dark', dark],
])('%s theme tokens', (_name, tokens) => {
  it('defines every status colour and 8 lane colours', () => {
    for (const s of status) {
      expect(tokens[`color-status-${s}`], s).toBeDefined()
      expect(tokens[`color-status-${s}-bg`], s).toBeDefined()
    }
    for (const lane of lanes) expect(tokens[lane], lane).toBeDefined()
    expect(new Set(lanes.map((l) => tokens[l])).size).toBe(8)
  })

  it.each(grounds)('has AA contrast for colours on %s', (ground) => {
    const names = [...textual, ...status.map((s) => `color-status-${s}`), ...lanes]
    for (const name of names) {
      expect(contrast(tokens[name], tokens[ground]), `${name} on ${ground}`).toBeGreaterThanOrEqual(
        AA,
      )
    }
  })

  it('has AA contrast for a status colour on its own tint', () => {
    for (const s of status) {
      const ratio = contrast(tokens[`color-status-${s}`], tokens[`color-status-${s}-bg`])
      expect(ratio, s).toBeGreaterThanOrEqual(AA)
    }
  })

  it('has AA contrast for text on rows and on filled buttons', () => {
    const pairs = [
      ['color-text', 'color-selection'],
      ['color-text', 'color-selection-inactive'],
      ['color-text', 'color-hover'],
      ['color-text-muted', 'color-selection'],
      ['color-on-accent', 'color-accent'],
      ['color-on-danger', 'color-danger'],
    ]
    for (const [fg, bg] of pairs) {
      expect(contrast(tokens[fg], tokens[bg]), `${fg} on ${bg}`).toBeGreaterThanOrEqual(AA)
    }
  })
})
