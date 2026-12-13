# Security policy

## Supported versions

Canopy is in early development. Security fixes go to the `main` branch and
into the next release. Only the latest release gets fixes. If there is no
release yet, use the latest `main`.

## Report a vulnerability

Do not open a public issue, discussion or pull request for a security
problem. Use GitHub private vulnerability reporting:

1. Open the [Security tab](https://github.com/Plebo13/canopy/security) of the
   repository.
2. Click **Report a vulnerability**.
3. Complete the form and send it.

You can also use the
[direct link](https://github.com/Plebo13/canopy/security/advisories/new).

The report is private. Only the repository maintainers and the people they
add to the advisory can read it.

## What to include

- The version of Canopy.
- Your operating system and its version.
- The steps to reproduce the problem.
- The impact: what an attacker can do.

Do not put real tokens, passwords, passphrases or private keys in the report.
Use fake values.

## What to expect

We try to reply in 7 days.
We do not offer a bug bounty.

Give us time to fix the problem before you make it public.

## Sensitive areas

These areas are the most sensitive. A report about one of them is very
valuable:

- Credentials and the askpass bridge, which answers password, passphrase and
  host-key prompts from Git and SSH.
- Process spawning and argument building, where Canopy starts `git`, the
  "Open in" programs and the external merge tool.
- The Git config allow list. Other keys, such as `http.extraHeader`, can hold
  tokens.
- Repository content that the app window shows, for example file names,
  commit messages and diffs. This content can be an injection risk.
- Masking of URLs and secrets in the command log and in error messages.
- Parsing of untrusted Git output, for example from a cloned repository.

Refer to [docs/architecture.md](docs/architecture.md) for the design of these
areas.
