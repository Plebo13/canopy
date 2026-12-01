import { homeDir } from '@tauri-apps/api/path'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import * as api from '../api/repos'
import { initRepository } from '../api/remote'
import type { RepoEntry } from '../api/repos'
import { errorMessage } from '../api/git'
import { sortEntries } from '../repos'
import { closeActiveTab, closeTab, cycleTab, openTab, type Tabs } from '../tabs'

/** The saved repositories and the open tabs. */
class RepoStore {
  entries = $state<RepoEntry[]>([])
  tabs = $state<Tabs>({ open: [], active: null })
  home = $state<string | null>(null)
  loading = $state(true)
  scanning = $state(false)
  error = $state<string | null>(null)
  notice = $state<string | null>(null)

  sorted = $derived(sortEntries(this.entries))

  private scanCancelled = false

  entry(path: string): RepoEntry | undefined {
    return this.entries.find((e) => e.path === path)
  }

  /** Loads the list and restores the tabs from the last run. */
  async init(): Promise<void> {
    try {
      const [entries, session, home] = await Promise.all([
        api.listRepositories(),
        api.getSession(),
        homeDir().catch(() => null),
      ])
      this.entries = entries
      this.home = home
      this.tabs = { open: session.openTabs, active: session.activeTab }
    } catch (err) {
      this.error = errorMessage(err)
    } finally {
      this.loading = false
    }
  }

  /** Reloads branches, for example after the window gets focus again. */
  async refresh(): Promise<void> {
    try {
      this.entries = await api.listRepositories()
    } catch (err) {
      this.error = errorMessage(err)
    }
  }

  /** Asks for a folder, adds its repository and opens it in a tab. */
  async addWithDialog(): Promise<void> {
    const path = await openDialog({ directory: true, title: 'Open Repository' })
    if (typeof path !== 'string') return
    this.clearMessages()
    try {
      const entry = await api.addRepository(path)
      this.entries = [...this.entries.filter((e) => e.path !== entry.path), entry]
      this.open(entry.path)
    } catch (err) {
      this.error = errorMessage(err)
    }
  }

  /** Asks for a folder, makes a new repository in it and opens it. */
  async initWithDialog(): Promise<void> {
    const path = await openDialog({ directory: true, title: 'Folder for the new repository' })
    if (typeof path !== 'string') return
    this.clearMessages()
    try {
      this.addEntry(await initRepository(path))
    } catch (err) {
      this.error = errorMessage(err)
    }
  }

  /** Adds the repository at `path` (for example a new worktree) and opens it. */
  async addAndOpen(path: string): Promise<void> {
    try {
      this.addEntry(await api.addRepository(path))
    } catch (err) {
      this.error = errorMessage(err)
    }
  }

  /** Shows an entry that the backend already put in the list, and opens it. */
  addEntry(entry: RepoEntry): void {
    this.entries = [...this.entries.filter((e) => e.path !== entry.path), entry]
    this.open(entry.path)
  }

  /** Asks for a folder and adds every repository below it. */
  async scanWithDialog(): Promise<void> {
    if (this.scanning) return
    const root = await openDialog({ directory: true, title: 'Scan Folder for Repositories' })
    if (typeof root !== 'string') return
    this.clearMessages()
    this.scanning = true
    this.scanCancelled = false
    try {
      const { found, added } = await api.scanForRepositories(root)
      this.notice =
        found === 0
          ? 'No repositories found in this folder.'
          : `Found ${plural(found, 'repository', 'repositories')}, ${added} new.`
      if (added > 0) await this.refresh()
    } catch (err) {
      if (this.scanCancelled) this.notice = 'Scan cancelled.'
      else this.error = errorMessage(err)
    } finally {
      this.scanning = false
    }
  }

  async cancelScan(): Promise<void> {
    this.scanCancelled = true
    await api.cancelScan().catch((err) => (this.error = errorMessage(err)))
  }

  /** Removes a repository from the list. The folder on disk stays. */
  async remove(path: string): Promise<void> {
    this.clearMessages()
    try {
      await api.removeRepository(path)
      this.entries = this.entries.filter((e) => e.path !== path)
      this.setTabs(closeTab(this.tabs, path))
    } catch (err) {
      this.error = errorMessage(err)
    }
  }

  open(path: string): void {
    this.setTabs(openTab(this.tabs, path))
  }

  close(path: string): void {
    this.setTabs(closeTab(this.tabs, path))
  }

  /** Closes the active tab. Does nothing when the repository manager is shown. */
  closeActive(): void {
    if (this.tabs.active === null) return
    this.setTabs(closeActiveTab(this.tabs))
  }

  /** Selects the next or the previous tab. The repository manager is the first tab. */
  cycleTab(step: 1 | -1): void {
    this.setTabs(cycleTab(this.tabs, step))
  }

  showManager(): void {
    this.setTabs({ ...this.tabs, active: null })
  }

  clearMessages(): void {
    this.error = null
    this.notice = null
  }

  private setTabs(tabs: Tabs): void {
    this.tabs = tabs
    api
      .setSession({ openTabs: tabs.open, activeTab: tabs.active })
      .catch((err) => console.error('could not save open tabs', err))
  }
}

function plural(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`
}

export const repos = new RepoStore()
