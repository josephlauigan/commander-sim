#!/usr/bin/env bash
# Installs engine-guard into a repository (all its worktrees) and plan-approve into ~/.claude/bin.
# Usage: install.sh [--repo PATH] [--bin-dir DIR] [--check | --uninstall]      (--repo: default the current directory)
# It does not edit ~/.claude/settings.json: it prints the ask rules to add there.
set -euo pipefail
src=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=. bin=$HOME/.claude/bin mode=install
die() { echo "install.sh: $*" >&2; exit 1; }
while (($#)); do
  case $1 in
  --repo) repo=${2:?--repo needs a path}; shift ;;
  --bin-dir) bin=${2:?--bin-dir needs a path}; shift ;;
  --check) mode=check ;;
  --uninstall) mode=uninstall ;;
  *) die "unknown argument: $1" ;;
  esac
  shift
done
common=$(git -C "$repo" rev-parse --path-format=absolute --git-common-dir)
files=(plan-approve check.py pre-commit)   # the checker before the hook that runs it
dests=("$bin/plan-approve" "$common/engine-guard/check.py" "$common/hooks/pre-commit")
# ours FILE NAME: a plain file that carries our marker line for NAME
ours() { [[ -f $1 && ! -L $1 ]] && grep -qE "^# engine-guard $2( |,)" "$1"; }
names=(plan-approve checker pre-commit)
hooks_path_set() { git -C "$repo" config --get core.hooksPath >/dev/null; }

case $mode in
install)
  hooks_path_set && die "core.hooksPath is set, so git would not run the hook in $common/hooks. Nothing installed."
  for i in "${!files[@]}"; do
    d=${dests[i]}
    [[ ! -e $d && ! -L $d ]] || ours "$d" "${names[i]}" || die "$d exists and is not ours. Nothing installed."
  done
  for i in "${!files[@]}"; do
    d=${dests[i]}
    mkdir -p "$(dirname "$d")"
    cp "$src/${files[i]}" "$d.new"   # one command a line: set -e ignores a failure inside an && list
    chmod 755 "$d.new"
    mv -f "$d.new" "$d"
    echo "installed $d"
  done
  cat <<RULES

Add these to "permissions" -> "ask" in ~/.claude/settings.json, so every approval is JD's click:
  "Bash(plan-approve:*)",
  "Bash(~/.claude/bin/plan-approve:*)",
  "Bash(\$HOME/.claude/bin/plan-approve:*)",
  "Bash($bin/plan-approve:*)",
  "Bash(*/plan-approve *)",
  "Bash(*/plan-approve\" *)"
RULES
  ;;
check)
  rc=0
  for i in "${!files[@]}"; do
    d=${dests[i]}
    if [[ ! -e $d ]]; then echo "missing: $d"; rc=1
    elif ! cmp -s "$src/${files[i]}" "$d"; then echo "differs from the source: $d"; rc=1
    elif [[ ! -x $d ]]; then echo "not executable: $d"; rc=1
    else echo "ok: $d"; fi
  done
  if hooks_path_set; then echo "NOT ACTIVE: core.hooksPath is set"; rc=1; fi
  exit $rc
  ;;
uninstall)
  for i in 2 1 0; do
    d=${dests[i]}
    if ours "$d" "${names[i]}"; then rm "$d"; echo "removed $d"
    elif [[ -e $d || -L $d ]]; then echo "left alone (not ours): $d"; fi
  done
  rmdir "$common/engine-guard" 2>/dev/null || true   # approval records stay
  ;;
esac
