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

### Frontend: icons, tokens and resizable panes

- Icons are SVG files from Lucide (ISC license) in `src/lib/icons/`. The
  `Icon` component draws them with `currentColor`. There is no runtime
  dependency. Add a file and its name in `ICON_NAMES` to add an icon.
- Colours, row heights and toolbar sizes are CSS variables in
  `src/styles/global.css`, for light and dark. Text, status and lane colours
  have a contrast of at least 4.5:1 on the background, surface, hover and
  selection colours. A test checks this.
- The `Splitter` component resizes a pane with the pointer and the arrow keys.
  The size is clamped to a minimum and a maximum and saved in local storage
  per pane key (`canopy.pane.<key>`). The logic is in `src/lib/layout.ts`.

### Writes go through the `git` CLI

Hooks, config, SSH, GPG signing and credential helpers then work exactly as
in the terminal. `GitCli` (`src-tauri/src/git/cli.rs`) is the only place that
starts `git`:

- Arguments are passed as an array, never as a shell string.
- `GIT_TERMINAL_PROMPT=0` stops Git from waiting on a prompt the UI cannot
  answer. Prompts go through the askpass bridge instead (see
  [Credentials](#credentials-for-fetch-pull-push-and-clone)).
- Calls are async (`tokio::process`). The child process is killed when the
  future is dropped, so callers can cancel any operation.
- A failure returns `GitError::Failed` with Git's stderr verbatim.

### Working tree: staging and commits

- The changes view uses `git status --porcelain=v2` (see Status), and
  `git diff` / `git diff --cached` for one file at a time. An untracked file
  has no Git diff, so Canopy reads the file and shows it as added lines
  (binary if it has a NUL byte in the first 8000 bytes, as Git checks).
- Diffs are read with `--no-color --no-ext-diff --no-textconv` and the
  prefixes `a/` and `b/`. User settings such as `diff.noprefix` or
  `diff.external` would change the patch.
- Whole files: `git add`, `git restore --staged` (`git rm --cached` before
  the first commit), `git restore --worktree` and `git clean -f` for
  untracked files. All paths go after `--`, and `GIT_LITERAL_PATHSPECS=1` is
  set, so a file named `*.txt` is never a pattern.
- Hunks and lines (`RawPatch`, `src-tauri/src/git/patch.rs`): the UI sends
  the hunk index, the hunk range it showed and the selected line indexes.
  The backend reads the diff again as raw bytes, checks that the range is the
  same, and builds a patch with only the selected changes:

  | Unselected line | Stage (forward) | Unstage, discard (reverse) |
  | --------------- | --------------- | -------------------------- |
  | added (`+`)     | left out        | becomes context            |
  | removed (`-`)   | becomes context | left out                   |

  The patch goes to `git apply --cached` (stage), `--cached --reverse`
  (unstage) or `--reverse` (discard) on stdin. A different range means the
  file changed; the user gets a clear message instead of a wrong patch.

- To stage lines of an untracked file, Canopy first runs `git add -N`. If the
  apply fails, it removes the entry again, so the file stays untracked.
- Commits use `git commit --file=-` with the message on stdin, so long
  messages and messages that start with `-` work. Hooks, `commit.gpgSign`
  and templates work as in the terminal. Lines that start with `#` stay,
  because Git does not edit the message.
- A commit can be cancelled (`cancel_operation`), for example while a slow
  hook runs. A plain `git commit` does not hold `index.lock` while hooks
  run, so a cancel leaves no lock behind.
- One confirmation dialog (`ConfirmDialog.svelte`) is used for all
  destructive actions. Cancel has the focus.

### Command layer and mutation journal

- Every change to a repository runs through `Ops::mutate`
  (`src-tauri/src/git/ops/`). New operations are functions in that module.
- Mutations of one repository run one after the other (one lock per
  repository). Reads never wait for this lock.
- Before and after the change, `mutate` reads `HEAD` (branch and commit) and
  all refs under `refs/heads`, `refs/remotes`, `refs/tags` and `refs/stash`.
  The journal entry stores `HEAD` before and after and only the refs that
  changed, so it stays small in repositories with many tags.
- The entry is also written when the operation fails or is cancelled, because
  a part of the change may have happened.
- Each operation takes a `CancelToken`. A cancel drops the running future,
  which kills its Git process.
- The journal is a JSON Lines file per repository in the app data folder
  (`journal/<hash>.jsonl`, `src-tauri/src/journal.rs`). It keeps the last
  1000 entries. It never writes into the repository.
- The journal is the base for an operation-log undo later. There is no UI
  for it yet.

### Command log

- `GitCli` reports every process to a `CommandObserver`
  (`src-tauri/src/git/observe.rs`): arguments, folder, duration, outcome,
  exit code and the first 64 KiB of stderr. A process that Canopy stops early
  (cancel, or enough output read) is reported as "stopped".
- Credentials in URLs are masked before the record leaves the Git layer
  (`mask_secrets`). For `http` and `https`, a user name without a password is
  masked too, because tokens are often given as the user name.
- "Open in" also reports each program that it starts (see "Open in"). These
  records have a `program` field. Git records do not have it.
- The app sends each record as the Tauri event `git-command`. The frontend
  keeps the last 1000 records in memory. Nothing is written to disk.
- The pane opens with Cmd/Ctrl+Shift+L or the button in the status bar.
  **Copy** gives a command line that works in POSIX shells and fish.

### Effective-config view

- **Git setup** in the repository header shows the values Git uses in that
  repository, with scope and source file. It reads
  `git config --list --show-scope --show-origin -z` once.
- Only an allow list of keys leaves the backend (`ALLOWED_KEYS` in
  `src-tauri/src/git/config.rs`): identity, signing, SSH, askpass, hooks,
  credential helpers, pull/push defaults and include paths. Other values can
  hold secrets, for example `http.extraHeader`.
- Values from `includeIf` show the included file as source. For single-value
  keys the view marks values that a later one replaces.
- Environment variables that change Git (`GIT_SSH_COMMAND`, `SSH_AUTH_SOCK`,
  `GIT_AUTHOR_*`, ...) are listed, set or not.
- Hooks come from `git rev-parse --git-path hooks`, which respects
  `core.hooksPath`. A hook without the executable bit is marked, because Git
  does not run it on macOS and Linux.

### Git version

- At start, `git --version` is checked against the minimum, 2.34
  (`MIN_GIT_VERSION`). A missing or older Git blocks the app with a dialog
  that shows the found version, its path and install advice.
- An unknown version format counts as supported, so unusual builds still work.

### Status

- `GitCli::status` runs `git status --porcelain=v2 -z --branch` with
  `--no-optional-locks` and parses the output record by record
  (`src-tauri/src/git/status.rs`).
  `--no-optional-locks` stops status from writing the index, so it never
  blocks a command that the user runs in a terminal.
- Untracked files are listed one by one, unless the user set
  `status.showUntrackedFiles=no`.
- At most 50,000 entries are read. Git is stopped at the limit.
- Paths that are not valid UTF-8 keep their exact bytes (`pathBytes`), so
  they can go back to Git unchanged.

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

### Branches, remotes and tags

- `GitCli::refs` (`src-tauri/src/git/refs.rs`) reads all branches, remote
  branches and tags in one `git for-each-ref` call. Each field ends with NUL,
  so no name can break the parse.
- Ahead/behind counts come from `%(upstream:track,nobracket)`. Git
  translates this text (`ahead 2`), so this read and `git remote -v` run
  with `LC_ALL=C`. Only the language of Git's messages changes.
- Remote branches are grouped by the longest configured remote name, because
  remote names can contain `/`. `refs/remotes/<remote>/HEAD` is left out.
- Remote URLs come from `git remote -v`, so `insteadOf` and `pushurl` apply.
  Passwords in URLs are masked.
- Branch changes are in `src-tauri/src/git/ops/branches.rs`:

  | Action                 | Git commands                                                                           |
  | ---------------------- | -------------------------------------------------------------------------------------- |
  | Check out a branch     | `switch --no-guess --end-of-options <name>`                                            |
  | Check out a remote one | `switch --no-track --create=<local> <full ref>`, `branch --set-upstream-to=<full ref>` |
  | Check out a tag        | `switch --detach <commit>`                                                             |
  | Create                 | `branch <name> <start>` or `switch --create=<name> <start>`                            |
  | Rename                 | `branch --move <old> <new>`                                                            |
  | Delete                 | `branch -d <name>`, or `-D` after the second confirmation                              |

- Existing refs come from the UI as full ref names or commit hashes, never
  as short names. `--end-of-options` (Git 2.24) stops a name that starts
  with `-` from being read as an option. Git refuses to create such names,
  but they can exist.
- New names are checked with `git check-ref-format refs/heads/<name>`. The
  full name stops `@{-1}` from being expanded.
- A remote checkout does not use `--track <short name>`: a local branch
  called `origin/x` would make the short name ambiguous.
- Delete without force counts the commits that are not in the upstream (or
  in `HEAD` without upstream), as `git branch -d` does. Then the UI can name
  the number of commits in the second confirmation, and Canopy does not
  read Git's translated message. The journal keeps the deleted commit.
- Create follows the user's `branch.autoSetupMerge`; Canopy does not pass
  `--track` or `--no-track`.
- The sidebar is one ARIA tree with one focus stop. Long lists show 500 rows
  each; the filter finds the rest.
- `buildRows` (`src/lib/branches.ts`) groups local and remote branch names
  into folders at every `/`. The cap of 500 applies to the branches of a list
  before the grouping. A folder key is `folder:<list>:<path>`; Git does not
  allow `:` in ref names, so keys of different lists cannot collide. A branch
  and a folder can have the same name; their keys differ. The collapsed keys
  of a repository are saved in `localStorage`. The filter matches the full
  branch name and opens all folders.

### Commit history

- `GitCli::log` starts one `git log` process per history view and reads its
  output page by page (`LogStream`, `src-tauri/src/git/log.rs`). Git stops
  when the pipe is full, so only the pages that were asked for are produced.
  Large histories are never loaded into memory at once.
- The frontend opens a stream with `log_open`, reads pages with `log_next`
  and closes it with `log_close`. At most 32 streams stay open; opening one
  more closes the oldest. Dropping a stream kills its Git process.
- `log_open` has a scope. `head` (the default) shows the history of `HEAD`.
  `all` shows the history of all branches, remote branches, tags and `HEAD`,
  for the branch graph. It runs `git log --branches --remotes --tags HEAD`.
  Canopy names these namespaces and does not use `--all`, so internal refs
  never show: `refs/stash`, `refs/notes/*`, `refs/prefetch/*` from
  `git maintenance`, and refs that other tools add. `HEAD` is added, so a
  detached `HEAD` on no branch shows too. When `HEAD` has no commit (an
  orphan branch), `HEAD` is left out and the other branches still show.
- The log uses `--date-order`, so a commit always comes before its parents.
  The branch graph needs this order.
- `--decorate=full` gives full ref names, so branches, remote branches and
  tags are told apart without guessing. The result does not depend on the
  user's `log.decorate` setting.
- Values from the UI that go to Git as revisions (commit hashes) must be
  full hexadecimal hashes of the length that the repository uses: 40 digits
  for SHA-1, 64 digits for SHA-256. This stops them from being read as
  options. Git reads an abbreviated hash as a ref name first, so a tag named
  like a short hash could show a different commit. In a SHA-1 repository, a
  tag can also have 64 hex digits as its name. Canopy refuses all of these.
  `GitCli::validate_object_id` does the check. It reads the hash algorithm
  once per repository path with `git rev-parse --show-object-format` and
  keeps it in memory, so later checks start no Git process. The entry is
  dropped when the repository leaves the list, is added again, or is made
  by init or clone. A hash with the length of the other algorithm makes
  Canopy ask Git once more, so a folder that was replaced behind Canopy's
  back is found.
- Commit details show the changes against the first parent. Merges are shown
  like that too. At most 5000 files are listed.
- The list renders only the visible rows (`CommitList.svelte`). It loads the
  next page when fewer than 100 loaded rows are left below the viewport.
  It has a header with the columns Subject, Author, Hash and Date, and the
  choice "All branches / Current branch". The choice sets the scope of
  `log_open` and is saved in `localStorage` (`canopy.historyScope`). The
  default is all branches.
- The branch graph lanes are computed in the frontend, one page at a time
  (`src/lib/graph.ts`, pure functions). The history store (`History`) calls
  `layoutPage` for each page that `log_next` returns.
  - The state is one list of lanes. Each lane holds the hash of the commit
    that it waits for, and a colour index. The state is all that moves from
    one page to the next, so the full history is never loaded. A page
    boundary in the middle of a merge needs nothing more: the lane of the
    second parent is in the state.
  - For each commit, the layout takes the leftmost lane that waits for it.
    If no lane waits, the commit is a branch tip and opens a new lane.
    The first parent keeps the lane of the commit. Each other parent joins a
    lane that already waits for it, or opens a new lane in the first free
    column. A commit without a parent frees its lane. A parent that is
    never listed (a shallow clone) leaves its lane open to the end.
  - When more than one lane waits for one commit (a fork), the lanes meet in
    the leftmost lane at that commit. This keeps the main line on the left.
  - A new lane takes the next colour of the 8 lane colours (`--lane-1` to
    `--lane-8`), round robin, and skips colours that an open lane uses.
  - A row has the dot column, the colour, a merge flag and a list of edges.
    An edge is `through` (a lane passes the row), `in` (from the top to the
    dot) or `out` (from the dot to the bottom). `CommitGraph.svelte` draws
    each visible row as one SVG. The graph column shows at most 12 lanes;
    lanes further right are cut off.
  - File history (`FileHistory`) does not give a graph: its commits are a
    subset of the history, so the parents do not match the rows. The list
    has no graph column then.
- A history reloads when its tab is shown, the window gets focus, or a
  change finishes, but only if a ref moved. `ref_fingerprint` hashes the
  same ref snapshot that the journal uses (`HEAD`, branches, remote
  branches, tags, stash), so a new tag or a fetch also reloads it.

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

### Keyboard shortcuts

- `SHORTCUTS` in `src/lib/shortcuts.ts` is the only list of shortcuts. The key
  handling and the help overlay (`ShortcutHelp.svelte`) both read it. A test
  fails when two shortcuts use the same keys.
- A binding uses `mod` (Cmd on macOS, Ctrl elsewhere) or `ctrl` (always Ctrl).
  `shortcutFor` matches the key event. Extra modifiers do not match. Symbols
  such as `?` and `/` ignore Shift, because keyboard layouts differ.
- `App.svelte` has one `keydown` listener in the capture phase
  (`handleKeydown` in `src/lib/stores/shortcuts.svelte.ts`). It runs before
  the focused element sees the key. Components set the handlers with
  `registerShortcuts`. `RepositoryView` does this only while its tab is shown.
  A handler that returns `false` lets the key go on.
- No shortcut runs while a dialog or a menu is open. When only the help is
  open, its own keys close it. The help overlay counts as a dialog, so the
  handler passes `helpOnly` to `shortcutFor` when it is the only one open.
  In a text field, only combinations with Cmd, Ctrl or Alt run, and only if
  the shortcut has `inTextField` (tabs, views, branch filter,
  command log, commit and help). Cmd+F or Ctrl+F in a text field goes to the
  branch filter. On Windows and Linux it replaces the Find of the web view.
- On macOS the app menu owns Cmd+W (`menuOnMac`), so the page does not handle it.
- `openModal` (`src/lib/focus.ts`) opens a dialog and gives the focus back when
  it closes. `ContextMenu` does the same.

### Credentials for fetch, pull, push and clone

Status: decided in phase 0, implemented in phase 4 (`src-tauri/src/git/askpass.rs`,
`src-tauri/src/prompts.rs`). The Flatpak part is implemented in phase 6.

Goal: authentication works as in the terminal. Canopy never stores, caches or
logs a credential.

#### What works without Canopy's help

- **Credential helpers** (`osxkeychain`, Git Credential Manager, `libsecret`,
  `store`, `cache`, helpers per URL). Git calls them itself. Canopy does not
  change `credential.*` and never runs `git credential` on its own.
  Helpers with their own window (for example Git Credential Manager) show it as
  usual.
- **SSH agent.** `ssh` finds the agent through `SSH_AUTH_SOCK` or
  `IdentityAgent` in `ssh_config`. Canopy passes its environment to Git
  unchanged and never sets `GIT_SSH_COMMAND`, `GIT_SSH` or `-o` options. So
  `core.sshCommand`, `ssh_config`, `ProxyJump` and agents like 1Password or
  Secretive work.
- After a prompt (below) succeeds, Git sends the credential to the configured
  helper (`credential approve`). Saving is the helper's job, not Canopy's.

#### Prompts: the askpass bridge

Git and `ssh` ask for input through an askpass program when no terminal is
available. Canopy provides one:

1. For each network operation, the backend creates a one-time token (32 random
   bytes) and listens on a local socket: a Unix domain socket in a folder with
   mode `0700` on macOS and Linux, a named pipe with remote clients rejected
   on Windows. No TCP port is opened.
2. Git runs with these extra variables:
   - `GIT_ASKPASS` = the Canopy executable, but only if neither `GIT_ASKPASS`
     nor `core.askpass` is already set.
   - `SSH_ASKPASS` = the Canopy executable and `SSH_ASKPASS_REQUIRE=force`,
     but only if `SSH_ASKPASS` is not already set.
   - `CANOPY_ASKPASS_ENDPOINT` and `CANOPY_ASKPASS_TOKEN`.
3. The Canopy executable checks `CANOPY_ASKPASS_ENDPOINT` at the start of
   `main()`, before Tauri starts. If it is set, it runs as askpass: it sends the
   token and the prompt text to the socket, prints the answer to stdout and
   exits. Exit code 1 means "cancelled". No second binary is needed in the
   bundles.
4. The backend checks the token and sends the prompt to the UI. The dialog
   names the repository, the operation (for example "Push to origin") and
   shows Git's prompt text verbatim.
5. The dialog kind comes from the prompt text:
   - `Password`, `passphrase`, `PIN`, `token`: hidden input.
   - `Username`: plain input.
   - `(yes/no` (an unknown SSH host key): a confirmation that shows the full
     text with the fingerprint. The default button is **Cancel**. Canopy never
     accepts a host key on its own and never sets `StrictHostKeyChecking`.
   - Anything else: plain input with the full text.
6. The answer goes back once and is not kept. It never appears in the command
   log, the journal or the app log. The command log shows only "Git asked:
   \<prompt\>".

A prompt that gets no answer in 5 minutes is cancelled. Cancelling the
operation also closes its open prompt.

#### Prompts the UI cannot answer

Some programs ignore askpass and read the terminal, for example
`pinentry-curses` for GPG, or a custom credential helper. Canopy never gives
Git a terminal: `stdin` is closed and `GIT_TERMINAL_PROMPT=0` stays set.

- In a packaged app there is no controlling terminal, so such a program fails
  at once. Canopy shows Git's stderr verbatim, plus a hint when it recognizes
  the error (for example "terminal prompts disabled", "Permission denied
  (publickey)", "Host key verification failed", "gpg failed to sign").
  The hint links to the effective-config view.
- When `pnpm tauri dev` runs in a terminal, such a program can wait on that
  terminal. For this case, and for any other hang: when a network operation
  reports no progress for 60 seconds and no prompt is open, Canopy shows
  "Git is waiting for input that Canopy cannot show" with **Cancel** and
  **Keep waiting**.
- Cancel stops the whole process tree (Git, `ssh`, helpers), for every Git
  command (`src-tauri/src/git/tree.rs`). On macOS and Linux, Git runs in its
  own process group, and the group gets `SIGKILL`. On Windows, Canopy runs
  `taskkill /T /F` while Git still runs, because Windows finds the children
  through their parent. A job object would need `unsafe` code, which this
  crate forbids. A test on macOS and Linux checks that a hook's child process
  stops. For the Flatpak, see below.

#### Environment of a GUI app

On macOS, an app started from the Finder does not load the shell profile, so
`PATH` and `SSH_AUTH_SOCK` from `.zshrc` are not there. Canopy does not run the
login shell to read them (slow and fragile). Instead, the effective-config
view shows the Git executable, its version and whether `SSH_AUTH_SOCK` is set.
A setting for the Git executable path follows if users need it.

#### Flatpak

Status: implemented in phase 6 (`src-tauri/src/git/flatpak.rs`,
`src-tauri/src/git/cli.rs`, `src-tauri/src/git/askpass.rs`). Not tested in a
real Flatpak yet.

Decided: the Flatpak runs the host's Git, not a bundled Git.

- Canopy is in a Flatpak when `/.flatpak-info` exists. Canopy reads the app
  ID from the key `name` in the group `[Application]` of this file. Outside a
  Flatpak, nothing changes.
- Git commands run as `flatpak-spawn --host --watch-bus ... git <args>`. The
  manifest needs `--talk-name=org.freedesktop.Flatpak` and access to the home
  folder. This removes the sandbox, but credential helpers, `ssh`, hooks and
  signing on the host work as in the terminal.
- `flatpak-spawn --host` does not pass the app's environment. Canopy passes
  each variable that it sets with `--env=NAME=VALUE`, for example
  `GIT_TERMINAL_PROMPT`, `GIT_LITERAL_PATHSPECS` and the askpass variables.
  Canopy passes each variable that it removes (`GIT_DIR`, `GIT_WORK_TREE`,
  `GIT_INDEX_FILE`) with `--unset-env=NAME`.
- The arguments stay an array, and each option is one argument.
  `flatpak-spawn` reads the leading arguments that start with `-` as its own
  options. The first other argument is `git`. So Git's arguments are never
  read as options of `flatpak-spawn`.
- The repository folder goes to the host with `--directory=`. The path must
  be the same in the sandbox and on the host. This is true for folders in the
  home folder.
- The command log shows Git's arguments, not the `flatpak-spawn` arguments.
- For `--unset-env`, `flatpak-spawn` runs the command through `/usr/bin/env`
  on the host. If the host has no Git, `env` exits with code 127. Canopy shows
  this as the normal "Git not found" message. If `flatpak-spawn` is missing,
  the message names `flatpak-spawn`.
- Cancel kills `flatpak-spawn` like any Git process. Because of
  `--watch-bus`, the Flatpak session helper on the host then sends `SIGINT` to
  the process group of the host command. This stops Git, `ssh` and the
  helpers on the host.

Askpass in the Flatpak:

- The host Git cannot start `/app/bin/canopy`. For each network operation,
  Canopy makes a new folder with mode `0700` in
  `$XDG_RUNTIME_DIR/app/<app-id>/`. Flatpak shows this folder at the same
  path in the sandbox and on the host.
- The folder holds the askpass socket and this script (mode `0700`):

  ```sh
  #!/bin/sh
  exec flatpak run --command=canopy <app-id> "$@"
  ```

- `GIT_ASKPASS` and `SSH_ASKPASS` point to the script, with the same rules as
  outside the Flatpak. Git starts the script with the prompt. `flatpak run`
  starts a second instance of the app, which runs as the askpass client.
- The one-time token is not in the script. It goes to Git with `--env=`, and
  `flatpak run` passes the environment to the app.
- The app ID and the command name go into the script. Canopy accepts only
  letters, digits, `.`, `_` and `-` in them, and no `-` at the start.
  Otherwise Canopy runs without askpass and logs a warning.
- The folder is removed when the operation ends.

What was checked:

- The source code of `flatpak-spawn` (flatpak-xdg-utils): the option parsing,
  `--unset-env` through `/usr/bin/env -u`, and the retry without
  `--watch-bus` for an old session helper.
- The source code of the Flatpak session helper: the host command runs in its
  own session and process group. With `--watch-bus`, the helper calls
  `killpg(pid, SIGINT)` when `flatpak-spawn` leaves the session bus.
- The source code of `flatpak run`: the arguments after the app ID go to the
  command without changes. The environment goes to the app, except a fixed
  list (for example `PATH`, `LD_*`, `TMPDIR`, `XDG_RUNTIME_DIR`).
- Unit tests check the `flatpak-spawn` arguments and environment, the exit
  code 127, the command log, the script, and the folder modes.
- An integration test runs real Git with the script and a fake `flatpak`
  program that starts the Canopy executable. The prompts reach the UI side.
- Not checked: a real Flatpak on a Linux desktop. The manifest is in
  `flatpak/`. The release workflow builds the bundle. The checklist for the
  board is in `flatpak/README.md`.

Limits:

- A background job in a hook script does not stop on `SIGINT`, because a
  non-interactive shell ignores `SIGINT` for background jobs.
- If the session helper does not support `--watch-bus` (very old Flatpak),
  `flatpak-spawn` runs without it. Then cancel does not stop Git on the host.
- The `--env=` arguments, with the one-time token, are visible in the process
  list of the host. The token alone is not sufficient: the socket is in a
  `0700` folder in the user's `$XDG_RUNTIME_DIR`.
- In the sandbox, `XDG_RUNTIME_DIR` is always `/run/user/<uid>`. If the host
  uses a different folder, the host Git cannot find the script.
- The effective-config view shows the environment of the sandbox. Git on the
  host gets the environment of the user session, plus the variables above.

#### Tests

A test credential helper and a test askpass script in the fixture check that a
helper answer is used without a prompt, that a prompt reaches the bridge, and
that a wrong token is rejected. Tests use `file://` remotes or a local HTTP
server on `127.0.0.1`. No test reaches the internet.

### Network operations

- Fetch, pull, push and clone run with `--progress`. `run_with_progress`
  reads stderr while Git runs and sends each line as a `git-progress` event.
  The stderr in errors and in the command log keeps only the last state of a
  line that Git overwrites with `\r`.
- Canopy passes no option that changes what Git does. `fetch.prune`,
  `pull.rebase`, `pull.ff` and `push.default` work as in the terminal. A pull
  with divergent branches and no `pull.rebase` fails with Git's message and
  a hint.
- Push without upstream runs `git push --set-upstream <remote> HEAD`.
- Force push always runs
  `--force-with-lease=<remote ref>:<expected> --force-if-includes`.
  `<expected>` is the commit of the upstream branch that the confirmation
  showed. If someone pushed after the last fetch, Git rejects the push.
- A killed `git clone` cannot clean up. Canopy removes what the clone wrote:
  the folder, or only its content if the folder was empty before.
- Clone and init are not journaled: there is no repository before them.
  Their commands are still marked as changes in the command log.

### Merge, cherry-pick, revert and reset

- A stop on conflicts is a result (`ApplyOutcome::Conflicts`), not an error.
  Canopy checks for unmerged entries after Git fails.
- `head_info` names the stopped merge, cherry-pick or revert and returns the
  message from `MERGE_MSG` for the commit editor. A banner offers Abort.
  A rebase that stopped (for example from `pull.rebase=true`) is not shown;
  Canopy does not rebase.
- Merge commits are cherry-picked and reverted with `--mainline=1`.
- `reset_preview` counts the commits that leave the branch and lists the
  tracked files with uncommitted changes. The confirmation of a hard reset
  lists them. Untracked files stay.

### Stash and worktrees

- Apply, pop and drop take the index and the commit that the UI showed.
  Canopy checks that `stash@{n}` is still that commit, so a stash made in a
  terminal meanwhile cannot make Canopy drop the wrong entry.
- `stash push --include-untracked` runs without `GIT_LITERAL_PATHSPECS`.
  With it, Git saves untracked files but does not remove them. The command
  passes no paths, so this is safe.
- Remove of a worktree with changes or untracked files needs a second
  confirmation. Canopy counts the files with `git status` first, so the
  check does not depend on the language of Git's messages.

### File history and blame

- File history runs `git log --follow --name-status -z -- <path>` as a
  paged stream, like the commit history. A `0x01` byte before each commit
  marks where its fields start. The status after the fields gives the path
  of the file in that commit, so the diff of each commit uses the right path
  after a rename.
- Blame runs `git blame --porcelain`. Git computes the whole blame before it
  prints the porcelain output, so paging would not show lines sooner. Canopy
  reads at most 100,000 lines and stops Git after that. Each commit is sent
  once; lines refer to it by index. `blame.ignoreRevsFile` applies.

### File tree at a commit

- `tree_list` reads one folder level of a commit:
  `git ls-tree -z --long --full-tree <commit> -- <dir>/` (no path for the
  top folder). The UI loads a folder only when the user opens it, so a
  large repository is not read at once. Entries come in Git's tree order.
- Canopy reads the entries one by one and keeps at most 50,000 of one
  folder. Then it stops Git, and the command log shows `ls-tree` as
  stopped. The result is `{ entries, truncated }`. `truncated` is true only
  if the folder has more than 50,000 entries; a folder with exactly 50,000
  entries is complete. The File Tree tab keeps the flag for each loaded
  folder (also in the list cache) and shows the note "Only the first 50,000
  entries are shown." after the last entry of that folder.
- One entry (one `ls-tree` record) is at most 64 KiB. A longer entry is an
  error, and Canopy stops Git. An error text shows at most the first 200
  bytes of the entry.
- Each entry is a file, a folder, a link (mode `120000`) or a submodule
  (a gitlink, mode `160000`). Files and links usually have a size; folders
  and submodules do not.
- The size of a file or link can be missing (`size: null`). This occurs
  when the object is not in the repository, for example in a partial
  clone. Git then prints `BAD` as the size; the folder still lists.
- `ls-tree` runs with `GIT_NO_LAZY_FETCH=1`. In a partial clone, Git then
  does not download missing blobs from the remote only to get their sizes.
  Git 2.44 and later read this variable; older Git ignores it.
- `file_at` runs `git cat-file blob <commit>:<path>`. Canopy reads at most
  one byte more than 5 MB, then stops Git. For a larger file, `truncated` is set,
  there is no text, and `git cat-file -s` gives the size. A file with a NUL
  byte in its first 8000 bytes, or one that is not UTF-8, is binary and has
  no text. Line endings stay as they are in the commit.
- `commit` must be a full hexadecimal hash of the repository's length (40 or
  64 digits), never an abbreviated hash (see "Commit history" above). A hash has no colon, so Git
  splits `<commit>:<path>` at the first colon, and no argument can start
  with `-`. Paths come after `--` and are literal (`GIT_LITERAL_PATHSPECS`).
- The parser reads the `-z` output, so names with newlines, tabs, `#` or a
  leading `-` are safe. A path that is not UTF-8 also comes with its exact
  bytes (`pathBytes`). The UI sends these bytes back.

### Syntax highlighting

Diffs, the blame view and the merge editor colour code with one engine: the
Lezer parsers that CodeMirror 6 uses (`@codemirror/language`,
`@lezer/highlight` and one `@codemirror/lang-*` package per language).

- `src/lib/languages.ts` maps a file extension to a language id
  (`languageIdForPath`). The set is fixed: JavaScript, JSX, TypeScript, TSX,
  Rust, Python, JSON, CSS, HTML, Markdown, YAML, C and C++ (one parser), Java
  and Go. A new language needs its own issue. An unknown extension, or a name
  without one, shows plain text.
- Each language loads with a dynamic `import()` (`loadLanguage`) the first
  time a file needs it. The start bundle does not contain the parsers. Each
  language loads once. `FileLanguage`
  (`src/lib/stores/language.svelte.ts`) holds the language of one view and
  ignores a load that a newer file replaced.
- `highlightLines` and `highlightDiff` (`src/lib/highlight.ts`) are pure.
  They parse the text and return lines of tokens: `{ text, classes }`.
  A component renders each token as a text span with a class. File content
  never goes into `{@html}`, so it cannot add markup.
- The classes are the `tok-*` names of `classHighlighter`. The colours are
  the variables `--tok-*` in `src/styles/global.css`, for light and dark.
  Each colour has at least 4.5:1 contrast on the normal, added and removed
  line backgrounds and on the merge editor blocks. The merge editor uses the
  same classes through `syntaxHighlighting(classHighlighter)`.
- **Diff limit.** A hunk shows only a part of a file. `highlightDiff` parses
  the old side of each hunk (context and removed lines) and the new side
  (context and added lines) as two separate texts. A hunk that starts inside
  a block comment or a multi-line string can show wrong colours, because the
  parser did not see the start. Blame parses the whole file, so it does not
  have this limit.
- **Size limits.** A text of more than 1,000,000 characters is not
  highlighted (a whole diff, the blame lines, or a side of the merge
  editor). A line of more than 2,000 characters shows as plain text. Such a
  line is parsed as an empty line, so the others keep their colours.
- The setting "Syntax highlighting" is on by default. It is in the status
  bar and in local storage (`canopy.syntaxHighlighting`). When it is off, no
  parser loads.
- The parse runs on the UI thread, once for each diff or blame. The size
  limit keeps it short.

### Conflict editor

- `conflict_file` reads the three versions from the index stages
  (`git ls-files --unmerged`, then `git cat-file blob`) and the working file.
  Text is sent with LF line ends; `crlf` says that the working file uses
  CRLF, and saving converts back.
- `conflict_sides` reads the two sides of a conflicted file for the
  conflict overview. The operation comes from `MERGE_HEAD`,
  `CHERRY_PICK_HEAD` or `REVERT_HEAD`. Canopy reads only the pseudo ref
  itself (`GitCli::pseudo_ref_commit`): `git rev-parse --symbolic-full-name`
  must print the name itself. A branch or tag with the same name (for example
  a fetched tag `MERGE_HEAD`) is not used. If Git finds the name ambiguous,
  Canopy shows an error and does not guess. The `label` of each side is a
  list of names (`Vec<String>`), because a ref name can contain `,`. Ours is
  the current branch (the short hash if `HEAD` is detached; a name that is
  not UTF-8 is shown with replacement characters). Theirs is the local
  branches that point at the pseudo ref (`git for-each-ref --points-at`),
  else the remote branches, else the short hash. The change of each side comes from the index stages
  of the file, as in the `XY` code of `git status`. The last commit of each
  side is `git log -1 <side> -- <path>`. A conflict without one of the three
  pseudo refs (for example from `git stash apply`) gives an error.
- The editor parses the conflict markers in the working file
  (`src/lib/conflicts.ts`), so `merge.conflictStyle` (`merge`, `diff3`,
  `zdiff3`), merge drivers and `rerere` results stay as Git wrote them.
  Markers that do not form a complete block stay text.
- The merge editor is a modal that fills the window. It has three panes:
  ours on the left, theirs on the right and the result below. An optional
  fourth pane shows the base part of diff3 and zdiff3 markers. The panes
  are CodeMirror 6 views (core packages only: `@codemirror/state`, `view`
  and `commands`). `src/lib/mergeView.ts` is the only file that uses them.
- The model is in `src/lib/mergeEditor.ts`. It has no UI and no CodeMirror.
  It builds the three panes from the markers and maps each conflict to
  line ranges in every pane. The result is one text. Each conflict in it
  has a block (offsets and the sides taken, in the order of the clicks). An
  open conflict stays in the result with its markers, and the user cannot
  edit it. A change by the user moves the blocks (`applyChanges`), so edits
  outside the blocks stay when a choice changes. A new choice replaces only
  the text of its own block.
- Every pane text ends each line with a newline, also the last one. A flag
  keeps the missing final newline of the file. The text still has LF line
  ends only; `crlf` is used when the file is saved.
- Scroll is synced on the conflict blocks: the start and the end of each
  conflict are fixed points, and the lines between them move in proportion
  (`alignLine`).
- The keys of the merge editor are in `src/lib/shortcuts.ts` with the scope
  `merge`. The app does not run them; the dialog reads them itself, so they
  can share a key with an app shortcut (Cmd/Ctrl+Enter).
- `Resolution` (`src/lib/stores/resolution.svelte.ts`) holds the state:
  the model, the result, the selected conflict, and the save and cancel
  steps. Resolve is possible when no conflict is open. "Stage with markers"
  asks first. Cancel asks first when the user changed something.
- `MergeEditor` has a `language` property for a CodeMirror language
  extension. `ChangesView` gives it `languageExtension` (see "Syntax
  highlighting"). The panes get the extension in a compartment, so turning
  the setting off takes it away at once.
- Saving writes the file through the command layer (operation `resolve`);
  "mark resolved" also runs `git add`. Staging a file with markers asks
  first.
- A whole side: `git checkout --ours|--theirs` and `git add`. If that side
  deleted the file, `git rm`. Binary, non-UTF-8 and files over 5 MB offer
  only this. `ConflictOverview` shows it in the Changes view (see below).
- The merge banner shows while a merge, cherry-pick or revert is stopped
  (`head_info.sequence`). `bannerText` (`src/lib/sequence.ts`) builds the
  text. The names of the sides come from `conflict_sides` of the first
  conflicted file; `Changes.sequenceSides` keeps them until the operation
  ends. "Fix N conflicts" counts the conflicted files. Continue is off
  while a conflict is left.
- `ConflictOverview` shows two side cards for the selected conflicted file:
  the branch, the change kind and the last commit. A checked card asks for
  confirmation, then runs `resolve_side` for the whole file. "Merge in
  Canopy" opens the merge editor. "Merge in external tool" runs
  `open_merge_tool`. If no tool is set, it points to the Git setup.
- Continue runs `git merge|cherry-pick|revert --continue` with
  `GIT_EDITOR=true`, so Git uses its prepared message without an editor.
  To change the message, commit from the commit editor. Nothing in the
  editor depends on the operation, so a rebase can use it later.
- "Merge in external tool" (`open_merge_tool`) runs
  `git mergetool --no-prompt -- <path>` through the command layer
  (operation `mergetool`). It waits until the tool closes, and Cancel kills
  the process tree, which includes the tool. In the Flatpak, it runs on the
  host like all Git commands.
- Git runs the tool from `merge.tool`, `mergetool.<tool>.cmd`,
  `mergetool.<tool>.trustExitCode` and `mergetool.keepBackup` as the user
  set them. Canopy does not change these settings. If the tool reports
  success, Git stages the file. The result is `ApplyOutcome::Conflicts` if
  the file still has a conflict after that, else `Done`. If the tool fails,
  the error shows Git's stderr.
- If `merge.tool` is not set, Git would guess a tool. Canopy reads
  `merge.tool` first and stops with the error code
  `mergeToolNotConfigured`, so the UI can point to the Git setup view.
- When stderr is empty, a failed command shows stdout (for example
  "nothing to commit" from `git revert --continue`).

### Open in

`open_in(repo, target, path, command)` opens the repository or a file in
another program (`src-tauri/src/open.rs`). The scope rule in `AGENTS.md`
applies: Canopy starts only programs that the user or the OS chose, never
through a shell, and each start shows in the command log.

| Target        | Without `path`              | With `path`                                |
| ------------- | --------------------------- | ------------------------------------------ |
| `fileManager` | Opens the repo folder (1)   | Selects the file or folder                 |
| `terminal`    | Terminal in the repo folder | Terminal in the folder of the file         |
| `editor`      | `<command> <repo>`          | `<command> <file>`                         |
| `defaultApp`  | Selects the repo folder (2) | Opens the file with the OS default program |

(1) On macOS, the file manager selects the repo folder in its parent folder.
It does not open the folder. `/usr/bin/open` starts a folder that is a
bundle (for example `Tool.app` or `x.prefPane`), and a clone of
`https://host/x/Tool.app.git` gets the folder `Tool.app`. Git sets no
quarantine flag, so Gatekeeper does not check it. A fixed list cannot know
all bundle types, so macOS always selects. On Windows and Linux, a repo
folder with a type from `EXECUTABLE_TYPES` is selected too, as a second
guard.

(2) `defaultApp` never opens a folder, on all systems. It selects the folder
in the file manager, as `fileManager` does. A folder can be a bundle that
macOS `open` starts, and the list of types is not complete. `resolve` follows
symbolic links, so a link in the repository that points to a folder (and a
submodule folder) is a folder here too. A folder of a type in
`EXECUTABLE_TYPES` is still refused with an error.

- File manager and default program use the Rust functions of
  `tauri-plugin-opener` (`reveal_item_in_dir`, `open_path`). The plugin is
  not registered and the capabilities give no `opener` permission, so the
  web view cannot open paths or URLs itself. On Linux, "select the file"
  uses `org.freedesktop.FileManager1`. If that fails (for example in the
  Flatpak), it opens the folder through the OpenURI portal.
- The default program does not open files that the OS would run. The UI
  shows an error that tells the user to use the file manager. Canopy refuses:
  - Files and folders of a type in `EXECUTABLE_TYPES` (any case):
    programs, scripts, installers and links. For example Windows `.exe`,
    `.bat`, `.ps1`, `.py`, `.msh`, `.library-ms`, `.msix`, `.wsb`; macOS
    `.app`, `.command`, `.prefPane`, `.kext`, `.mobileconfig`; Linux
    `.desktop`, `.sh`, `.run`, `.flatpakref`.
  - On Windows, also each type in `PATHEXT`.
  - On macOS and Linux, a file with any execute bit, whatever its name.
    Git keeps this bit (mode 100755), so a cloned repository can set it,
    and macOS runs such a file in Terminal when it opens it.
  - The plan reads the metadata of the item once. Only a regular file is
    opened. A folder or a special file is only selected in the file
    manager. If the metadata cannot be read, the result is an error, never
    an open. The OS call checks the item again (regular file, no execute
    bit) right before the open. The repository folder of "File manager" on
    Windows and Linux has its own call, which checks for a folder. A race
    remains: a checkout can replace the file between the check and the open,
    because no OS API opens a path through a handle.
- `command` is the user's setting from the frontend: the editor command
  (required for `editor`) or the terminal command (optional for
  `terminal`). It is ignored for the other targets. The backend does not
  store it.

Paths:

- `repo` and `path` are made canonical (symbolic links and `..` resolved).
  `repo` must contain `.git` (a folder, or a file for a linked worktree).
  `path` is relative to `repo` and must exist and be inside it after this.
  So `..` and symbolic links out of the repository are refused.
- The program gets the canonical, absolute path as one argument. An
  absolute path never starts with `-`; a second check refuses an argument
  that does.

Commands from a setting:

- The command is split once into program and arguments
  (`split_command`). Spaces and tabs separate arguments. `'...'` and
  `"..."` keep spaces in one argument. There is no escape character, so
  Windows paths with `\` work. Nothing else is special: no variables,
  globs, `;` or pipes.
- The program must be a name or an absolute path. A relative path (`./x`,
  `bin/x`) is refused, because it would be found in the repository. A name
  is searched only in the absolute folders of `PATH`, so `.` in `PATH`
  cannot find a program in the repository. On Windows the extensions of
  `PATHEXT` are tried (for example `code.cmd`). A program inside the
  repository is refused.
- A program that starts with `-` is refused. In the Flatpak,
  `flatpak-spawn` would read it as its own option.
- The errors for a program do not show the user's text, because the
  command can contain a secret and the error goes to the log. The error for
  a program that starts with `-` has no text from the command. The errors
  for a program that is not found, relative, inside the repository, or that
  cannot start show the file name part of the program (what follows the last
  `/` or `\`) only when it is a plain name: 1 to 64 characters of `A-Z`,
  `a-z`, `0-9`, `.`, `_`, `+` and `-`, not starting with `-`. Otherwise they
  show the fixed text "named in the command". So `code` shows, and
  `KEY=abc code` or `/opt/x/code --token=abc` does not.
- The error for a quote that is not closed does not contain the command,
  because the command can contain a secret and the error goes to the log.
- The editor gets the path as the last argument. A terminal command gets no
  extra argument: it runs in the folder. For terminals that need the folder
  as an argument, the user can write `.`, for example
  `wezterm start --cwd .`.

Default terminals:

- macOS: `/usr/bin/open -a /System/Applications/Utilities/Terminal.app --
  <dir>`. If that app does not exist, `/Applications/Utilities/Terminal.app`.
  Canopy uses the full path, not the name `Terminal`.
- Windows: `wt -d <dir>`. If `wt` is not found, or the folder contains `;`
  (which `wt` reads as its own separator), `%SystemRoot%\System32\cmd.exe`
  in the folder, in a new console window. Canopy does not search `PATH` for
  `cmd`.
- Linux: the first found of `x-terminal-emulator`, `gnome-terminal`,
  `konsole`, `xfce4-terminal`, `kitty`, `alacritty`, `xterm`, in the folder.
- As for a command from a setting, a default terminal inside the repository
  is refused.

Processes:

- Programs start without a shell, with stdin, stdout and stderr closed. On
  macOS and Linux they get their own process group. On Windows, terminals
  get a new console window and other programs get none (so `code.cmd` does
  not show a console). Canopy waits for the process in a background thread,
  so no zombie stays, but it never stops the process.
- On Windows, an editor that resolves to `.cmd` or `.bat` runs through
  `cmd.exe /c` inside Rust std. This is safe only with Rust 1.77.2 or later
  (CVE-2024-24576: std escapes the arguments for `cmd.exe`). Canopy sets
  `rust-version = "1.90"`.
- The tests use a fake `Launcher`. No test starts a terminal or an editor.

Flatpak:

- Terminal and editor run on the host as
  `flatpak-spawn --host --directory=<dir> <program> <args>`, without
  `--watch-bus`, so the program keeps running when Canopy exits.
- A name in a command goes to the host unchanged. The host finds it in its
  `PATH`. Canopy cannot see the host folders, so it does not check the name.
- To find a default terminal, Canopy runs
  `flatpak-spawn --host test -x /usr/bin/<name>` for each name in the list.
  These checks show in the command log too.
- File manager and default program use the portals from the sandbox.

Command log:

- Each start is one record with `program`, `cwd` and `args`, after the same
  masking as Git records. `ok` means that the program started; Canopy does
  not wait for it to end. A program that cannot start is `notStarted`, with
  the reason in `stderr`.
- The log shows the arguments of the editor and terminal commands as the
  user typed them, and the program as typed or as found in `PATH`. A secret
  in a command shows there. The log is in memory only.
- File manager and default program are OS calls, not processes. The log
  shows them as `reveal <path>` and `open <path>`.
- In the Flatpak, the log shows the host program, not `flatpak-spawn`.

Limit: the backend cannot check that `command` really comes from the
user's setting. A changed web view could ask for any program on the
user's system. It cannot run a program from the repository or use a shell.

Frontend:

- `settings.terminalCommand` and `settings.editorCommand`
  (`src/lib/stores/settings.svelte.ts`) are kept in local storage
  (`canopy.terminalCommand`, `canopy.editorCommand`) as typed. The settings
  dialog (`SettingsDialog.svelte`, opened from the status bar) edits them.
  An empty value is removed. `settings.hasEditor` is true when the editor
  command is not empty. The Editor entries of all menus show only then.
- `RepoActions.openIn(target, path, repo)` calls `open_in` and gives the
  command that goes with the target (`commandFor` in `src/lib/openIn.ts`:
  the editor command for `editor`, the terminal command for `terminal`,
  nothing for the others). It is not a Git action: it does not set `busy`.
  If it fails, the error bar of the repository shows the full message of
  the backend.
- The menus are built by `repoEntries` (toolbar), `fileMenuItems` (files) and
  `worktreeEntries` (worktrees) in `src/lib/openIn.ts`. The file manager
  label is "Finder" (macOS), "Explorer" (Windows) or "File manager".
- `FileTree` has the prop `menuItems(file)`. It opens `ContextMenu` on right
  click, on the Menu key and on Shift+F10. A right click inside a selection
  keeps the selection. `ContextMenu` stops the keydown events that it gets,
  so a key like Delete does not reach the owner of the tree. The Changes
  view turns the entries off for a deleted file. The trees of the commit
  details open the file in the working tree, not the version of the commit.

### Reads

Reads use the `git` CLI for now. On a repository with 54,000 commits and a
commit-graph file, the first page of `git log --date-order` takes about
0.1 s. Add `gix` or `git2` only when a measured read path is too slow.

## Layout

```
src-tauri/
  src/git/        Git layer: CLI wrapper, status, log, diff, refs, config, command observer (no Tauri imports)
  src/git/ops/    Command layer: the only place that changes a repository
  src/git/askpass.rs  Askpass bridge (socket server and the askpass client mode)
  src/prompts.rs  Shows askpass prompts in the UI
  src/journal.rs  Mutation journal files
  src/command_log.rs  Sends command records to the frontend
  src/repos/      Repository list and open tabs, saved as JSON (no Tauri imports)
  src/commands/   Tauri command handlers (thin)
  src/state.rs    State shared by the commands
  src/open.rs     "Open in": path check, command splitting, program starts
  capabilities/   Tauri permission sets
src/
  lib/api/        Typed wrappers around `invoke`
  lib/components/ Svelte components
  lib/stores/     Shared state (runes)
  lib/*.ts        Pure helpers (tabs, path display), with unit tests
  styles/         Global CSS and design tokens (light and dark)
docs/             Design notes and decisions
```
