import { SvelteMap, SvelteSet } from 'svelte/reactivity'
import { errorMessage } from '../api/git'
import {
  fileAt,
  treeList,
  type FileBlob,
  type TreeEntry as CommitEntry,
  type TreeListing,
} from '../api/history'
import type { TreeEntry } from '../fileTree'
import { LruCache } from '../lru'
import { ancestors, depthOf, toTreeEntries } from '../treeAt'

/** Folder listings kept in memory, over all commits of one repository. */
const LIST_CACHE_SIZE = 300
/** Files kept in memory. Only small files are kept (see `BLOB_CACHE_MAX_SIZE`). */
const BLOB_CACHE_SIZE = 30
const BLOB_CACHE_MAX_SIZE = 256 * 1024

/**
 * The file tree of one commit at a time, for the File Tree tab. Folders load one level
 * when the user opens them. The listings are cached per commit and folder, so going back
 * to a commit costs no Git call. When another commit is shown, the open folders and the
 * selected file stay, if they exist in the new commit.
 */
export class TreeAt {
  /** The entries for `FileTree`. Replaced as a whole, never changed in place. */
  entries = $state.raw<TreeEntry[]>([])
  /** The commit whose tree is shown. */
  commit = $state<string | null>(null)
  /** The top folder of the commit is loading. */
  loading = $state(false)
  /** The full message when the top folder failed to load. */
  error = $state<string | null>(null)
  /** The selected file, as a path from the top of the repository. */
  selectedPath = $state<string | null>(null)
  selectedEntry = $state.raw<CommitEntry | null>(null)
  blob = $state.raw<FileBlob | null>(null)
  blobLoading = $state(false)
  /** The full message when the file failed to load. */
  blobError = $state<string | null>(null)
  /** The path of a selected file that the new commit does not have. */
  vanished = $state<string | null>(null)

  readonly repo: string
  /** The loaded folders of the shown commit, by path. */
  private lists = new SvelteMap<string, CommitEntry[]>()
  /** The loaded folders that Git cut at 50,000 entries, by path. `''` is the top folder. */
  private cut = new SvelteSet<string>()
  private errors = new SvelteMap<string, string>()
  private byPath = new SvelteMap<string, CommitEntry>()
  /** The folders the user has open. They stay open when the commit changes. */
  private expanded = new SvelteSet<string>()
  private listCache = new LruCache<string, TreeListing>(LIST_CACHE_SIZE)
  private blobCache = new LruCache<string, FileBlob>(BLOB_CACHE_SIZE)
  private generation = 0
  private blobGeneration = 0

  constructor(repo: string) {
    this.repo = repo
  }

  /**
   * Shows the tree of `commit`. Does nothing if it is shown already. After an error, the same
   * commit loads again: this is what Retry calls.
   */
  async show(commit: string): Promise<void> {
    if (this.commit === commit && this.lists.size > 0 && this.error === null) return
    const generation = ++this.generation
    this.commit = commit
    this.loading = true
    this.error = null

    const lists = new SvelteMap<string, CommitEntry[]>()
    const cut = new SvelteSet<string>()
    const errors = new SvelteMap<string, string>()
    const byPath = new SvelteMap<string, CommitEntry>()
    const put = (dir: string, { entries, truncated }: TreeListing) => {
      lists.set(dir, entries)
      if (truncated) cut.add(dir)
      for (const entry of entries) byPath.set(entry.path, entry)
    }
    const get = (dir: string) => this.fetchList(commit, dir, byPath.get(dir)?.pathBytes)

    try {
      const top = await get('')
      if (generation !== this.generation) return
      put('', top)
    } catch (err) {
      if (generation !== this.generation) return
      this.error = errorMessage(err)
      this.loading = false
      return
    }

    // The open folders and the parents of the selected file. Parents come first, because a
    // folder exists only if its parent lists it.
    const wanted = [...new SvelteSet([...this.expanded, ...ancestors(this.selectedPath)])]
    const depths = [...new SvelteSet(wanted.map(depthOf))].sort((a, b) => a - b)
    for (const depth of depths) {
      const level = wanted.filter(
        (dir) => depthOf(dir) === depth && byPath.get(dir)?.kind === 'folder',
      )
      await Promise.all(
        level.map(async (dir) => {
          try {
            put(dir, await get(dir))
          } catch (err) {
            errors.set(dir, errorMessage(err))
          }
        }),
      )
      if (generation !== this.generation) return
    }

    this.lists = lists
    this.cut = cut
    this.errors = errors
    this.byPath = byPath
    this.entries = toTreeEntries(lists, errors, cut)
    this.loading = false
    this.keepSelection()
  }

