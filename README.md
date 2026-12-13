# Canopy

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/history-dark.png">
    <img src="docs/images/history-light.png" alt="The Canopy window with the commit history of a demo repository. A graph, branches and tags are on the left. The commit list and the changed files of the selected commit are on the right." width="900">
  </picture>
</p>

Canopy is a fast and focused Git client for Windows, macOS and Linux.
Its goals are speed, a polished user interface and a small set of features.

## Status

Canopy is in early development. It is not ready for daily use.
Version 0.1.0 is a pre-release.

Canopy can do these things now:

- Keep a list of the repositories on your computer.
- Add one repository with **Open Repository…** (Cmd+O on macOS, Ctrl+O on
  Windows and Linux).
- Add all repositories in a folder with **Scan Folder…**.
- Show the current branch of each repository.
- Open repositories in tabs. Canopy opens the same tabs again at the next start.
- Use the toolbar for Fetch, Pull, Push, Stash and a new branch. Pull and
  Push show how many commits the current branch is behind or ahead. The
  repository name and the current branch are in the center. Choose the branch
  to check out another local branch.
- Use the sidebar entries **Local Changes** and **All Commits** to switch
  between the changes and the history. Drag the borders of the sidebar, the
  commit list and the file tree of a commit to resize them. Canopy saves the
  sizes.
- Show the commit history with branches and tags. A graph on the left of the
  list draws one coloured lane for each line of descent, with merge and fork
  lines. A merge commit has a ring, other commits have a dot. The buttons
  **All branches** and **Current branch** above the list choose which
  commits to show. Canopy remembers the choice.
- Show the subject, the author, the short hash and the date of each commit in
  columns with a header. Use the tab **Commit** to read the metadata, the parents and the
  full message. Use the tab **Changes** to see the changed files as a tree
  and the diff of the selected file. Use the tab **File Tree** to browse all
  files of the commit. Open a folder to load it. Select a file to read it
  with line numbers and syntax colours. The buttons copy the path or open the
  history or the blame of the file. A binary file shows only its size. The
  tab keeps the open folders and the selected file when you select another
  commit.
- Show the diff of a changed file, inline or side by side. Use the icon
  buttons in the diff header to switch the layout or to open the history or
  the blame of the file.
- Show the changes as two file trees, Unstaged and Staged, with the diff on
  the right and the commit box below the diff. Switch each tree to a list.
  Select a folder to stage or unstage all files in it. Drag the borders of
  the trees to resize them.
- Stage and unstage files, folders, hunks and single lines. Discard changes.
- Commit and amend. Hooks and commit signing work as in the terminal.
- Show local branches, remote branches and tags in the sidebar. A branch
  name with `/` in it goes into a folder. Collapse a folder with a click on its
  arrow, with Enter or with the Left arrow key. Canopy remembers the collapsed
  folders of each repository. Local branches show how many commits they are
  behind (`1↓`) and ahead (`2↑`) of their upstream.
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
- Resolve merge, cherry-pick and revert conflicts in a merge editor. It shows
  ours on the left, theirs on the right and the editable result below.
  Take one side or both for each conflict. Then continue or abort.
- Show a banner while a merge, cherry-pick or revert is stopped on conflicts.
  It names the branches and counts the conflicts. For a conflicted file, two
  cards show the branch, the change and the last commit of each side. Use
  a whole side, open the merge editor, or open your merge tool.
- Show code in colour in diffs, in blame and in the merge editor. This works
  for JavaScript, TypeScript, Rust, Python, JSON, CSS, HTML, Markdown, YAML,
  C, C++, Java and Go. Other files show as plain text. Turn it off with
  "Syntax highlighting" in the status bar.
- Open the repository or a file in other programs. Use **Open in** in the
  toolbar for the file manager, a terminal or your editor. Right-click a file
  (or press the Menu key) to show it in the file manager, open it in your
  editor or open it with the default app of your system. Right-click a
  worktree in the sidebar to open its folder. Set the terminal command and
  the editor command in **Settings** in the status bar. The editor entries show
  only when an editor command is set. Canopy refuses to open a program or a
  script with the default app. Each start shows in the command log.
