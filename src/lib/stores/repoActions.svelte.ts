import type { Refs } from '../api/branches'
import { errorCode, errorMessage } from '../api/git'
import { continueSequence } from '../api/files'
import * as ops from '../api/operations'
import { openIn, type OpenTarget } from '../api/open'
import type { ApplyOutcome, ResetMode, Sequence, StashEntry, Worktree } from '../api/operations'
import * as remote from '../api/remote'
import { cancelOperation, newOpId } from '../api/worktree'
import { errorHint } from '../changes'
import { commandFor } from '../openIn'
import { confirm } from './confirm.svelte'
import { watchProgress } from '../progress'
import { credentials } from './credentials.svelte'
import { prompt } from './prompt.svelte'
import { settings } from './settings.svelte'

/** No progress for this long, and no prompt open: Git may wait for input Canopy cannot show. */
export const STALL_MS = 60_000

export interface Running {
  label: string
  opId: number
  /** The last progress line from Git. */
  line: string | null
}

export interface ActionError {
  title: string
  message: string
  hint: string | null
}

const OPEN_ERROR = 'Could not open'

const SEQUENCE_NAMES: Record<Sequence, string> = {
  merge: 'merge',
  cherryPick: 'cherry-pick',
  revert: 'revert',
}

/**
 * Fetch, pull, push, merge, cherry-pick, revert, reset, stash and worktrees
 * for one repository. One per tab. Only one runs at a time.
 */
export class RepoActions {
  running = $state.raw<Running | null>(null)
  stalled = $state(false)
  error = $state.raw<ActionError | null>(null)
  /** A short message after an action, for example "Nothing to stash." */
  notice = $state<string | null>(null)

  /** Called after an action changed the repository. */
  onChanged: (() => void) | null = null
  /** Called when an action stopped on conflicts. */
  onConflicts: (() => void) | null = null
  /** Called with the path of a worktree to open in a tab. */
  onOpenRepository: ((path: string) => void) | null = null

  readonly repo: string
  private lastProgress = 0
  private stallTimer: ReturnType<typeof setInterval> | undefined

  constructor(repo: string) {
    this.repo = repo
  }

  get busy(): boolean {
    return this.running !== null
  }

  // ---- Network ----

  async fetch(remoteName: string | null = null): Promise<void> {
    await this.run(
      remoteName ? `Fetching from ${remoteName}` : 'Fetching',
      'Fetch failed',
      (opId) => remote.fetchRemote(this.repo, remoteName, opId),
    )
  }

  async pull(): Promise<void> {
    await this.run('Pulling', 'Pull failed', async (opId) => {
      await remote.pull(this.repo, opId)
    })
  }

  /** Pushes the current branch. Without upstream, asks for the remote if there are several. */
  async push(refs: Refs | null, pick?: (remotes: string[]) => Promise<string | null>) {
    const head = refs?.head
    if (!refs || head?.kind !== 'branch') {
      this.error = {
        title: 'Cannot push',
        message: 'HEAD is detached. Check out a branch or create one, then push.',
        hint: null,
      }
      return
    }
    const branch = refs.branches.find((b) => b.name === head.name)
    if (branch?.upstream && !branch.upstream.gone) {
      await this.run(`Pushing ${head.name}`, 'Push failed', (opId) =>
        remote.push(this.repo, { kind: 'upstream' }, opId),
      )
      return
    }
    const names = refs.remotes.filter((r) => r.fetchUrls.length > 0).map((r) => r.name)
    if (names.length === 0) {
      this.error = {
        title: 'Cannot push',
        message: 'The repository has no remote. Add one with `git remote add` first.',
        hint: null,
      }
      return
    }
    const target = names.length === 1 ? names[0] : await pick?.(names)
    if (!target) return
    await this.run(`Pushing ${head.name} to ${target}`, 'Push failed', (opId) =>
      remote.push(this.repo, { kind: 'setUpstream', remote: target }, opId),
    )
  }

