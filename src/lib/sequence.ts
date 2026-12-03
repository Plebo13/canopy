import type { ConflictSides } from './api/files'
import type { Sequence } from './api/operations'

export const sequenceNames: Record<Sequence, string> = {
  merge: 'merge',
  cherryPick: 'cherry-pick',
  revert: 'revert',
}

const quote = (names: string[]) => `'${names.join(', ')}'`

/**
 * The text of the banner while a merge, cherry-pick or revert is stopped.
 * `conflicts` is the number of files with conflicts. `branch` is the current
 * branch, used when the sides are not known. Without the names of the sides,
 * the text has no names.
 */
export function bannerText(
  sequence: Sequence,
  conflicts: number,
  sides: ConflictSides | null,
  branch: string | null,
): string {
  const ours = sides?.ours.label.length ? quote(sides.ours.label) : branch ? `'${branch}'` : null
  const theirs = sides?.theirs.label.length ? quote(sides.theirs.label) : null
  const into = ours ? ` ${sequence === 'merge' ? 'into' : 'on'} ${ours}` : ''
  let what: string
  if (sequence === 'merge') what = theirs ? `Merging branch ${theirs}${into}` : 'Merging'
  else if (sequence === 'cherryPick')
    what = theirs ? `Cherry-picking ${theirs}${into}` : 'Cherry-picking'
  else what = theirs ? `Reverting ${theirs}${into}` : 'Reverting'
  if (conflicts > 0) {
    const n = conflicts === 1 ? '1 conflict' : `${conflicts} conflicts`
    return `${what}. Fix ${n} and then continue.`
  }
  return `${what}. All conflicts are fixed. Continue to commit with Git's message, or change the message in Changes first.`
}
