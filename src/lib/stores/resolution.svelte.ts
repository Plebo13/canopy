import * as api from '../api/files'
import type { ConflictFile, ConflictSides, Side } from '../api/files'
import { errorCode, errorMessage } from '../api/git'
import { cancelOperation, newOpId } from '../api/worktree'
import type { RepoPath } from '../api/worktree'
import {
  applyChanges,
  buildMergeModel,
  isEditAllowed,
  openCount,
  resultText,
  startOver,
  takePick,
  undoPick,
  type Change,
  type Edit,
  type MergeModel,
  type MergeState,
  type Pick,
} from '../mergeEditor'
import { confirm } from './confirm.svelte'

/** The merge editor for one conflicted file. */
export class Resolution {
  file = $state.raw<ConflictFile | null>(null)
  error = $state<string | null>(null)
  busy = $state(false)
  /** The three panes of the file. `null` while the file loads, and for side-only files. */
  model = $state.raw<MergeModel | null>(null)
  /** The text of the result and the place of the conflicts in it. */
  merge = $state.raw<MergeState | null>(null)
  /**
   * The last change that the model made (a choice, start over). The result
   * pane applies it to its own text. A change by the user is not here, because
   * the pane has it already.
   */
  push = $state.raw<{ id: number; change: Change } | null>(null)
  /** The conflict that is selected, from 0. */
  active = $state(0)
  /** Show the base part of diff3 conflicts. */
  showBase = $state(false)
  /** Both sides of the conflict, for the overview cards. `null` while they load. */
  sides = $state.raw<ConflictSides | null>(null)
  /** Why the sides could not be read. The rest of the overview still works. */
  sidesError = $state<string | null>(null)
  /** The side that the user is taking now (confirmation or write in progress). */
  taking = $state<Side | null>(null)
  /** The external merge tool is open for this file, with the ID to cancel it. */
  externalOpId = $state<number | null>(null)
  /** No merge tool is set up in Git: the overview points to the Git setup. */
  toolMissing = $state(false)
  /** The text that is on disk now, for the check if something changed. */
  private saved = ''

  /** Called after the file was saved or resolved. */
  onChanged: (() => void) | null = null

  readonly repo: string
  readonly path: RepoPath
  private generation = 0
  private pushId = 0

  constructor(repo: string, path: RepoPath) {
    this.repo = repo
    this.path = path
  }

  /**
   * Only a whole side can be taken: the file is binary or large, one side
   * deleted it, or it is missing in the working tree.
   */
  sideOnly = $derived(
    !!this.file &&
      (this.file.binary ||
        !this.file.hasOurs ||
        !this.file.hasTheirs ||
        this.file.working === null),
  )

  /** The number of conflicts in the file. */
  total = $derived(this.model?.conflicts.length ?? 0)
  /** The number of conflicts without a choice. */
  remaining = $derived(this.merge ? openCount(this.merge) : 0)
  /** The names of the sides, from the markers Git wrote. */
  labels = $derived({
    ours: this.model?.conflicts[0]?.oursLabel || 'current',
    theirs: this.model?.conflicts[0]?.theirsLabel || 'incoming',
  })

  async load(): Promise<void> {
    const generation = ++this.generation
    this.error = null
    // The sides are only for the cards: if they fail, the file still opens.
    const sides = api
      .conflictSides(this.repo, this.path)
      .then((value) => ({ value, error: null }))
      .catch((err) => ({ value: null, error: errorMessage(err) }))
    try {
      const file = await api.conflictFile(this.repo, this.path)
      const result = await sides
      if (generation !== this.generation) return
      this.file = file
      this.sides = result.value
      this.sidesError = result.error
      this.saved = file.working ?? ''
      this.reset()
    } catch (err) {
      if (generation === this.generation) this.error = errorMessage(err)
    }
  }

  private reset(): void {
    const file = this.file
    const model = file && !this.sideOnly ? buildMergeModel(file.working ?? '') : null
    this.model = model
    this.merge = model?.initial ?? null
    this.push = null
    this.active = 0
    this.showBase = false
  }

  /** The text of the result, as it will be saved. */
  text(): string {
    return this.model && this.merge ? resultText(this.model, this.merge) : this.saved
  }

  /** Did the user change the result since the file was loaded or saved? */
  hasChanges(): boolean {
    return this.model !== null && this.text() !== this.saved
  }

  private apply(edit: Edit): void {
    this.merge = edit.state
    this.push = { id: ++this.pushId, change: edit.change }
  }

  /** Takes a side of the selected conflict. A side taken twice is let go. */
  take(pick: Pick): void {
    if (!this.model || !this.merge || !this.model.conflicts[this.active]) return
    this.apply(takePick(this.model, this.merge, this.active, pick))
  }

