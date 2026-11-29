# Canopy

Canopy is a fast and focused Git client for Windows, macOS and Linux.
Its goals are speed, a polished user interface and a small set of features.

## Status

Canopy is in early development. It is not ready for daily use.

Canopy can do these things now:

- Keep a list of the repositories on your computer.
- Add one repository with **Open Repository…** (Cmd+O on macOS, Ctrl+O on
  Windows and Linux).
- Add all repositories in a folder with **Scan Folder…**.
- Show the current branch of each repository.
- Open repositories in tabs. Canopy opens the same tabs again at the next start.
- Show the commit history of the current branch, with branches and tags.
- Show the message, author, parents and changed files of a commit.
- Show the diff of a changed file, inline or side by side.
- Stage and unstage files, hunks and single lines. Discard changes.
- Commit and amend. Hooks and commit signing work as in the terminal.
- Show local branches, remote branches and tags in the sidebar. Local
  branches show how many commits they are ahead of or behind their upstream.
- Check out, create, rename and delete branches. Check out a remote branch
  as a new tracking branch. Check out a tag (detached `HEAD`).
- Show the remotes of a repository with their fetch and push URLs.
- Fetch, pull and push, with progress and Cancel. Force push always uses
  `--force-with-lease`.
- Answer password, passphrase and host-key prompts from Git and SSH in a
  dialog. Canopy does not save the answers.
- Clone a repository and create a new repository.
- Merge a branch into the current branch. Cherry-pick, revert and reset a
  commit from the history.
- Stash changes, and apply, pop and drop stashes.
- Create, open and remove worktrees.
- Show the history of one file, also across renames.
- Show the blame of a file: the commit, author and date of each line.
- Resolve merge, cherry-pick and revert conflicts in a 3-way editor. Then
  continue or abort.
- Show every Git command that Canopy runs in the command log
  (Cmd+Shift+L on macOS, Ctrl+Shift+L on Windows and Linux).
- Show the Git setup of a repository: identity, signing, SSH, credential
  helpers and hooks, with the file that sets each value.

Canopy does not have accounts or telemetry. It connects only to the remotes
of your repositories.

| Platform | Status  |
| -------- | ------- |
| macOS    | Planned |
| Windows  | Planned |
| Linux    | Planned |

## Installation

Canopy needs Git 2.34 or later on your `PATH`.

No release is available yet. To try Canopy, build it from source.
Refer to [Development setup](#development-setup).

## Development setup

### Prerequisites

- Rust (stable). Install it with [rustup](https://rustup.rs).
- Node.js 20 or later.
- pnpm.
- Git 2.34 or later, available on your `PATH`.
- The Tauri system dependencies for your platform. Refer to the
  [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

### Run the app

1. Install the frontend dependencies:

   ```sh
   pnpm install
   ```

2. Start the app in development mode:

   ```sh
   pnpm tauri dev
   ```

### Build the app

Run this command to make a production bundle:

```sh
pnpm tauri build
```

### Test the app

Run these commands in the repository root:

```sh
pnpm lint
pnpm check
pnpm test
```

Run these commands in `src-tauri/`:

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

## Repository layout

| Path                      | Content                                          |
| ------------------------- | ------------------------------------------------ |
| `src-tauri/src/git/`      | Git layer: the `git` CLI wrapper and Git errors. |
| `src-tauri/src/git/ops/`  | Command layer: all changes to a repository.      |
| `src-tauri/src/repos/`    | The saved repository list and open tabs.         |
| `src-tauri/src/commands/` | Tauri command handlers.                          |
| `src/`                    | Frontend: Svelte components, state and styles.   |
| `docs/`                   | Design notes and decisions.                      |

Read [docs/architecture.md](docs/architecture.md) for more information.
Read [docs/roadmap.md](docs/roadmap.md) for the planned features and known bugs.

## Contribute

Contributions are welcome.
Read [AGENTS.md](AGENTS.md) before you make a change.
It gives the conventions for code, tests and commits.

## License

Canopy uses the MIT license. Refer to [LICENSE](LICENSE).
