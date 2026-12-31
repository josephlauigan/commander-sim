"""Tests of code/scripts/engine-guard (the one-engine-branch-at-a-time hook, plan-approve and install.sh).

Real git in throwaway repositories, with the guard installed by install.sh; HOME and the git configuration point into the
temporary directory, so nothing of the machine's is read or written. No cargo, no network.
Run from the repository root:  python3 -m unittest discover -s code/scripts/tests -p test_engine_guard.py
"""
import hashlib
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SOURCE = Path(__file__).resolve().parents[1] / "engine-guard"
ENGINE = "code/rust/crates/sim-core/src"


class Case(unittest.TestCase):
    repo_name = "repo"

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="engine-guard-test."))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(HOME=str(self.tmp), XDG_CONFIG_HOME=str(self.tmp), GIT_CONFIG_NOSYSTEM="1", GIT_EDITOR="true",
                        GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@t", GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@t")
        self.repo = self.tmp / self.repo_name
        self.bin = self.tmp / "bin"
        self.guard = self.repo / ".git" / "engine-guard"
        self.repo.mkdir()
        self.git(self.repo, "init", "-q", "-b", "main")
        for name in ("a.rs", "b.rs", "c.rs"):
            self.put(self.repo, f"{ENGINE}/{name}", "".join(f"// {name} {i}\n" for i in range(9)))
        self.put(self.repo, "docs/deck.md", "deck\n")
        self.git(self.repo, "commit", "-qm", "base")
        self.publish()
        self.install()

    # ------------------------------------------------------------ helpers
    def run_(self, cwd, *cmd):
        return subprocess.run([str(c) for c in cmd], cwd=cwd, env=self.env, capture_output=True, text=True)

    def git(self, cwd, *args):
        r = self.run_(cwd, "git", *args)
        self.assertEqual(r.returncode, 0, f"git {args}: {r.stdout}{r.stderr}")
        return r.stdout.strip()

    def put(self, tree, path, text):
        f = tree / path
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text(text)
        self.git(tree, "add", path)

    def edit(self, tree, name, line="change"):
        """stage an edit of an engine file (appended, so edits of one file by two commits differ)"""
        f = tree / ENGINE / name
        self.put(tree, f"{ENGINE}/{name}", (f.read_text() if f.exists() else "") + line + "\n")

    def commit(self, cwd, *args):
        return self.run_(cwd, "git", *(args or ("commit", "-qm", "work")))

    def allowed(self, cwd, *args):
        r = self.commit(cwd, *args)
        self.assertEqual(r.returncode, 0, "commit refused:\n" + r.stderr)

    def refused(self, cwd, *args, why="commit refused. It adds engine changes"):
        head = self.git(cwd, "rev-parse", "HEAD")
        r = self.commit(cwd, *args)
        self.assertNotEqual(r.returncode, 0, "commit was allowed")
        self.assertEqual(self.git(cwd, "rev-parse", "HEAD"), head)
        self.assertIn(why, r.stderr)  # refused for the rule, not because the guard broke
        self.assertNotIn("no-verify", r.stderr)
        return r.stderr

    def wt(self, branch, start="main", folder=None):
        path = self.tmp / (folder or "wt-" + branch.replace("/", "-"))
        self.git(self.repo, "worktree", "add", "-q", "-b", branch, path, start)
        return path

    def open_branch(self, branch, name, **kw):
        """a worktree whose branch has one committed engine change, made past the hook"""
        tree = self.wt(branch, **kw)
        self.edit(tree, name, branch)
        self.git(tree, "commit", "-qm", branch, "--no-verify")
        return tree

    def publish(self):
        self.git(self.repo, "update-ref", "refs/remotes/origin/main", "main")

    def land(self, branch):
        """the branch's PR is merged and fetched"""
        self.git(self.repo, "merge", "-q", "--no-ff", "-m", "merge " + branch, branch)
        self.publish()

    def main_edits(self, *names):
        for name in names:
            self.edit(self.repo, name, "main")
        self.git(self.repo, "commit", "-qm", "main moves", "--no-verify")
        self.publish()

    def install(self, *args):
        return self.run_(self.tmp, "bash", SOURCE / "install.sh", "--repo", self.repo, "--bin-dir", self.bin, *args)

    def approve_cmd(self, *args, cwd=None):
        return self.run_(cwd or self.tmp, self.bin / "plan-approve", "--repo", self.repo, *args)

    def plan(self, branches, together=(), reviewed=True, name="plan"):
        lines = [f"{i}. {b}" for i, b in enumerate(branches, 1)] + [f"together: {', '.join(g)}" for g in together]
        path = self.tmp / f"{name}.md"
        path.write_text("# Why split\n1. not read\n\n```engine-plan\n" + "\n".join(lines) + "\n```\n")
        if reviewed:
            self.review(path)
        return path

    def review(self, plan, digest=None, reviewer="Reviewer: sonnet (independent)"):
        digest = digest or hashlib.sha256(plan.read_bytes()).hexdigest()
        plan.with_name(plan.stem + ".review.md").write_text(f"{reviewer}\nsha256: {digest}\nfine\n")

    def approve(self, branches, together=(), **kw):
        flags = [a for g in together for a in ("--together", ",".join(g))]
        r = self.approve_cmd(self.plan(branches, together, **kw), *branches, *flags)
        self.assertEqual(r.returncode, 0, r.stderr)
        return r.stdout


