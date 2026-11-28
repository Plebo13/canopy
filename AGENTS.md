# AGENTS.md

Guidance for AI coding agents (and human contributors) working on **Canopy**.

## Project

Canopy is a fast, focused, open-source Git client for Windows, macOS and Linux.
Goals: speed, a polished UI, and a deliberately small feature set. Think "Fork",
not "kitchen sink". License: MIT.

## Tech stack

- **Core / backend:** Rust (stable toolchain)
- **App shell:** Tauri 2
- **Frontend:** Svelte + TypeScript (Vite), pnpm
- **Git access:**
  - Writes (commit, merge, rebase, push, pull, checkout, ...) go through the
    system `git` CLI, so hooks, config, SSH and credential helpers behave exactly
    as users expect.
  - Reads (log, status, diff, graph) may use `git2` or `gix` for speed.
  - Never reimplement write operations on top of libgit2 or gix without discussion.

## Layout (planned; adjust as the repo evolves)

```
src-tauri/        Rust backend, Tauri commands
  src/git/        Git layer (CLI wrapper + read-optimized access)
  src/commands/   Tauri command handlers (thin; no Git logic here)
src/              Frontend (Svelte components, stores, styles)
docs/             Design notes and decisions
```

## Commands

```sh
pnpm install              # install frontend dependencies
pnpm tauri dev            # run the app in development mode
pnpm tauri build          # production build / bundles

cargo fmt --all           # format Rust (run in src-tauri/)
cargo clippy --all-targets -- -D warnings
cargo test                # Rust tests

pnpm lint                 # frontend lint
pnpm check                # frontend type check
pnpm test                 # frontend tests
```

Run formatting, lint and tests for the part you changed before finishing a task.

## Conventions

- Keep the Git layer free of UI concerns and Tauri command handlers thin.
- Errors: use typed errors in the backend (`thiserror`); surface readable messages
  to the UI, and never swallow Git stderr.
- Never run Git commands through a shell string. Pass arguments as an array to
  avoid injection via branch names, paths or remote URLs.
- Long-running Git operations must be async and cancellable, and must not block
  the UI thread.
- Do not assume a repo is small: avoid loading full history into memory; page or
  stream results.
- Cross-platform: handle Windows paths and line endings, and don't assume a POSIX
  shell or specific `git` install location.
- Frontend: accessible by default (keyboard navigation, focus states, light and dark
  themes), no heavy UI dependencies without discussion.

## Scope: what Canopy does and doesn't do (for now)

In scope: repository list, open/clone, stage/unstage (file, hunk, line), commit and
amend, history with branch graph, branches, merge, simple rebase, fetch/pull/push,
diff viewer (inline and side by side).

Out of scope until discussed: interactive rebase UI, conflict resolver, submodules,
stash, hosting-provider integrations (PRs, issues), plugins.

## Testing

- Git-layer tests create throwaway repositories in temp directories; never touch
  the developer's real repositories.
- Add a test for every bug fix when practical.

## Commits and pull requests

- Small, focused changes; one concern per PR.
- Imperative commit subjects ("Add hunk staging"), under about 72 characters.
- Don't commit generated bundles, secrets, or local config.
- Don't add dependencies without a short justification in the PR description.

## Security

- Treat repository contents (file names, branch names, commit messages, config)
  as untrusted input.
- Never log credentials or tokens.