  /** Force push with lease, after a confirmation that names what can be lost. */
  async forcePush(refs: Refs | null): Promise<void> {
    const head = refs?.head
    const branch = head?.kind === 'branch' ? refs?.branches.find((b) => b.name === head.name) : null
    const upstream = branch?.upstream
    const tracking = refs?.remotes
      .flatMap((r) => r.branches)
      .find((b) => b.refname === upstream?.refname)
    if (!branch || !upstream || !tracking) {
      this.error = {
        title: 'Cannot force push',
        message: 'The current branch has no upstream. Push it once without force.',
        hint: null,
      }
      return
    }
    const ok = await confirm.ask({
      title: `Force push ${branch.name} to ${upstream.name}?`,
      message:
        `${upstream.name} is replaced by your branch. Commits on ${upstream.name} that are not in ` +
        `${branch.name} are lost on the remote. Canopy pushes only if ${upstream.name} is still at ` +
        `${tracking.commit.slice(0, 7)}, the commit you see.`,
      items: [`${upstream.name} at ${tracking.commit.slice(0, 7)}`],
      confirmLabel: 'Force push',
      acknowledge: `I understand that commits on ${upstream.name} can be lost.`,
    })
    if (!ok) return
    await this.run(`Force pushing ${branch.name}`, 'Force push failed', (opId) =>
      remote.push(this.repo, { kind: 'forceWithLease', expected: tracking.commit }, opId),
    )
  }

  // ---- History ----

  async merge(refname: string, label: string, noFf: boolean, into: string): Promise<void> {
    await this.run(`Merging ${label}`, 'Merge failed', (opId) =>
      ops
        .merge(this.repo, refname, noFf, opId)
        .then((o) => this.outcome(o, `Merge of ${label} into ${into}`)),
    )
  }

  async cherryPick(commit: string): Promise<void> {
    await this.run(`Cherry-picking ${commit.slice(0, 7)}`, 'Cherry-pick failed', (opId) =>
      ops.cherryPick(this.repo, commit, opId).then((o) => this.outcome(o, 'The cherry-pick')),
    )
  }

  async revert(commit: string): Promise<void> {
    await this.run(`Reverting ${commit.slice(0, 7)}`, 'Revert failed', (opId) =>
      ops.revert(this.repo, commit, opId).then((o) => this.outcome(o, 'The revert')),
    )
  }

  /** Aborts a stopped merge, cherry-pick or revert after a confirmation. */
  async abort(sequence: Sequence): Promise<void> {
    const name = SEQUENCE_NAMES[sequence]
    const ok = await confirm.ask({
      title: `Abort the ${name}?`,
      message: `The files go back to the state before the ${name}. Conflict resolutions you made are lost.`,
      confirmLabel: `Abort ${name}`,
    })
    if (!ok) return
    await this.run(`Aborting the ${name}`, 'Abort failed', () =>
      ops.abortSequence(this.repo, sequence),
    )
  }

  /** Ends a merge, cherry-pick or revert with Git's prepared message. */
  async continueSequence(sequence: Sequence): Promise<void> {
    const name = SEQUENCE_NAMES[sequence]
    await this.run(`Continuing the ${name}`, `Could not continue the ${name}`, (opId) =>
      continueSequence(this.repo, sequence, opId),
    )
  }

  /**
   * Resets the current branch to `commit` after a confirmation. A hard
   * reset lists the changed files that are lost.
   */
  async reset(commit: string, mode: ResetMode, branch: string): Promise<void> {
    let preview: ops.ResetPreview
    try {
      preview = await ops.resetPreview(this.repo, commit)
    } catch (err) {
      this.showError('Reset failed', err)
      return
    }
    const short = commit.slice(0, 7)
    const n = preview.commitsLeft
    const leaving =
      n === 0 ? '' : `${n === 1 ? '1 commit leaves' : `${n} commits leave`} ${branch}. `
    const keep: Record<ResetMode, string> = {
      soft: 'Your changes stay. The changes of the commits that leave become staged changes.',
      mixed: 'Your changes stay in the files, but nothing is staged.',
      hard: 'All uncommitted changes in tracked files are lost. Untracked files stay.',
    }
    const files = preview.changedFiles
    const lost = mode === 'hard' && (files.length > 0 || n > 0)
    const ok = await confirm.ask({
      title: `Reset ${branch} to ${short} (${mode})?`,
      message: leaving + keep[mode],
      items:
        mode === 'hard' && files.length > 0
          ? [...files, ...(preview.filesTruncated ? ['and more files'] : [])]
          : undefined,
      confirmLabel: mode === 'hard' ? 'Reset and discard' : 'Reset',
      acknowledge: lost
        ? files.length > 0
          ? `I understand that the changes in ${files.length === 1 ? 'this file are' : `these ${files.length} files are`} lost.`
          : 'I understand that the commits leave the branch.'
        : undefined,
    })
    if (!ok) return
    await this.run(`Resetting to ${short}`, 'Reset failed', () =>
      ops.reset(this.repo, commit, mode),
    )
  }

