import { describe, expect, it } from 'vitest'
import type { ConfigEntry } from './api/config'
import { groupEntries, originLabel } from './gitSetup'

const entry = (key: string, value: string, scope = 'global'): ConfigEntry => ({
  key,
  value,
  scope,
  origin: `file:/home/ana/${scope}.gitconfig`,
})

describe('groupEntries', () => {
  it('puts keys into their sections', () => {
    const sections = groupEntries([
      entry('user.email', 'a@example.invalid'),
      entry('commit.gpgsign', 'true'),
      entry('core.sshcommand', 'ssh -i key'),
      entry('core.hookspath', '/hooks'),
      entry('includeif.gitdir:~/work/.path', '~/work.gitconfig'),
      entry('pull.rebase', 'true'),
    ])
    const byTitle = Object.fromEntries(sections.map((s) => [s.title, s.entries.map((e) => e.key)]))
    expect(byTitle['Identity']).toEqual(['user.email'])
    expect(byTitle['Signing']).toEqual(['commit.gpgsign'])
    expect(byTitle['SSH and credentials']).toEqual(['core.sshcommand'])
    expect(byTitle['Hooks']).toEqual(['core.hookspath'])
    expect(byTitle['Included files']).toEqual(['includeif.gitdir:~/work/.path'])
    expect(byTitle['Other']).toEqual(['pull.rebase'])
  })

  it('marks values that a later value replaces', () => {
    const [identity] = groupEntries([
      entry('user.email', 'home@example.invalid'),
      entry('user.email', 'work@example.invalid', 'local'),
    ])
    expect(identity.entries.map((e) => e.overridden)).toEqual([true, false])
  })

  it('never marks list values as replaced', () => {
    const sections = groupEntries([
      entry('credential.helper', ''),
      entry('credential.helper', 'osxkeychain'),
    ])
    const creds = sections.find((s) => s.title === 'SSH and credentials')!
    expect(creds.entries.every((e) => !e.overridden)).toBe(true)
  })
})

describe('originLabel', () => {
  it('shows file paths and other sources', () => {
    expect(originLabel('file:/home/ana/.gitconfig')).toBe('/home/ana/.gitconfig')
    expect(originLabel('command line:')).toBe('command line')
  })
})
