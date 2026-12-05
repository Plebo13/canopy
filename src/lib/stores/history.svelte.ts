import { commitFileDiff, type FileDiff } from '../api/diff'
import { errorMessage } from '../api/git'
import * as api from '../api/history'
import type { Commit, CommitDetails, FileChange, LogScope } from '../api/history'
import { emptyGraph, layoutPage, maxWidth, type GraphRow, type GraphState } from '../graph'
import { LruCache } from '../lru'

/** Commits per request. */
const PAGE_SIZE = 300

/** Commit details kept in memory per history view. */
const DETAILS_CACHE_SIZE = 50

/** File diffs kept in memory per history view. */
const DIFF_CACHE_SIZE = 30

/** Wait this long after the selection changes before loading details. */
const DETAILS_DELAY_MS = 60

const SCOPE_KEY = 'canopy.historyScope'

/** Read the saved scope of the history. It is `all` unless `head` was chosen. */
export function loadScope(): LogScope {
  try {
    return localStorage.getItem(SCOPE_KEY) === 'head' ? 'head' : 'all'
  } catch {
    return 'all'
  }
}

function saveScope(scope: LogScope): void {
  try {
    localStorage.setItem(SCOPE_KEY, scope)
  } catch {
    // Storage is full or blocked: the choice just does not persist.
  }
}

/** The tabs of the commit details. Add `fileTree` here when the File Tree tab exists. */
export type DetailsTab = 'commit' | 'changes' | 'tree'

/** The history of one repository, loaded page by page. One per open tab. */
export class History {
  commits = $state.raw<Commit[]>([])
  /** The graph row of each commit in `commits`, same index. */
  graph = $state.raw<GraphRow[]>([])
  /** The most columns of any loaded row, at least 1. */
  graphWidth = $state(1)
  /** `all`: all branches, remote branches and tags. `head`: only the current branch. */
  scope = $state<LogScope>(loadScope())
  done = $state(false)
  loading = $state(false)
  error = $state<string | null>(null)

  selected = $state(-1)
  details = $state.raw<CommitDetails | null>(null)
  detailsError = $state<string | null>(null)

  /** The tab of the details pane. Kept when another commit is selected. */
  detailsTab = $state<DetailsTab>('changes')

  /** Path of the file whose diff is shown. Kept when another commit is selected. */
  selectedPath = $state<string | null>(null)
  diff = $state.raw<FileDiff | null>(null)
  diffError = $state<string | null>(null)

  /** The selected commit while the history reloads. `null` at all other times. */
  private kept = $state.raw<Commit | null>(null)
  /**
   * The commit that the details show. While `reload` runs, the list is empty, and this stays
   * the commit that was selected before. So the details pane stays in the page, and a focused
   * tab or row in it keeps the focus.
   */
  selectedCommit = $derived(this.commits[this.selected] ?? this.kept)
  /** The selected file, if the selected commit changes it. */
  selectedFile = $derived(this.details?.files.find((f) => f.path === this.selectedPath) ?? null)

  readonly repo: string
  private streamId: number | null = null
  /** The open lanes after the last loaded commit. */
  private graphState: GraphState = emptyGraph
  /** The refs when the history was loaded (see `ref_fingerprint`). */
  private fingerprint: string | null = null
  /** `error` was set by `checkForChanges`, so the next good check clears it. */
  private errorFromCheck = false
  /** Increases on every reload, so answers for an older load are ignored. */
  private generation = 0
  private detailsCache = new LruCache<string, CommitDetails>(DETAILS_CACHE_SIZE)
  private diffCache = new LruCache<string, FileDiff>(DIFF_CACHE_SIZE)
  private detailsTimer: ReturnType<typeof setTimeout> | undefined

  constructor(repo: string) {
    this.repo = repo
  }

  /** Starts the history again from the top. Keeps the selected commit if it is still there. */
  async reload(): Promise<void> {
    const keep = this.selectedCommit?.hash
    this.kept = this.selectedCommit
    this.closeStream()
    const generation = ++this.generation
    this.commits = []
    this.graph = []
    this.graphWidth = 1
    this.graphState = emptyGraph
    this.done = false
    this.error = null
    this.errorFromCheck = false
    this.loading = true
    try {
      // Read the refs first: a ref that moves while the log loads is seen
      // by the next check.
      const fingerprint = await api.refFingerprint(this.repo)
      const id = await api.logOpen(this.repo, this.scope)
      if (generation !== this.generation) {
        void api.logClose(id)
        return
      }
      this.streamId = id
      this.fingerprint = fingerprint
    } catch (err) {
      if (generation === this.generation) {
        this.error = errorMessage(err)
        this.loading = false
        this.kept = null
      }
      return
    }
    this.loading = false
    await this.loadMore()
    // A newer reload has its own `kept`, and does the selection.
    if (generation !== this.generation) return
    const index = keep ? this.commits.findIndex((c) => c.hash === keep) : -1
    this.select(index === -1 ? 0 : index)
  }