class OneBranch(Case):
    def test_replay_of_12_22_three_branches_from_main(self):
        self.assertEqual(self.install().returncode, 0)
        mana, copies, counters = self.wt("fix-mana"), self.wt("fix-copies"), self.wt("fix-counters")
        self.edit(mana, "a.rs")
        self.allowed(mana)
        self.edit(copies, "b.rs")  # not even the same file
        msg = self.refused(copies)
        for part in ("fix-mana: 1 engine file(s) changed", str(mana), "git fetch origin", "Continue the work",
                     "stack on it", "wait for it to merge", "ask JD for an exception"):
            self.assertIn(part, msg)
        self.edit(counters, "c.rs")
        self.refused(counters)
        self.edit(mana, "b.rs")
        self.allowed(mana)

    def test_branches_from_a_docs_commit_that_is_not_on_main_still_conflict(self):
        audit = self.wt("audit")
        self.put(audit, "docs/audit.md", "plan\n")
        self.allowed(audit)
        trees = [self.wt(b, start="audit") for b in ("mana", "copies", "counters")]
        for tree, name in zip(trees, ("a.rs", "b.rs", "c.rs")):
            self.edit(tree, name)
        self.allowed(trees[0])
        self.assertIn("mana:", self.refused(trees[1]))
        self.refused(trees[2])

    def test_a_docs_branch_is_not_under_the_engine_branch_forked_from_it(self):
        deck = self.wt("deck")
        self.put(deck, "docs/deck.md", "swap\n")
        self.allowed(deck)
        eng = self.wt("eng", start="deck")
        self.edit(eng, "a.rs")
        self.allowed(eng)
        self.edit(deck, "b.rs")
        self.assertIn("eng:", self.refused(deck))

    def test_landing_the_open_branch_frees_the_next(self):
        one, two = self.open_branch("one", "a.rs"), self.wt("two")
        self.edit(two, "b.rs")
        self.refused(two)
        self.land("one")
        self.allowed(two)

    def test_no_engine_commit_allowed_with_a_broken_checker(self):
        self.open_branch("one", "a.rs")
        two = self.wt("two")
        (self.guard / "check.py").write_text("this is not python (\n")
        self.put(two, "docs/deck.md", "swap\n")
        self.put(two, "code/rust/crates/sim-core/tests/t.rs", "// a test is not the engine\n")
        self.allowed(two)

    def test_engine_commit_refused_when_the_guard_fails(self):
        two = self.wt("two")
        self.edit(two, "b.rs")
        checker = self.guard / "check.py"
        good = checker.read_text()
        for broken in ("this is not python (\n", "raise SystemExit(1)\n", None):
            checker.unlink() if broken is None else checker.write_text(broken)
            self.assertIn("Tell JD", self.refused(two, why="the guard itself failed"))
        checker.write_text(good)
        self.git(self.repo, "update-ref", "-d", "refs/remotes/origin/main")
        self.refused(two, why="the guard itself failed")

    def test_reverting_to_main_adds_no_engine_change(self):
        two = self.open_branch("two", "b.rs")
        self.open_branch("one", "a.rs")
        self.git(two, "checkout", "-q", "main", "--", f"{ENGINE}/b.rs")
        self.allowed(two)

    def test_deleted_and_renamed_files_count(self):
        one, two = self.wt("one"), self.wt("two")
        self.git(one, "rm", "-q", f"{ENGINE}/a.rs")
        self.allowed(one)
        self.git(two, "rm", "-q", f"{ENGINE}/b.rs")
        self.assertIn("one: 1 engine file(s)", self.refused(two))
        self.git(two, "reset", "-q", "--hard")
        self.git(two, "mv", f"{ENGINE}/b.rs", "docs/moved.rs")
        self.refused(two)
        self.git(two, "reset", "-q", "--hard")
        self.git(one, "reset", "-q", "--hard", "main")
        self.git(one, "mv", f"{ENGINE}/a.rs", f"{ENGINE}/z.rs")
        self.allowed(one)
        self.edit(two, "b.rs")
        self.assertIn("one: 2 engine file(s)", self.refused(two))


