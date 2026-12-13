# Contributing to Canopy

Thank you for your interest in Canopy.
This guide tells you how to set up, pick an issue and send a pull request.

[AGENTS.md](AGENTS.md) holds the rules for code, tests, commits and security.
Read it before you make a change.
This guide does not copy those rules.

## Set up

Follow the steps in the README section
[Development setup](README.md#development-setup).

## Run the checks

Run all checks for the part you changed before you open a pull request.

Run these commands in `src-tauri/`:

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

Run these commands in the repository root:

```sh
pnpm lint
pnpm check
pnpm test
```

All checks must pass.
Do not skip a test or make a test weaker to get a pass.

## One issue = one change

Each issue gets one focused change.
Each pull request closes one issue.
Do not add other changes to the same pull request.
If you find another problem, open a new issue for it.

## Claim an issue

1. Find an open issue that you want to work on.
2. Write a comment on the issue to say that you want to work on it.
3. Wait until a maintainer assigns the issue to you.
4. Start work after the assignment.

If you cannot finish the work, write a comment on the issue.
A maintainer then assigns the issue to a different person.

## Branch and commit rules

- Make a new branch for each issue. Do not work on `main`.
- Make small, focused commits.
- Start each commit subject with a verb in the imperative form.
  For example: `Add hunk staging`.
- Keep each commit subject under 72 characters.
- Do not commit generated bundles, secrets or local configuration.
- Do not add a dependency without a short reason in the pull request.

## Send a pull request

1. Push your branch to your fork.
2. Open a pull request against `main`.
3. Link the issue in the description. For example: `Closes #123`.
4. List the checks that you ran, and show that they passed.
5. Write the operating system that you tested on.
6. Update the README and the documents in `docs/` when your change affects them.

A maintainer reviews your pull request and can ask for changes.
Only the maintainers merge pull requests.

## What is out of scope

Some features are not part of Canopy now.
Read the section "Scope" in [AGENTS.md](AGENTS.md#scope-what-canopy-does-and-doesnt-do-for-now).
The section "Later" in [docs/roadmap.md](docs/roadmap.md#later-not-in-this-round)
lists work that is planned for a later round.

Open a discussion before you start work on a feature that is out of scope.
A pull request for such a feature will not be merged without a maintainer decision.

## Where to ask

Ask questions in
[GitHub Discussions](https://github.com/Plebo13/canopy/discussions).
Use a GitHub issue for a bug report or a task.
