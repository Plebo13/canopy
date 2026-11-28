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

### Reads

No read library is added yet. Add `gix` or `git2` when the first read path
(status, log or graph) needs it, and measure first.

## Layout

```
src-tauri/
  src/git/        Git layer: CLI wrapper, typed errors (no Tauri imports)
  src/commands/   Tauri command handlers (thin)
  capabilities/   Tauri permission sets
src/
  lib/api/        Typed wrappers around `invoke`
  lib/components/ Svelte components
  lib/stores/     Shared state (runes)
  styles/         Global CSS and design tokens (light and dark)
docs/             Design notes and decisions
```
