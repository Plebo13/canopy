import type { ViewMode } from '../navigation'

/** The file whose history or blame shows instead of the main view. */
export interface FileViewState {
  path: string
  /** The commit to start from, or `null` for the working tree. */
  commit: string | null
  tab: 'history' | 'blame'
}

/**
 * What one repository tab shows: History or Changes, and optionally the
 * history or blame of one file on top. The sidebar entries and the shortcuts
 * Mod+1 and Mod+2 all go through here.
 */
export class Navigation {
  mode = $state<ViewMode>('history')
  fileView = $state<FileViewState | null>(null)

  /** Show History or Changes. A file view closes. */
  show(mode: ViewMode): void {
    this.fileView = null
    this.mode = mode
  }

  /** Show the history or the blame of a file. The mode stays, so closing returns to it. */
  openFile(path: string, tab: FileViewState['tab'], commit: string | null): void {
    this.fileView = { path, commit, tab }
  }

  closeFile(): void {
    this.fileView = null
  }
}
