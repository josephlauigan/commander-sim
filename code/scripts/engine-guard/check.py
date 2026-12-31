# engine-guard checker, run by pre-commit (installed by code/scripts/engine-guard/install.sh)
"""One engine branch at a time. Exit 0 allows the commit and 10 refuses it (the reason is printed); any other exit means
the guard itself failed, and pre-commit refuses then too. Python standard library only."""
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

ENGINE = "code/rust/crates/sim-core/src"
MAIN = "refs/remotes/origin/main"
REFUSE = 10


def git(*args, ok=(0,)):
    """-> (exit code, output). GIT_INDEX_FILE and GIT_DIR, set by git for the hook, are passed on"""
    r = subprocess.run(["git", *args], capture_output=True)
    if r.returncode not in ok:
        raise RuntimeError(f"git {' '.join(args)}: {os.fsdecode(r.stderr).strip()}")
    return r.returncode, os.fsdecode(r.stdout)


def engine_files(commit):
    """{path: "mode hash"} of the engine files of a commit"""
    out = git("ls-tree", "-r", "-z", "--full-tree", commit, "--", ENGINE)[1]
    entries = (e.split("\t", 1) for e in out.split("\0") if e)
    return {path: f"{meta.split()[0]} {meta.split()[2]}" for meta, path in entries}


def staged_files(head, before):
    """the engine files as this commit would have them. Read with diff-index, which takes no lock and honours
    GIT_INDEX_FILE (`commit -a` and `commit PATH` use a temporary index)"""
    base = head or git("hash-object", "-t", "tree", os.devnull)[1].strip()
    out = git("diff-index", "--cached", "--no-renames", "--ita-invisible-in-index", "-z", base, "--", ENGINE)[1]
    files, fields = dict(before), out.split("\0")
    for meta, path in zip(fields[::2], fields[1::2]):
        _, mode, _, blob, status = meta.split()
        if status == "D":
            files.pop(path, None)
        else:
            files[path] = f"{mode} {blob}"
    return files


def merge_bases(commit):
    return [engine_files(b) for b in git("merge-base", "--all", MAIN, commit, ok=(0, 1))[1].split()]


def changed(files, main, bases):
    """engine files that differ from origin/main AND from every merge base: added, edited and deleted ones"""
    paths = set(files).union(main, *bases)
    return {p for p in paths if files.get(p) != main.get(p) and all(files.get(p) != b.get(p) for b in bases)}


def is_ancestor(a, b):
    return git("merge-base", "--is-ancestor", a, b, ok=(0, 1))[0] == 0


def other_branches():
    """(branch, tip, worktree path) of each worktree that is on a branch with a commit and still exists"""
    for record in git("worktree", "list", "--porcelain", "-z")[1].split("\0\0"):
        f = dict(line.partition(" ")[::2] for line in record.split("\0") if line)
        if "branch" in f and "prunable" not in f and f["HEAD"].strip("0"):
            yield f["branch"].removeprefix("refs/heads/"), f["HEAD"], f["worktree"]


def approvals(guard):
    """-> (plan order, together groups, excepted branches, note). A changed plan copy is no approval"""
    plan, groups, note = [], [], ""
    try:
        record = json.loads((guard / "approval.json").read_text())
        data = (guard / "plan.md").read_bytes()
    except FileNotFoundError:
        pass
    else:
        if hashlib.sha256(data).hexdigest() == record["hash"]:
            plan, groups = record["branches"], record["together"]
        else:
            note = "The stored copy of the approved plan has changed, so the plan approval does not count."
    excepted = {json.loads(p.read_text())["branch"] for p in guard.glob("exceptions/*.json")}
    return plan, groups, excepted, note


def check():
    rc, ref = git("symbolic-ref", "-q", "HEAD", ok=(0, 1))
    me = ref.strip().removeprefix("refs/heads/") if rc == 0 else None
    head = git("rev-parse", "-q", "--verify", "HEAD", ok=(0, 1))[1].strip()
    merge_file = Path(git("rev-parse", "--git-path", "MERGE_HEAD")[1].rstrip("\n"))
    merged = merge_file.read_text().split() if merge_file.exists() else []
    tips = ([head] if head else []) + merged

    main = engine_files(MAIN)
    before = engine_files(head) if head else {}
    index = staged_files(head, before)
    mine = changed(index, main, [b for t in tips for b in merge_bases(t)])
    if all(index.get(p) == before.get(p) for p in mine):
        return 0  # this commit adds no engine change
    if head and len(merged) == 1 and is_ancestor(merged[0], MAIN):
        # finishing a merge of main: a file is no engine work if it is what git itself combines from the two sides
        auto = engine_files(git("merge-tree", "--write-tree", "--no-messages", *tips, ok=(0, 1))[1].split()[0])
        if all(index.get(p) in (before.get(p), auto.get(p)) for p in mine):
            return 0

    # HEAD counts as something a branch can be stacked on only if it has engine work of its own: otherwise branches that
    # merely start from the same commit (of main, or of an audit or docs branch) would all "contain" it
    own_head = head and changed(before, main, merge_bases(head))
    open_branches = []
    for branch, tip, path in other_branches():
        if branch == me:
            continue
        theirs = changed(engine_files(tip), main, merge_bases(tip))
        if not theirs:
            continue
        if (own_head and is_ancestor(head, tip)) or any(is_ancestor(tip, t) for t in tips):
            continue  # stacked work
        open_branches.append((branch, theirs, path))
    if not open_branches:
        return 0

    common = Path(git("rev-parse", "--git-common-dir")[1].rstrip("\n"))
    plan, groups, excepted, note = approvals(common / "engine-guard")
    refusals = []
    for branch, theirs, path in open_branches:
        shared = sorted(mine & theirs)
        planned = me in plan and branch in plan
        together = planned and any(me in g and branch in g for g in groups)
        if planned and not together and plan.index(me) < plan.index(branch):
            continue
        same_file_rule = together or me in excepted or branch in excepted
        if same_file_rule and not shared:
            continue
        lines = [f"  - {branch}: {len(theirs)} engine file(s) changed ({path})"]
        if same_file_rule:
            lines += ["    both branches change:"] + [f"      {p}" for p in shared]
        elif planned:
            lines.append("    the approved plan puts it before this branch")
        refusals += lines
    if not refusals:
        return 0

    this = f"branch {me}" if me else "this detached worktree"
    print("\n".join([
        f"engine-guard: commit refused. It adds engine changes on {this} while another open branch also changes the",
        f"engine ({ENGINE}):",
        *refusals,
        *([note] if note else []),
        "What to do:",
        "  1. Continue the work in the open branch.",
        "  2. Or stack on it: merge the open branch into this one and build on top of it.",
        "  3. Or wait for it to merge into main.",
        "  If it has already merged, run `git fetch origin` and commit again.",
        "  Last resort: ask JD for an exception.",
    ]), file=sys.stderr)
    return REFUSE


if __name__ == "__main__":
    try:
        sys.exit(check())
    except Exception as e:  # fail closed
        print(f"engine-guard: {type(e).__name__}: {e}", file=sys.stderr)
        sys.exit(3)