  /** Loads one folder. `FileTree` calls this when the user opens a folder that is not loaded. */
  async loadFolder(dir: string): Promise<void> {
    const commit = this.commit
    if (commit === null) return
    const generation = this.generation
    try {
      const { entries, truncated } = await this.fetchList(
        commit,
        dir,
        this.byPath.get(dir)?.pathBytes,
      )
      if (generation !== this.generation) return
      this.lists.set(dir, entries)
      if (truncated) this.cut.add(dir)
      else this.cut.delete(dir)
      for (const entry of entries) this.byPath.set(entry.path, entry)
      this.errors.delete(dir)
    } catch (err) {
      if (generation !== this.generation) return
      this.errors.set(dir, errorMessage(err))
    }
    this.entries = toTreeEntries(this.lists, this.errors, this.cut)
  }

  /** Records that the user opened or closed a folder. */
  setExpanded(dir: string, expanded: boolean): void {
    if (expanded) this.expanded.add(dir)
    else this.expanded.delete(dir)
  }

  /** Selects a file of the shown commit, or clears the selection with `null`. */
  select(path: string | null): void {
    if (path !== null && path === this.selectedPath && (this.blob || this.blobLoading)) return
    this.vanished = null
    this.selectedPath = path
    this.selectedEntry = path === null ? null : (this.byPath.get(path) ?? null)
    void this.loadBlob()
  }

  /** Loads the selected file again, for example after an error. */
  retryBlob(): void {
    void this.loadBlob()
  }

  /** After a commit change: the selected file stays if the new commit has it. */
  private keepSelection(): void {
    const path = this.selectedPath
    if (path === null) return
    const entry = this.byPath.get(path)
    if (!entry || entry.kind === 'folder') {
      this.selectedPath = null
      this.selectedEntry = null
      this.blob = null
      this.blobError = null
      this.blobLoading = false
      this.blobGeneration++
      this.vanished = path
      return
    }
    this.selectedEntry = entry
    void this.loadBlob()
  }

  private async fetchList(
    commit: string,
    dir: string,
    dirBytes: number[] | undefined,
  ): Promise<TreeListing> {
    const key = `${commit}\0${dir}`
    const hit = this.listCache.get(key)
    if (hit) return hit
    // The cache keeps the whole listing, so a folder that was cut stays marked as cut.
    const listing = await treeList(this.repo, commit, dir, dirBytes)
    this.listCache.set(key, listing)
    return listing
  }

  private async loadBlob(): Promise<void> {
    const generation = ++this.blobGeneration
    const commit = this.commit
    const entry = this.selectedEntry
    this.blob = null
    this.blobError = null
    this.blobLoading = false
    // A submodule is a commit of another repository. It has no file to read.
    if (commit === null || !entry || entry.kind === 'folder' || entry.kind === 'submodule') return

    const key = `${commit}\0${entry.path}`
    const hit = this.blobCache.get(key)
    if (hit) {
      this.blob = hit
      return
    }
    this.blobLoading = true
    try {
      const blob = await fileAt(this.repo, commit, entry.path, entry.pathBytes)
      if (generation !== this.blobGeneration) return
      if (blob.size <= BLOB_CACHE_MAX_SIZE) this.blobCache.set(key, blob)
      this.blob = blob
    } catch (err) {
      if (generation === this.blobGeneration) this.blobError = errorMessage(err)
    } finally {
      if (generation === this.blobGeneration) this.blobLoading = false
    }
  }
}
