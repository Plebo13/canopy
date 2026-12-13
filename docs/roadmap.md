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

## Gap check against Fork (November 2026)

Phases 1 to 5 give the daily workflow of [Fork](https://git-fork.com): clone,
line staging, commit and amend, branches, merge, fetch, pull and push, stash,
cherry-pick, revert, reset, blame, file history and the 3-way conflict editor.
Canopy also has worktrees, the command log, the effective-config view and
Linux support. Fork does not have these.

| Fork feature                                     | State                                     | Planned in |
| ------------------------------------------------ | ----------------------------------------- | ---------- |
| Tags: create, delete, push                       | Missing. Tags are listed and checked out. | Phase 7    |
| Remotes: add, edit, remove; delete remote branch | Missing. Remotes are listed.              | Phase 7    |
| Continue or abort a stopped rebase               | Missing                                   | Phase 7    |
| Commit search                                    | Missing                                   | Phase 7    |
| Recent commit messages                           | Missing                                   | Phase 7    |
| Diff: ignore whitespace                          | Missing                                   | Phase 7    |
| Branch graph lanes, all branches in history      | Done                                      | Phase 6b   |
| Simple rebase onto another branch                | Missing                                   | Phase 7    |
| Interactive rebase                               | Missing                                   | Phase 8    |
| Submodules                                       | Missing                                   | Phase 8    |
| Git LFS                                          | Missing. LFS filters run through `git`.   | Phase 8    |
| Git-flow                                         | Missing                                   | Phase 8    |
| Image diffs                                      | Missing                                   | Phase 8    |
| Stashes in the commit list                       | Missing                                   | Later      |
| Browse the file tree at a commit                 | Done                                      | Phase 6b   |
| Restore lost commits (reflog)                    | Missing                                   | Later      |
| Diff: highlight changed words                    | Missing                                   | Later      |
| GitHub notifications                             | Refused (decision 7)                      | Never      |

## Phase 0: Gap check and plan

- [x] Gap check against Fork (table above)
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
- The askpass bridge in the Flatpak was not done. Phase 6 added it.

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
- [x] Theme toggle: light, dark, system. Saved in local storage. The buttons are
      in the status bar. The default is system, and it follows the OS theme.
- [x] Keyboard shortcuts for all primary actions, listed in a help overlay
      (`?` or Cmd/Ctrl+/). One registry (`src/lib/shortcuts.ts`) feeds the key
      handling and the overlay. Every dialog and menu works with the keyboard,
      and the focus returns to where it was when it closes.
- [x] Flatpak: Git runs on the host with `flatpak-spawn --host`, with every
      variable passed with `--env=` or `--unset-env=`, and with askpass
      through a script in `$XDG_RUNTIME_DIR/app/<app-id>/` (see
      [architecture.md](architecture.md#flatpak)). Not tested in a real
      Flatpak yet (see the bug list).
- [x] Release workflow on version tags: Windows (MSI and NSIS), macOS (DMG,
      Intel and Apple Silicon), Linux (deb, rpm, AppImage). A tag `v*` creates
      a draft release, marked as a pre-release below 1.0.0 or with a tag
      suffix (decision 8). A manual run or a pull request is a dry run with
      workflow artifacts. Bundles are unsigned (see the decisions).
      macOS has one DMG per architecture, not a universal DMG.
- [ ] Flatpak manifest and bundle: `flatpak/` has the manifest, the desktop
      file, the metainfo file and a checklist for the board. The release
      workflow and its dry run build `Canopy-x86_64.flatpak`. Not on Flathub
      (see the decisions). The board still has to run the checklist on a
      Linux desktop.

Acceptance: the release workflow builds all bundles in a dry run on a branch.

### 6b: UI for 0.1.0

The board holds 0.1.0 until this section is done (decision 9). The goal is a
UI with the function of [Fork](https://git-fork.com), not a copy of it.

- [x] Design foundation: an icon set (SVG files from Lucide, no runtime
      dependency), tokens for toolbars, rows, selection, status badges and
      8 lane colours, and a `Splitter` for panes that can be resized with
      the pointer and the arrow keys. The sizes are saved.
- [x] Toolbar with icons and labels (Fetch, Pull, Push, Stash, Branch, More).
      Pull shows the commits behind and Push the commits ahead as a badge.
      The repo name and the current branch show in the center. The branch
      opens a menu to check out another local branch. The toolbar has a slot
      for the "Open in" menu (see the "Open in" item below).
      "Local Changes" and "All Commits" in the sidebar replace the
      History/Changes switch. The sidebar, the commit list and the file tree
      of the commit details can be resized.
- [x] Sidebar: branches in folders by `/`, icons per row kind, ahead and
      behind counts as `1↓ 2↑`.
- [x] One file tree for the Changes view and the commit details: folders,
      status badges, tree/list toggle, keyboard navigation, multi-select.
      The Changes view and the Changes tab of the commit details use it.
- [x] Commit details with the tabs Commit, Changes and File Tree. The header
      shows a local avatar (initials, no network), the author, the short hash,
      the date and the subject. The Commit tab shows the metadata and the
      message. The Changes tab shows the file tree and the diff. The diff header
      has icon buttons for inline, side by side, history and blame. The File Tree
      tab shows the folders of the commit, loaded one level at a time.
- [x] Changes view: Unstaged and Staged as trees, the diff on the right, the
      commit box below the diff.
- [x] Branch graph lanes (moved from phase 7): one lane per line of descent,
      with merge and fork edges. An option shows all branches, not only
      `HEAD`. The graph is computed page by page; Canopy never loads the full
      history. The list gets the columns Subject, Author, Hash and Date.
- [x] Merge banner: "Merging branch 'X' into 'Y'. Fix N conflicts and then
      continue." with Abort and Continue. Same for cherry-pick and revert.
- [x] Conflict overview: for the selected file, one card per side with the
      branch, the change kind and the last commit. Take a whole side, open
      the merge editor, or open the external merge tool.
- [x] Interactive merge editor (decision 10): a modal with ours on the left,
      theirs on the right and the editable result below. Take left, right or
      both per conflict, previous and next conflict, line numbers, base as an
      option. It replaces the inline conflict editor of phase 5.
- [x] External merge tool (decision 11): `git mergetool --no-prompt -- <path>`
      through the command layer, with the user's `merge.tool` setup.
- [x] Syntax highlighting (decision 13) in diffs, file views and the merge
      editor, for a fixed set of languages. A setting turns it off.
- [x] File tree at a commit (moved from "Later", decision 13): browse the
      folders of a commit, open a file, then History or Blame.
- [x] Open in (decision 13): open the repo or a file in the file manager, a
      terminal, the user's editor or the default program. No shell. Each
      program start shows in the command log. The toolbar has an "Open in"
      menu. Files (Changes view, commit details) and worktrees have context
      menu entries. The terminal command and the editor command are in the
      settings dialog; without an editor command, the editor entries are
      hidden.

Acceptance: every item has unit or integration tests (see each issue). QA
does an end-to-end check by hand with a merge conflict in 3 files (diff3
style, CRLF, delete/modify), in light and dark, with the keyboard only.

## Phase 7: Fork parity

Starts after phase 6 (decision 5). These features close the gaps to Fork that
are in scope today.

- [ ] Tags: create a lightweight or annotated tag on any commit, delete a
      tag (with confirmation), push one tag or all tags, delete a remote tag
      (with confirmation).
- [ ] Remotes: add, rename, change the URL, remove (with confirmation).
      Delete a remote branch with `git push <remote> --delete` (with
      confirmation).
- [ ] Rebase in progress: when a rebase stops (for example a pull with
      `pull.rebase=true`), a banner shows Continue, Skip and Abort. Conflicts
      open the conflict editor.
- [ ] History search: filter by message, author and commit hash. The text is
      a fixed string, not a pattern (`--fixed-strings`). Results stream like
      the normal history.
- [ ] Commit editor: pick one of the last 20 commit messages of the
      repository.
- [ ] Diff: an option to ignore whitespace changes (`-w`) in all diff views.
      Hunk and line staging is off while the option is on.
- [ ] Rebase onto another branch: rebase the current branch onto a branch
      chosen in the sidebar. A warning shows when the commits are on a remote
      branch. Stops use the rebase banner and the conflict editor.

Acceptance: integration tests for each Git action, including tag and remote
names that start with `-`, a rejected remote-branch delete, and a rebase that
stops on a conflict and is continued, skipped and aborted. Branch graph lanes
moved to 6b (decision 12).

## Phase 8: Fork features added by the board

Starts after phase 7 (decisions 5 and 6). Each feature needs a short design in
`architecture.md` before code. The board reviews the design first.

- [ ] Interactive rebase: reorder, reword, squash, fixup, edit and drop the
      commits of the current branch. It uses the rebase banner from phase 7 and
      the conflict editor. A warning shows when the commits are on a remote
      branch. Open design point: how Canopy gives Git the todo list
      (`GIT_SEQUENCE_EDITOR` for this command only) without a change to the
      user's `sequence.editor` or hooks.
- [ ] Submodules: list submodules with their state, init and update (also
      recursive), open a submodule in a tab, show a changed submodule in the
      Changes view as a commit change. Clone can recurse into submodules.
- [ ] Git LFS: use the user's `git lfs`; show a message when it is not
      installed. Mark LFS files in the file lists and diffs. Track and untrack
      a pattern. Fetch and pull LFS objects with progress and cancel.
- [ ] Git-flow: start and finish feature, release and hotfix branches with
      the names from the `gitflow.*` config. Open design point: run the
      `git flow` extension when it is installed, or run plain Git commands
      through the command layer.
- [ ] Image diffs: show the old and new image side by side with their size
      for PNG, JPEG, GIF, WebP, BMP and ICO. SVG shows as an image only, never
      as inline markup. Images over 20 MB show only the size.

Acceptance: integration tests for each Git action with the test fixture.
No test reaches the internet: LFS tests use a local remote.

## Later (not in this round)

- [ ] Operation-log undo (uses the journal from phase 1) and a reflog view
- [ ] Resizable columns (resizable panes moved to 6b)
- [ ] Diff: highlight changed words
- [ ] Stashes in the commit list

## Known bugs

- [x] Cmd+W / Ctrl+W closes the whole window instead of the active tab.
      The app menu sends `menu:close-tab` on macOS. The frontend handles
      Ctrl+W on Windows and Linux.
- [x] History: `select()` with an index out of range did not cancel the
      pending details timer, and it did not clear `detailsError`. An old error
      could stay on screen. Fixed in `src/lib/stores/history.svelte.ts`.
- [x] History: `checkForChanges()` only compares HEAD. New or moved branches and
      tags do not show until the next reload. Fixed with `ref_fingerprint`.
- [x] History: an error from `checkForChanges()` stays visible after the next
      successful check.
- [x] History: the details cache removed the oldest entry, not the least
      recently used one. Fixed with `LruCache`.
- [x] Flatpak: `GitCli` ran Git in the sandbox, without the user's setup,
      and askpass could not work. Git now runs on the host.
- [x] Open in: `defaultApp` could open a folder that is a bundle (a link in
      the repository to a folder, or the repo folder). It now only selects a
      folder in the file manager, on all systems (N9, CAN-97).
- [x] Open in: the errors for a program showed the first token of the user's
      command, and the log got it. They now show no text for an option-like
      token and only a short file name for other tokens (N10, CAN-97).
- [ ] Check the Flatpak on a Linux desktop by hand: Git on the host, askpass
      for HTTPS and SSH, and cancel of a fetch that waits for a prompt.
- [x] The focus did not return to the previous element after a dialog or a
      menu closed. Fixed with `openModal` and `ContextMenu` (`src/lib/focus.ts`).
- [x] Cmd/Ctrl+Enter committed only from the subject field. It now also works
      from the description field and from the lists of files.
- [x] Changes view: Delete discarded the last file shown in the diff, not the
      row that the tree had focused. It now acts on the focused row (a folder
      row discards the files in it) and still asks first. (CAN-82)
- [x] Changes view: Backspace or Delete on the Tree/List button or on a row
      button opened the discard dialog. The key now works only on the tree
      itself. (CAN-82)
- [x] The focus went to `<body>` after a whole-side resolve and after Continue
      or Abort of a merge, cherry-pick or revert. It now goes to the next
      conflicted row, or to the file list. (CAN-82)
- [x] The commit details pane unmounted when the history reloaded, and a
      focused tab or row lost the focus. The pane now stays while the
      history reloads. (CAN-82)
- [x] The banner kept the names of the first commit of a multi-commit
      cherry-pick or revert. The names are read again for each step. (CAN-82)
- [ ] The banner key for a step uses HEAD and Git's prepared message, because
      `head_info` has no hash of `CHERRY_PICK_HEAD` or `REVERT_HEAD`. Add
      `sequence_head` to `HeadInfo` and key on it. (CAN-82)
- [x] Commit details: the subject, the author and the message now use
      `dir="auto"` for right-to-left text. (CAN-82)
- [x] File Tree tab: Retry did nothing after a load error on a commit change.
      Fixed in `TreeAt.show()`. (CAN-82)
- [x] File Tree tab: Copy path had no feedback for screen readers. A polite
      status region now says that the path was copied, or that it was not. (CAN-82)
- [x] "Open in" entries were active for files that are not in the working
      tree: a staged file that is deleted on disk, and files that a commit
      deleted. (CAN-82)
- [x] The focus did not return to the Settings button after the dialog closed
      when a mouse click had not focused the button. (CAN-82)
- [x] Sidebar: the saved folder state dropped the newest folder after 1000
      keys, and kept keys of folders that are gone. (CAN-82)
- [x] Sidebar: Left, Enter and a click on the arrow changed the hidden saved
      state while a filter was set. They do nothing now. (CAN-82)
- [x] Sidebar: a screen reader said "renovate 3". It now says "3 branches".
      (CAN-82)
- [ ] File Tree tab: holding an arrow key loads one file per row. A short
      delay would save Git calls. The highlight code joins the lines and
      splits them again. Both are small. (CAN-82)
- [ ] Check the shortcuts by hand in the built app on Windows and Linux. In
      particular, Ctrl+Tab can be taken by the OS or the web view. Cmd/Ctrl+Alt+Arrow
      switches tabs too.
- [x] File tree at a commit: a short hash can resolve to a tag or a branch
      with the same name, not to the commit. Fixed: `tree_list` and `file_at`
      accept only full hashes (CAN-84).
- [x] File tree at a commit: a folder with a missing blob does not list. In a
      partial clone, the list can fetch blobs from the remote only to get the
      sizes. Fixed: a missing blob has no size, and `ls-tree` does not fetch
      (CAN-84).
- [x] File tree at a commit: one very long `ls-tree` record had no size
      limit, and its error text was not cut. Fixed: one record is at most
      64 KiB, and the error text is cut (CAN-91).
- [x] File tree at a commit: a full hash was accepted when its length was
      not the hash length of the repository. Fixed: the object ID checks
      accept only the hash length of the repository (CAN-92).
- [x] Open in, macOS: when the repo folder has a program name (for example
      `Tool.app`), "File manager" starts that folder as a program. It must
      show the folder. Fixed in CAN-80. `main` had this bug from 2026-12-03
      20:12 to 2026-12-04 06:21 UTC. No release was made in that time.
- [x] Open in: errors showed the user's command text (for example
      `KEY=abc code`, or a program path with a space), which can hold a
      secret. The default program also opened an item when its metadata could
      not be read. Fixed: an error shows a program name only when it is a
      plain name, and the default program opens only a regular file
      (CAN-105, CAN-107).
- [x] macOS 0.1.0 DMG: macOS says "Canopy is damaged" after a download, and
      **Open Anyway** does not appear. The app bundle had only the linker
      signature (`Info.plist=not bound`, `Sealed Resources=none`). Fixed: the
      bundler signs the whole `.app` ad-hoc (CAN-137). The 0.1.0 bundles need
      the `xattr` command from the README.
- [ ] Open in: a file path that is not valid UTF-8 cannot be opened. This is
      a known limit.
- [ ] Commit details: "Open in" stays on for a file that a later commit
      deleted or renamed. A click shows "does not exist" (CAN-103).
- [ ] Commit list: lanes after the twelfth are cut off at the edge of the
      graph column (CAN-102).
- [ ] Commit list: the column headers are not grid column headers, so a
      screen reader does not connect them to the cells (CAN-102).
- [ ] Commit list: "All branches / Current branch" is one setting for all
      repositories, not one per repository (CAN-102).
- [ ] Check the 6b UI by hand in light and dark, with the keyboard only.
      The engineers had no GUI. Only automatic tests ran. Use the fixture
      script and the checklist in CAN-106.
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
   to open an unsigned app on macOS and Windows. macOS bundles are ad-hoc
   signed (`signingIdentity` `-`), not Developer ID signed.
4. **Flatpak runs the host's Git** with `flatpak-spawn --host`, so the user's
   setup works fully. The app has no sandbox. See
   [architecture.md](architecture.md#flatpak). Publishing to Flathub is a
   separate decision.
5. **Order after phase 5** (board, November 2026): phase 6 (polish, bugs,
   release) first, then phase 7 (Fork parity), then phase 8.
6. **Scope added for 1.0** (board, November 2026): branch graph lanes and
   simple rebase onto a branch (phase 7); interactive rebase UI, submodules,
   Git LFS, git-flow and image diffs (phase 8). Stashes in the commit list
   and the reflog stay in "Later". Decisions 12 and 13 moved the branch graph
   lanes and the file tree at a commit to 6b.
7. **No GitHub notifications** and no other hosting-provider integrations.
   They need network calls to a provider and break "Private by default".
8. **The first release is 0.1.0, a pre-release** (board, December 2026).
   1.0 needs phases 7 and 8 (decision 6).
9. **0.1.0 waits for the new UI** (board, December 2026). The release
   review starts again when section 6b is done.
10. **The merge editor uses CodeMirror 6** (board, December 2026), core
    packages only (`@codemirror/state`, `@codemirror/view`,
    `@codemirror/commands`). A plain text area cannot mark conflict blocks or
    keep them read-only.
    Later (board, December 2026): the board accepts a bigger JS bundle.
    With the merge editor, the start bundle is about 542 kB (240 kB
    before). That is about 300 kB more, not the planned 150 kB. The syntax
    languages load only when needed.
11. **External merge tool: yes** (board, December 2026). Canopy runs
    `git mergetool` with the user's own tool setup. Canopy does not start a
    merge tool directly.
12. **Branch graph lanes move to 6b** (board, December 2026), from phase 7.
13. **Extras for 0.1.0** (board, December 2026): syntax highlighting, "Open
    in" (file manager, terminal, editor, default program) and the file tree
    at a commit. Not planned: Quick Launch, a Submodules section (phase 8)
    and Gravatar avatars. Gravatar needs a network call and breaks "Private
    by default"; Canopy shows initials.