  // ---- Stash ----

  /** Asks for a message and stashes the changes. */
  async stash(): Promise<void> {
    await prompt.ask({
      title: 'Stash changes',
      message:
        'Saves your changes and removes them from the working tree. Apply them later from the sidebar.',
      label: 'Message (optional)',
      value: '',
      allowEmpty: true,
      confirmLabel: 'Stash',
      option: { label: 'Also stash untracked files', checked: false },
      submit: async (message, untracked) => {
        try {
          const created = await ops.stashPush(this.repo, message.trim() || null, untracked)
          this.notice = created ? null : 'There are no changes to stash.'
          this.onChanged?.()
          return null
        } catch (err) {
          return errorMessage(err)
        }
      },
    })
  }

  async applyStash(entry: StashEntry, pop: boolean): Promise<void> {
    await this.run(
      pop ? 'Popping the stash' : 'Applying the stash',
      pop ? 'Pop failed' : 'Apply failed',
      () =>
        ops.stashApply(this.repo, entry, pop).then((o) => {
          if (o === 'conflicts') {
            this.notice = pop
              ? 'The stash was applied with conflicts and is kept. Resolve the files in Changes, then drop the stash.'
              : 'The stash was applied with conflicts. Resolve the files in Changes.'
            this.onConflicts?.()
          }
        }),
    )
  }

  async dropStash(entry: StashEntry): Promise<void> {
    const ok = await confirm.ask({
      title: 'Drop this stash?',
      message: 'The stashed changes are lost.',
      items: [`stash@{${entry.index}}: ${entry.message}`],
      confirmLabel: 'Drop',
    })
    if (!ok) return
    await this.run('Dropping the stash', 'Drop failed', () => ops.stashDrop(this.repo, entry))
  }

  // ---- Worktrees ----

  /** Asks for a folder and a branch name, and adds a worktree. */
  async addWorktree(start: { ref: string; label: string }, folder: string | null): Promise<void> {
    if (!folder) return
    await prompt.ask({
      title: 'New worktree',
      message: `A new branch starts at ${start.label}. The worktree is created in ${folder}.`,
      label: 'Branch name',
      value: '',
      confirmLabel: 'Create',
      submit: async (name) => {
        const trimmed = name.trim()
        const path = `${folder.replace(/[\\/]$/, '')}/${trimmed.replace(/[\\/]/g, '-')}`
        try {
          const created = await ops.addWorktree(this.repo, path, {
            name: trimmed,
            start: start.ref,
          })
          this.onChanged?.()
          this.onOpenRepository?.(created)
          return null
        } catch (err) {
          return errorMessage(err)
        }
      },
    })
  }

  /** Adds a worktree for an existing branch in `folder/<branch>` and opens it. */
  async addWorktreeForBranch(branch: string, folder: string | null): Promise<void> {
    if (!folder) return
    const path = `${folder.replace(/[\\/]$/, '')}/${branch.replace(/[\\/]/g, '-')}`
    let created: string | null = null
    await this.run(
      `Creating a worktree for ${branch}`,
      'Could not create the worktree',
      async () => {
        created = await ops.addWorktree(this.repo, path, { existing: branch })
      },
    )
    if (created) this.onOpenRepository?.(created)
  }

