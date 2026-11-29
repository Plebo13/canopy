import * as api from '../api/files'
import type { Blame } from '../api/files'
import { errorMessage } from '../api/git'

/** One run of lines from the same commit, for the gutter. */
export interface BlameRun {
  /** Index of the first line. */
  start: number
  length: number
  commit: number
}

/** Groups neighbor lines that come from the same commit. */
export function blameRuns(blame: Blame): BlameRun[] {
  const runs: BlameRun[] = []
  blame.lines.forEach((line, i) => {
    const last = runs[runs.length - 1]
    if (last && last.commit === line.commit) last.length++
    else runs.push({ start: i, length: 1, commit: line.commit })
  })
  return runs
}

/** Blame of one file, in the working tree or at a commit. */
export class BlameView {
  blame = $state.raw<Blame | null>(null)
  loading = $state(false)
  error = $state<string | null>(null)

  readonly repo: string
  readonly path: string
  readonly commit: string | null

  constructor(repo: string, path: string, commit: string | null) {
    this.repo = repo
    this.path = path
    this.commit = commit
  }

  async load(): Promise<void> {
    this.loading = true
    this.error = null
    try {
      this.blame = await api.blame(this.repo, this.path, this.commit)
    } catch (err) {
      this.error = errorMessage(err)
    } finally {
      this.loading = false
    }
  }
}