class MergesAndAge(Case):
    def test_clean_merge_of_main_is_not_engine_work(self):
        self.open_branch("one", "a.rs")
        two = self.wt("two")
        self.put(two, "docs/two.md", "x\n")
        self.allowed(two)
        self.main_edits("b.rs")
        self.git(two, "merge", "-q", "--no-ff", "--no-commit", "main")
        self.allowed(two)

    def test_merge_of_main_into_an_engine_branch_adds_nothing(self):
        two = self.open_branch("two", "b.rs")
        self.open_branch("one", "a.rs")
        self.main_edits("c.rs")
        self.git(two, "merge", "-q", "--no-ff", "--no-commit", "main")
        self.allowed(two)

    def both_edited_b(self):
        """two open branches; main then edits another line of the file `two` changed, so git combines the two"""
        self.open_branch("one", "a.rs")
        two = self.open_branch("two", "b.rs")
        f = self.repo / ENGINE / "b.rs"
        self.put(self.repo, f"{ENGINE}/b.rs", "// main's first line\n" + f.read_text())
        self.put(self.repo, "docs/deck.md", "theirs\n")
        self.git(self.repo, "commit", "-qm", "main moves", "--no-verify")
        self.publish()
        return two

    def test_merge_of_main_that_git_combined_in_an_engine_file(self):
        two = self.both_edited_b()
        self.git(two, "merge", "-q", "--no-ff", "--no-commit", "main")
        self.allowed(two)

    def test_the_same_with_a_conflict_in_a_document_only(self):
        two = self.both_edited_b()
        self.put(two, "docs/deck.md", "ours\n")
        self.allowed(two)
        self.assertNotEqual(self.run_(two, "git", "merge", "main").returncode, 0)
        self.put(two, "docs/deck.md", "both\n")
        self.allowed(two)

    def test_a_hand_edit_slipped_into_a_merge_of_main_is_refused(self):
        two = self.both_edited_b()
        self.git(two, "merge", "-q", "--no-ff", "--no-commit", "main")
        for name in ("b.rs", "c.rs", "new.rs"):  # the combined file, one the merge left alone, a new one
            self.edit(two, name, "by hand")
            self.assertIn("one:", self.refused(two))
            self.git(two, "reset", "-q", "--hard")
            self.git(two, "merge", "-q", "--no-ff", "--no-commit", "main")
        self.allowed(two)

    def test_merge_with_a_hand_resolved_deck_conflict(self):
        self.open_branch("one", "a.rs")
        two = self.wt("two")
        self.put(two, "docs/deck.md", "ours\n")
        self.allowed(two)
        self.put(self.repo, "docs/deck.md", "theirs\n")
        self.main_edits("b.rs")
        self.assertNotEqual(self.run_(two, "git", "merge", "main").returncode, 0)
        self.put(two, "docs/deck.md", "both\n")
        self.allowed(two)

    def conflicted_engine_merge(self):
        two = self.open_branch("two", "b.rs")
        self.main_edits("b.rs")
        self.assertNotEqual(self.run_(two, "git", "merge", "main").returncode, 0)
        self.put(two, f"{ENGINE}/b.rs", "resolved by hand\n")
        return two

    def test_hand_resolved_engine_conflict_alone_is_allowed(self):
        self.allowed(self.conflicted_engine_merge())

    def test_hand_resolved_engine_conflict_with_another_open_branch_is_refused(self):
        two = self.conflicted_engine_merge()
        self.open_branch("one", "a.rs")
        self.assertIn("one:", self.refused(two))

    def test_main_moving_on_during_a_merge(self):
        self.open_branch("one", "a.rs")
        two = self.wt("two")
        self.put(two, "docs/two.md", "x\n")
        self.allowed(two)
        self.main_edits("b.rs")
        self.git(two, "merge", "-q", "--no-ff", "--no-commit", "main")
        self.main_edits("b.rs")  # fetched between the merge and its commit: only MERGE_HEAD's merge base explains b.rs
        self.allowed(two)

    def test_a_branch_behind_main_has_no_engine_changes(self):
        old = self.wt("old")
        self.put(old, "docs/old.md", "x\n")
        self.allowed(old)
        self.git(self.repo, "rm", "-q", f"{ENGINE}/b.rs")
        self.main_edits("a.rs", "new.rs")
        two = self.wt("two")
        self.edit(two, "c.rs")
        self.allowed(two)


