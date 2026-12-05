import type { FileDiff } from '../api/diff'
import { conflictSides } from '../api/files'
import type { ConflictSides } from '../api/files'
import { errorMessage } from '../api/git'
import * as api from '../api/worktree'
import type { HeadInfo, PatchAction, Status } from '../api/worktree'
import {
  commitMessage,
  errorHint,
  hunkSelection,
  keySet,
  lineKey,
  nextChange,
  selectRange,
  splitMessage,
  splitStatus,
  toSelections,
  toggleKey,
  type ChangeItem,
} from '../changes'
import { confirm } from './confirm.svelte'

export interface ShownError {
  /** What Canopy tried to do, for example "Commit failed". */
  title: string
  /** Git's message, verbatim. */
  message: string
  hint: string | null
}

type LinePos = { hunk: number; line: number }

/** The working tree of one repository: status, staging and the commit editor. One per tab. */
export class Changes {
  status = $state.raw<Status | null>(null)
  lists = $derived(this.status ? splitStatus(this.status) : { unstaged: [], staged: [] })
  loading = $state(false)
  /** A change to the repository is running. */
  busy = $state(false)
  error = $state.raw<ShownError | null>(null)

  /** The row whose diff is shown. */
  focusedKey = $state<string | null>(null)
  /** Rows that actions apply to. Always contains the focused row. */
  selectedKeys = $state.raw<ReadonlySet<string>>(keySet())
  focused = $derived(this.findItem(this.focusedKey))

  diff = $state.raw<FileDiff | null>(null)
  diffError = $state<string | null>(null)
  /** Selected diff lines, as `hunk:line` keys. */
  selectedLines = $state.raw<ReadonlySet<string>>(keySet())
  /** The line the keyboard is on. */
  cursor = $state.raw<LinePos | null>(null)

  subject = $state('')
  body = $state('')
  amend = $state(false)
  head = $state.raw<HeadInfo | null>(null)
  /**
   * The two sides of the running merge, cherry-pick or revert, for the banner.
   * `null` until a conflicted file gives them, and while no sequence runs.
   */
  sequenceSides = $state.raw<ConflictSides | null>(null)
  /**
   * Which sequence step `sequenceSides` belong to: the kind, HEAD and the message that Git
   * prepared. `git cherry-pick A B` moves from A to B in a terminal, and each step has its own
   * names. `HeadInfo` has no hash of `CHERRY_PICK_HEAD` yet. A new step makes a commit (HEAD
   * moves) or has another message, so this key changes with it.
   */
  private sidesKey: string | null = null
  committing = $state(false)

  /** Called after HEAD moved, so the history can reload. */
  onHeadChanged: (() => void) | null = null

  readonly repo: string
  private lineAnchor: LinePos | null = null
  private generation = 0
  private commitOpId: number | null = null
  /** The prepared message that the editor was filled with, if any. */
  private prepared: string | null = null

  constructor(repo: string) {
    this.repo = repo
  }

  // ---- Loading ----

  /** Reads status and HEAD again. Keeps the focused row if it still exists. */
  async refresh(): Promise<void> {
    if (this.loading) return
    this.loading = true
    const previous = this.focused
    const previousIndex = previous ? this.listOf(previous.area).indexOf(previous) : -1
    try {
      const [status, head] = await Promise.all([api.getStatus(this.repo), api.headInfo(this.repo)])
      this.status = status
      this.head = head
      this.usePreparedMessage(head)
      void this.updateSequenceSides(head)
    } catch (err) {
      this.showError('Could not read the status', err)
      return
    } finally {
      this.loading = false
    }

    // Keep the focus on the same row, or on the row now at its place.
    let focused = this.findItem(this.focusedKey)
    if (!focused && previous) {
      const list = this.listOf(previous.area)
      focused = list[Math.min(previousIndex, list.length - 1)] ?? null
    }
    this.focusedKey = focused?.key ?? null
    const keys = [...this.selectedKeys].filter((key) => this.findItem(key) !== null)
    if (focused) keys.push(focused.key)
    this.selectedKeys = keySet(keys)
    await this.loadDiff()
  }

  private async loadDiff(): Promise<void> {
    const item = this.focused
    const generation = ++this.generation
    this.selectedLines = keySet()
    this.cursor = null
    this.lineAnchor = null
    this.diffError = null
    if (!item || item.conflicted) {
      this.diff = null
      return
    }
    try {
      const diff = await api.worktreeDiff(
        this.repo,
        item.area,
        api.repoPath(item.entry),
        item.area === 'staged' ? api.origRepoPath(item.entry) : null,
        item.untracked,
      )
      if (generation === this.generation) this.diff = diff
    } catch (err) {
      if (generation === this.generation) {
        this.diff = null
        this.diffError = errorMessage(err)
      }
    }
  }

  // ---- Row selection ----

