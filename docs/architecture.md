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

### Reads

No read library is added yet. Add `gix` or `git2` when the first read path
(status, log or graph) needs it, and measure first.

## Layout

```
src-tauri/
  src/git/        Git layer: CLI wrapper, repo info, folder scan (no Tauri imports)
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
