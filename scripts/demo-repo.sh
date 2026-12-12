#!/bin/sh
# Make a demo repository for Canopy screenshots and checks by hand.
#
# Usage:
#   sh scripts/demo-repo.sh                (ends in a merge with 3 conflicts)
#   sh scripts/demo-repo.sh --no-conflict  (no merge; changes are not staged)
#
# The script makes a new repository in a new temp folder and prints its path
# on the last line of standard output. It writes only into that temp folder.
# It does not read or change your Git config: HOME, XDG_CONFIG_HOME and
# GIT_CONFIG_GLOBAL point into the temp folder, and the system config is off.
# All authors and emails are made up. It uses no network.
# Needs Git 2.28 or later. Remove the temp folder when you do not need it.
set -eu

MODE=conflict
case "${1:-}" in
  '') ;;
  --no-conflict) MODE=clean ;;
  -h | --help)
    sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'
    exit 0
    ;;
  *)
    echo "demo-repo.sh: unknown option: $1 (use --help)" >&2
    exit 2
    ;;
esac

ROOT=$(mktemp -d "${TMPDIR:-/tmp}/canopy-demo.XXXXXX")
mkdir -p "$ROOT/home"
export HOME="$ROOT/home"
export XDG_CONFIG_HOME="$ROOT/home/.config"
export GIT_CONFIG_GLOBAL="$ROOT/home/.gitconfig"
export GIT_CONFIG_NOSYSTEM=1
: >"$GIT_CONFIG_GLOBAL"
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY \
  GIT_CONFIG GIT_CONFIG_PARAMETERS GIT_CONFIG_COUNT GIT_TEMPLATE_DIR \
  GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL \
  2>/dev/null || true

REPO="$ROOT/demo-app"
git init -q -b main "$REPO"
cd "$REPO"

# Repository config only. Canopy reads it when it opens the repo, and it has
# priority over your global config, so your name, hooks and signing key do
# not show up in commits that you make in the demo repo.
git config user.name "Robin Demo"
git config user.email "robin.demo@example.com"
git config core.autocrlf false
git config core.hooksPath "$REPO/.git/hooks"
git config commit.gpgsign false
git config tag.gpgsign false
git config merge.conflictStyle diff3
# A fake external merge tool, for the "Merge in external tool" check.
git config merge.tool canopyfake
# shellcheck disable=SC2016 # Git expands $MERGED, not this shell.
git config mergetool.canopyfake.cmd \
  'printf "resolved by the fake merge tool\n" > "$MERGED"'
git config mergetool.canopyfake.trustExitCode true
git config mergetool.keepBackup false

# Fixed dates: from 2025-03-03 09:00 UTC, 3 hours per commit.
T=1740992400
tick() {
  T=$((T + 10800))
  export GIT_AUTHOR_DATE="@$T +0000" GIT_COMMITTER_DATE="@$T +0000"
}
# Made-up authors. The committer is always the repository user.
as() {
  case "$1" in
    ada) GIT_AUTHOR_NAME="Ada Example" GIT_AUTHOR_EMAIL="ada@example.com" ;;
    sam) GIT_AUTHOR_NAME="Sam Sample" GIT_AUTHOR_EMAIL="sam@example.com" ;;
    kim) GIT_AUTHOR_NAME="Kim Placeholder" GIT_AUTHOR_EMAIL="kim@example.com" ;;
    *) GIT_AUTHOR_NAME="Robin Demo" GIT_AUTHOR_EMAIL="robin.demo@example.com" ;;
  esac
  export GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL
}
commit() {
  tick
  git add -A
  git commit -q "$@"
}
merge() {
  tick
  git merge -q --no-ff "$1" -m "Merge branch '$1'"
}
# settings.py with 4 separate places that both sides change.
settings() {
  cat >src/app/core/settings.py <<EOF
"""Settings for the demo app."""

DEFAULT_TIMEOUT = $1
MAX_RETRIES = 3


def greeting(name: str) -> str:
    return $2


def retry_delay(attempt: int) -> float:
    return $3


def log_level() -> str:
    return "$4"
EOF
}

# --- Base project: nested folders, several languages ------------------------
mkdir -p src/app/core src/app/web/components scripts "docs/user guide"
cat >README.md <<'EOF'
# Demo App

A small made-up project to show Canopy.
EOF
cat >src/app/core/main.rs <<'EOF'
// Entry point.
fn main() {
    let greeting = "hello";
    println!("{greeting}, world");
}
EOF
cat >src/app/web/components/Button.tsx <<'EOF'
export function Button(props: { label: string }) {
  return <button type="button">{props.label}</button>
}
EOF
cat >src/app/web/index.ts <<'EOF'
const answer: number = 42
console.log(`answer = ${answer}`)
EOF
cat >src/app/web/styles.css <<'EOF'
body {
  color: #222;
  background: #fafafa;
}
EOF
cat >scripts/build.py <<'EOF'
def build(target: str) -> int:
    print(f"building {target}")
    return 0