  /**
   * Selects files of one list. `ids` are the paths (`entry.path`) that the file tree
   * reports; a selected folder gives all its files. Files that are not in the list are
   * ignored. Selecting in one list clears the selection in the other.
   */
  setSelection(area: api.DiffSide, ids: Iterable<string>): void {
    const keys = [...ids].map((id) => `${area}:${id}`).filter((key) => this.findItem(key))
    const same =
      keys.length === this.selectedKeys.size && keys.every((key) => this.selectedKeys.has(key))
    if (!same) this.selectedKeys = keySet(keys)
  }

  /** Shows the diff of one file. The selection stays as it is. */
  focusFile(area: api.DiffSide, id: string): void {
    const key = `${area}:${id}`
    if (this.focusedKey === key || !this.findItem(key)) return
    this.focusedKey = key
    void this.loadDiff()
  }

  /** The paths of the selected rows of one list. */
  selectedIdsIn(area: api.DiffSide): ReadonlySet<string> {
    return keySet(this.selectedIn(area).map((i) => i.entry.path))
  }

  /** The selected rows of one list. */
  selectedIn(area: api.DiffSide): ChangeItem[] {
    return this.listOf(area).filter((i) => this.selectedKeys.has(i.key))
  }

  // ---- Whole files ----

  async stage(items: ChangeItem[]): Promise<void> {
    if (items.length === 0) return
    await this.run('Could not stage', () =>
      api.stagePaths(
        this.repo,
        items.map((i) => api.repoPath(i.entry)),
      ),
    )
  }

  async unstage(items: ChangeItem[]): Promise<void> {
    if (items.length === 0) return
    // A rename needs both paths, so the old path comes back too.
    const paths = items.flatMap((i) => {
      const orig = api.origRepoPath(i.entry)
      return orig ? [api.repoPath(i.entry), orig] : [api.repoPath(i.entry)]
    })
    await this.run('Could not unstage', () => api.unstagePaths(this.repo, paths))
  }

  /** Discards unstaged changes after a confirmation. Conflicted files are skipped. */
  async discard(items: ChangeItem[]): Promise<void> {
    const targets = items.filter((i) => i.area === 'unstaged' && !i.conflicted)
    if (targets.length === 0) return
    const untracked = targets.filter((i) => i.untracked)
    const tracked = targets.filter((i) => !i.untracked)
    const ok = await confirm.ask({
      title:
        targets.length === 1 ? 'Discard changes?' : `Discard changes in ${targets.length} files?`,
      message:
        untracked.length > 0
          ? 'Unstaged changes are lost. New files that Git does not track are deleted. This cannot be undone.'
          : 'Unstaged changes are lost. Staged changes stay. This cannot be undone.',
      items: targets.map((i) => (i.untracked ? `${i.entry.path} (deleted)` : i.entry.path)),
      confirmLabel: untracked.length > 0 ? 'Discard and delete' : 'Discard',
      acknowledge:
        untracked.length > 0
          ? `I understand that ${untracked.length === 1 ? 'this new file is' : `these ${untracked.length} new files are`} deleted.`
          : undefined,
    })
    if (!ok) return
    await this.run('Could not discard', () =>
      api.discardPaths(
        this.repo,
        tracked.map((i) => api.repoPath(i.entry)),
        untracked.map((i) => api.repoPath(i.entry)),
      ),
    )
  }

  // ---- Hunks and lines ----

  /** Stages, unstages or discards one hunk of the focused file. */
  async applyHunk(hunk: number, action: PatchAction): Promise<void> {
    if (!this.diff) return
    await this.applyParts(action, [hunkSelection(this.diff.hunks, hunk)], 'this hunk')
  }

  /** Stages, unstages or discards the selected lines of the focused file. */
  async applyLines(action: PatchAction): Promise<void> {
    if (!this.diff) return
    const selections = toSelections(this.diff.hunks, this.selectedLines)
    if (selections.length === 0) return
    const n = selections.reduce((sum, s) => sum + (s.lines?.length ?? 0), 0)
    await this.applyParts(action, selections, n === 1 ? '1 line' : `${n} lines`)
  }

  private async applyParts(
    action: PatchAction,
    selections: api.HunkSelection[],
    what: string,
  ): Promise<void> {
    const item = this.focused
    if (!item) return
    if (action === 'discard') {
      const ok = await confirm.ask({
        title: `Discard ${what}?`,
        message: `The selected changes in ${item.entry.path} are lost. This cannot be undone.`,
        confirmLabel: 'Discard',
      })
      if (!ok) return
    }
    const titles: Record<PatchAction, string> = {
      stage: 'Could not stage',
      unstage: 'Could not unstage',
      discard: 'Could not discard',
    }
    await this.run(titles[action], () =>
      api.applySelection(this.repo, api.repoPath(item.entry), item.untracked, action, selections),
    )
  }

  /** Selects or clears one diff line; with `range`, selects from the last clicked line. */
  toggleLine(pos: LinePos, range = false): void {
    if (!this.diff) return
    this.cursor = pos
    if (range && this.lineAnchor) {
      this.selectedLines = selectRange(this.diff.hunks, this.selectedLines, this.lineAnchor, pos)
      return
    }
    this.selectedLines = toggleKey(this.selectedLines, lineKey(pos.hunk, pos.line))
    this.lineAnchor = pos
  }

