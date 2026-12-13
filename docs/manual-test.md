# Manual test on Windows and Linux

Canopy is tested by hand on macOS only. This checklist is for testers on
Windows and Linux. It takes about 45 minutes.

Do the steps in sequence. Each step gives the expected result. Write down
**pass**, **fail** or **skipped** for each step. Then send the result with the
[platform test report form](https://github.com/Plebo13/canopy/issues/new?template=platform_test_report.yml).
For each failed step, also open a
[bug report](https://github.com/Plebo13/canopy/issues/new?template=bug_report.yml).

The step numbers (1 to 14) are the same in the report form.

## Before you start

You need:

- A computer with Windows 10 or 11, or with a Linux desktop.
- Git 2.34 or later on your `PATH`. Run `git --version` to check.
- Your Git identity (`user.name` and `user.email`). Use your normal Git setup.
  Do not change it for this test.
- A text editor.
- An empty, private test repository on a Git host (for example GitHub,
  GitLab or Codeberg). You must have SSH and HTTPS access to it. Do not use a
  repository with important data.

Read the [known bugs](roadmap.md#known-bugs) first. Do not report them again.

### Make the local test repositories

Run these commands in a terminal. On Windows, use **Git Bash**.

```sh
mkdir -p "$HOME/canopy tests"
cd "$HOME/canopy tests"
git init -b main second-repo
git init -b main canopy-test
cd canopy-test
printf 'line 1\nline 2\nline 3\n' > notes.txt
git add notes.txt
git commit -m "Add notes"
git switch -c feature
printf 'line 1\nfeature line\nline 3\n' > notes.txt
git commit -am "Change line 2 on feature"
git switch main
printf 'line 1\nmain line\nline 3\n' > notes.txt
git commit -am "Change line 2 on main"
```

The folder name `canopy tests` has a space. This is intentional.

The Flatpak can open repositories in your home folder only. The commands above
put the test repositories there.

### Open the command log

The command log shows each Git command that Canopy runs. Press
**Ctrl+Shift+L** to show or hide it. If a step fails, copy the lines of the
failed command into your report. Remove tokens, passwords and private URLs
first.

## Notes for each platform

Read the [Installation](../README.md#installation) section of the README for
the install steps. The bundles are not signed. The README tells you how to
continue when the system shows a warning.

### Windows

- Windows SmartScreen shows **Windows protected your PC** when you start the
  installer. Refer to the [Windows](../README.md#windows) install steps.
- Test the MSI or the NSIS installer (`-setup.exe`). Write down which one you
  used. If you have time, test the other one on a second computer.
- Git for Windows normally has a credential helper (Git Credential Manager).
  Step 6 tells you how to turn it off for the test repository only.

### Linux

- The AppImage must be executable before it can start. Run
  `chmod +x Canopy_*.AppImage`. Refer to the [Linux](../README.md#linux)
  install steps.
- The Flatpak does not contain Git. It runs the Git of your computer (the
  host). Git 2.34 or later must be installed on the host. Refer to
  [flatpak/README.md](../flatpak/README.md).
- Write down the name and version of your distribution and of your desktop
  environment (for example Ubuntu 24.04 with GNOME 46).

## Steps

### 1. Install and first start

1. Download the bundle for your system from the
   [Releases page](https://github.com/Plebo13/canopy/releases).
2. Install it. Use the README steps for your system.
3. Start Canopy from the start menu or the application menu.

Expected result:

- The installer or the package manager completes without an error.
- Canopy is in the start menu or the application menu, with its icon.
- The window opens. The tab **Repositories** shows **No repositories yet.**
- The status bar at the bottom shows your Git version.
- No terminal window opens.

### 2. Open a repository and scan a folder

1. Click **Open Repository…** (or press Ctrl+O).
2. Select the folder `canopy tests/canopy-test`.
3. Click the tab **Repositories**.
4. Click **Scan Folder…**. Select the folder `canopy tests`.

Expected result:

- After step 2, `canopy-test` opens in a new tab. The center of the toolbar
  shows `canopy-test` and the branch `main`.
- **All Commits** shows 3 commits. The graph shows the branches `main` and
  `feature`.
- After step 4, Canopy shows **Found 2 repositories, 1 new.**
- The list shows `canopy-test` and `second-repo`.
- Close Canopy and start it again. The same tabs open again.

### 3. Stage and discard

1. In a text editor, add the line `line 4` at the end of
   `canopy tests/canopy-test/notes.txt`. Save the file.
2. In the same folder, make a new file with the name `naïve file.txt`.
   Type some text in it and save it.
3. In Canopy, click **Local Changes** in the sidebar.
4. Select `notes.txt` in the tree **Unstaged**.
5. Click **Stage all** in the tree **Unstaged**. Then click **Unstage all**
   in the tree **Staged**.
6. Point to `notes.txt` in the tree **Unstaged**. Click the discard button
   (↺). Click **Discard** in the dialog.
7. Do step 6 again for `naïve file.txt`. Select the check box in the
   dialog. Click **Discard and delete**.

Expected result:

- Both files show in the tree **Unstaged**. The name `naïve file.txt` shows
  correctly, not as `na\303\257ve file.txt`.
- The diff of `notes.txt` shows one added line (`line 4`). It shows the same
  change as `git diff` in Git Bash or a terminal. On Windows, check that the
  line ends do not make Canopy mark more lines than `git diff` does.
- **Stage all** moves both files to **Staged**. **Unstage all** moves them
  back.
- Each discard asks for a confirmation first. The dialog names the file.
- After step 6, `notes.txt` has 3 lines again. After step 7,
  `naïve file.txt` is deleted. **Local Changes** shows no changes.

### 4. Commit

1. Add the line `line 4` to `notes.txt` again. Save the file.
2. In **Local Changes**, stage `notes.txt`.
3. In the commit box, type the subject `Add line 4`.
4. Click **Commit 1 file** (or press Ctrl+Enter).

Expected result:

- **Local Changes** shows no changes.
- In **All Commits**, `Add line 4` is the first commit, with your name.
- The command log shows `git commit` with exit code 0.
- If you use commit hooks or commit signing, they work as in the terminal.

### 5. Fetch, pull and push over SSH

1. Run this command in Git Bash or a terminal. Replace `SSH_URL` with the SSH
   URL of your test repository on the Git host.

   ```sh
   git -C "$HOME/canopy tests/canopy-test" remote add origin SSH_URL
   ```

2. In Canopy, click **Push** in the toolbar.
3. On the website of your Git host, add the line `line 5` at the end of
   `notes.txt` on `main`. Commit the change. Do not change line 2.
4. In Canopy, click **Fetch**.
5. Click **Pull**.

Expected result:

- If SSH does not know the host yet, Canopy shows **Confirm the connection**
  with the host key. Click **Accept and connect** only if the fingerprint is
  correct.
- If your SSH key has a passphrase and no SSH agent has the key, Canopy shows
  **Git asks for input**. Type the passphrase and click **Send**.
- If an SSH agent has the key, no prompt shows. This is correct.
- The push completes. The Git host shows the branch `main` with 4 commits.
- After **Fetch**, the **Pull** button shows `1↓` (1 commit behind).
- After **Pull**, the commit from step 3 is the first commit in
  **All Commits**.
- No terminal window opens. No prompt shows outside Canopy.

### 6. Fetch, pull and push over HTTPS (askpass)

Git asks for the password through Canopy (askpass).

1. Run these commands. Replace `HTTPS_URL` with the HTTPS URL of your test
   repository. The second command turns off all credential helpers for this
   test repository only. Your global Git config does not change.

   ```sh
   git -C "$HOME/canopy tests/canopy-test" remote set-url origin HTTPS_URL
   git -C "$HOME/canopy tests/canopy-test" config --local credential.helper ""
   ```

2. In Canopy, click **Fetch**.
3. Type your user name. Click **Send**.
4. Type your password or access token. Click **Send**. (GitHub and GitLab
   need an access token, not your account password.)
5. Add the line `line 6` at the end of `notes.txt`. Stage and commit it in
   Canopy (refer to step 4). Click **Push**. Answer the prompts again.
6. Click **Fetch** again. Click **Cancel** in the prompt.
7. Click **Fetch** again. Type a wrong password.

Expected result:

- Canopy shows the dialog **Git asks for input** for the user name and for
  the password. The password field hides the text.
- No terminal window and no other window asks for the password.
- Fetch and push complete. The Git host shows the new commit.
- After **Cancel**, the fetch stops. Canopy shows no password.
- With a wrong password, Canopy shows the error message from Git.
- The command log does not show the password or the token.

### 7. Create and delete a branch

1. Click **Branch** in the toolbar.
2. Type `test/qa-branch` as the branch name. Keep **Check out the new branch**
   selected. Click **Create**.
3. Click the branch name in the center of the toolbar. Select `main`.
4. In the sidebar, right-click `test/qa-branch` (or select it and press the
   Menu key). Click **Delete…**. Click **Delete** in the dialog.

Expected result:

- After step 2, the toolbar shows `test/qa-branch`. The sidebar shows the
  branch in a folder `test`.
- After step 3, the toolbar shows `main`.
- The delete dialog asks for a confirmation and names the branch.
- After step 4, the branch is not in the sidebar. The branch on the Git host
  does not change.

### 8. Stash

1. Change `notes.txt` in a text editor. Save the file.
2. Click **Stash** in the toolbar. Type the message `qa stash`. Click
   **Stash**.
3. In the sidebar, right-click the stash under **Stashes**. Click
   **Pop (apply and drop)**.
4. Do step 2 again. Right-click the stash. Click **Drop…**. Click **Drop** in
   the dialog.

Expected result:

- After step 2, **Local Changes** shows no changes. **Stashes** shows
  `qa stash`.
- After step 3, the change is back in `notes.txt`. **Stashes** is empty.
- **Drop…** asks for a confirmation first. After step 4, the stash is gone
  and the change is lost.

### 9. Merge conflict in the merge editor, then abort

1. Make sure that `main` is the current branch and that **Local Changes** is
   empty.
2. In the sidebar, right-click the branch `feature`. Click
   **Merge into main**.
3. In **Local Changes**, select `notes.txt`.
4. Click **Merge in Canopy**.
5. In the merge editor, click **Take left**. Then click **Take right**.
6. Click **Resolve**.
7. In the banner at the top, click **Abort merge**. Click **Abort merge** in
   the dialog.

Expected result:

- After step 2, a banner at the top says that Canopy merges `feature` into
  `main` and that 1 conflict is open. The banner has **Continue merge** and
  **Abort merge**.
- After step 3, two cards show the change of each side (`main` and
  `feature`).
- The merge editor shows `main` on the left, `feature` on the right and the
  result below.
- After step 5, the result has both lines, in this order: `main line`, then
  `feature line`.
- After step 6, the editor closes. `notes.txt` is in **Staged**.
- The abort dialog asks for a confirmation first. After step 7, the banner is
  gone. `notes.txt` has `main line` again. **Local Changes** shows no changes.

### 10. Blame

1. Click **All Commits** in the sidebar. Select the commit `Add line 4`.
2. Click the tab **Changes**. Select `notes.txt`.
3. Click the blame button in the diff header.

Expected result:

- The tab **Blame** (with the short hash of the commit) shows each line of
  `notes.txt` with the commit, the author and the date.
- The line `line 4` shows the commit `Add line 4`.

### 11. Open in (file manager and terminal)

1. Click **Open in** in the toolbar. Click **Explorer** (Windows) or
   **File manager** (Linux).
2. Click **Open in** again. Click **Terminal**.
3. In **Local Changes**, make a change to `notes.txt`. Right-click `notes.txt`.
   Click **Show in Explorer** or **Show in File manager**.

Expected result:

- Step 1 opens the folder `canopy-test` in the file manager.
- Step 2 opens a terminal in the folder `canopy-test`. On Windows, this is
  Windows Terminal, or `cmd` when Windows Terminal is not installed. On Linux,
  this is your default terminal (`x-terminal-emulator`) or the first terminal
  that Canopy finds.
- Step 3 opens the folder and selects `notes.txt`.
- The command log shows each program that Canopy starts.
- If no terminal opens, write down the name of your terminal program. You can
  set a terminal command in **Settings** in the status bar.

### 12. Theme switch

1. In the status bar, click **Dark**.
2. Click **Light**.
3. Click **System**. Change the light or dark mode of your system.
4. Close Canopy and start it again.

Expected result:

- Each button changes the colours at once. All text is easy to read.
- With **System**, Canopy follows the mode of your system.
- After the start, Canopy uses the same theme as before.

### 13. Keyboard shortcuts (Ctrl+W, Ctrl+Tab)

1. Open `canopy-test` and `second-repo` in tabs.
2. Press **Ctrl+Tab** three times.
3. Press **Ctrl+Shift+Tab**.
4. Select the tab `second-repo`. Press **Ctrl+W**.
5. Press **?** (or **Ctrl+/**) to show the list of shortcuts. Press it again.

Expected result:

- **Ctrl+Tab** selects the next tab. After the last tab, it selects the tab
  **Repositories**.
- **Ctrl+Shift+Tab** selects the previous tab.
- **Ctrl+W** closes only the tab `second-repo`. The window stays open.
- The list of shortcuts opens and closes. It shows Ctrl (not ⌘) in each
  shortcut.

### 14. Uninstall

1. Close Canopy.
2. Remove Canopy:
   - Windows: open **Settings**, **Apps**, **Installed apps**. Find
     **Canopy**. Click **Uninstall**.
   - Debian and Ubuntu: find the package name with `dpkg -l | grep -i canopy`.
     Then run `sudo apt remove <package-name>`.
   - Fedora: find the package name with `rpm -qa | grep -i canopy`. Then run
     `sudo dnf remove <package-name>`.
   - AppImage: delete the AppImage file.
   - Flatpak: run `flatpak uninstall --user dev.canopy.app`.
3. Look for the folder with the saved data of Canopy:
   - Windows: `%APPDATA%\dev.canopy.app`
   - Linux: `~/.local/share/dev.canopy.app`
   - Flatpak: `~/.var/app/dev.canopy.app`

Expected result:

- Canopy is not in the start menu or the application menu.
- The folder `canopy tests` and its repositories do not change.
- Write down if the data folder is still there. This is not a failure.

## After the test

- Delete the folder `canopy tests` if you do not need it.
- Delete the test repository on the Git host if you do not need it.
- Send the result with the
  [platform test report form](https://github.com/Plebo13/canopy/issues/new?template=platform_test_report.yml).
  Give your system, the install type and the output of `git --version`. For
  each failed step, give what you did, what you expected and what happened.
