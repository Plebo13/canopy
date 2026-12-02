import type { Language } from '@codemirror/language'
import { beforeAll, describe, expect, it } from 'vitest'
import type { DiffLine, Hunk, LineKind } from './api/diff'
import {
  canHighlight,
  highlightDiff,
  highlightLines,
  MAX_LINE_LENGTH,
  MAX_TEXT_LENGTH,
  type Token,
} from './highlight'
import { loadLanguage } from './languages'

let js: Language
let rust: Language
beforeAll(async () => {
  js = (await loadLanguage('javascript')).language
  rust = (await loadLanguage('rust')).language
})

const join = (lines: Token[][]) => lines.map((l) => l.map((t) => t.text).join(''))
const classOf = (line: Token[], text: string) => line.find((t) => t.text === text)?.classes

describe('highlightLines', () => {
  it('splits a text into lines of tokens', () => {
    const lines = highlightLines('const a = 1\nreturn "x"', js)
    expect(lines).toHaveLength(2)
    expect(classOf(lines[0], 'const')).toBe('tok-keyword')
    expect(classOf(lines[0], '1')).toBe('tok-number')
    expect(classOf(lines[1], '"x"')).toBe('tok-string')
  })

  it('shows plain text without a language', () => {
    expect(highlightLines('a b\n\nc', null)).toEqual([
      [{ text: 'a b', classes: '' }],
      [],
      [{ text: 'c', classes: '' }],
    ])
  })

  it('has an empty last line for a trailing newline', () => {
    expect(highlightLines('a\n', null)).toEqual([[{ text: 'a', classes: '' }], []])
    expect(highlightLines('', null)).toEqual([[]])
  })

  it('gives the empty lines no tokens and keeps the line count', () => {
    const lines = highlightLines('let a\n\n\nlet b', js)
    expect(lines).toHaveLength(4)
    expect(lines[1]).toEqual([])
    expect(lines[2]).toEqual([])
  })

  it('splits a token that spans lines', () => {
    const lines = highlightLines('/* one\n two */ let x', js)
    expect(lines[0]).toEqual([{ text: '/* one', classes: 'tok-comment' }])
    expect(lines[1][0]).toEqual({ text: ' two */', classes: 'tok-comment' })
    expect(classOf(lines[1], 'let')).toBe('tok-keyword')
  })

  it('handles CRLF and leaves the carriage return out', () => {
    const lines = highlightLines('const a = 1\r\nconst b = 2\r\n', js)
    expect(lines).toHaveLength(3)
    expect(join(lines)).toEqual(['const a = 1', 'const b = 2', ''])
    expect(classOf(lines[1], 'const')).toBe('tok-keyword')
  })

  it('handles a CRLF line in plain text', () => {
    expect(highlightLines('a\r\nb', null)).toEqual([
      [{ text: 'a', classes: '' }],
      [{ text: 'b', classes: '' }],
    ])
  })

  it('does not highlight a line that is too long, and keeps the others', () => {
    const long = 'x'.repeat(MAX_LINE_LENGTH + 1)
    const lines = highlightLines(`const a = 1\nlet s = "${long}"\nconst b = 2`, js)
    expect(lines).toHaveLength(3)
    expect(lines[1]).toEqual([{ text: `let s = "${long}"`, classes: '' }])
    expect(classOf(lines[0], 'const')).toBe('tok-keyword')
    expect(classOf(lines[2], 'const')).toBe('tok-keyword')
  })

  it('highlights a line of exactly the longest length', () => {
    const text = `const s = "${'x'.repeat(MAX_LINE_LENGTH - 12)}"`
    expect(text).toHaveLength(MAX_LINE_LENGTH)
    expect(classOf(highlightLines(text, js)[0], 'const')).toBe('tok-keyword')
  })

  it('does not highlight a text that is too large', () => {
    const text = 'a\n'.repeat(MAX_TEXT_LENGTH / 2 + 1)
    const lines = highlightLines(text, js)
    expect(lines[0]).toEqual([{ text: 'a', classes: '' }])
    expect(lines.flat().every((t) => t.classes === '')).toBe(true)
  })

  it('keeps unusual characters as text', () => {
    const lines = highlightLines('const s = "<b>&amp;</b>" // 日本語 😀', js)
    expect(join(lines)).toEqual(['const s = "<b>&amp;</b>" // 日本語 😀'])
  })
})

describe('canHighlight', () => {
  it('accepts up to the limit', () => {
    expect(canHighlight(0)).toBe(true)
    expect(canHighlight(MAX_TEXT_LENGTH)).toBe(true)
    expect(canHighlight(MAX_TEXT_LENGTH + 1)).toBe(false)
  })
})

const line = (kind: LineKind, text: string): DiffLine => ({
  kind,
  text,
  oldLine: null,
  newLine: null,
  noNewline: false,
})
const hunk = (lines: DiffLine[]): Hunk => ({
  oldStart: 1,
  oldLines: 1,
  newStart: 1,
  newLines: 1,
  section: '',
  lines,
})

describe('highlightDiff', () => {
  it('gives tokens for every line of every hunk', () => {
    const hunks = [
      hunk([
        line('context', 'let a = 1'),
        line('removed', 'let b = 2'),
        line('added', 'let c = 3'),
      ]),
      hunk([line('added', 'return 1')]),
    ]
    const out = highlightDiff(hunks, js)!
    expect(out.map((h) => h.length)).toEqual([3, 1])
    expect(join(out[0])).toEqual(['let a = 1', 'let b = 2', 'let c = 3'])
    expect(classOf(out[0][1], 'let')).toBe('tok-keyword')
    expect(classOf(out[1][0], 'return')).toBe('tok-keyword')
  })

  it('returns null without a language', () => {
    expect(highlightDiff([hunk([line('added', 'a')])], null)).toBeNull()
  })

  it('returns null for a diff that is too large', () => {
    const big = line('added', 'x'.repeat(MAX_TEXT_LENGTH + 1))
    expect(highlightDiff([hunk([big])], js)).toBeNull()
  })

  it('parses the old and the new side apart', () => {
    // The removed line opens a comment. It must not colour the added line.
    const out = highlightDiff(
      [
        hunk([
          line('removed', '/* start'),
          line('added', 'let x = 1'),
          line('context', 'let y = 2'),
        ]),
      ],
      js,
    )!
    expect(out[0][0]).toEqual([{ text: '/* start', classes: 'tok-comment' }])
    expect(classOf(out[0][1], 'let')).toBe('tok-keyword')
    expect(classOf(out[0][2], 'let')).toBe('tok-keyword')
  })

  it('shows a comment that continues over context lines on the new side', () => {
    const out = highlightDiff(
      [hunk([line('added', '/* start'), line('context', 'let inside'), line('added', '*/')])],
      js,
    )!
    expect(out[0][1]).toEqual([{ text: 'let inside', classes: 'tok-comment' }])
  })

  it('removes the carriage return of CRLF lines', () => {
    const out = highlightDiff([hunk([line('added', 'let a = 1\r'), line('added', 'let b\r')])], js)!
    expect(join(out[0])).toEqual(['let a = 1', 'let b'])
  })

  it('works for an empty diff and an empty line', () => {
    expect(highlightDiff([], rust)).toEqual([])
    expect(highlightDiff([hunk([line('context', '')])], rust)).toEqual([[[]]])
  })
})
