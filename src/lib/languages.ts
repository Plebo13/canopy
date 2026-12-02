/**
 * Which language a file has, and how to load its parser.
 *
 * The set is fixed. A new language needs its own issue. Each parser loads
 * with a dynamic `import()` the first time a file needs it, so the start
 * bundle does not contain them.
 */

import { syntaxHighlighting, type LanguageSupport } from '@codemirror/language'
import type { Extension } from '@codemirror/state'
import { classHighlighter } from '@lezer/highlight'

export type LanguageId =
  | 'javascript'
  | 'jsx'
  | 'typescript'
  | 'tsx'
  | 'rust'
  | 'python'
  | 'json'
  | 'css'
  | 'html'
  | 'markdown'
  | 'yaml'
  | 'cpp'
  | 'java'
  | 'go'

/** File extension (lower case, without the dot) to language. */
export const EXTENSIONS: Readonly<Record<string, LanguageId>> = {
  js: 'javascript',
  mjs: 'javascript',
  cjs: 'javascript',
  jsx: 'jsx',
  ts: 'typescript',
  mts: 'typescript',
  cts: 'typescript',
  tsx: 'tsx',
  rs: 'rust',
  py: 'python',
  pyi: 'python',
  pyw: 'python',
  json: 'json',
  css: 'css',
  html: 'html',
  htm: 'html',
  xhtml: 'html',
  md: 'markdown',
  markdown: 'markdown',
  yml: 'yaml',
  yaml: 'yaml',
  c: 'cpp',
  h: 'cpp',
  cc: 'cpp',
  cpp: 'cpp',
  cxx: 'cpp',
  hh: 'cpp',
  hpp: 'cpp',
  hxx: 'cpp',
  java: 'java',
  go: 'go',
}

/**
 * The language of a file, from the extension of its name. Returns `null`
 * for an unknown extension and for a name without one (`Makefile`,
 * `.gitignore`). Both `/` and `\` separate folders.
 */
export function languageIdForPath(path: string): LanguageId | null {
  const name = path.slice(Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1)
  const dot = name.lastIndexOf('.')
  // A dot at the start is a hidden file, not an extension.
  if (dot <= 0) return null
  const extension = name.slice(dot + 1).toLowerCase()
  return Object.hasOwn(EXTENSIONS, extension) ? EXTENSIONS[extension] : null
}

const LOADERS: Record<LanguageId, () => Promise<LanguageSupport>> = {
  javascript: async () => (await import('@codemirror/lang-javascript')).javascript(),
  jsx: async () => (await import('@codemirror/lang-javascript')).javascript({ jsx: true }),
  typescript: async () =>
    (await import('@codemirror/lang-javascript')).javascript({ typescript: true }),
  tsx: async () =>
    (await import('@codemirror/lang-javascript')).javascript({ jsx: true, typescript: true }),
  rust: async () => (await import('@codemirror/lang-rust')).rust(),
  python: async () => (await import('@codemirror/lang-python')).python(),
  json: async () => (await import('@codemirror/lang-json')).json(),
  css: async () => (await import('@codemirror/lang-css')).css(),
  html: async () => (await import('@codemirror/lang-html')).html(),
  markdown: async () => (await import('@codemirror/lang-markdown')).markdown(),
  yaml: async () => (await import('@codemirror/lang-yaml')).yaml(),
  cpp: async () => (await import('@codemirror/lang-cpp')).cpp(),
  java: async () => (await import('@codemirror/lang-java')).java(),
  go: async () => (await import('@codemirror/lang-go')).go(),
}

const loaded = new Map<LanguageId, Promise<LanguageSupport>>()

/** Load the parser of a language. Each language loads once. A failed load can be tried again. */
export function loadLanguage(id: LanguageId): Promise<LanguageSupport> {
  let support = loaded.get(id)
  if (!support) {
    support = LOADERS[id]()
    loaded.set(id, support)
    support.catch(() => loaded.delete(id))
  }
  return support
}

/**
 * A CodeMirror extension for the merge editor: the parser of the file and
 * the same `tok-*` classes that the diff uses, so one stylesheet colours all
 * views. `null` for an unknown extension.
 */
export async function languageExtension(path: string): Promise<Extension | null> {
  const id = languageIdForPath(path)
  if (!id) return null
  return [await loadLanguage(id), syntaxHighlighting(classHighlighter)]
}