  /** Shows all branches or only the current one, and loads the history again. */
  async setScope(scope: LogScope): Promise<void> {
    if (scope === this.scope) return
    this.scope = scope
    saveScope(scope)
    await this.reload()
  }

  /** Loads the next page, if there is one and no load is running. */
  async loadMore(): Promise<void> {
    if (this.loading || this.done || this.streamId === null) return
    const generation = this.generation
    this.loading = true
    try {
      const page = await api.logNext(this.streamId, PAGE_SIZE)
      if (generation !== this.generation) return
      const laid = layoutPage(this.graphState, page.commits)
      this.graphState = laid.state
      this.commits = this.commits.concat(page.commits)
      this.graph = this.graph.concat(laid.rows)
      this.graphWidth = Math.max(this.graphWidth, maxWidth(laid.rows))
      this.done = page.done
      if (page.done) this.streamId = null
    } catch (err) {
      if (generation === this.generation) {
        this.error = errorMessage(err)
        this.streamId = null
      }
    } finally {
      if (generation === this.generation) this.loading = false
    }
  }

  /**
   * Reloads if HEAD or any branch, remote branch or tag moved since the
   * history was loaded (commit, checkout, fetch, branch create or delete).
   */
  async checkForChanges(): Promise<void> {
    if (this.loading) return
    try {
      const fingerprint = await api.refFingerprint(this.repo)
      if (this.errorFromCheck) {
        this.error = null
        this.errorFromCheck = false
      }
      if (fingerprint !== this.fingerprint) await this.reload()
    } catch (err) {
      this.error = errorMessage(err)
      this.errorFromCheck = true
    }
  }

  select(index: number): void {
    clearTimeout(this.detailsTimer)
    this.kept = null
    if (index < 0 || index >= this.commits.length) {
      this.selected = -1
      this.details = null
      this.detailsError = null
      this.diff = null
      this.diffError = null
      return
    }
    this.selected = index
    this.detailsError = null
    const hash = this.commits[index].hash
    // The same commit again, for example after a reload: keep what the pane shows.
    if (this.details?.hash === hash) return
    this.diff = null
    this.diffError = null
    const cached = this.detailsCache.get(hash)
    clearTimeout(this.detailsTimer)
    if (cached) {
      this.details = cached
      this.loadSelectedDiff()
      return
    }
    this.details = null
    this.detailsTimer = setTimeout(() => this.loadDetails(hash), DETAILS_DELAY_MS)
  }

  /** Shows the diff of a file of the selected commit. */
  selectFile(file: FileChange): void {
    this.selectedPath = file.path
    this.loadSelectedDiff()
  }

  /**
   * Loads more pages until `hash` is loaded, then selects it. Stops after
   * `maxPages` pages. Returns false if the commit was not found.
   */
  async reveal(hash: string, maxPages = 30): Promise<boolean> {
    for (let page = 0; page <= maxPages; page++) {
      if (this.selectHash(hash)) return true
      if (this.done || this.error) return false
      await this.loadMore()
    }
    return this.selectHash(hash)
  }

  /** Selects a commit by hash, if it is loaded. Returns false if it is not. */
  selectHash(hash: string): boolean {
    const index = this.commits.findIndex((c) => c.hash === hash)
    if (index !== -1) this.select(index)
    return index !== -1
  }

  dispose(): void {
    clearTimeout(this.detailsTimer)
    this.generation++
    this.closeStream()
  }

  private async loadDetails(hash: string): Promise<void> {
    try {
      const details = await api.commitDetails(this.repo, hash)
      this.detailsCache.set(hash, details)
      if (this.selectedCommit?.hash === hash) {
        this.details = details
        this.loadSelectedDiff()
      }
    } catch (err) {
      if (this.selectedCommit?.hash === hash) this.detailsError = errorMessage(err)
    }
  }

  /** Loads the diff of the selected file, if the selected commit has it. */
  private async loadSelectedDiff(): Promise<void> {
    const commit = this.selectedCommit
    const file = this.selectedFile
    this.diffError = null
    if (!commit || !file) {
      this.diff = null
      return
    }
    const key = `${commit.hash}\0${file.oldPath ?? ''}\0${file.path}`
    const cached = this.diffCache.get(key)
    if (cached) {
      this.diff = cached
      return
    }
    this.diff = null
    const isCurrent = () =>
      this.selectedCommit?.hash === commit.hash && this.selectedFile?.path === file.path
    try {
      const diff = await commitFileDiff(
        this.repo,
        commit.hash,
        commit.parents[0] ?? null,
        file.path,
        file.oldPath,
      )
      this.diffCache.set(key, diff)
      if (isCurrent()) this.diff = diff
    } catch (err) {
      if (isCurrent()) this.diffError = errorMessage(err)
    }
  }

  private closeStream(): void {
    if (this.streamId !== null) {
      void api.logClose(this.streamId).catch(() => {})
      this.streamId = null
    }
  }
}