  /** Moves the keyboard cursor to the next or previous changed line. */
  moveCursor(step: 1 | -1, extend = false): void {
    if (!this.diff) return
    const next = nextChange(this.diff.hunks, this.cursor, step)
    if (!next) return
    if (extend) {
      if (!this.lineAnchor) this.lineAnchor = this.cursor ?? next
      this.selectedLines = selectRange(this.diff.hunks, this.selectedLines, this.lineAnchor, next)
    }
    this.cursor = next
  }

  clearLineSelection(): void {
    this.selectedLines = keySet()
    this.lineAnchor = null
  }

  // ---- Commit ----

  /** Turns amend on or off. On, an empty editor gets the message of HEAD. */
  setAmend(on: boolean): void {
    this.amend = on
    if (on && !this.subject.trim() && !this.body.trim() && this.head?.message) {
      const { subject, body } = splitMessage(this.head.message)
      this.subject = subject
      this.body = body
    }
  }

  get canCommit(): boolean {
    const staged = this.lists.staged.length > 0
    return (
      !this.busy &&
      !this.committing &&
      this.subject.trim().length > 0 &&
      // A merge can end with a commit that changes nothing.
      (staged || this.amend || this.head?.merging === true) &&
      !(this.amend && !this.head?.message)
    )
  }

  /** Commits. On failure the message stays, and Git's output is shown. */
  async commit(): Promise<void> {
    if (!this.canCommit) return
    const opId = api.newOpId()
    this.commitOpId = opId
    this.committing = true
    this.error = null
    try {
      await api.commit(this.repo, commitMessage(this.subject, this.body), this.amend, opId)
      this.subject = ''
      this.body = ''
      this.amend = false
      this.onHeadChanged?.()
    } catch (err) {
      this.showError(this.amend ? 'Amend failed' : 'Commit failed', err, true)
    } finally {
      this.committing = false
      this.commitOpId = null
      await this.refresh()
    }
  }

  /** Stops a running commit, for example a slow hook. */
  async cancelCommit(): Promise<void> {
    if (this.commitOpId !== null) await api.cancelOperation(this.commitOpId)
  }

  dismissError(): void {
    this.error = null
  }

  // ---- Helpers ----

  /**
   * Reads the names of the sides for the banner from the first conflicted
   * file. If that fails, the banner works without the names; the conflict
   * overview of the file shows the error.
   */
  private async updateSequenceSides(head: HeadInfo): Promise<void> {
    if (!head.sequence) {
      this.sequenceSides = null
      this.sidesKey = null
      return
    }
    const key = [head.sequence, this.status?.branch.oid ?? '', head.sequenceMessage ?? ''].join(
      '\0',
    )
    if (this.sidesKey === key && this.sequenceSides) return
    // The names of an earlier step are wrong now. The banner has no names until the new ones come.
    if (this.sidesKey !== key) this.sequenceSides = null
    const file = this.lists.unstaged.find((i) => i.conflicted)
    if (!file) return
    this.sidesKey = key
    try {
      const sides = await conflictSides(this.repo, api.repoPath(file.entry))
      if (this.sidesKey === key) this.sequenceSides = sides
    } catch {
      if (this.sidesKey === key) this.sidesKey = null
    }
  }

  /**
   * A stopped merge, cherry-pick or revert: offer Git's prepared message in
   * an empty editor. When the sequence ends (abort), an unchanged prepared
   * message is cleared again.
   */
  private usePreparedMessage(head: HeadInfo): void {
    const empty = !this.subject.trim() && !this.body.trim()
    if (head.sequenceMessage && empty && !this.amend) {
      const { subject, body } = splitMessage(head.sequenceMessage)
      this.subject = subject
      this.body = body
      this.prepared = head.sequenceMessage
    } else if (!head.sequence && this.prepared !== null) {
      if (commitMessage(this.subject, this.body) === commitMessage(...splitPair(this.prepared))) {
        this.subject = ''
        this.body = ''
      }
      this.prepared = null
    }
  }

  private async run(title: string, action: () => Promise<void>): Promise<void> {
    if (this.busy) return
    this.busy = true
    this.error = null
    try {
      await action()
    } catch (err) {
      this.showError(title, err)
    } finally {
      this.busy = false
      await this.refresh()
    }
  }

  private showError(title: string, err: unknown, commit = false): void {
    const message = errorMessage(err)
    const hint =
      errorHint(message) ??
      (commit
        ? 'Git or a hook stopped the commit. The output is below. Your message is kept.'
        : null)
    this.error = { title, message, hint }
  }

  private listOf(area: api.DiffSide): ChangeItem[] {
    return area === 'staged' ? this.lists.staged : this.lists.unstaged
  }

  private findItem(key: string | null): ChangeItem | null {
    if (!key) return null
    return (
      this.lists.unstaged.find((i) => i.key === key) ??
      this.lists.staged.find((i) => i.key === key) ??
      null
    )
  }
}

function splitPair(message: string): [string, string] {
  const { subject, body } = splitMessage(message)
  return [subject, body]
}
