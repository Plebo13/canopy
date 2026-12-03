import { describe, expect, it } from 'vitest'
import type { ConflictSides } from './api/files'
import { bannerText } from './sequence'

const sides = (operation: ConflictSides['operation'], ours: string[], theirs: string[]) =>
  ({
    operation,
    ours: { label: ours, change: 'modified', lastCommit: null },
    theirs: { label: theirs, change: 'modified', lastCommit: null },
  }) satisfies ConflictSides

describe('bannerText', () => {
  it('names both branches of a merge and counts the conflicts', () => {
    expect(bannerText('merge', 2, sides('merge', ['main'], ['feature']), null)).toBe(
      "Merging branch 'feature' into 'main'. Fix 2 conflicts and then continue.",
    )
    expect(bannerText('merge', 1, sides('merge', ['main'], ['feature']), null)).toMatch(
      /Fix 1 conflict and/,
    )
  })

  it('joins the names of several branches', () => {
    expect(bannerText('merge', 1, sides('merge', ['main'], ['a', 'b']), null)).toMatch(
      /'a, b' into 'main'/,
    )
  })

  it('has its own text for cherry-pick and revert', () => {
    expect(bannerText('cherryPick', 1, sides('cherryPick', ['main'], ['abc1234']), null)).toBe(
      "Cherry-picking 'abc1234' on 'main'. Fix 1 conflict and then continue.",
    )
    expect(bannerText('revert', 3, sides('revert', ['main'], ['abc1234']), null)).toMatch(
      /^Reverting 'abc1234' on 'main'\. Fix 3 conflicts/,
    )
  })

  it('works without the sides, with the current branch if known', () => {
    expect(bannerText('merge', 2, null, null)).toBe('Merging. Fix 2 conflicts and then continue.')
    expect(bannerText('cherryPick', 1, null, 'main')).toBe(
      'Cherry-picking. Fix 1 conflict and then continue.',
    )
  })

  it('says when all conflicts are fixed', () => {
    expect(bannerText('merge', 0, sides('merge', ['main'], ['feature']), null)).toMatch(
      /^Merging branch 'feature' into 'main'\. All conflicts are fixed\./,
    )
  })
})