  /** Puts the selected conflict back to open. */
  undo(): void {
    if (!this.model || !this.merge || !this.model.conflicts[this.active]) return
    this.apply(undoPick(this.model, this.merge, this.active))
  }

  /** Takes back every choice and edit: the file as Git wrote it. Nothing is saved. */
  startOver(): void {
    if (!this.model || !this.merge) return
    this.apply(startOver(this.model, this.merge))
    this.active = 0
  }

  /** Selects conflict `index`. */
  select(index: number): void {
    if (index >= 0 && index < this.total) this.active = index
  }

  next(): void {
    this.select(this.active + 1)
  }

  previous(): void {
    this.select(this.active - 1)
  }

  /** The user typed in the result pane. The pane has the change already. */
  edit(changes: readonly Change[]): void {
    if (this.merge) this.merge = applyChanges(this.merge, changes)
  }

  /** May the user make this change? Open conflicts are read-only. */
  allowEdit(changes: readonly Change[]): boolean {
    const merge = this.merge
    return !merge || isEditAllowed(merge.blocks, (pos) => merge.doc[pos], changes)
  }

  /**
   * Saves the text. With `markResolved` the file is staged too; if
   * conflict markers are left, the user must confirm first. Resolves `true` if
   * the file was saved.
   */
  async save(markResolved: boolean): Promise<boolean> {
    if (!this.file || this.busy) return false
    if (markResolved && this.remaining > 0) {
      const ok = await confirm.ask({
        title: 'Conflicts are left',
        message: `${this.remaining === 1 ? '1 conflict is' : `${this.remaining} conflicts are`} not resolved. The file is staged with the conflict markers in it.`,
        items: [this.path.path],
        confirmLabel: 'Stage with markers',
      })
      if (!ok) return false
    }
    const text = this.text()
    const ok = await this.run(() =>
      api.saveResolution(this.repo, this.path, text, this.file?.crlf ?? false, markResolved),
    )
    if (ok) this.saved = text
    return ok
  }

  /**
   * Asks before the editor closes if the user would lose work. Resolves `true`
   * if the editor can close.
   */
  async confirmClose(): Promise<boolean> {
    if (!this.hasChanges()) return true
    return confirm.ask({
      title: 'Discard your changes?',
      message: `The choices and edits in the merge editor are not saved. If you close it, they are lost. The file keeps the content that it has on disk now.`,
      items: [this.path.path],
      confirmLabel: 'Discard changes',
    })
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
        : `The file gets the ${name} version. The changes from the ${other} side${this.hasChanges() ? ' and your edits here' : ''} are not used.`,
      items: [this.path.path],
      confirmLabel: deletes ? 'Delete the file' : `Use ${name}`,
    })
    if (!ok) return
    await this.run(() => api.resolveSide(this.repo, this.path, side))
  }

  /** Takes a whole side from a card. `taking` keeps the card checked until it is done. */
  async chooseSide(side: Side, labels: { ours: string; theirs: string }): Promise<void> {
    if (this.taking || this.busy) return
    this.taking = side
    try {
      await this.takeSide(side, labels)
    } finally {
      this.taking = null
    }
  }

  /**
   * Opens the merge tool of the user and waits until it closes. Without a
   * configured tool, `toolMissing` is set instead of an error. The caller
   * reads the result from the file again after it (`onChanged`).
   */
  async openExternal(): Promise<void> {
    if (!this.file || this.busy) return
    const opId = newOpId()
    this.externalOpId = opId
    this.toolMissing = false
    await this.run(async () => {
      try {
        await api.openMergeTool(this.repo, this.path, opId)
      } catch (err) {
        if (errorCode(err) === 'mergeToolNotConfigured') {
          this.toolMissing = true
          return false
        }
        // After a cancel the tool may have saved the file: read it again.
        if (errorCode(err) !== 'cancelled') throw err
      } finally {
        this.externalOpId = null
      }
      return true
    })
    if (this.file && !this.error && !this.toolMissing) await this.load()
  }

  /** Stops the external merge tool that Canopy waits for. */
  async cancelExternal(): Promise<void> {
    if (this.externalOpId === null) return
    try {
      await cancelOperation(this.externalOpId)
    } catch (err) {
      this.error = errorMessage(err)
    }
  }

  /** Runs a change of the file. If `action` returns `false`, nothing changed and `onChanged` is not called. */
  private async run(action: () => Promise<void | boolean>): Promise<boolean> {
    this.busy = true
    this.error = null
    try {
      const changed = await action()
      if (changed === false) return false
      this.onChanged?.()
      return true
    } catch (err) {
      this.error = errorMessage(err)
      return false
    } finally {
      this.busy = false
    }
  }
}