class Stacked(Case):
    def test_stacked_branches_both_ways(self):
        one = self.wt("one")
        self.edit(one, "a.rs")
        self.allowed(one)
        two = self.wt("two", start="one")
        self.edit(two, "b.rs")
        self.allowed(two)  # one is contained in two
        self.edit(one, "a.rs", "review fix")
        self.allowed(one)  # two contains one's HEAD
        self.edit(two, "c.rs")
        self.assertIn("one:", self.refused(two))  # one moved on
        self.git(two, "reset", "-q", "--hard")
        self.git(two, "merge", "-q", "--no-ff", "--no-commit", "one")
        self.allowed(two)  # MERGE_HEAD contains one
        self.edit(two, "c.rs")
        self.allowed(two)


class Worktrees(Case):
    def test_detached_and_removed_copies_are_ignored(self):
        one = self.open_branch("one", "a.rs")
        self.git(self.repo, "worktree", "add", "-q", "--detach", self.tmp / "review copy", "one")
        self.git(self.repo, "worktree", "add", "-q", "--orphan", "-b", "empty", self.tmp / "orphan")
        two = self.wt("two")
        self.edit(two, "b.rs")
        self.assertNotIn("review copy", self.refused(two))
        shutil.rmtree(one)  # prunable; only the detached copy and the empty branch are left
        self.allowed(two)

    def test_a_detached_worktree_that_commits_is_checked(self):
        self.open_branch("one", "a.rs")
        copy = self.tmp / "copy"
        self.git(self.repo, "worktree", "add", "-q", "--detach", copy, "main")
        self.edit(copy, "b.rs")
        self.assertIn("this detached worktree", self.refused(copy))
        self.land("one")
        self.allowed(copy)

    def test_the_main_checkout_is_checked_too(self):
        self.open_branch("one", "a.rs")
        self.git(self.repo, "switch", "-qc", "direct")
        self.edit(self.repo, "b.rs")
        self.refused(self.repo)

    def test_intent_to_add_is_not_part_of_the_commit(self):
        self.open_branch("one", "a.rs")
        two = self.wt("two")
        (two / ENGINE / "new.rs").write_text("later\n")
        self.git(two, "add", "-N", f"{ENGINE}/new.rs")
        self.put(two, "docs/deck.md", "swap\n")
        self.allowed(two)

    def test_commit_all_partial_commit_git_C_and_subdirectory(self):
        self.open_branch("one", "a.rs")
        two = self.wt("two")
        (two / ENGINE / "b.rs").write_text("unstaged\n")
        self.put(two, "docs/deck.md", "swap\n")
        self.allowed(two)  # the engine edit is not part of this commit
        self.refused(two, "commit", "-qam", "all")
        self.refused(two, "commit", "-qm", "partial", f"{ENGINE}/b.rs")
        self.git(two, "add", f"{ENGINE}/b.rs")
        self.put(two, "docs/deck.md", "swap again\n")
        self.allowed(two, "commit", "-qm", "partial", "docs/deck.md")
        for cwd, args in ((self.tmp, ["git", "-C", two]), (two / "docs", ["git"])):  # git -C, and a subdirectory
            r = self.run_(cwd, *args, "commit", "-qm", "x")
            self.assertIn("commit refused. It adds engine changes", r.stderr)
            self.assertNotEqual(r.returncode, 0)
        self.land("one")
        self.allowed(two, "commit", "-qam", "all")