- Show every Git command that Canopy runs in the command log
  (Cmd+Shift+L on macOS, Ctrl+Shift+L on Windows and Linux).
- Run the primary actions with the keyboard. Press `?` or Cmd+/ (Ctrl+/ on
  Windows and Linux) to see the list of shortcuts.
- Show the Git setup of a repository: identity, signing, SSH, credential
  helpers and hooks, with the file that sets each value.

Canopy does not have accounts or telemetry. It connects only to the remotes
of your repositories.

To report a security problem, refer to [SECURITY.md](SECURITY.md).

The release workflow builds bundles for macOS, Windows and Linux. Only macOS
is tested by hand. Nobody has tested Windows and Linux by hand yet. Automatic
tests run on all three platforms. Refer to the bug list in
[docs/roadmap.md](docs/roadmap.md#known-bugs).

| Platform | Bundles | Tested by hand |
| -------- | ------- | -------------- |
| macOS    | Built   | Yes            |
| Windows  | Built   | No             |
| Linux    | Built   | No             |

Do you use Windows or Linux? Help us test Canopy. Follow the steps in
[docs/manual-test.md](docs/manual-test.md) and send the result.

## Try it and give feedback

Canopy is young. Your feedback helps more than anything else right now.

- **Releases:** get a bundle from the
  [Releases page](https://github.com/Plebo13/canopy/releases). Refer to
  [Installation](#installation).
- **Platform test report:** tell us if Canopy works on your system. Use the
  [platform test report form](https://github.com/Plebo13/canopy/issues/new?template=platform_test_report.yml).
  The steps are in [docs/manual-test.md](docs/manual-test.md).
- **Discussions:** ask a question, share an idea or show your setup in
  [Discussions](https://github.com/Plebo13/canopy/discussions).

Do you want to know what comes next? Read [docs/roadmap.md](docs/roadmap.md).
Do you want to fix a bug or write a feature? Read
[CONTRIBUTING.md](CONTRIBUTING.md).

## Installation

Canopy needs Git 2.34 or later on your `PATH`.

Download a bundle from the
[Releases page](https://github.com/Plebo13/canopy/releases).
The board publishes each release. No release is available until then.
To try Canopy before that, build it from source.
Refer to [Development setup](#development-setup).

| Platform | Bundles                                              |
| -------- | ---------------------------------------------------- |
| macOS    | DMG for Apple Silicon (`aarch64`) and Intel (`x64`). |
| Windows  | MSI and NSIS installer (`-setup.exe`).               |
| Linux    | `.deb`, `.rpm`, `.AppImage` and `.flatpak` (x86_64). |

The bundles are **not signed**. There is no Apple Developer account and no
Windows code-signing certificate. macOS and Windows show a warning when you
open Canopy for the first time. The steps below remove the warning.

Each release also has a file named `SHA256SUMS.txt`.
Use it to check that your download is complete and unchanged.

### macOS

1. Download the DMG that matches your Mac.
   Choose `aarch64` for Apple Silicon and `x64` for Intel.
2. Open the DMG. Drag **Canopy** to the **Applications** folder.
3. Open **Canopy** from the **Applications** folder.
   macOS shows a message that it cannot check the developer of the app.
   Click **Done**.
4. Open **System Settings**, then **Privacy & Security**.
5. Scroll to the **Security** section. Click **Open Anyway** next to Canopy.
6. Enter your password. Click **Open**.

The macOS bundles have an ad-hoc signature. It has no developer identity, so
macOS still shows the message in step 3.

The 0.1.0 bundles have no signature for the app bundle. For these bundles,
macOS says that Canopy is damaged, and **Open Anyway** does not appear. You
must remove the quarantine flag. Run this command in a terminal:

```sh
xattr -dr com.apple.quarantine /Applications/Canopy.app
```

You can also use this command if a later bundle says that Canopy is damaged.

### Windows

1. Download the MSI or the NSIS installer (`-setup.exe`).
2. Run the installer.
   Windows SmartScreen shows the message **Windows protected your PC**.
3. Click **More info**.
4. Click **Run anyway**.
5. Follow the steps of the installer.

### Linux

Install the bundle for your distribution:

- Debian and Ubuntu: `sudo apt install ./Canopy_*.deb`
- Fedora: `sudo dnf install ./Canopy-*.rpm`
- Other distributions: make the AppImage executable and run it.

  ```sh
  chmod +x Canopy_*.AppImage
  ./Canopy_*.AppImage
  ```

- Flatpak: install `Canopy-x86_64.flatpak`. The Flatpak runs the Git of your
  computer, so it has no sandbox. Refer to [flatpak/README.md](flatpak/README.md)
  for the steps and the permissions.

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

### Make a release

The workflow `.github/workflows/release.yml` builds the release bundles.

1. Set the same version in these files:
   - `package.json`
   - `src-tauri/tauri.conf.json`
   - `src-tauri/Cargo.toml` and `src-tauri/Cargo.lock`
   - the `<releases>` block of `flatpak/dev.canopy.app.metainfo.xml`. Add a
     `<release>` with the version and the `date` (`YYYY-MM-DD`). Set
     `type="development"` for a pre-release. The date of a pull request is a
     placeholder. Change it to the day of the tag.
2. Push a tag that names the version, for example `v0.1.0`.
3. The workflow builds all bundles. It creates a **draft** release with the
   bundles and `SHA256SUMS.txt`. The draft is a **pre-release** when the
   version is below 1.0.0 (for example `v0.1.0`) or the tag has a suffix (for
   example `v1.2.0-rc.1`).
4. Check the draft. Then publish it on GitHub.

The workflow stops when the tag does not match the version in `package.json`,
`src-tauri/tauri.conf.json` or `src-tauri/Cargo.toml`. It also stops when the
metainfo file is not valid, for example when the release has no `date`. It does
not check the version in the metainfo file. Check it yourself. The build uses
`--locked`, so it stops when `Cargo.lock` has an old version.

To test the build without a release, start the workflow by hand
(**Actions**, **Release**, **Run workflow**) or open a pull request that
changes the workflow. The bundles are then workflow artifacts. No release is
created.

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

To test the app by hand or to make screenshots, use a demo repository.
Run this command in the repository root (macOS, Linux):

```sh
sh scripts/demo-repo.sh
```

The script makes a new repository in a temp folder and shows its path on the
last line. Open that folder in Canopy. The repository has a history with
several branches, merges, tags and a stash. It stops in a merge with conflicts
in 3 files. To get changes that are not staged and no merge, add
`--no-conflict`. All authors and emails are made up. The script does not read
or change your Git config and does not use the network. When you do not need
the repository, remove its temp folder.

## Repository layout

| Path                      | Content                                          |
| ------------------------- | ------------------------------------------------ |
| `src-tauri/src/git/`      | Git layer: the `git` CLI wrapper and Git errors. |
| `src-tauri/src/git/ops/`  | Command layer: all changes to a repository.      |
| `src-tauri/src/repos/`    | The saved repository list and open tabs.         |
| `src-tauri/src/commands/` | Tauri command handlers.                          |
| `src/`                    | Frontend: Svelte components, state and styles.   |
| `docs/`                   | Design notes and decisions.                      |
| `scripts/`                | Helper scripts, for example the demo repository. |

Read [docs/architecture.md](docs/architecture.md) for more information.
Read [docs/roadmap.md](docs/roadmap.md) for the planned features and known bugs.

## Contribute

Contributions are welcome.
Read [CONTRIBUTING.md](CONTRIBUTING.md) to learn how to set up, pick an issue
and send a pull request.
Read [AGENTS.md](AGENTS.md) for the conventions for code, tests and commits.

## License

Canopy uses the MIT license. Refer to [LICENSE](LICENSE).
