import * as api from '../api/branches'
import type { LocalBranch, Refs, RemoteBranch, Tag } from '../api/branches'
import { errorCode, errorMessage } from '../api/git'
import * as ops from '../api/operations'
import {
  buildRows,
  type Extras,
  isParent,
  folderKeys,
  loadCollapsed,
  remoteCheckout,
  type ParentRow,
  type Row,
  saveCollapsed,
} from '../branches'
import { keySet, toggleKey } from '../changes'
import { cancelOperation, newOpId } from '../api/worktree'
import { confirm } from './confirm.svelte'
import { prompt } from './prompt.svelte'

const READ_ERROR = 'Could not read the branches'

export interface BranchError {
  title: string
  message: string
}

/** Branches, remotes and tags of one repository, for the sidebar. One per tab. */
export class Branches {
  refs = $state.raw<Refs | null>(null)
  loading = $state(false)
  error = $state.raw<BranchError | null>(null)
  /** A change runs. `busyLabel` says which, for example "Checking out main". */
  busyLabel = $state<string | null>(null)

  filter = $state('')
  collapsed = $state.raw<ReadonlySet<string>>(keySet())
  focusedKey = $state<string | null>(null)

  extras = $state.raw<Extras>({ stashes: [], worktrees: [] })
  rows = $derived(this.refs ? buildRows(this.refs, this.filter, this.collapsed, this.extras) : [])
  focused = $derived(this.rows.find((r) => r.key === this.focusedKey) ?? null)
  detached = $derived(this.refs?.head?.kind === 'detached')

  /** Called after a change moved HEAD or a ref. */
  onChanged: (() => void) | null = null

  readonly repo: string
  private opId: number | null = null

  constructor(repo: string) {
    this.repo = repo
    this.collapsed = loadCollapsed(repo)
  }

  async refresh(): Promise<void> {
    if (this.loading) return
    this.loading = true
    try {
      const [refs, stashes, worktrees] = await Promise.all([
        api.getRefs(this.repo),
        ops.stashList(this.repo),
        ops.listWorktrees(this.repo),
      ])
      this.refs = refs
      this.extras = { stashes, worktrees }
      if (this.error?.title === READ_ERROR) this.error = null
    } catch (err) {
      this.error = { title: READ_ERROR, message: errorMessage(err) }
    } finally {
      this.loading = false
    }
  }

  // ---- Tree ----

  /** A filter is set. Every list and folder shows open then, and none can be toggled. */
  get filtering(): boolean {
    return this.filter.trim() !== ''
  }

  /**
   * Opens or closes a list or a folder, and saves it. While a filter is set, everything shows
   * open and nothing changes on screen, so the saved state is left alone.
   */
  toggle(row: ParentRow): void {
    if (this.filtering) return
    this.collapsed = toggleKey(this.collapsed, row.key)
    saveCollapsed(this.repo, this.collapsed, this.refs ? folderKeys(this.refs) : undefined)
  }

  isOpen(row: ParentRow): boolean {
    return this.filtering || !this.collapsed.has(row.key)
  }

  focus(key: string): void {
    this.focusedKey = key
  }

  // ---- Checkout ----

  /** Checks out what the row points to. Sections and remotes do nothing. */
  async checkout(row: Row): Promise<void> {
    if (row.kind === 'branch') await this.checkoutLocal(row.branch)
    else if (row.kind === 'remoteBranch') await this.checkoutRemote(row.branch)
    else if (row.kind === 'tag') await this.checkoutTag(row.tag)
    else if (isParent(row)) this.toggle(row)
  }

  async checkoutLocal(branch: LocalBranch): Promise<void> {
    if (branch.current) return
    await this.run('Checkout failed', `Checking out ${branch.name}`, (opId) =>
      api.checkoutBranch(this.repo, branch.name, opId),
    )
  }

  async checkoutRemote(branch: RemoteBranch): Promise<void> {
    if (!this.refs) return
    const plan = remoteCheckout(this.refs, branch)
    if (plan.kind === 'local') {
      const local = this.refs.branches.find((b) => b.name === plan.name)
      if (local) await this.checkoutLocal(local)
      return
    }
    if (plan.kind === 'create') {
      await this.run('Checkout failed', `Checking out ${branch.shortName}`, (opId) =>
        api.checkoutRemoteBranch(this.repo, branch.refname, plan.name, opId),
      )
      return
    }
    await prompt.ask({
      title: `Check out ${branch.shortName}`,
      message: `A local branch "${plan.name}" exists and tracks another branch. Enter a name for the new local branch. It tracks ${branch.shortName}.`,
      label: 'Local branch name',
      value: plan.name,
      confirmLabel: 'Check out',
      submit: (name) =>
        this.attempt((opId) => api.checkoutRemoteBranch(this.repo, branch.refname, name, opId)),
    })
  }

  /** Checks out the commit of a tag. HEAD is then detached; the sidebar says so. */
  async checkoutTag(tag: Tag): Promise<void> {
    await this.run('Checkout failed', `Checking out ${tag.name}`, (opId) =>
      api.checkoutDetached(this.repo, tag.commit, opId),
    )
  }

