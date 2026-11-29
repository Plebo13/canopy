import * as api from '../api/files'
import type { ConflictFile, Side } from '../api/files'
import { errorMessage } from '../api/git'
import type { RepoPath } from '../api/worktree'
import {
  conflictCount,
  joinSegments,
  parseConflicts,
  resolveConflict,
  type Choice,
  type Segment,
} from '../conflicts'
import { confirm } from './confirm.svelte'

/** The conflict editor for one conflicted file. */
export class Resolution {
  file = $state.raw<ConflictFile | null>(null)
  error = $state<string | null>(null)
  busy = $state(false)
  /** The text of the result, as it will be saved. */
  text = $state('')
  /** The user edits the whole text by hand. */
  editing = $state(false)

  segments = $derived<Segment[]>(parseConflicts(this.text))
  remaining = $derived(conflictCount(this.segments))
  changed = $derived(this.file !== null && this.text !== (this.file.working ?? ''))

  /** Called after the file was saved or resolved. */
  onChanged: (() => void) | null = null

  readonly repo: string
  readonly path: RepoPath
  private generation = 0

  constructor(repo: string, path: RepoPath) {
    this.repo = repo
    this.path = path
  }

  async load(): Promise<void> {
    const generation = ++this.generation
    this.error = null
    try {
      const file = await api.conflictFile(this.repo, this.path)
      if (generation !== this.generation) return
      this.file = file
      this.text = file.working ?? ''
      this.editing = false
    } catch (err) {
      if (generation === this.generation) this.error = errorMessage(err)
    }
  }

  /** Resolves conflict number `index` with a choice. Nothing is saved yet. */
  choose(index: number, choice: Choice): void {
    this.text = joinSegments(resolveConflict(this.segments, index, choice))
  }

  /** Starts over from the file on disk. */
  revert(): void {
    this.text = this.file?.working ?? ''
    this.editing = false
  }

  /**
   * Saves the text. With `markResolved` the file is staged too; if
   * conflict markers are left, the user must confirm first.
   */
  async save(markResolved: boolean): Promise<void> {
    if (!this.file || this.busy) return
    if (markResolved && this.remaining > 0) {
      const ok = await confirm.ask({
        title: 'Conflicts are left',
        message: `${this.remaining === 1 ? '1 conflict is' : `${this.remaining} conflicts are`} not resolved. The file is staged with the conflict markers in it.`,
        items: [this.path.path],
        confirmLabel: 'Stage with markers',
      })
      if (!ok) return
    }
    await this.run(() =>
      api.saveResolution(this.repo, this.path, this.text, this.file?.crlf ?? false, markResolved),
    )
  }

  /** Resolves the whole file with one side, after a confirmation. */
  async takeSide(side: Side, labels: { ours: string; theirs: string }): Promise<void> {
    if (!this.file || this.busy) return
    const name = side === 'ours' ? labels.ours : labels.theirs
    const other = side === 'ours' ? labels.theirs : labels.ours
    const deletes = side === 'ours' ? !this.file.hasOurs : !this.file.hasTheirs
    const ok = await confirm.ask({
      title: deletes ? `Delete ${this.path.path}?` : `Use the ${name} version?`,
      message: deletes
        ? `The ${name} side deleted this file. The file is deleted, and the changes from the ${other} side are not used.`
        : `The file gets the ${name} version. The changes from the ${other} side${this.changed ? ' and your edits here' : ''} are not used.`,
      items: [this.path.path],
      confirmLabel: deletes ? 'Delete the file' : `Use ${name}`,
    })
    if (!ok) return
    await this.run(() => api.resolveSide(this.repo, this.path, side))
  }

  private async run(action: () => Promise<void>): Promise<void> {
    this.busy = true
    this.error = null
    try {
      await action()
      this.onChanged?.()
    } catch (err) {
      this.error = errorMessage(err)
    } finally {
      this.busy = false
    }
  }
}