EOF
cat >config.yaml <<'EOF'
name: demo-app
version: 1
EOF
cat >"docs/user guide/Read me.md" <<'EOF'
# User guide

A path with spaces.
EOF
settings 30 'f"Hello, {name}"' '1.0 * attempt' info
printf 'Notes for Windows\r\n\r\nline endings: CRLF\r\nstatus: draft\r\n' >windows-notes.txt
cat >src/app/legacy_api.py <<'EOF'
def fetch(path: str) -> str:
    return "legacy:" + path
EOF
as ada
commit -m "Add the base project"

as sam
printf '    // Second change, for Blame.\n' >>src/app/core/main.rs
commit -m "Extend main.rs"

# --- Branches that split and merge (graph lanes) ----------------------------
git switch -q -c feature/search
as ada
printf 'export function search(q: string) {\n  return q.trim()\n}\n' >src/app/web/search.ts
commit -m "Add a search helper"

git switch -q main
git switch -q -c feature/dark-mode
as kim
printf 'body.dark {\n  color: #eee;\n  background: #1e1e1e;\n}\n' >>src/app/web/styles.css
commit -m "Add dark mode colours"

git switch -q feature/search
as ada
printf 'export function search(q: string) {\n  return q.trim().toLowerCase()\n}\n' >src/app/web/search.ts
commit -m "Ignore case in search"

git switch -q main
as sam
printf 'version: 2\n' >>config.yaml
commit -m "Bump the version to 2"
as robin
merge feature/search

git switch -q -c fix/login-timeout
as kim
printf 'TIMEOUT_NOTE = "see settings.py"\n' >scripts/timeout.py
commit -m "Explain the login timeout"

git switch -q feature/dark-mode
as kim
printf 'body.dark a {\n  color: #8ab4f8;\n}\n' >>src/app/web/styles.css
commit -m "Colour links in dark mode"

git switch -q main
as robin
merge feature/dark-mode
merge fix/login-timeout

# Tags: one annotated release tag, one light tag.
tick
git tag -a v0.1.0 -m "Demo App 0.1.0"
git branch release/0.1

# A branch that is not merged, with two "/" in its name.
git switch -q -c feature/ui/new-sidebar
as sam
printf '# Sidebar idea\n\nShow the branches as a tree.\n' >docs/sidebar.md
commit -m "Sketch a new sidebar"
git switch -q main

as ada
printf 'name: demo-app\nversion: 3\n' >config.yaml
commit -m "Bump the version to 3"
git tag v0.2.0-beta

# A stash.
tick
printf 'body {\n  color: #111;\n  background: #fff;\n}\n' >src/app/web/styles.css
git stash push -q -m "Try a lighter background"

# --- Two sides that change the same lines -------------------------------------
git switch -q -c feature/settings
as kim
settings 60 'f"Welcome, {name}"' '2.0 ** attempt' debug
printf 'Notes for Windows\r\n\r\nline endings: CRLF\r\nstatus: final\r\n' >windows-notes.txt
git rm -q src/app/legacy_api.py
commit -m "Tune the settings and remove the legacy API"

git switch -q main
as sam
settings 45 'f"Hi, {name}!"' '0.5 * attempt' warning
printf 'Notes for Windows\r\n\r\nline endings: CRLF\r\nstatus: reviewed\r\n' >windows-notes.txt
printf 'def fetch(path: str) -> str:\n    return "v1:" + path\n' >src/app/legacy_api.py
commit -m "Change the settings and the legacy API"

if [ "$MODE" = conflict ]; then
  # The merge stops with 3 conflicts. Exit code 1 is expected here.
  tick
  git merge feature/settings -m "Merge branch 'feature/settings'" >/dev/null 2>&1 || true
  # windows-notes.txt gets two-side markers (no base part), with CRLF.
  git checkout -q --conflict=merge -- windows-notes.txt
else
  # Changes that are not staged, for the Changes view and the commit GIF.
  cat >src/app/web/components/Button.tsx <<'EOF'
export function Button(props: { label: string; disabled?: boolean }) {
  return (
    <button type="button" disabled={props.disabled}>
      {props.label}
    </button>
  )
}
EOF
  printf 'button:disabled {\n  opacity: 0.5;\n}\n' >>src/app/web/styles.css
  printf 'export function Badge(props: { text: string }) {\n  return <span class="badge">{props.text}</span>\n}\n' \
    >src/app/web/components/Badge.tsx
fi

echo "Demo repository ($MODE). Open this folder in Canopy:" >&2
echo "$REPO"
