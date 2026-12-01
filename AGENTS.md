# AGENTS.md

Guidance for AI coding agents (and human contributors) working on **Canopy**.

## Project

Canopy is a fast, focused, open-source Git client for Windows, macOS and Linux.
Goals: speed, a polished UI, and a deliberately small feature set. Think "Fork",
not "kitchen sink". License: MIT.

Canopy is open source and open to contributions from others. Keep this in mind
when writing code: make it easy for new contributors to read, understand and
change.

## Principles

These rules apply to every change. Discuss an exception before you write code.

- **Private by default.** No account, no telemetry, no update checks, no
  network calls except Git talking to the user's own remotes.
- **Respect the user's Git setup.** `ssh_config`, `core.sshCommand`,
  `includeIf`, `core.hooksPath`, hooks, credential helpers and commit signing
  must work as in the terminal. Never reimplement what `git` does, and never
  override a user setting to make Canopy's work easier.
- **One command layer for mutations.** Every action that changes a repository
  goes through the command layer (`src-tauri/src/git/ops/`). It records the
  ref state before the change in a journal, so an operation-log undo can be
  added later. Do not call `GitCli::run` for a mutation from anywhere else.
- **Every Git command is visible.** Each `git` process that Canopy starts,
  read or write, appears in the command log pane with its arguments, exit
  code and stderr. Secrets in arguments (for example a password in a URL) are
  masked.
- **Confirm destructive operations.** `reset --hard`, force push (also
  `--force-with-lease`), branch delete, discard, stash drop and worktree
  remove ask for confirmation first. The dialog names what will be lost.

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

## README

`README.md` at the repo root is the entry point for new users and developers.
Keep it current: when a change affects anything the README describes (features,
setup, commands, layout, requirements), update the README in the same change.
Create it if it does not exist.

It should cover, in this order:

1. What Canopy is and its goals (one short paragraph).
2. Status and supported platforms.
3. Installation for users.
4. Development setup: prerequisites (Rust, Node, pnpm, Tauri system dependencies)
   and the commands to install, run, build and test.
5. Repository layout (short overview, link to `docs/` for details).
6. How to contribute (link to `AGENTS.md` for conventions).
7. License.

Write it in Simplified Technical English (ASD-STE100 style):

- Use short sentences (at most about 20 words for instructions, 25 for descriptions).
- Use the active voice and the imperative for instructions ("Run `pnpm install`.").
- Write one instruction per sentence. Use numbered lists for steps in sequence.
- Use simple, common words. Use one word for one meaning, and use it consistently.
- Do not use idioms, slang or ambiguous phrasing.
- Keep paragraphs short. Prefer lists and tables to long prose.
- Show commands in code blocks that users can copy without changes.

## Scope: what Canopy does and doesn't do (for now)

In scope: repository list, open/clone/init, stage/unstage (file, hunk, line),
discard, commit and amend, history with branch graph lanes, branches and tags,
remotes, merge, simple rebase, fetch/pull/push, diff viewer (inline and side by
side), stash (push, apply, pop, drop), cherry-pick, revert, reset, worktrees,
blame, file history, conflict resolver (3-way view for merge, cherry-pick,
revert and rebase), command log, effective-config view.

Added to scope by the board (November 2026), planned after the release work in
`docs/roadmap.md`: interactive rebase UI, submodules, Git LFS, git-flow, image
diffs.

Added to scope by the board (December 2026) for 0.1.0, in section 6b of
`docs/roadmap.md`: an interactive merge editor, the external merge tool
(`git mergetool`), syntax highlighting, the file tree at a commit, and "Open
in" (file manager, terminal, editor, default program). "Open in" starts only
programs that the user or the OS chose, never through a shell, and each start
shows in the command log.

Out of scope until discussed: hosting-provider integrations (PRs, issues,
notifications), plugins.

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
