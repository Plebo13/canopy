import * as api from '../api/history'
import type { Commit, CommitDetails } from '../api/history'
import { errorMessage } from '../api/git'

/** Commits per request. */
const PAGE_SIZE = 300

/** Commit details kept in memory per history view. */
const DETAILS_CACHE_SIZE = 50

/** Wait this long after the selection changes before loading details. */
const DETAILS_DELAY_MS = 60

/** The history of one repository, loaded page by page. One per open tab. */
export class History {
  commits = $state.raw<Commit[]>([])
  done = $state(false)
  loading = $state(false)
  error = $state<string | null>(null)

  selected = $state(-1)
  details = $state.raw<CommitDetails | null>(null)
  detailsError = $state<string | null>(null)

  selectedCommit = $derived(this.commits[this.selected] ?? null)

  readonly repo: string
  private streamId: number | null = null
  /** Increases on every reload, so answers for an older load are ignored. */
  private generation = 0
  // A plain cache: the UI reads `details`, never the cache itself.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private detailsCache = new Map<string, CommitDetails>()
  private detailsTimer: ReturnType<typeof setTimeout> | undefined

  constructor(repo: string) {
    this.repo = repo
  }

  /** Starts the history again from HEAD. Keeps the selected commit if it is still there. */
  async reload(): Promise<void> {
    const keep = this.selectedCommit?.hash
    this.closeStream()
    const generation = ++this.generation
    this.commits = []
    this.done = false
    this.error = null
    this.loading = true
    try {
      const id = await api.logOpen(this.repo)
      if (generation !== this.generation) {
        void api.logClose(id)
        return
      }
      this.streamId = id
    } catch (err) {
      if (generation === this.generation) {
        this.error = errorMessage(err)
        this.loading = false
      }
      return
    }
    this.loading = false
    await this.loadMore()
    const index = keep ? this.commits.findIndex((c) => c.hash === keep) : -1
    this.select(index === -1 ? 0 : index)
  }

  /** Loads the next page, if there is one and no load is running. */
  async loadMore(): Promise<void> {
    if (this.loading || this.done || this.streamId === null) return
    const generation = this.generation
    this.loading = true
    try {
      const page = await api.logNext(this.streamId, PAGE_SIZE)
      if (generation !== this.generation) return
      this.commits = this.commits.concat(page.commits)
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

  /** Reloads if HEAD moved since the history was loaded (commit, checkout, pull). */
  async checkForChanges(): Promise<void> {
    if (this.loading) return
    try {
      const head = await api.headCommit(this.repo)
      if (head !== (this.commits[0]?.hash ?? null)) await this.reload()
    } catch (err) {
      this.error = errorMessage(err)
    }
  }

  select(index: number): void {
    if (index < 0 || index >= this.commits.length) {
      this.selected = -1
      this.details = null
      return
    }
    this.selected = index
    this.detailsError = null
    const hash = this.commits[index].hash
    const cached = this.detailsCache.get(hash)
    clearTimeout(this.detailsTimer)
    if (cached) {
      this.details = cached
      return
    }
    this.details = null
    this.detailsTimer = setTimeout(() => this.loadDetails(hash), DETAILS_DELAY_MS)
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
      if (this.detailsCache.size > DETAILS_CACHE_SIZE) {
        const oldest = this.detailsCache.keys().next().value
        if (oldest !== undefined) this.detailsCache.delete(oldest)
      }
      if (this.selectedCommit?.hash === hash) this.details = details
    } catch (err) {
      if (this.selectedCommit?.hash === hash) this.detailsError = errorMessage(err)
    }
  }

  private closeStream(): void {
    if (this.streamId !== null) {
      void api.logClose(this.streamId).catch(() => {})
      this.streamId = null
    }
  }
}
