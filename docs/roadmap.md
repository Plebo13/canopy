# Roadmap

This file lists the planned features and the known bugs. The order of the
sections is the planned order of work. Scope limits are in
[AGENTS.md](../AGENTS.md#scope-what-canopy-does-and-doesnt-do-for-now).

Status markers:

- [ ] Not started
- [x] Done

## Done

- [x] Project setup (Tauri 2, Svelte 5, Vite, pnpm)
- [x] Repository list: open a folder, scan a folder, tabs that stay open after a restart
- [x] Commit history with a details pane
- [x] CI on macOS, Windows and Linux (branch `add-ci`, not merged yet)
- [x] Diff viewer, inline and side by side (branch `diff-viewer`, not merged yet)

## Next

- [ ] Push `add-ci` and `diff-viewer`, open the pull requests, and fix CI failures.
      Windows is the most likely platform to fail.

## Features

### 1. Changes and commit

- [ ] Working-copy view with unstaged and staged files
- [ ] Stage and unstage whole files
- [ ] Discard changes, with a confirmation dialog
- [ ] Commit message editor (subject and body)
- [ ] Amend the last commit
- [ ] Show diffs for the working tree and the index in the diff viewer
- [ ] Show the output of hooks and Git errors clearly when a commit fails

### 2. Hunk and line staging

- [ ] Stage and unstage a single hunk
- [ ] Stage and unstage selected lines
- [ ] Build the patch from the diff parser and apply it with `git apply --cached`

### 3. Branches

- [ ] Sidebar with local branches, remote branches and tags
- [ ] Check out a branch
- [ ] Create, rename and delete a branch

### 4. Branch graph

- [ ] Graph lanes and merge lines next to the commit list
- [ ] Option to show all branches in the history, not only HEAD

### 5. Fetch, pull and push

- [ ] Run as long operations with progress and a cancel button
- [ ] Handle credentials: Git prompts are off now (`GIT_TERMINAL_PROMPT=0`),
      so this needs a design for credential helpers and SSH
- [ ] Show ahead and behind counts for the current branch

### 6. Merge and simple rebase

- [ ] Merge a branch into the current branch
- [ ] Rebase the current branch onto another branch
- [ ] On a conflict, show the state and offer abort or continue
      (a conflict resolver is out of scope)

### 7. Clone

- [ ] Clone a repository from a URL, with progress and cancel
- [ ] Add the clone to the repository list

## Polish

- [ ] Resizable panes and columns
- [ ] Custom app menu, so that Cmd+W / Ctrl+W closes the tab and not the window
- [ ] Diff option: ignore whitespace
- [ ] Diff: highlight the changed words in a line
- [ ] Release builds: signed bundles for each platform, built by a GitHub workflow

## Bug fixes

- [ ] Cmd+W / Ctrl+W closes the whole window instead of the active tab.
- [ ] History: `select()` with an index out of range does not cancel the
      pending details timer, and it does not clear `detailsError`. An old error
      can stay on screen. (`src/lib/stores/history.svelte.ts`)
- [ ] History: `checkForChanges()` only compares HEAD. New or moved branches and
      tags do not show until the next reload.
- [ ] History: an error from `checkForChanges()` stays visible after the next
      successful check.
- [ ] History: the details cache on `main` removes the oldest entry, not the
      least recently used one. The `diff-viewer` branch fixes this with `LruCache`.
- [ ] Check the app on Windows and Linux by hand. Only macOS was tested, and
      only with automatic tests and builds.
