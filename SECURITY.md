# Security policy

## Supported versions

Canopy is in early development. Only the latest 0.x release gets security
fixes. Update to the latest release before you report a problem.

## Report a vulnerability

Do not open a public issue for a security problem.
Use GitHub private vulnerability reporting:

1. Open the [Security tab](https://github.com/Plebo13/canopy/security) of the
   repository.
2. Click **Report a vulnerability**.
3. Fill in the form and submit it.

Only the maintainers can read your report.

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

Please give us time to fix the problem before you tell other people about it.

## Sensitive areas

These areas are the most sensitive. A report about one of them is very
valuable:

- Credentials and the askpass bridge, which answers password, passphrase and
  host-key prompts from Git and SSH.
- Process spawning and argument building, where Canopy starts `git` and other
  programs.
- Masking of URLs and secrets in the command log and in error messages.
- Parsing of untrusted Git output, for example from a cloned repository.

Refer to [docs/architecture.md](docs/architecture.md) for the design of these
areas.
