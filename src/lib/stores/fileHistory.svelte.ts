import { commitFileDiff, type FileDiff } from '../api/diff'
import * as api from '../api/files'
import type { FileCommit } from '../api/files'
import { errorMessage } from '../api/git'

const PAGE_SIZE = 300

/** The history of one file, loaded page by page, with the diff of the selected commit. */
export class FileHistory {
  commits = $state.raw<FileCommit[]>([])
  done = $state(false)
  loading = $state(false)
  error = $state<string | null>(null)
  selected = $state(-1)
  diff = $state.raw<FileDiff | null>(null)
  diffError = $state<string | null>(null)

  selectedCommit = $derived(this.commits[this.selected] ?? null)

  readonly repo: string
  readonly path: string
  private streamId: number | null = null
  private generation = 0

  constructor(repo: string, path: string) {
    this.repo = repo
    this.path = path
  }

  async reload(): Promise<void> {
    this.close()
    const generation = ++this.generation
    this.commits = []
    this.done = false
    this.error = null
    this.loading = true
    try {
      const id = await api.fileLogOpen(this.repo, this.path)
      if (generation !== this.generation) {
        void api.fileLogClose(id)
        return
      }
      this.streamId = id
    } catch (err) {
      if (generation === this.generation) this.error = errorMessage(err)
      return
    } finally {
      if (generation === this.generation) this.loading = false
    }
    await this.loadMore()
    this.select(0)
  }

  async loadMore(): Promise<void> {
    if (this.loading || this.done || this.streamId === null) return
    const generation = this.generation
    this.loading = true
    try {
      const page = await api.fileLogNext(this.streamId, PAGE_SIZE)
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

  /** Selects a commit and loads the diff of the file in it. */
  select(index: number): void {
    const commit = this.commits[index]
    this.selected = commit ? index : -1
    this.diff = null
    this.diffError = null
    if (!commit) return
    const isCurrent = () => this.selectedCommit?.hash === commit.hash
    commitFileDiff(this.repo, commit.hash, commit.parents[0] ?? null, commit.path, commit.oldPath)
      .then((diff) => {
        if (isCurrent()) this.diff = diff
      })
      .catch((err) => {
        if (isCurrent()) this.diffError = errorMessage(err)
      })
  }

  dispose(): void {
    this.generation++
    this.close()
  }

  private close(): void {
    if (this.streamId !== null) {
      void api.fileLogClose(this.streamId).catch(() => {})
      this.streamId = null
    }
  }
}
