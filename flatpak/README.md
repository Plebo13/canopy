# Canopy Flatpak

This folder holds the Flatpak package of Canopy.

| File                          | Use                                          |
| ----------------------------- | -------------------------------------------- |
| `dev.canopy.app.yml`          | The manifest. It builds Canopy from source.  |
| `dev.canopy.app.desktop`      | The entry in the application menu.           |
| `dev.canopy.app.metainfo.xml` | The AppStream data (name, summary, license). |

The Flatpak runs the Git of your computer, not a Git inside the Flatpak.
Refer to [architecture.md](../docs/architecture.md#flatpak) for the design.

Canopy does not publish this Flatpak to Flathub. The release workflow builds
a `.flatpak` bundle. The bundle is not signed.

## Permissions

The manifest has these `finish-args`. Each one has a reason.

| Permission                            | Reason                                                                                                                                                                                                                                                                                                  |
| ------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `--talk-name=org.freedesktop.Flatpak` | Canopy starts Git with `flatpak-spawn --host`. This call needs the session helper of Flatpak. **This permission removes the sandbox.** Any command on the host can run. This is wanted: it makes Git, `ssh`, credential helpers, hooks and signing work as in the terminal (decision 4 in the roadmap). |
| `--filesystem=home`                   | The repositories are in the home folder. Canopy reads them directly. The path must be the same in the sandbox and on the host. Folders outside the home folder do not work.                                                                                                                             |
| `--socket=wayland`                    | Show the window on Wayland.                                                                                                                                                                                                                                                                             |
| `--socket=fallback-x11`               | Show the window on X11 when no Wayland is available.                                                                                                                                                                                                                                                    |
| `--share=ipc`                         | X11 needs shared memory with the display server.                                                                                                                                                                                                                                                        |
| `--device=dri`                        | Let the web view use the graphics card.                                                                                                                                                                                                                                                                 |

The Flatpak does **not** have `--share=network`. Git runs on the host and
uses the network there. Canopy makes no network call of its own.

The prompt for a password works without a permission. Flatpak always shares
`$XDG_RUNTIME_DIR/app/dev.canopy.app/` between the sandbox and the host.
Canopy puts the askpass socket and the askpass script there.

The **build** has `--share=network`. The build downloads the Rust crates
(`cargo --locked`) and the npm packages (`pnpm --frozen-lockfile`).
This is not a permission of the installed app. Flathub does not allow network
access during a build. A Flathub package needs generated source lists. This is
a separate decision.

## Build the Flatpak on your computer

You need a Linux computer with `flatpak` and `flatpak-builder`.

1. Add the Flathub repository:

   ```sh
   flatpak remote-add --if-not-exists --user flathub https://dl.flathub.org/repo/flathub.flatpakrepo
   ```

2. Install the runtime and the SDK extensions:

   ```sh
   flatpak install --user flathub org.gnome.Platform//50 org.gnome.Sdk//50 \
     org.freedesktop.Sdk.Extension.rust-stable//25.08 \
     org.freedesktop.Sdk.Extension.node24//25.08
   ```

3. Build and install Canopy. Run this command in the repository root:

   ```sh
   flatpak-builder --user --install --force-clean build-dir flatpak/dev.canopy.app.yml
   ```

4. Start Canopy:

   ```sh
   flatpak run dev.canopy.app
   ```

## Install the bundle of a release

The release workflow builds `Canopy-x86_64.flatpak`. There is no bundle for
`aarch64` yet.

1. Download `Canopy-x86_64.flatpak` from the release. Check it with
   `SHA256SUMS.txt`.
2. Add the Flathub repository (step 1 above). The bundle needs the GNOME
   runtime from Flathub.
3. Install the bundle:

   ```sh
   flatpak install --user ./Canopy-x86_64.flatpak
   ```

4. Start Canopy from the application menu, or run `flatpak run dev.canopy.app`.

Canopy needs Git 2.34 or later **on the host**.

## Checklist for the board

Do this on a Linux desktop before you publish a release. Use a computer that
has Git, `flatpak` and `flatpak-spawn` on the host. Mark each step.

1. Install the bundle from the draft release. Use the steps above.
2. Run `flatpak info --show-permissions dev.canopy.app`. Check that the list
   has the permissions of the table above and no other permission.
3. Start Canopy. Check that the window opens and that the icon and the name
   show in the application menu.
4. Open a repository in your home folder. Check that the history shows.
5. Open the command log. Check that it shows the Git commands, for example
   `git log`. Check that the commands show Git's arguments only.
6. Make a test repository on an HTTPS remote that asks for a password. The
   remote must be private. Make sure that no credential helper has the
   password. For this test, run
   `git -C <test-repo> config --local credential.helper ''` in a terminal.
   An empty value resets the list of helpers for this repository only. Your
   global Git config does not change. When the test is done, run
   `git -C <test-repo> config --local --unset-all credential.helper` to
   remove the setting.
7. Open the test repository in Canopy. Click **Fetch**.
8. Check that a prompt for the user name or the password shows **in Canopy**.
   No terminal window and no other window may show a prompt.
9. Enter the correct password. Check that the fetch ends without an error.
10. Click **Fetch** again. Enter a wrong password. Check that Canopy shows
    the error of Git.
11. Click **Fetch** again. Click **Cancel** in the prompt. Check that the
    fetch stops and that Canopy shows no password.
12. Start a fetch from a slow remote and click **Cancel**. In a terminal, run
    `pgrep -a git`. Check that no `git` process of the fetch is left.
13. Optional: do steps 7 to 9 for an SSH remote with a passphrase. Check that
    the passphrase prompt shows in Canopy.
14. Open a repository outside the home folder, for example on `/mnt`. This
    is not supported. Write down what Canopy shows.
15. Remove Git from the `PATH` of the host, or use a host without Git. Check
    that Canopy shows the message "Git not found".

Write the result of each step in the issue. Write the Linux distribution and
the Flatpak version, too.
