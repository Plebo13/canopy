/**
 * Syntax highlighting as data. The Lezer parser of a language gives a tree.
 * `highlightLines` turns the tree into lines of tokens, and a component
 * renders each token as a text span with a CSS class. There is no HTML string
 * anywhere, so file content cannot add markup.
 *
 * The classes are `tok-keyword`, `tok-string` and so on, from
 * `classHighlighter`. `src/styles/global.css` colours them for both themes.
 */

import type { Language } from '@codemirror/language'
import { classHighlighter, highlightTree } from '@lezer/highlight'
import type { Hunk } from './api/diff'

/** A text of more than this many characters (about 1 MB) is not highlighted. */
export const MAX_TEXT_LENGTH = 1_000_000

/** A line of more than this many characters is not highlighted. */
export const MAX_LINE_LENGTH = 2000

/** A piece of a line. `classes` is empty for plain text. */
export interface Token {
  text: string
  classes: string
}

const plainLine = (line: string): Token[] => (line === '' ? [] : [{ text: line, classes: '' }])

/**
 * True if a text is small enough to highlight: at most `MAX_TEXT_LENGTH`
 * characters. Lines that are too long are skipped one by one.
 */
export function canHighlight(textLength: number): boolean {
  return textLength <= MAX_TEXT_LENGTH
}

/**
 * Highlight lines that are split already. Returns one array of tokens for
 * each line, and an empty array for an empty line. A trailing `\r` (CRLF) is
 * left out of the tokens. Without a language, for too much text, and for a
 * line that is too long, the line is one plain token.
 */
export function highlightSplit(lines: readonly string[], language: Language | null): Token[][] {
  const clean = lines.map((line) => (line.endsWith('\r') ? line.slice(0, -1) : line))
  const length = clean.reduce((sum, line) => sum + line.length + 1, 0)
  if (!language || !canHighlight(length)) return clean.map(plainLine)

  // A line that is too long is parsed as an empty line, so it cannot slow
  // the parser down. Its line number stays.
  const parsed = clean.map((line) => (line.length > MAX_LINE_LENGTH ? '' : line))
  const tree = language.parser.parse(parsed.join('\n'))

  const ranges: { from: number; to: number; classes: string }[] = []
  highlightTree(tree, classHighlighter, (from, to, classes) => ranges.push({ from, to, classes }))

  const out: Token[][] = []
  let offset = 0
  let next = 0
  for (let i = 0; i < clean.length; i++) {
    const line = clean[i]
    const start = offset
    const end = start + parsed[i].length
    offset = end + 1
    if (parsed[i] !== line) {
      out.push(plainLine(line))
      continue
    }

    const tokens: Token[] = []
    let cursor = start
    // Ranges are in order and do not overlap. A range can span many lines.
    while (next < ranges.length && ranges[next].to <= start) next++
    for (let r = next; r < ranges.length && ranges[r].from < end; r++) {
      const from = Math.max(ranges[r].from, start)
      const to = Math.min(ranges[r].to, end)
      if (from > cursor)
        tokens.push({ text: line.slice(cursor - start, from - start), classes: '' })
      if (to > from)
        tokens.push({ text: line.slice(from - start, to - start), classes: ranges[r].classes })
      cursor = Math.max(cursor, to)
    }
    if (cursor < end) tokens.push({ text: line.slice(cursor - start), classes: '' })
    out.push(tokens)
  }
  return out
}

/**
 * Highlight a text. Returns one array of tokens per line, split at `\n` or
 * `\r\n`. A text that ends with a newline has a last, empty line.
 */
export function highlightLines(text: string, language: Language | null): Token[][] {
  return highlightSplit(text.split('\n'), language)
}

/**
 * Highlight the lines of a diff. Each hunk is parsed in two parts, as the old
 * file (context and removed lines) and as the new file (context and added
 * lines). A hunk shows only a part of a file, so a hunk that starts inside a
 * comment or a string can get wrong colours.
 *
 * Returns the tokens of each line of each hunk, or `null` if nothing is
 * highlighted (no language, or a diff of more than `MAX_TEXT_LENGTH`
 * characters).
 */
export function highlightDiff(
  hunks: readonly Hunk[],
  language: Language | null,
): Token[][][] | null {
  if (!language) return null
  let length = 0
  for (const hunk of hunks) for (const line of hunk.lines) length += line.text.length + 1
  if (!canHighlight(length)) return null

  return hunks.map((hunk) => {
    const oldIndexes: number[] = []
    const newIndexes: number[] = []
    hunk.lines.forEach((line, i) => {
      if (line.kind !== 'added') oldIndexes.push(i)
      if (line.kind !== 'removed') newIndexes.push(i)
    })
    const side = (indexes: number[]) =>
      highlightSplit(
        indexes.map((i) => hunk.lines[i].text),
        language,
      )
    const oldTokens = side(oldIndexes)
    const newTokens = side(newIndexes)

    const lines: Token[][] = new Array(hunk.lines.length)
    // Context lines take the tokens of the new side. Removed lines take the old side.
    oldIndexes.forEach((lineIndex, k) => (lines[lineIndex] = oldTokens[k]))
    newIndexes.forEach((lineIndex, k) => (lines[lineIndex] = newTokens[k]))
    return lines
  })
}
