# Roadmap

This file lists the planned features, their acceptance criteria and the known
bugs. The order of the phases is the planned order of work. Scope limits are in
[AGENTS.md](../AGENTS.md#scope-what-canopy-does-and-doesnt-do-for-now).

Status markers:

- [ ] Not started
- [~] Partly done
- [x] Done

## Rules for every phase

- A feature is done when its acceptance criteria are met and CI passes on
  macOS, Windows and Linux.
- Integration tests run the real `git` against temporary repositories. They use
  an isolated config (`HOME`, `XDG_CONFIG_HOME` and `GIT_CONFIG_GLOBAL` point
  into the temporary folder, `GIT_CONFIG_NOSYSTEM=1`). They never read or
  change the developer's repositories or config.
- Each phase ends with `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`,
  `pnpm lint`, `pnpm check` and `pnpm test`.
- Each phase ends with a summary: what is done, what could not be tested on
  which OS, and a manual checklist for Windows and Linux.

## Done

- [x] Project setup (Tauri 2, Svelte 5, Vite, pnpm)
- [x] Repository list: open a folder, scan a folder, tabs that stay open after a restart
- [x] Commit history, streamed page by page, with a details pane
- [x] Diff viewer for files in a commit, inline and side by side
- [x] CI on macOS, Windows and Linux (fmt, clippy, Rust tests, lint, type check, frontend tests)

## Gap check (November 2026)

| Feature                                      | State   | Notes                                                                                |
| -------------------------------------------- | ------- | ------------------------------------------------------------------------------------ |
| `git` CLI wrapper (args as array, cancel)    | Done    | `GitCli` in `src-tauri/src/git/cli.rs`                                               |
| Command layer with mutation journal          | Missing | No mutation exists yet                                                               |
| Command log pane                             | Missing |                                                                                      |
| Effective-config view                        | Missing |                                                                                      |
| Git version check                            | Partial | `git_version` shows the version in the status bar. No minimum, no clear error.       |
| Status parsing (porcelain v2, `-z`)          | Missing |                                                                                      |
| Test fixture generator                       | Partial | `test_support.rs` makes a repo with one commit. No `includeIf`, no `core.hooksPath`. |
| Diff parser for working tree and index       | Partial | `PatchParser` works on any patch. Only commit diffs call it now.                     |
| Status view, staging, discard, commit, amend | Missing |                                                                                      |
| Branch sidebar, checkout, branch actions     | Missing | The history shows branch and tag labels only.                                        |
| Remotes, ahead/behind                        | Missing |                                                                                      |
| Fetch, pull, push, clone, init               | Missing | `GIT_TERMINAL_PROMPT=0` is set. Credential design is in `architecture.md`.           |
| Stash, cherry-pick, revert, reset            | Missing |                                                                                      |
| Merge                                        | Missing | Needed to start a merge conflict from the app                                        |
| Worktrees                                    | Missing |                                                                                      |
| Blame, file history                          | Missing |                                                                                      |
| Conflict editor                              | Missing |                                                                                      |
| Theme toggle (light, dark, system)           | Partial | The theme follows the system (`prefers-color-scheme`). No toggle.                    |
| Keyboard navigation                          | Partial | Tab bar, repository list and commit list. Cmd/Ctrl+O and Cmd/Ctrl+T.                 |
| Release packaging                            | Missing | `bundle.targets` is `all`, but no release workflow, no Flatpak.                      |

## Phase 0: Gap check and plan

- [x] Gap check (table above)
- [x] Principles and new scope in `AGENTS.md`
- [x] Credential design in [architecture.md](architecture.md#credentials-for-fetch-pull-push-and-clone)

## Phase 1: Foundation

### 1.1 Command observer and command log

- [x] `GitCli` reports every process to an observer: start time, repository,
      arguments, duration, exit code, stderr (first 64 KiB).
- [x] Arguments are masked before they leave the Git layer:
      `https://user:secret@host` becomes `https://user:***@host`.
- [x] The backend sends each entry as a Tauri event. The frontend keeps the
      last 1000 entries in memory. Nothing is written to disk.
- [x] Command log pane: toggle with Cmd/Ctrl+Shift+L, filter "changes only",
      copy one entry as a command line.

Acceptance: a test runs a failing command and checks that the observer gets
the arguments, exit code and stderr. A test checks the URL masking.

### 1.2 Command layer and mutation journal

- [x] Module `src-tauri/src/git/ops/`. Every mutation is a function there. It
      takes a cancel token and returns a typed result.
- [x] Before the mutation, the layer records `HEAD` (symbolic name and object
      ID) and all refs under `refs/heads`, `refs/remotes`, `refs/tags` and
      `refs/stash` (one `git for-each-ref` call). After the mutation it records
      the same again.
- [x] One journal entry per mutation: ID, time, repository, operation name,
      arguments, refs before, refs after, result (ok, failed, cancelled).
- [x] The journal is a JSON Lines file per repository in the app data folder,
      not in the repository. It keeps the last 1000 entries.
- [x] Mutations on the same repository run one after the other (one lock per
      repository). Reads do not wait for the lock.

Acceptance: tests check that a mutation writes one entry with correct
before/after refs, that a failed mutation is recorded as failed, and that a
cancelled mutation is recorded as cancelled.

### 1.3 Git version check

- [x] Parse `git version X.Y.Z` (also `X.Y.Z.windows.N` and `(Apple Git-N)`).
- [x] Minimum version 2.34 (see the decisions). An older Git shows a
      blocking message with the found version, the found path and the minimum.
- [x] Git not found shows a message with install links per OS.

Acceptance: unit tests for the version parser with real version strings from
all three OSes.

### 1.4 Effective-config view

- [x] Read with `git config --show-origin --show-scope -z --get-all <key>` for
      an allow list of keys: `user.name`, `user.email`, `user.signingkey`,
      `commit.gpgsign`, `tag.gpgsign`, `gpg.format`, `gpg.program`,
      `gpg.ssh.program`, `core.sshCommand`, `core.hooksPath`, `credential.helper`,
      `credential.*.helper`, `pull.rebase`, `push.default`, `init.defaultBranch`.
- [x] Show the environment values that override config: `GIT_SSH_COMMAND`,
      `GIT_SSH`, `GIT_AUTHOR_*`, `GIT_COMMITTER_*`, `SSH_AUTH_SOCK` (set or not).
- [x] Show each value with its scope and source file, including files pulled in
      by `includeIf`. Multi-value keys show all values in order.
- [x] Show the hooks that exist and are executable in the effective hooks folder.
- [x] Only allow-listed keys are read. Other config values can contain tokens
      (for example `http.extraHeader`).

Acceptance: integration test with a fixture that uses `includeIf` and
`core.hooksPath`. The test checks the value and the source file of
`user.email`, and the listed hooks.

### 1.5 Status parsing

- [x] Run `git status --porcelain=v2 -z --branch --untracked-files=all`.
      Parse headers (`branch.oid`, `branch.head`,
      `branch.upstream`, `branch.ab`) and entries `1`, `2`, `u` and `?`.
- [x] Paths with spaces, newlines, non-UTF-8 bytes and Windows separators
      survive a round trip.
- [x] At most 50,000 entries. The result says when it was cut.

Acceptance: parser unit tests with captured output, and integration tests for
modified, added, deleted, renamed, unmerged, untracked and detached-HEAD states.

### 1.6 Test fixture generator

- [x] `test_support::Fixture` builds an isolated environment (see "Rules for
      every phase") and a repository in it.
- [x] Builder options: commits with files, branches, a remote (bare repository
      in the temp folder), `includeIf "gitdir:..."` with a different identity,
      custom `core.hooksPath` with hooks that pass or fail, conflicts.
- [x] Hooks are `#!/bin/sh` scripts, so they run on Windows with Git for Windows.
- [x] Paths are canonical before they go into `includeIf`. On macOS the temp
      folder is behind the `/var` to `/private/var` link.

Acceptance: the fixture tests pass on all three OSes in CI.

## Phase 2: Working tree

- [x] Status view with unstaged, staged, untracked and conflicted files.
      It refreshes on window focus and after each mutation.
- [x] Stage and unstage a file (`git add`, `git restore --staged`), also for
      several selected files.
- [x] Working-tree and index diffs (`git diff`, `git diff --cached`) through
      `PatchParser`.
- [x] Stage and unstage a hunk or selected lines with `git apply --cached`
      (and `--reverse` for unstage). The backend reads the diff again as raw
      bytes and checks the selection against it, so CRLF files and changed
      files are safe.
- [x] Discard a file, a hunk or lines, with confirmation. Untracked files are
      deleted only after the user checks a box that names them.
- [x] Commit editor: subject and body, subject length hint at 50 and 72.
- [x] Amend: loads the last message. Warns when the commit is already on a
      remote branch.
- [x] A commit that a hook or signing rejects shows the full hook output and
      stderr, and keeps the message. A slow commit can be cancelled.

Acceptance: integration tests for line staging (added, removed and mixed lines,
no newline at end of file, CRLF files), a failing `pre-commit` hook in a custom
`core.hooksPath`, `commit-msg` hook that changes the message, amend.

Limits (later work):

- The staging diff is inline only. Side by side stays in the history view.
- The file lists show at most 2000 files each. "Stage all" and "Unstage all"
  include the rest.
- Lines of a staged rename cannot be unstaged one by one. Unstage the file.
- Discarding lines of a file with `core.autocrlf` and CRLF in the working
  tree can fail, because `git apply` does not convert line endings. Whole
  files work.
- Cancel stops Git, but on Windows a hook's child processes keep running.
  Fixed in phase 4: cancel stops the whole process tree.

## Phase 3: Branches and remotes

- [x] Sidebar: local branches, remote branches grouped by remote, tags.
      Filter field. Current branch marked.
- [x] Ahead/behind counts against the upstream for each local branch, read in
      one `git for-each-ref` call (`%(upstream:track)`).
- [x] Check out a local branch, a remote branch (creates a tracking branch) and
      a tag or commit (detached, with a notice).
- [x] Create, rename and delete a branch. Delete of an unmerged branch needs a
      second confirmation (`-D`).
- [x] Remotes list with fetch and push URLs (masked).
- [x] History refreshes when any ref changes, not only `HEAD` (bug fix below).

Acceptance: integration tests for each action, including names with `/`, `#`,
non-ASCII characters and names that start with `-`.

Limits (later work):

- Remote branches cannot be deleted yet. This needs `git push --delete`
  (phase 4).
- Tags can be checked out, but not created or deleted. Remotes can be
  listed, but not added, edited or removed.
- Ahead/behind counts are as new as the last fetch.
- The sidebar has a fixed width.
- Ref names that are not valid UTF-8 show replacement characters. Canopy
  cannot act on them.

## Phase 4: Remote and history operations

- [x] Fetch (one remote or all, `--prune` only if the user config says so),
      pull (respects `pull.rebase` and `pull.ff`), push, push with
      `--force-with-lease=<ref>:<expected>` and `--force-if-includes`.
- [x] Clone (URL and target folder) and init. The new repository is added to
      the list.
- [x] Progress from `--progress` stderr, a cancel button, and the credential
      flow from `architecture.md`.
- [x] Merge a branch into the current branch (fast-forward or merge commit).
      A conflict leads to the conflict editor (phase 5).
- [x] Stash push (with message, optional untracked), apply, pop, drop. Drop
      needs confirmation.
- [x] Cherry-pick and revert of one commit.
- [x] Reset soft, mixed and hard. Hard needs confirmation that lists the
      changed files that will be lost.
- [x] Worktrees: list, create (new or existing branch), open in a tab, remove
      (with confirmation), prune.

Acceptance: integration tests against a local bare remote, including a
rejected push, force-with-lease that must fail after someone else pushed,
cancel during clone, a stash with untracked files, cherry-pick conflict,
worktree create and remove. A credential test uses a local HTTP server or
`file://` remote with a test credential helper. No test reaches the internet.

Limits (later work):

- Conflicts are resolved in the Changes view: edit the file, stage it,
  commit. The 3-way conflict editor follows in phase 5.
- A rebase that stops (for example from `pull.rebase=true`) has no banner
  and no Abort in Canopy. Use `git rebase --continue` or `--abort` in a
  terminal.
- **Fetch** fetches all remotes. The menu fetches one remote.
- Remote branches cannot be deleted from the sidebar yet.
- Clone has no options (depth, branch, submodules).
- The process tree test runs only on macOS and Linux. On Windows,
  `taskkill` stops the tree, but no test checks it yet.
- The askpass bridge in the Flatpak is not done. Phase 6 adds it.

## Phase 5: Blame, file history and conflicts

- [x] File history (`git log --follow -- <path>`), streamed like the commit history.
- [x] Blame (`git blame --porcelain`), with a jump to the commit. Not paged:
      Git prints porcelain output only after the whole blame (see
      `architecture.md`); Canopy reads at most 100,000 lines.
- [x] Conflict editor: list of conflicted files, 3-way view (base, ours,
      theirs) from the index stages, per conflict choose ours, theirs or both,
      manual edit, mark resolved (`git add`).
- [x] Continue and abort for merge, cherry-pick and revert. The editor does not
      depend on the operation, so rebase can use it later.
- [x] Binary and delete/modify conflicts: choose a side, no text merge.

Acceptance: integration tests with conflicts from merge, cherry-pick and
revert, including a delete/modify conflict and a file with CRLF line endings.

Limits (later work):

- The conflict editor uses Git's default marker size (7). A file with a
  `conflict-marker-size` attribute can be resolved by hand or with a side.
- Blame cannot go to the parent of a commit ("blame before this change").
- File history shows the history of `HEAD`, not of other branches.
- The editor shows the whole file; very long files make the result view
  slow. Files over 5 MB offer only a side.

## Phase 6: Polish, bugs and release

- [ ] Fix all bugs in the bug list below.
  - [x] macOS app menu: **File > Close Tab** (`Cmd+W`) sends `menu:close-tab`
        to the main window. **Close Window** moves to `Cmd+Shift+W`.
- [ ] Theme toggle: light, dark, system. Saved in local storage.
- [ ] Keyboard shortcuts for all primary actions, listed in a help overlay.
      Every action can be reached with the keyboard only.
- [ ] Release workflow on version tags: Windows (MSI and NSIS), macOS (DMG,
      Intel and Apple Silicon), Linux (deb, rpm, AppImage), Flatpak manifest.
      Bundles are unsigned (see the decisions).

Acceptance: the release workflow builds all bundles in a dry run on a branch.

## Later (not in this round)

- [ ] Branch graph lanes and an option to show all branches in the history
- [ ] Simple rebase onto another branch (uses the conflict editor)
- [ ] Operation-log undo (uses the journal from phase 1)
- [ ] Resizable panes and columns
- [ ] Diff: ignore whitespace, highlight changed words

## Known bugs

- [ ] Cmd+W / Ctrl+W closes the whole window instead of the active tab.
      The macOS app menu sends `menu:close-tab`. The frontend must close the
      active tab on this event and on Ctrl+W (Windows and Linux).
- [x] History: `select()` with an index out of range did not cancel the
      pending details timer, and it did not clear `detailsError`. An old error
      could stay on screen. Fixed in `src/lib/stores/history.svelte.ts`.
- [x] History: `checkForChanges()` only compares HEAD. New or moved branches and
      tags do not show until the next reload. Fixed with `ref_fingerprint`.
- [x] History: an error from `checkForChanges()` stays visible after the next
      successful check.
- [x] History: the details cache removed the oldest entry, not the least
      recently used one. Fixed with `LruCache`.
- [ ] Check the app on Windows and Linux by hand. Only automatic tests and
      builds ran on these OSes.

## Decisions

1. **Minimum Git version: 2.34.** The
   features Canopy uses need at least 2.30 (`--force-if-includes`). 2.34 makes
   `ort` the default merge strategy, so conflicts look the same on every
   supported system, and the conflict tests check one behavior only.
   Ubuntu 22.04 ships 2.34. Debian 11 (2.30) is out of long-term support.
2. **Merge** is part of phase 4. Rebase comes later.
3. **Release bundles are unsigned** for now. There is no Apple Developer
   account and no Windows code-signing certificate. The README tells users how
   to open an unsigned app on macOS and Windows.
4. **Flatpak runs the host's Git** with `flatpak-spawn --host`, so the user's
   setup works fully. The app has no sandbox. See
   [architecture.md](architecture.md#flatpak). Publishing to Flathub is a
   separate decision.