  /** Removes a worktree. A worktree with changes needs a second confirmation. */
  async removeWorktree(tree: Worktree): Promise<void> {
    const ok = await confirm.ask({
      title: 'Remove this worktree?',
      message: 'The folder is deleted. Its branch stays.',
      items: [tree.path],
      confirmLabel: 'Remove',
    })
    if (!ok) return
    let dirty: number | null = null
    await this.run('Removing the worktree', 'Could not remove the worktree', async () => {
      try {
        await ops.removeWorktree(this.repo, tree.path, false)
      } catch (err) {
        if (errorCode(err) !== 'worktreeDirty') throw err
        dirty = (err as { files?: number }).files ?? 0
      }
    })
    if (dirty === null) return
    const n: number = dirty
    const force = await confirm.ask({
      title: 'The worktree has changes',
      message: `${n === 1 ? '1 file has' : `${n} files have`} uncommitted changes or ${n === 1 ? 'is' : 'are'} untracked. They are lost when the folder is deleted.`,
      items: [tree.path],
      confirmLabel: 'Remove anyway',
      acknowledge: `I understand that the changes in ${n === 1 ? '1 file are' : `${n} files are`} lost.`,
    })
    if (!force) return
    await this.run('Removing the worktree', 'Could not remove the worktree', () =>
      ops.removeWorktree(this.repo, tree.path, true),
    )
  }

  async pruneWorktrees(): Promise<void> {
    await this.run('Pruning worktrees', 'Prune failed', () => ops.pruneWorktrees(this.repo))
  }

  // ---- Open in ----

  /**
   * Opens the repository, or `path` in it, in another program with the user's
   * commands from the settings. `repo` is another folder for a worktree. A
   * failure shows with the full message from the backend. This is not a Git
   * operation, so it neither blocks the other actions nor refreshes anything.
   */
  async openIn(target: OpenTarget, path: string | null = null, repo = this.repo): Promise<void> {
    try {
      await openIn(repo, target, path, commandFor(target, settings))
      // The message of an earlier try is out of date now. Other errors stay.
      if (this.error?.title === OPEN_ERROR) this.error = null
    } catch (err) {
      this.error = { title: OPEN_ERROR, message: errorMessage(err), hint: null }
    }
  }

  // ---- Running ----

  async cancel(): Promise<void> {
    if (this.running) await cancelOperation(this.running.opId)
  }

  /** "Keep waiting" after a stall warning. */
  keepWaiting(): void {
    this.lastProgress = Date.now()
    this.stalled = false
  }

  dismiss(): void {
    this.error = null
    this.notice = null
  }

  private outcome(outcome: ApplyOutcome, what: string): void {
    if (outcome === 'conflicts') {
      this.notice = `${what} stopped on conflicts. Resolve the files in Changes and commit, or abort.`
      this.onConflicts?.()
    }
  }

  /** Runs one action with progress, cancel and the stall check. */
  private async run(label: string, title: string, action: (opId: number) => Promise<void>) {
    if (this.running) return
    const opId = newOpId()
    this.running = { label, opId, line: null }
    this.error = null
    this.notice = null
    this.stalled = false
    this.lastProgress = Date.now()
    const stopWatching = watchProgress(opId, (line) => {
      this.lastProgress = Date.now()
      this.stalled = false
      if (this.running?.opId === opId) this.running = { ...this.running, line }
    })
    this.stallTimer = setInterval(() => this.checkStall(), 5000)
    try {
      await action(opId)
    } catch (err) {
      if (errorCode(err) === 'cancelled') this.notice = `${label} was cancelled.`
      else this.showError(title, err)
    } finally {
      stopWatching()
      clearInterval(this.stallTimer)
      this.running = null
      this.stalled = false
      this.onChanged?.()
    }
  }

  private checkStall(): void {
    // A prompt that waits for the user is not a stall.
    if (credentials.current) {
      this.lastProgress = Date.now()
      return
    }
    this.stalled = Date.now() - this.lastProgress > STALL_MS
  }

  private showError(title: string, err: unknown): void {
    const message = errorMessage(err)
    this.error = { title, message, hint: errorHint(message) }
  }
}
