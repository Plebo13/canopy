# Architecture

This note records the initial structure and the decisions behind it.
Update it when a decision changes.

## Overview

```
Svelte UI (src/)  ──invoke──▶  Tauri commands (src-tauri/src/commands/)
                                      │
                                      ▼
                              Git layer (src-tauri/src/git/)
                                      │
                         ┌────────────┴────────────┐
                         ▼                         ▼
                 system `git` CLI          git2 / gix (later)
                 (all writes)              (fast reads)
```

## Decisions

### Frontend: plain Svelte 5 + Vite, no SvelteKit

Canopy is one window with panes, not a set of pages. SvelteKit would add
routing and SSR that a desktop app does not use. Shared state lives in
`.svelte.ts` modules that use runes (`src/lib/stores/`).

### Writes go through the `git` CLI

Hooks, config, SSH, GPG signing and credential helpers then work exactly as
in the terminal. `GitCli` (`src-tauri/src/git/cli.rs`) is the only place that
starts `git`:

- Arguments are passed as an array, never as a shell string.
- `GIT_TERMINAL_PROMPT=0` stops Git from waiting on a prompt the UI cannot
  answer. Credential handling will need its own design.
- Calls are async (`tokio::process`). The child process is killed when the
  future is dropped, so callers can cancel any operation.
- A failure returns `GitError::Failed` with Git's stderr verbatim.

### Thin command handlers

Handlers in `commands/` only convert between Tauri and the Git layer.
`CommandError` turns any backend error into `{ message }` for the UI.

### Repository list and tabs

Canopy works like Fork: it lists repositories that already exist on disk.

- The list and the open tabs are saved in `repositories.json` in the app
  data folder (`RepoList`, `src-tauri/src/repos/store.rs`). Writes go to a
  temporary file first, then replace the old file. An unreadable file is
  moved to `repositories.json.bak` and is not overwritten.
- Paths are stored in normalized form (`paths::normalize_path`). When you add
  a subfolder, Canopy stores the top-level folder of its working tree.
- Removing a repository only removes it from the list. Canopy never deletes
  folders.
- A folder that no longer exists stays in the list and is shown as missing.
- **Scan Folder** looks up to 4 levels deep. It does not enter repositories,
  hidden folders, `node_modules` or `target`, and it does not follow symbolic
  links. It runs on a blocking thread and can be cancelled (`cancel_scan`).
- The branch of each repository is read with `git symbolic-ref`, with at most
  8 `git` processes at the same time. The list reloads when the window gets
  focus.

### Commit history

- `GitCli::log` starts one `git log` process per history view and reads its
  output page by page (`LogStream`, `src-tauri/src/git/log.rs`). Git stops
  when the pipe is full, so only the pages that were asked for are produced.
  Large histories are never loaded into memory at once.
- The frontend opens a stream with `log_open`, reads pages with `log_next`
  and closes it with `log_close`. At most 32 streams stay open; opening one
  more closes the oldest. Dropping a stream kills its Git process.
- The log uses `--date-order`, so a commit always comes before its parents.
  The branch graph needs this order.
- `--decorate=full` gives full ref names, so branches, remote branches and
  tags are told apart without guessing. The result does not depend on the
  user's `log.decorate` setting.
- Values from the UI that go to Git as revisions (commit hashes) must be
  hexadecimal. This stops them from being read as options.
- Commit details show the changes against the first parent. Merges are shown
  like that too. At most 5000 files are listed.
- The list renders only the visible rows (`CommitList.svelte`). It loads the
  next page when fewer than 100 loaded rows are left below the viewport.
- A history reloads when its tab is shown or the window gets focus, but only
  if `HEAD` moved.

### Diff viewer

- `GitCli::commit_file_diff` runs `git diff-tree -p -M` for one file and
  parses the unified diff with `PatchParser` (`src-tauri/src/git/diff.rs`).
  The parser does not depend on where the patch comes from, so working-tree
  and index diffs can use it later.
- The parser counts the lines that each hunk header announces. A removed
  line such as `--- x` is therefore never read as a file header.
- At most 20,000 lines are read per file. Git is stopped at the limit.
- For a rename, both paths go to Git, so it shows only the changed lines.
- All Git calls set `GIT_LITERAL_PATHSPECS=1`. A file named `*.txt` or
  `:(exclude)x` means that exact file, never a pattern.
- The frontend shows the diff inline or side by side
  (`toSplitRows` in `src/lib/diff.ts`). The choice is kept in local storage.
  The selected file stays selected when another commit is selected, and the
  last 30 diffs are cached per tab.

### Reads

Reads use the `git` CLI for now. On a repository with 54,000 commits and a
commit-graph file, the first page of `git log --date-order` takes about
0.1 s. Add `gix` or `git2` only when a measured read path is too slow.

## Layout

```
src-tauri/
  src/git/        Git layer: CLI wrapper, repo info, folder scan, log (no Tauri imports)
  src/repos/      Repository list and open tabs, saved as JSON (no Tauri imports)
  src/commands/   Tauri command handlers (thin)
  src/state.rs    State shared by the commands
  capabilities/   Tauri permission sets
src/
  lib/api/        Typed wrappers around `invoke`
  lib/components/ Svelte components
  lib/stores/     Shared state (runes)
  lib/*.ts        Pure helpers (tabs, path display), with unit tests
  styles/         Global CSS and design tokens (light and dark)
docs/             Design notes and decisions
```