class OddNames(Case):
    repo_name = "my repo"

    def test_spaces_and_slashes(self):
        one = self.wt("fix/deep/one", folder="wt with space")
        self.edit(one, "sub dir/odd name.rs")
        self.allowed(one)
        two = self.wt("fix/two", folder="other tree")
        self.edit(two, "sub dir/second file.rs")
        msg = self.refused(two)
        self.assertIn("fix/deep/one: 1 engine file(s) changed", msg)
        self.assertIn("wt with space", msg)
        r = self.approve_cmd("--exception", "fix/two", "small deck PR")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.allowed(two)
        self.approve(["fix/deep/one", "fix/two"])
        self.edit(one, "sub dir/odd name.rs")
        self.allowed(one)


class Plans(Case):
    def test_plan_order_and_advancing_after_a_merge(self):
        one, two = self.wt("one"), self.wt("two")
        out = self.approve(["one", "two"])
        self.assertIn("Reviewer: sonnet (independent)", out)
        self.assertIn(hashlib.sha256((self.tmp / "plan.md").read_bytes()).hexdigest(), out)
        self.edit(two, "b.rs")
        self.allowed(two)  # nothing earlier is open
        self.edit(one, "a.rs")
        self.allowed(one)  # a later branch is open
        self.edit(two, "b.rs", "more")
        self.assertIn("the approved plan puts it before this branch", self.refused(two))
        self.land("one")
        self.allowed(two)

    def test_a_branch_outside_the_plan_still_conflicts(self):
        one, two = self.wt("one"), self.wt("two")
        self.approve(["one", "two"])
        self.open_branch("other", "c.rs")
        self.edit(one, "a.rs")
        self.assertIn("other:", self.refused(one))

    def test_outsider_refused_while_a_planned_branch_is_open(self):
        self.approve(["one", "two"])
        self.open_branch("one", "a.rs")
        other = self.wt("other")
        self.edit(other, "c.rs")
        self.refused(other)

    def test_a_changed_plan_copy_is_no_approval(self):
        one = self.wt("one")
        self.approve(["one", "two"])
        self.open_branch("two", "b.rs")
        with open(self.guard / "plan.md", "a") as f:
            f.write("edited\n")
        self.edit(one, "a.rs")
        self.assertIn("has changed", self.refused(one))
        self.assertIn("NOT approved", self.approve_cmd("--status").stdout)
        self.approve(["one", "two"])
        self.allowed(one)

    def test_refused_approvals_record_nothing(self):
        def no(args, why):
            r = self.approve_cmd(*args)
            self.assertNotEqual(r.returncode, 0, args)
            self.assertIn(why, r.stderr)
            self.assertFalse((self.guard / "approval.json").exists())
            self.assertFalse((self.guard / "plan.md").exists())

        plan = self.plan(["one", "two"], reviewed=False)
        no([plan, "one", "two"], "no review")
        self.review(plan, digest="0" * 64)
        no([plan, "one", "two"], "does not name this plan's sha256")
        self.review(plan, reviewer="reviewed by me")
        no([plan, "one", "two"], "no 'Reviewer:' line")
        self.review(plan, reviewer="Reviewer:")
        no([plan, "one", "two"], "no 'Reviewer:' line")
        self.review(plan)
        plan.write_text(plan.read_text() + "changed after the review\n")
        no([plan, "one", "two"], "does not name this plan's sha256")
        self.review(plan)
        for wrong in (["two", "one"], ["one"], ["one", "two", "three"]):
            no([plan, *wrong], "in the plan's order")
        for text, why in (("no block", "exactly one"),
                          ("```engine-plan\n1. a\n```\n```engine-plan\n1. b\n```\n", "exactly one"),
                          ("```engine-plan\n2. a\n```\n", "line not understood"),
                          ("```engine-plan\n1. a\n2. a\n```\n", "once"),
                          ("```engine-plan\n1. a\ntogether: a, zz\n```\n", "together")):
            plan.write_text(text)
            self.review(plan)
            no([plan, "a"], why)

    def test_together_branches(self):
        one, two, three = self.wt("one"), self.wt("two"), self.wt("three")
        self.approve(["one", "two", "three"], together=[("two", "three")])
        self.edit(two, "b.rs")
        self.allowed(two)
        self.edit(three, "c.rs")
        self.allowed(three)  # the order alone would refuse it
        self.edit(two, "b.rs", "more")
        self.allowed(two)
        self.edit(three, "b.rs", "three")
        msg = self.refused(three)
        self.assertIn("both branches change:", msg)
        self.assertIn(f"{ENGINE}/b.rs", msg)
        self.assertNotIn(f"{ENGINE}/c.rs", msg)

    def test_exception_branches(self):
        one, deck, third = self.wt("one"), self.wt("deck"), self.wt("third")
        self.edit(one, "a.rs")
        self.allowed(one)
        self.edit(deck, "c.rs")
        self.refused(deck)
        for bad in ("", "   "):
            self.assertNotEqual(self.approve_cmd("--exception", "deck", bad).returncode, 0)
        self.refused(deck)
        self.assertEqual(self.approve_cmd("--exception", "deck", "deck PR, two cards").returncode, 0)
        self.allowed(deck)  # no shared file
        self.edit(deck, "a.rs", "deck")
        msg = self.refused(deck)
        self.assertIn(f"{ENGINE}/a.rs", msg)
        self.git(deck, "reset", "-q", "--hard")
        self.edit(one, "b.rs")
        self.allowed(one)  # an open exception branch does not block
        self.edit(one, "c.rs", "one")
        self.assertIn(f"{ENGINE}/c.rs", self.refused(one))  # unless both change the file
        self.git(one, "reset", "-q", "--hard")
        self.edit(third, "new.rs")
        self.assertIn("one:", self.refused(third))  # the exception is deck's only
        self.assertNotIn("deck:", self.refused(third))

        # exceptions survive a plan, and a second one does not replace the first
        self.approve(["one", "third"])
        self.git(self.repo, "branch", "late/fix")
        self.assertEqual(self.approve_cmd("--exception", "late/fix", "typo").returncode, 0)
        status = self.approve_cmd("--status").stdout
        for part in ("plan approved", "one third", "exception", "deck: deck PR, two cards", "late/fix: typo"):
            self.assertIn(part, status)
        self.edit(deck, "new2.rs")
        self.allowed(deck)

    def test_an_exception_needs_a_local_branch(self):
        self.wt("two")
        for name in ("tow", "refs/heads/two", "origin/main"):
            r = self.approve_cmd("--exception", name, "reason")
            self.assertNotEqual(r.returncode, 0, name)
            self.assertIn("not a local branch", r.stderr)
        self.assertFalse((self.guard / "exceptions").exists())
        self.assertEqual(self.approve_cmd("--exception", "two", "reason").returncode, 0)

    def test_the_repository_copy_records_nothing(self):
        self.wt("one")
        plan = self.plan(["one"])
        for args in ([plan, "one"], ["--exception", "one", "no click"]):
            r = self.run_(self.tmp, SOURCE / "plan-approve", "--repo", self.repo, *args)
            self.assertNotEqual(r.returncode, 0, args)
            self.assertIn("~/.claude/bin/plan-approve", r.stderr)
        self.assertEqual(sorted(p.name for p in self.guard.iterdir()), ["check.py"])
        for args in (["--hash", plan], ["--status"]):
            r = self.run_(self.tmp, SOURCE / "plan-approve", "--repo", self.repo, *args)
            self.assertEqual(r.returncode, 0, r.stderr)

    def test_together_must_be_on_the_command_line(self):
        plan = self.plan(["a", "b", "c", "d"], together=[("a", "b"), ("c", "d")])
        good = ["--together", "a,b", "--together", "c,d"]
        for flags in ([], good[:2], good + ["--together", "a,c"], good + good[:2], ["--together", "c,d", "--together", "a,b"],
                      ["--together", "b,a", "--together", "c,d"], ["--together", "a,b", "--together", "b,d"],
                      ["--together", "a,b,c", "--together", "c,d"]):
            r = self.approve_cmd(plan, "a", "b", "c", "d", *flags)
            self.assertNotEqual(r.returncode, 0, flags)
            self.assertIn("--together a,b --together c,d", r.stderr)
            self.assertFalse((self.guard / "approval.json").exists())
        r = self.approve_cmd(plan, "a", "b", "c", "d", *good)
        self.assertEqual(r.returncode, 0, r.stderr)
        r = self.approve_cmd(self.plan(["a", "b"]), "a", "b", "--together", "a,b")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("give: none", r.stderr)

    def test_hash_status_and_running_from_a_worktree(self):
        self.assertIn("no plan approved", self.approve_cmd("--status").stdout)
        plan = self.plan(["one"])
        self.assertEqual(self.approve_cmd("--hash", plan).stdout.strip(), hashlib.sha256(plan.read_bytes()).hexdigest())
        tree = self.wt("one")
        r = self.run_(tree / "docs", self.bin / "plan-approve", plan, "one")  # no --repo
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("one", (self.guard / "approval.json").read_text())


