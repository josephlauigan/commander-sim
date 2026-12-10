"""Tests of code/scripts/test-impact-gen: strace parsing (symlinked aliases, directory fds), the canary measurement helpers,
the broken-catalog variants, the staleness hash and the committed manifest.

No cargo, no strace, no network: the strace output is a fixture written here, the repositories are throwaway ones.
Run from the repository root:  python3 -m unittest discover -s code/scripts/tests -p 'test_*.py'
"""
import contextlib
import importlib.machinery
import importlib.util
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPTS = os.path.join(HERE, "..")


def load(name):
    loader = importlib.machinery.SourceFileLoader("tool_" + name.replace("-", "_"), os.path.join(SCRIPTS, name))
    spec = importlib.util.spec_from_loader(loader.name, loader)
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


gen = load("test-impact-gen")
ts = load("test-select")


def write(root, path, text="x"):
    full = os.path.join(root, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w") as fh:
        fh.write(text)


class StraceParsing(unittest.TestCase):
    """The practice HTTP helper (code/rust/crates/practice/tests/common/mod.rs) symlinks every code/data/* entry and decklists/
    into a temporary directory and the test reads through it; an `strace` without -y named only the temporary path."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = os.path.realpath(os.path.join(self.tmp.name, "repo"))
        self.alias = os.path.realpath(self.tmp.name) + "/practice-test-1001"
        self.cwd = os.path.join(self.root, "code", "rust", "crates", "practice")
        patch = mock.patch.object(gen, "TRACKED_TMP", set())  # no tracked *.tmp file: independent of where this runs
        patch.start()
        self.addCleanup(patch.stop)
        for p in ("code/data/decks.json", "code/data/ownership.toml", "code/data/printings/gix.txt", "decklists/JD/gix.md",
                  "code/rust/crates/practice/tests/fixtures/rel.json"):
            write(self.root, p)
        os.makedirs(os.path.join(self.alias, "data", "images"))
        os.symlink(os.path.join(self.root, "decklists"), os.path.join(self.alias, "decklists"))
        for n in ("decks.json", "ownership.toml", "printings"):
            os.symlink(os.path.join(self.root, "code", "data", n), os.path.join(self.alias, "data", n))

    def parse(self, lines, root=None):
        path = os.path.join(self.tmp.name, "trace")
        with open(path, "w") as fh:
            fh.write("\n".join(lines) + "\n")
        return gen.parse_strace(path, self.cwd, root or self.root)

    def trace(self):
        r, a = self.root, self.alias
        return [
            f'1001 openat(AT_FDCWD, "{a}/data/decks.json", O_RDONLY|O_CLOEXEC) = 5<{r}/code/data/decks.json>',
            f'1001 openat(AT_FDCWD, "{a}/decklists", O_RDONLY|O_NONBLOCK|O_CLOEXEC|O_DIRECTORY) = 6<{r}/decklists>',
            f'1001 getdents64(6<{r}/decklists>, 0x55d0c8a0, 32768) = 48',
            f'1001 openat(6<{r}/decklists>, "JD", O_RDONLY|O_NONBLOCK|O_CLOEXEC|O_DIRECTORY) = 7<{r}/decklists/JD>',
            f'1002 openat(7<{r}/decklists/JD>, "gix.md", O_RDONLY|O_CLOEXEC) = 8<{r}/decklists/JD/gix.md>',
            f'1002 newfstatat(AT_FDCWD, "{a}/data/ownership.toml", {{st_mode=S_IFREG|0644, st_size=1234}}, 0) = 0',
            f'1002 access("{a}/data/ownership.toml", F_OK) = 0',
            f'1002 openat(AT_FDCWD, "{a}/decklists/nope.md", O_RDONLY|O_CLOEXEC) = -1 ENOENT (No such file or directory)',
            f'1002 openat(AT_FDCWD, "{a}/decklists/gone", O_RDONLY|O_NONBLOCK|O_CLOEXEC|O_DIRECTORY) = -1 ENOENT (No such file)',
            f'1003 openat(AT_FDCWD, "{a}/data/printings/gix.txt", O_RDONLY <unfinished ...>',
            f'1003 <... openat resumed>) = 9<{r}/code/data/printings/gix.txt>',
            '1001 openat(AT_FDCWD, "/etc/passwd", O_RDONLY|O_CLOEXEC) = 3</etc/passwd>',
            f'1001 openat(AT_FDCWD, "{r}/code/data/scratch-1001.tmp", O_WRONLY|O_CREAT|O_CLOEXEC, 0666) = 4<{r}/code/data/scratch-1001.tmp>',
            '1001 openat(AT_FDCWD, "tests/fixtures/rel.json", O_RDONLY|O_CLOEXEC) = 10<%s/code/rust/crates/practice/tests/fixtures/rel.json>' % r,
            f'1001 openat(AT_FDCWD, "{r}/code/rust/target/release/deps/x", O_RDONLY|O_CLOEXEC) = 11<{r}/code/rust/target/release/deps/x>',
            f'1001 openat(AT_FDCWD, "{r}/.git/config", O_RDONLY|O_CLOEXEC) = 12<{r}/.git/config>',
            'garbage that is not a call',
            '1001 +++ exited with 0 +++',
        ]

    def test_aliases_directory_fds_and_unfinished_calls_resolve_to_repository_paths(self):
        files, dirs = self.parse(self.trace())
        self.assertEqual(files, {"code/data/decks.json", "code/data/ownership.toml", "code/data/printings/gix.txt", "decklists/JD/gix.md",
                                 "decklists/nope.md", "code/rust/crates/practice/tests/fixtures/rel.json"})
        self.assertEqual(dirs, {"decklists", "decklists/JD"})

    def test_a_trace_without_y_is_resolved_as_far_as_it_can_be(self):
        # no `= N<path>` and no `N<path>` on the directory fd: the old format
        lines = [f'1001 openat(AT_FDCWD, "{self.alias}/data/decks.json", O_RDONLY|O_CLOEXEC) = 5',
                 f'1001 openat(7, "gix.md", O_RDONLY|O_CLOEXEC) = 8',
                 f'1001 openat(AT_FDCWD, "{self.alias}/decklists", O_RDONLY|O_DIRECTORY) = 6']
        files, dirs = self.parse(lines)
        self.assertEqual(files, {"code/data/decks.json"})  # through os.path.realpath; the dirfd-relative open is dropped
        self.assertEqual(dirs, {"decklists"})

    def test_a_removed_alias_does_not_crash_and_drops_what_it_cannot_resolve(self):
        lines = [f'1001 newfstatat(AT_FDCWD, "{self.alias}/data/ownership.toml", {{st_mode=S_IFREG|0644}}, 0) = 0']
        shutil.rmtree(self.alias)
        self.assertEqual(self.parse(lines), (set(), set()))

    def test_without_pids_in_the_trace(self):
        files, _ = self.parse([f'openat(AT_FDCWD, "{self.alias}/data/decks.json", O_RDONLY) = 5<{self.root}/code/data/decks.json>'])
        self.assertEqual(files, {"code/data/decks.json"})

    def test_the_old_alias_only_view_is_what_the_fix_replaces(self):
        # the open's own argument is outside the repository: only the annotation (or realpath) finds the file
        a = self.alias
        self.assertIsNone(gen.rel_to_root(a + "/data/decks.json", self.cwd, self.root))
        self.assertEqual(gen.rel_to_root(self.root + "/code/data/decks.json", self.cwd, self.root), "code/data/decks.json")

    def test_plain_open_and_stat_calls(self):
        r, a = self.root, self.alias
        files, dirs = self.parse([
            f'1 open("{a}/data/decks.json", O_RDONLY) = 3<{r}/code/data/decks.json>',
            f'1 stat("{a}/data/ownership.toml", {{st_mode=S_IFREG|0644}}) = 0',
            f'1 lstat("{a}/decklists", {{st_mode=S_IFLNK|0777}}) = 0',
            f'1 readlink("{a}/decklists", "{r}/decklists", 4096) = {len(r) + 10}',
        ])
        self.assertEqual(files, {"code/data/decks.json", "code/data/ownership.toml"})  # a stat of a directory is not a read of it
        self.assertEqual(dirs, set())

    def test_a_stat_inside_data_does_not_become_a_directory(self):
        _, dirs = self.parse([f'1 newfstatat(AT_FDCWD, "{self.root}/code/data", {{st_mode=S_IFDIR|0755}}, 0) = 0'])
        self.assertEqual(dirs, set())

    def test_the_keep_filter(self):
        for rel in ("code/data/decks.json", "decklists/JD/x.md", "documents/audit/x.md", "code/tests/fixtures/a.json", "code/scripts/cardgen",
                    "documents/x.md", "code/rust/crates/practice/tests/fixtures/rel.json", "code/rust/crates/practice/tests"):
            self.assertTrue(gen.keep(rel), rel)
        for rel in ("code/rust/target/x", ".git/config", "", ".", "code/data/x.tmp", "code/rust/crates/practice/src/lib.rs", "etc/passwd"):
            self.assertFalse(gen.keep(rel), rel)

    def test_a_repository_symlink_is_recorded_under_both_names(self):
        # the spelled path is what a retargeted symlink changes; the target is what the open reached (symlink_retarget)
        r = self.root
        write(r, "code/data/printings/one.txt")
        write(r, "code/data/printings/two.txt")
        os.symlink("one.txt", os.path.join(r, "code/data/printings/link.txt"))
        files, _ = self.parse([f'1 openat(AT_FDCWD, "{r}/code/data/printings/link.txt", O_RDONLY) = 3<{r}/code/data/printings/one.txt>'])
        self.assertEqual(files, {"code/data/printings/link.txt", "code/data/printings/one.txt"})

    def test_a_relative_spelling_and_a_symlinked_directory_are_recorded_too(self):
        r = self.root
        write(r, "code/data/real/x.txt")
        os.symlink("real", os.path.join(r, "code/data/linkdir"))
        files, _ = self.parse([f'1 openat(AT_FDCWD<{self.cwd}>, "../../../data/linkdir/x.txt", O_RDONLY) = 3<{r}/code/data/real/x.txt>',
                               f'1 stat("{r}/code/data/linkdir/x.txt", {{st_mode=S_IFREG|0644}}) = 0'])
        self.assertEqual(files, {"code/data/linkdir/x.txt", "code/data/real/x.txt"})

    def test_a_failed_open_through_a_symlink_records_both_names_as_well(self):
        r = self.root
        os.symlink("nowhere.txt", os.path.join(r, "code/data/dangling.txt"))
        files, _ = self.parse([f'1 openat(AT_FDCWD, "{r}/code/data/dangling.txt", O_RDONLY) = -1 ENOENT (No such file or directory)'])
        self.assertEqual(files, {"code/data/dangling.txt", "code/data/nowhere.txt"})

    def test_the_root_changelog_is_recorded(self):
        files, _ = self.parse([f'1 openat(AT_FDCWD, "{self.root}/CHANGELOG.md", O_RDONLY) = 3<{self.root}/CHANGELOG.md>'])
        self.assertEqual(files, {"CHANGELOG.md"})

    def test_every_path_the_selector_lists_as_data_is_one_the_generator_records(self):
        # a list-only path the generator drops is a path whose readers nobody can be selected for (root_changelog)
        for p in ts.EXACT_ALLOWED:
            self.assertTrue(gen.keep(p), p)
        for prefix in ts.PREFIX_ALLOWED:
            self.assertTrue(gen.keep(prefix + "x.txt"), prefix)
        self.assertTrue(gen.keep("code/rust/crates/sim-core/tests/enters_census_allow.txt"))
        self.assertTrue(gen.keep("code/rust/crates/sim-core/tests/fixtures/f.json"))

    def test_a_tracked_tmp_file_is_an_input_and_an_untracked_one_is_scratch(self):
        with mock.patch.object(gen, "TRACKED_TMP", {"code/tests/fixtures/input.tmp"}):
            self.assertTrue(gen.keep("code/tests/fixtures/input.tmp"))
            self.assertFalse(gen.keep("code/tests/fixtures/scratch-1234.tmp"))
            self.assertFalse(gen.keep("code/rust/target/x.tmp"))
        with mock.patch.object(gen, "TRACKED_TMP", True):  # git could not say: keep every .tmp
            self.assertTrue(gen.keep("code/data/x.tmp"))

    def test_tracked_tmp_files_are_read_from_git(self):
        with tempfile.TemporaryDirectory() as d:
            git = git_repo(d)
            write(d, "code/tests/fixtures/input.tmp")
            write(d, "code/tests/fixtures/other.json")
            git("add", "-A")
            git("commit", "-q", "-m", "x")
            write(d, "code/tests/fixtures/scratch.tmp")
            with mock.patch.object(gen, "ROOT", os.path.realpath(d)), mock.patch.object(gen, "TRACKED_TMP", None):
                self.assertTrue(gen.keep("code/tests/fixtures/input.tmp"))
                self.assertFalse(gen.keep("code/tests/fixtures/scratch.tmp"))
            with tempfile.TemporaryDirectory() as plain, mock.patch.object(gen, "ROOT", plain), mock.patch.object(gen, "TRACKED_TMP", None):
                self.assertTrue(gen.keep("code/data/x.tmp"))  # not a repository: nothing is known to be scratch


class CompileInputs(unittest.TestCase):
    """rustc's dependency files list what a binary embeds: data files are inputs, Rust sources are not (the selector
    handles those: a changed .rs is a test, a helper or full)"""

    def test_text_json_and_markdown_are_data_inputs_and_rust_is_not(self):
        with tempfile.TemporaryDirectory() as d:
            root = os.path.realpath(d)
            for p in ("code/rust/crates/sim-core/tests/leaves_inventory.txt", "code/data/plans/x.toml", "decklists/JD/g.md",
                      "code/tests/fixtures/f.json", "code/rust/crates/sim-core/src/lib.rs", "code/rust/crates/sim-core/tests/t.rs"):
                write(root, p)
            os.makedirs(os.path.join(root, "code/data/plans/dir"))
            with mock.patch.object(gen, "ROOT", root), mock.patch.object(gen, "RUST", os.path.join(root, "code", "rust")):
                got = gen.data_inputs([os.path.join(root, p) for p in (
                    "code/rust/crates/sim-core/tests/leaves_inventory.txt", "code/data/plans/x.toml", "decklists/JD/g.md",
                    "code/tests/fixtures/f.json", "code/rust/crates/sim-core/src/lib.rs", "code/rust/crates/sim-core/tests/t.rs",
                    "code/rust/target/release/deps/x.d", "code/data/plans/dir")])
            self.assertEqual(got, {"code/rust/crates/sim-core/tests/leaves_inventory.txt", "code/data/plans/x.toml", "decklists/JD/g.md",
                                   "code/tests/fixtures/f.json"})


class Canaries(unittest.TestCase):
    def test_panic_sites_are_normalised_and_deduplicated(self):
        out = ("thread 'a' panicked at crates/sim-core/src/testkit.rs:246:17:\nboom\n"
               "thread 'b' panicked at /home/x/rust/crates/sim-core/src/testkit.rs:246:9:\nboom\n"
               "thread 'c' panicked at /rustc/0123abcd/library/core/src/option.rs:1999:5:\n"
               "thread 'd' panicked at crates/sim-core/tests/validator.rs:12:5:\n")
        self.assertEqual(gen.panic_sites(out), ["crates/sim-core/src/testkit.rs:246",
                                                "rustc:library/core/src/option.rs:1999",
                                                "crates/sim-core/tests/validator.rs:12"])
        self.assertEqual(gen.panic_sites("test result: ok"), [])

    def test_own_source(self):
        self.assertTrue(gen.own_source("crates/sim-core/tests/validator.rs:12", "sim-core/validator"))
        self.assertTrue(gen.own_source("crates/sim-core/tests/validator/helper.rs:12", "sim-core/validator"))
        self.assertFalse(gen.own_source("crates/sim-core/tests/validator.rs:12", "sim-core/other"))
        self.assertFalse(gen.own_source("crates/sim-core/tests/validator_two.rs:12", "sim-core/validator"))
        self.assertFalse(gen.own_source("crates/sim-core/src/testkit.rs:246", "sim-core/--lib"))

    def test_two_smallest_per_site_and_every_own_source_failure(self):
        site = "crates/sim-core/src/testkit.rs:246"
        failures = {"sim-core/c": {site}, "sim-core/a": {site}, "sim-core/b": {site}, "sim-core/d": {site, "crates/sim-core/src/ai/plan_data.rs:1089"},
                    "sim-core/validator": {"crates/sim-core/tests/validator.rs:12"},
                    "cardgen/silent": {""}}
        sizes = {"sim-core/a": 30, "sim-core/b": 10, "sim-core/c": 10, "sim-core/d": 5, "sim-core/validator": 99, "cardgen/silent": 7}
        canaries, info = gen.choose_canaries(failures, sizes)
        self.assertEqual(info["sites"][site], {"failing": 4, "canaries": ["sim-core/d", "sim-core/b"]})
        self.assertEqual(info["sites"]["crates/sim-core/src/ai/plan_data.rs:1089"]["canaries"], ["sim-core/d"])
        self.assertEqual(info["sites"]["(no panic message)"]["canaries"], ["cardgen/silent"])
        self.assertEqual(info["validators"], ["sim-core/validator"])
        self.assertEqual(canaries, ["cardgen/silent", "sim-core/b", "sim-core/d", "sim-core/validator"])

    def test_the_choice_does_not_depend_on_order_or_timing(self):
        site = "crates/sim-core/src/testkit.rs:246"
        sizes = {"x/a": 1, "x/b": 1, "x/c": 1}
        one = gen.choose_canaries({"x/a": {site}, "x/b": {site}, "x/c": {site}}, sizes)
        two = gen.choose_canaries(dict(reversed(list({"x/a": {site}, "x/b": {site}, "x/c": {site}}.items()))), sizes)
        self.assertEqual(one, two)
        self.assertEqual(one[0], ["x/a", "x/b"])

    def test_no_failures_no_canaries(self):
        self.assertEqual(gen.choose_canaries({}, {}), ([], {"sites": {}, "validators": []}))


DOC = {"version": 1, "formats": {"a": 1}, "mine": [{"key": "gix", "cards": ["A"]}], "pool": [{"key": "cloud", "cards": ["B"]}]}
CARDS = {"version": 1, "cards": [{"name": "A", "x": 1}, {"name": "B", "x": 2}]}


class Variants(unittest.TestCase):
    def test_unknown_card_in_a_new_pool_deck(self):
        before = json.dumps(DOC)
        out = gen.variant_decks_unknown_card(DOC)
        self.assertEqual(json.dumps(DOC), before)  # the input is not edited
        self.assertEqual(out["mine"], DOC["mine"])
        added = out["pool"][-1]
        self.assertEqual(added["key"], "__sentinel__")
        self.assertEqual(added["cards"], [gen.SENTINEL_CARD])
        self.assertEqual(len(out["pool"]), 2)

    def test_deck_whose_cards_is_a_number(self):
        out = gen.variant_decks_cards_a_number(DOC)
        self.assertEqual(out["pool"][-1]["key"], "__sentinel__")
        self.assertIsInstance(out["pool"][-1]["cards"], int)

    def test_a_card_record_twice(self):
        out = gen.variant_cards_duplicate(CARDS)
        names = [c["name"] for c in out["cards"]]
        self.assertEqual(names, ["A", "B", "A"])
        self.assertEqual(len(CARDS["cards"]), 2)

    def test_the_variants_cover_both_catalogs_and_name_themselves(self):
        self.assertEqual([v[1] for v in gen.VARIANTS], ["code/data/decks.json", "code/data/decks.json", "code/data/cards.json"])
        self.assertTrue(all(v[0].startswith("V") for v in gen.VARIANTS))


class PerturbedFiles(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = os.path.realpath(self.tmp.name)
        self.original = json.dumps(DOC, indent=4) + "\n"  # a formatting json.dump will not reproduce
        write(self.root, "code/data/decks.json", self.original)
        self.patch = mock.patch.object(gen, "ROOT", self.root)
        self.patch.start()
        self.addCleanup(self.patch.stop)

    def read(self):
        with open(os.path.join(self.root, "code/data/decks.json"), "rb") as fh:
            return fh.read()

    def test_edited_inside_and_restored_byte_for_byte(self):
        with gen.Perturbed("code/data/decks.json", gen.variant_decks_unknown_card):
            self.assertIn(b"__sentinel__", self.read())
            self.assertEqual(len(gen.RESTORE), 1)
        self.assertEqual(self.read(), self.original.encode())
        self.assertEqual(gen.RESTORE, {})

    def test_restored_when_the_body_raises(self):
        with self.assertRaises(RuntimeError):
            with gen.Perturbed("code/data/decks.json", gen.variant_decks_cards_a_number):
                raise RuntimeError("boom")
        self.assertEqual(self.read(), self.original.encode())

    def test_restore_all_puts_back_what_a_signal_interrupted(self):
        p = gen.Perturbed("code/data/decks.json", gen.variant_decks_unknown_card)
        p.__enter__()
        self.assertIn(b"__sentinel__", self.read())
        gen.restore_all()  # what stop_all does on SIGTERM
        self.assertEqual(self.read(), self.original.encode())
        self.assertEqual(gen.RESTORE, {})

    def test_stop_all_restores_the_files(self):
        p = gen.Perturbed("code/data/decks.json", gen.variant_decks_unknown_card)
        p.__enter__()
        with self.assertRaises(SystemExit):
            gen.stop_all(15, None)
        self.assertEqual(self.read(), self.original.encode())


def git_repo(d):
    def git(*a):
        return subprocess.run(["git", "-C", d, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", *a],
                              check=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout.decode().strip()
    git("init", "-q", "-b", "main")
    return git


class TreeHashAndDirtyCheck(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = os.path.realpath(self.tmp.name)
        self.git = git_repo(self.root)
        os.makedirs(os.path.join(self.root, "code", "scripts"))
        shutil.copy(os.path.join(SCRIPTS, "test-select"), os.path.join(self.root, "code", "scripts", "test-select"))
        for p, t in (("code/rust/crates/sim-core/src/lib.rs", "pub fn a() {}\n"),
                     ("code/rust/crates/sim-core/tests/t.rs", "#[test] fn t() {}\n"),
                     ("code/rust/crates/sim-core/tests/user.rs", 'include!("shared.rs");\n'),
                     ("code/rust/crates/sim-core/tests/shared.rs", "pub fn s() {}\n"),
                     ("code/data/decks.json", json.dumps(DOC)), ("code/data/cards.json", json.dumps(CARDS)),
                     ("decklists/x.md", "x\n")):
            write(self.root, p, t)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "base")
        patch = mock.patch.object(gen, "ROOT", self.root)
        patch.start()
        self.addCleanup(patch.stop)

    def committed(self):
        return ts.GitRepo(self.root, "HEAD").tree_hash()

    def test_the_working_tree_hash_equals_the_selectors_hash_of_the_same_commit(self):
        self.assertEqual(gen.working_tree_hash(), self.committed())

    def test_unstaged_staged_and_new_files_are_handled_like_a_later_commit(self):
        base = gen.working_tree_hash()
        write(self.root, "code/data/decks.json", json.dumps(dict(DOC, version=2)))   # list file edited, unstaged
        write(self.root, "decklists/new.md", "new\n")                              # untracked
        self.assertEqual(gen.working_tree_hash(), base)
        write(self.root, "code/rust/crates/sim-core/src/lib.rs", "pub fn a() { }\n")    # engine edit, unstaged
        engine = gen.working_tree_hash()
        self.assertNotEqual(engine, base)
        self.git("add", "code/rust/crates/sim-core/src/lib.rs")                         # the same edit, staged
        self.assertEqual(gen.working_tree_hash(), engine)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "engine")
        self.assertEqual(self.committed(), engine)                                 # what test-select sees at that commit

    def test_shared_helpers_and_standalone_tests_are_covered_but_probe_lists_are_not(self):
        base = gen.working_tree_hash()
        write(self.root, "code/rust/crates/sim-core/tests/t.rs", "#[test] fn t() { }\n")
        self.assertNotEqual(gen.working_tree_hash(), base)       # a test's reads are measured from its source
        self.git("checkout", "--", "code/rust/crates/sim-core/tests/t.rs")
        write(self.root, "code/rust/crates/sim-core/tests/shared.rs", "pub fn s() { }\n")
        self.assertNotEqual(gen.working_tree_hash(), base)
        self.git("checkout", "--", "code/rust/crates/sim-core/tests/shared.rs")
        write(self.root, "code/rust/crates/sim-core/tests/practice_trigger_probe.rs", "#[test] fn p() { }\n")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "probe file")
        probe = gen.working_tree_hash()
        write(self.root, "code/rust/crates/sim-core/tests/practice_trigger_probe.rs", "#[test] fn p() { /* a list entry */ }\n")
        self.assertEqual(gen.working_tree_hash(), probe)         # the list-edited test files stay out of the hash

    def test_a_mode_change_is_covered_staged_unstaged_or_committed(self):
        write(self.root, "code/scripts/behavior", "#!/bin/sh\n")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "script")
        base = gen.working_tree_hash()
        os.chmod(os.path.join(self.root, "code/scripts/behavior"), 0o755)       # unstaged mode change, same blob
        unstaged = gen.working_tree_hash()
        self.assertNotEqual(unstaged, base)
        self.git("add", "code/scripts/behavior")
        self.assertEqual(gen.working_tree_hash(), unstaged)
        write(self.root, "code/scripts/behavior", "#!/bin/sh\necho\n")         # staged mode, then content edited unstaged
        edited = gen.working_tree_hash()
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "executable")
        self.assertEqual(self.committed(), edited)

    def test_a_deleted_tracked_file_leaves_the_hash(self):
        base = gen.working_tree_hash()
        os.remove(os.path.join(self.root, "code/rust/crates/sim-core/src/lib.rs"))
        self.assertNotEqual(gen.working_tree_hash(), base)

    def test_the_tooling_files_are_not_covered(self):
        base = gen.working_tree_hash()
        write(self.root, "code/scripts/test-select", "# edited\n" + open(os.path.join(self.root, "code", "scripts", "test-select")).read())
        self.assertEqual(gen.working_tree_hash(), base)

    def test_dirty_catalogs_are_refused_clean_ones_and_other_files_are_not(self):
        self.assertEqual(gen.catalogs_dirty(), "")
        write(self.root, "decklists/x.md", "changed\n")
        write(self.root, "code/rust/crates/sim-core/src/lib.rs", "changed\n")
        self.assertEqual(gen.catalogs_dirty(), "")
        write(self.root, "code/data/cards.json", json.dumps(dict(CARDS, version=9)))
        self.assertIn("code/data/cards.json", gen.catalogs_dirty())
        self.git("checkout", "--", "code/data/cards.json")
        write(self.root, "code/data/decks.json", "{}")
        self.assertIn("code/data/decks.json", gen.catalogs_dirty())

    def test_check_reports_fresh_and_stale(self):
        out = os.path.join(self.root, "manifest.json")
        with open(out, "w") as fh:
            json.dump({"tree_hash": gen.working_tree_hash()}, fh)
        for expect_exit, edit in ((0, None), (1, "code/rust/crates/sim-core/src/lib.rs")):
            if edit:
                write(self.root, edit, "pub fn a() { }\n")
            buf = io.StringIO()
            with mock.patch.object(sys, "argv", ["test-impact-gen", "--check", "--out", out]), \
                    contextlib.redirect_stdout(buf), self.assertRaises(SystemExit) as cm:
                gen.main()
            self.assertEqual(cm.exception.code, expect_exit, buf.getvalue())
            self.assertIn("fresh" if expect_exit == 0 else "stale", buf.getvalue())


class SelfCheck(unittest.TestCase):
    def test_http_catalog_must_show_its_reads(self):
        good = {"practice/http_catalog": {"reads": ["code/data/decks.json", "decklists/", "code/data/cards.json"]}}
        self.assertEqual(gen.self_check(good), [])
        files_only = {"practice/http_catalog": {"reads": ["code/data/decks.json", "decklists/JD/gix.md"]}}
        self.assertEqual(gen.self_check(files_only), [])  # a file under decklists/ counts as reading it
        lost = {"practice/http_catalog": {"reads": []}}
        self.assertEqual(gen.self_check(lost), ["practice/http_catalog does not read code/data/decks.json",
                                                "practice/http_catalog does not read decklists/"])
        self.assertEqual(gen.self_check({}), [])


class Analyse(unittest.TestCase):
    VOCAB = ["gix", "cloud"]

    def test_uses_and_scan_flags(self):
        uses, decks, cards = gen.analyse("sim-core", "test", {"code/data/decks.json", "code/data/cards.json"},
                                         'let g = table(&["gix", "kefka"]);', self.VOCAB)
        self.assertEqual((uses, decks, cards), (["gix"], False, False))
        _, decks, cards = gen.analyse("sim-core", "test", {"code/data/decks.json", "code/data/cards.json"},
                                      "for d in decks() { } for c in db().iter() {}", self.VOCAB)
        self.assertEqual((decks, cards), (True, True))
        _, decks, _ = gen.analyse("practice", "test", {"code/data/decks.json"}, "", self.VOCAB)
        self.assertTrue(decks)  # outside sim-core's integration tests every reader may scan every deck
        _, decks, cards = gen.analyse("sim-core", "test", set(), "decks()", self.VOCAB)
        self.assertEqual((decks, cards), (False, False))


class CommittedManifest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with open(os.path.join(SCRIPTS, "test-impact.json")) as fh:
            cls.m = json.load(fh)

    def test_shape(self):
        m = self.m
        self.assertEqual(m["version"], ts.MANIFEST_VERSION)
        self.assertRegex(m["tree_hash"], r"^[0-9a-f]{64}$")
        for k in ("deck_keys", "deps", "embedded", "binaries", "incomplete", "canaries", "canary_info"):
            self.assertIn(k, m)
        self.assertTrue(set(m["incomplete"]) <= set(m["binaries"]))

    def test_the_http_tests_reach_the_catalog_through_their_symlinks(self):
        # the failure that made six practice/http_* binaries look as if they read nothing
        reads = self.m["binaries"]["practice/http_catalog"]["reads"]
        self.assertIn("code/data/decks.json", reads)
        self.assertTrue(any(r == "decklists/" or r.startswith("decklists/") for r in reads), reads)

    def test_every_canary_is_a_binary_and_there_are_some(self):
        self.assertTrue(self.m["canaries"])
        self.assertTrue(set(self.m["canaries"]) <= set(self.m["binaries"]))
        self.assertTrue(set(self.m["canary_info"]["validators"]) <= set(self.m["canaries"]))
        for site, info in self.m["canary_info"]["sites"].items():
            self.assertTrue(set(info["canaries"]) <= set(self.m["canaries"]), site)

    def test_rule_and_ci_files_are_excluded_from_the_hash_only_while_no_binary_reads_them(self):
        readers = {}
        for k, b in self.m["binaries"].items():
            for r in b["reads"]:
                for path in ("CLAUDE.md", "AGENTS.md", ".github/workflows/ci.yml"):
                    if r == path or (r.endswith("/") and path.startswith(r)):
                        readers.setdefault(path, set()).add(k)
        for path in ("CLAUDE.md", "AGENTS.md", ".github/workflows/ci.yml"):
            if path in readers:
                self.assertFalse(ts.hash_excluded(path),
                                 "%s is read by %s, so it must be in the staleness hash: remove its exclusion in "
                                 "code/scripts/test-select (HASH_EXCLUDED / HASH_EXCLUDED_PREFIXES)" % (path, sorted(readers[path])))
            # no reader: excluding it is allowed (the PR that changes it is still full), not required

    def test_the_generator_records_reads_of_those_files(self):
        # the check above is only worth something while the generator would show such a read
        for rel in ("CLAUDE.md", "AGENTS.md", ".github/workflows/ci.yml", ".github/"):
            self.assertTrue(gen.keep(rel), rel)

    def test_a_binary_that_reads_nothing_is_not_an_http_test_unless_it_is_incomplete(self):
        empty = {k for k, b in self.m["binaries"].items() if not b["reads"]}
        http = {k for k in empty if k.startswith("practice/http_")}
        self.assertLessEqual(http, set(self.m["incomplete"]), http)


if __name__ == "__main__":
    unittest.main()
