import type { Language } from '@codemirror/language'
import { languageIdForPath, loadLanguage } from '../languages'
import { settings } from './settings.svelte'

/**
 * The language of one file, loaded on demand. `language` is `null` while the
 * parser loads, for an unknown extension, when the setting "Syntax
 * highlighting" is off, and when the load fails. The view then shows plain
 * text.
 *
 * Call `load` from an effect. It reads the setting, so the effect runs again
 * when the setting changes.
 */
export class FileLanguage {
  language = $state.raw<Language | null>(null)
  private generation = 0
  private current: string | null = null

  async load(path: string | null): Promise<void> {
    const generation = ++this.generation
    const id = path !== null && settings.syntaxHighlighting ? languageIdForPath(path) : null
    if (id !== this.current) {
      // Do not colour a file with the parser of the previous one.
      this.current = id
      this.language = null
    }
    if (!id) return
    try {
      const support = await loadLanguage(id)
      if (generation === this.generation) this.language = support.language
    } catch {
      if (generation === this.generation) this.language = null
    }
  }
}
