import { describe, expect, it } from 'vitest'
import { highlightLines } from './highlight'
import { EXTENSIONS, languageIdForPath, loadLanguage, type LanguageId } from './languages'

describe('languageIdForPath', () => {
  it.each<[string, LanguageId | null]>([
    ['src/main.rs', 'rust'],
    ['a/b/App.tsx', 'tsx'],
    ['a/b/app.jsx', 'jsx'],
    ['index.js', 'javascript'],
    ['lib.mjs', 'javascript'],
    ['types.d.ts', 'typescript'],
    ['tool.py', 'python'],
    ['package.json', 'json'],
    ['style.css', 'css'],
    ['page.html', 'html'],
    ['README.md', 'markdown'],
    ['ci.yml', 'yaml'],
    ['ci.yaml', 'yaml'],
    ['main.c', 'cpp'],
    ['util.h', 'cpp'],
    ['util.hpp', 'cpp'],
    ['Main.java', 'java'],
    ['main.go', 'go'],
  ])('maps %s', (path, id) => {
    expect(languageIdForPath(path)).toBe(id)
  })

  it('ignores the case of the extension', () => {
    expect(languageIdForPath('MAIN.RS')).toBe('rust')
    expect(languageIdForPath('Readme.MD')).toBe('markdown')
  })

  it('handles Windows separators', () => {
    expect(languageIdForPath('src\\lib\\main.go')).toBe('go')
  })

  it('returns null for unknown extensions and names without one', () => {
    expect(languageIdForPath('notes.txt')).toBeNull()
    expect(languageIdForPath('Makefile')).toBeNull()
    expect(languageIdForPath('.gitignore')).toBeNull()
    expect(languageIdForPath('archive.tar.gz')).toBeNull()
    expect(languageIdForPath('dir.rs/file')).toBeNull()
    expect(languageIdForPath('')).toBeNull()
    expect(languageIdForPath('file.')).toBeNull()
  })

  it('does not match names from the object prototype', () => {
    expect(languageIdForPath('file.constructor')).toBeNull()
    expect(languageIdForPath('file.__proto__')).toBeNull()
    expect(languageIdForPath('file.toString')).toBeNull()
  })

  it('only maps to languages that have a loader', async () => {
    for (const id of new Set(Object.values(EXTENSIONS))) {
      await expect(loadLanguage(id)).resolves.toBeDefined()
    }
  })
})

describe('loadLanguage', () => {
  it('loads each language once', () => {
    expect(loadLanguage('rust')).toBe(loadLanguage('rust'))
  })
})

/** A small sample of each language, and a class that its parser must give. */
const SAMPLES: [LanguageId, string, string][] = [
  ['javascript', 'const x = "a" // c\nfunction f() { return 1 }', 'tok-keyword'],
  ['jsx', 'const a = <div className="x">{1}</div>', 'tok-string'],
  ['typescript', 'interface A { x: number }\nlet y: string = "s"', 'tok-keyword'],
  ['tsx', 'const a: number = 1\nconst b = <b>{a}</b>', 'tok-keyword'],
  ['rust', 'fn main() { let x = "a"; // c\n}', 'tok-keyword'],
  ['python', 'def f(x):\n    return "a"  # c', 'tok-keyword'],
  ['json', '{"a": [1, true, null], "b": "c"}', 'tok-string'],
  ['css', 'a { color: #fff; margin: 0 }', 'tok-propertyName'],
  ['html', '<div class="a">text</div><!-- c -->', 'tok-string'],
  ['markdown', '# Title\n\nSome *text* and `code`.', 'tok-heading'],
  ['yaml', 'a: 1\nb:\n  - "x"\n# c', 'tok-propertyName'],
  ['cpp', '#include <a.h>\nint main() { return 0; } // c', 'tok-keyword'],
  ['java', 'class A { public static void main(String[] a) { } }', 'tok-keyword'],
  ['go', 'package main\nfunc main() { x := "a" }', 'tok-keyword'],
]

describe('every language parses a small sample', () => {
  it.each(SAMPLES)('%s', async (id, sample, expected) => {
    const language = (await loadLanguage(id)).language
    const tokens = highlightLines(sample, language)
    const classes = new Set(tokens.flat().flatMap((t) => t.classes.split(' ')))
    expect(classes).toContain(expected)
    // The tokens give back the text.
    expect(tokens.map((line) => line.map((t) => t.text).join('')).join('\n')).toBe(sample)
  })
})