  /** Checks out a commit with a detached HEAD. */
  async checkoutCommit(commit: string): Promise<void> {
    await this.run('Checkout failed', `Checking out ${commit.slice(0, 7)}`, (opId) =>
      api.checkoutDetached(this.repo, commit, opId),
    )
  }

  // ---- Create, rename, delete ----

  /**
   * Asks for a name and creates a branch. `start` is a full ref name or a
   * commit; without it, the branch starts at HEAD.
   */
  async create(start?: { ref: string; label: string }): Promise<void> {
    const head = this.refs?.head
    const from =
      start ??
      (head?.kind === 'branch' && this.refs?.headCommit
        ? { ref: `refs/heads/${head.name}`, label: head.name }
        : this.refs?.headCommit
          ? { ref: this.refs.headCommit, label: this.refs.headCommit.slice(0, 7) }
          : null)
    if (!from) {
      this.error = {
        title: 'Cannot create a branch',
        message: 'The repository has no commits yet. Make the first commit, then create branches.',
      }
      return
    }
    await prompt.ask({
      title: 'New branch',
      message: `The branch starts at ${from.label}.`,
      label: 'Branch name',
      value: '',
      confirmLabel: 'Create',
      option: { label: 'Check out the new branch', checked: true },
      submit: (name, checkout) =>
        this.attempt((opId) => api.createBranch(this.repo, name.trim(), from.ref, checkout, opId)),
    })
  }

  async rename(branch: LocalBranch): Promise<void> {
    await prompt.ask({
      title: `Rename ${branch.name}`,
      message: branch.upstream
        ? `The branch keeps its upstream ${branch.upstream.name}. The branch on the remote keeps its name.`
        : undefined,
      label: 'New name',
      value: branch.name,
      confirmLabel: 'Rename',
      submit: (name) =>
        name.trim() === branch.name
          ? Promise.resolve(null)
          : this.attempt(() => api.renameBranch(this.repo, branch.name, name.trim())),
    })
  }

  /**
   * Deletes a branch after a confirmation. If it has commits that are not
   * merged, a second confirmation names how many are lost.
   */
  async delete(branch: LocalBranch): Promise<void> {
    if (branch.current) return
    const ok = await confirm.ask({
      title: `Delete branch ${branch.name}?`,
      message: 'The local branch is removed. The branch on the remote is not changed.',
      items: [`${branch.name} at ${branch.commit.slice(0, 7)}`],
      confirmLabel: 'Delete',
    })
    if (!ok) return
    let notMerged: number | null = null
    await this.run('Could not delete the branch', `Deleting ${branch.name}`, async () => {
      try {
        await api.deleteBranch(this.repo, branch.name, false)
      } catch (err) {
        if (errorCode(err) !== 'notMerged') throw err
        notMerged = (err as { commits?: number }).commits ?? 0
      }
    })
    if (notMerged === null) return
    const n: number = notMerged
    const base =
      branch.upstream && !branch.upstream.gone ? branch.upstream.name : 'the current branch'
    const commits = n === 1 ? '1 commit' : `${n} commits`
    const force = await confirm.ask({
      title: `${branch.name} is not merged`,
      message: `${commits} on this branch ${n === 1 ? 'is' : 'are'} not in ${base}. If no other branch contains ${n === 1 ? 'it' : 'them'}, ${n === 1 ? 'it is' : 'they are'} lost.`,
      items: [`${branch.name} at ${branch.commit.slice(0, 7)} (${commits})`],
      confirmLabel: 'Delete anyway',
      acknowledge: `I understand that ${commits} can be lost.`,
    })
    if (!force) return
    await this.run('Could not delete the branch', `Deleting ${branch.name}`, () =>
      api.deleteBranch(this.repo, branch.name, true),
    )
  }

  /** Stops a running checkout, for example a slow `post-checkout` hook. */
  async cancel(): Promise<void> {
    if (this.opId !== null) await cancelOperation(this.opId)
  }

  dismissError(): void {
    this.error = null
  }

  // ---- Helpers ----

  /** Runs a change and shows its error in the sidebar. */
  private async run(
    title: string,
    label: string,
    action: (opId: number) => Promise<void>,
  ): Promise<void> {
    if (this.busyLabel !== null) return
    const opId = newOpId()
    this.opId = opId
    this.busyLabel = label
    this.error = null
    try {
      await action(opId)
    } catch (err) {
      this.error = { title, message: errorMessage(err) }
    } finally {
      this.busyLabel = null
      this.opId = null
      await this.changed()
    }
  }

  /** Runs a change from a dialog. Returns the error message for the dialog. */
  private async attempt(action: (opId: number) => Promise<void>): Promise<string | null> {
    const opId = newOpId()
    this.opId = opId
    try {
      await action(opId)
      this.error = null
      await this.changed()
      return null
    } catch (err) {
      return errorMessage(err)
    } finally {
      this.opId = null
    }
  }

  private async changed(): Promise<void> {
    await this.refresh()
    this.onChanged?.()
  }
}
