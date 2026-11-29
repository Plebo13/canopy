/** Pure helpers for the Git setup view. */

import type { ConfigEntry } from './api/config'

export interface SetupSection {
  title: string
  entries: SetupEntry[]
}

export interface SetupEntry extends ConfigEntry {
  /** A later value of the same key replaces this one. */
  overridden: boolean
}

/** Keys that Git reads as a list: every value is used, none is overridden. */
const MULTI_VALUE = /^(credential\.(.+\.)?helper|include\.path|includeif\..+\.path)$/

const SECTIONS: { title: string; match: (key: string) => boolean }[] = [
  { title: 'Identity', match: (k) => k === 'user.name' || k === 'user.email' },
  {
    title: 'Signing',
    match: (k) => k === 'user.signingkey' || k.endsWith('.gpgsign') || k.startsWith('gpg.'),
  },
  {
    title: 'SSH and credentials',
    match: (k) => k === 'core.sshcommand' || k === 'core.askpass' || k.startsWith('credential.'),
  },
  { title: 'Hooks', match: (k) => k === 'core.hookspath' },
  { title: 'Included files', match: (k) => k === 'include.path' || k.startsWith('includeif.') },
]

/** Groups config entries into sections and marks values that a later one replaces. */
export function groupEntries(entries: ConfigEntry[]): SetupSection[] {
  const lastIndex = new Map<string, number>()
  entries.forEach((e, i) => lastIndex.set(e.key, i))
  const marked: SetupEntry[] = entries.map((e, i) => ({
    ...e,
    overridden: !MULTI_VALUE.test(e.key) && lastIndex.get(e.key) !== i,
  }))

  const sections = SECTIONS.map((s) => ({ title: s.title, entries: [] as SetupEntry[] }))
  const other: SetupEntry[] = []
  for (const entry of marked) {
    const index = SECTIONS.findIndex((s) => s.match(entry.key))
    if (index === -1) other.push(entry)
    else sections[index].entries.push(entry)
  }
  sections.push({ title: 'Other', entries: other })
  return sections
}

/** A readable source: the file path, or "command line" and similar. */
export function originLabel(origin: string): string {
  if (origin.startsWith('file:')) return origin.slice('file:'.length)
  return origin.replace(/:$/, '')
}
