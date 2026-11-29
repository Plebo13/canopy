import { invoke } from '@tauri-apps/api/core'

export type LineKind = 'context' | 'added' | 'removed'

export interface DiffLine {
  kind: LineKind
  oldLine: number | null
  newLine: number | null
  text: string
  noNewline: boolean
}

export interface Hunk {
  oldStart: number
  oldLines: number
  newStart: number
  newLines: number
  section: string
  lines: DiffLine[]
}

export interface FileDiff {
  binary: boolean
  hunks: Hunk[]
  truncated: boolean
}

export const commitFileDiff = (
  repo: string,
  commit: string,
  parent: string | null,
  path: string,
  oldPath: string | null,
) => invoke<FileDiff>('commit_file_diff', { repo, commit, parent, path, oldPath })