class Install(Case):
    def files(self):
        return [self.guard / "check.py", self.bin / "plan-approve", self.repo / ".git" / "hooks" / "pre-commit"]

    def test_twice_check_and_uninstall(self):
        r = self.install()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn('"Bash(plan-approve:*)"', r.stdout)
        self.assertIn(f'"Bash({self.bin}/plan-approve:*)"', r.stdout)
        self.assertIn('"Bash(*/plan-approve *)"', r.stdout)
        self.assertIn(r'"Bash(*/plan-approve\" *)"', r.stdout)
        self.assertFalse((self.tmp / ".claude").exists())
        self.assertEqual(self.install("--check").returncode, 0)
        with open(self.files()[0], "a") as f:
            f.write("# old\n")
        r = self.install("--check")
        self.assertEqual(r.returncode, 1)
        self.assertIn("differs", r.stdout)
        self.assertEqual(self.install().returncode, 0)
        self.assertEqual(self.install("--check").returncode, 0)
        self.assertEqual(self.approve_cmd("--exception", "main", "y").returncode, 0)
        r = self.install("--uninstall")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual([f.exists() for f in self.files()], [False] * 3)
        self.assertEqual(len(list(self.guard.glob("exceptions/*.json"))), 1)
        self.assertEqual(self.install("--check").returncode, 1)
        self.assertEqual(self.install("--uninstall").returncode, 0)

    def test_a_failed_copy_is_not_reported_as_installed(self):
        self.assertEqual(self.install("--uninstall").returncode, 0)
        os.chmod(self.bin, 0o500)
        self.addCleanup(os.chmod, self.bin, 0o700)
        r = self.install()
        self.assertNotEqual(r.returncode, 0, r.stdout)
        self.assertNotIn("installed", r.stdout)
        self.assertEqual([f.exists() for f in self.files()], [False] * 3)

    def test_check_reports_a_hook_git_would_not_run(self):
        os.chmod(self.files()[2], 0o644)
        r = self.install("--check")
        self.assertEqual(r.returncode, 1, r.stdout)
        self.assertIn(f"not executable: {self.files()[2]}", r.stdout)
        os.chmod(self.files()[2], 0o755)
        self.assertEqual(self.install("--check").returncode, 0)
        self.git(self.repo, "config", "core.hooksPath", "elsewhere")
        r = self.install("--check")
        self.assertEqual(r.returncode, 1, r.stdout)
        self.assertIn("NOT ACTIVE", r.stdout)

    def test_foreign_files_are_not_overwritten_or_removed(self):
        for i, foreign in ((2, self.files()[2]), (1, self.files()[1])):
            self.assertEqual(self.install("--uninstall").returncode, 0)
            foreign.parent.mkdir(parents=True, exist_ok=True)
            foreign.write_text("#!/bin/sh\n# someone else's, mentions engine-guard\nexit 0\n")
            r = self.install()
            self.assertNotEqual(r.returncode, 0)
            self.assertIn("not ours", r.stderr)
            self.assertEqual([f.exists() for f in self.files()], [j == i for j in range(3)])
            self.assertEqual(self.install("--uninstall").returncode, 0)
            self.assertIn("someone else's", foreign.read_text())
            foreign.unlink()

    def test_core_hookspath_is_refused(self):
        self.assertEqual(self.install("--uninstall").returncode, 0)
        self.git(self.repo, "config", "core.hooksPath", "elsewhere")
        r = self.install()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("core.hooksPath", r.stderr)
        self.assertEqual([f.exists() for f in self.files()], [False] * 3)


if __name__ == "__main__":
    unittest.main()
