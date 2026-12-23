"""Adversarial selector tests. They failed on acd90d0e, the first version of crates mode.

Standard library only; no cargo, network, or edits to the checkout under review.
"""
import importlib.machinery
import importlib.util
import json
import os
import subprocess
import tempfile
import unittest

from test_select import FakeRepo, ci_step, git_repo, write


HERE = os.path.dirname(os.path.abspath(__file__))
_loader = importlib.machinery.SourceFileLoader("test_select_adv_tool", os.path.join(HERE, "..", "test-select"))
_spec = importlib.util.spec_from_loader(_loader.name, _loader)
ts = importlib.util.module_from_spec(_spec)
_loader.exec_module(ts)

C = "code/rust/crates/"
DEPS = {
    "sim-core": "",
    "practice": 'sim-core = { path = "../sim-core" }',
    "cardgen": 'sim-core = { path = "../sim-core" }',
    "sim-cli": 'cardgen = { path = "../cardgen" }\nsim-core = { path = "../sim-core" }',
}
MANIFEST = {"version": 2, "tree_hash": "H", "binaries": {}, "incomplete": []}
DOC = "documents/notes.md"
# A directory reader needs no literal mention of any one document's basename.
READER = '#[test]\nfn read_documents() {\n' \
         '    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");\n' \
         '    for f in std::fs::read_dir(root.join("documents")).unwrap() {\n' \
         '        assert_eq!(std::fs::read_to_string(f.unwrap().path()).unwrap(), "original\\n");\n    }\n}\n'


def modified(*paths):
    return [("M", p, None) for p in paths]


def repo(changes, extra=None, deps=None, tree_hash="H"):
    head = {C + c + "/Cargo.toml": '[package]\nname = "%s"\n[dependencies]\n%s\n' % (c, d)
            for c, d in {**DEPS, **(deps or {})}.items()}
    head.update(extra or {})
    return FakeRepo(changes, head=head, tree_hash=tree_hash)


def decide(r, manifest=MANIFEST):
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "manifest.json")
        if manifest is not None:
            with open(path, "w") as fh:
                json.dump(manifest, fh)
        return ts.decide(r, path, cap=False)


class ManifestSafety(unittest.TestCase):
    def test_stale_document_manifest_must_not_turn_full_into_no_tests(self):
        r = repo(modified(DOC), {C + "sim-core/tests/documents.rs": READER}, tree_hash="NEW")
        p = decide(r)
        self.assertEqual(p["mode"], "full", p)

    def test_mixed_code_and_document_change_must_check_manifest_freshness(self):
        r = repo(modified(C + "practice/src/lib.rs", DOC),
                 {C + "sim-core/tests/documents.rs": READER}, tree_hash="NEW")
        p = decide(r)
        self.assertEqual(p["mode"], "full", p)

    def test_document_freshness_error_must_remain_full(self):
        r = repo(modified(DOC), {C + "sim-core/tests/documents.rs": READER},
                 tree_hash=RuntimeError("git tree unavailable"))
        p = decide(r)
        self.assertEqual(p["mode"], "full", p)

    def test_unsupported_document_manifest_version_must_remain_full(self):
        r = repo(modified(DOC), {C + "sim-core/tests/documents.rs": READER})
        p = decide(r, dict(MANIFEST, version=1))
        self.assertEqual(p["mode"], "full", p)

    def test_missing_document_manifest_stays_full(self):
        self.assertEqual(decide(repo(modified(DOC)), None)["mode"], "full")

    def test_fresh_manifest_selects_document_directory_reader(self):
        manifest = dict(MANIFEST, binaries={"sim-core/documents": {"reads": ["documents/"]}})
        r = repo(modified(DOC), {C + "sim-core/tests/documents.rs": READER})
        self.assertIn("sim-core", decide(r, manifest)["selected"])


class DependencyForms(unittest.TestCase):
    def test_renamed_inherited_workspace_dependency_reaches_its_consumers(self):
        root = '[workspace]\nmembers = ["crates/sim-core", "crates/practice", "crates/cardgen", "crates/sim-cli"]\n' \
               '[workspace.dependencies]\nui = { package = "practice", path = "crates/practice" }\n'
        r = repo(modified(C + "practice/src/lib.rs"), {"code/rust/Cargo.toml": root},
                 deps={"cardgen": DEPS["cardgen"] + '\nui = { workspace = true }'})
        p = decide(r)
        self.assertEqual(p.get("crates"), ["cardgen", "practice", "sim-cli"], p)

    def test_direct_renamed_normal_dev_build_and_target_dependencies_work(self):
        for table in ("dependencies", "dev-dependencies", "build-dependencies", 'target."cfg(unix)".dependencies'):
            with self.subTest(table=table):
                cargo = '[package]\nname = "cardgen"\n[%s]\nui = { package = "practice", path = "../practice" }\n' % table
                r = repo(modified(C + "practice/src/lib.rs"), {C + "cardgen/Cargo.toml": cargo})
                self.assertEqual(decide(r)["crates"], ["cardgen", "practice", "sim-cli"])

    def test_new_or_removed_crate_manifest_is_full(self):
        for status, crate in (("A", "new-crate"), ("D", "practice")):
            with self.subTest(status=status):
                extra = {C + "new-crate/Cargo.toml": '[package]\nname = "new-crate"\n'} if status == "A" else {}
                r = repo([(status, C + crate + "/Cargo.toml", None)], extra)
                if status == "D":
                    r.head.pop(C + "practice/Cargo.toml")
                    r.files.remove(C + "practice/Cargo.toml")
                self.assertEqual(decide(r)["mode"], "full")

    def test_cross_crate_rename_tests_both_owners_and_source_reader(self):
        changes = [("R", C + "practice/src/decks.rs", C + "sim-cli/src/decks.rs")]
        r = repo(changes, {C + "cardgen/tests/names.rs": 'read("code/rust/crates/sim-cli/src/decks.rs");'})
        self.assertEqual(decide(r)["crates"], ["cardgen", "practice", "sim-cli"])

    def test_deleted_file_still_selects_literal_cross_crate_reader(self):
        r = repo([("D", C + "practice/static/help.txt", None)],
                 {C + "cardgen/tests/help.rs": 'let _ = include_str!("../../practice/static/help.txt");'})
        self.assertEqual(decide(r)["crates"], ["cardgen", "practice", "sim-cli"])


class RealGitAndCi(unittest.TestCase):
    def test_stale_document_change_can_skip_cargo_in_real_ci_step(self):
        """Real git + selector + workflow shell, with no fake selector and no Rust commands."""
        with tempfile.TemporaryDirectory() as d:
            git = git_repo(d)
            for name in ("test-select", "layout.py"):
                with open(os.path.join(HERE, "..", name)) as fh:
                    write(d, "code/scripts/" + name, fh.read())
            for path, text in repo([]).head.items():
                write(d, path, text)
            write(d, DOC, "original\n")
            write(d, "code/data/.keep", "")
            write(d, "decklists/.keep", "")
            git("add", "-A")
            git("commit", "-q", "-m", "measured baseline")
            baseline = ts.GitRepo(d, "HEAD", "HEAD").tree_hash()
            write(d, "code/scripts/test-impact.json", json.dumps(dict(MANIFEST, tree_hash=baseline)))
            # The reader arrives after measurement, so the recorded read set cannot be trusted.
            write(d, C + "sim-core/tests/documents.rs", READER)
            git("add", "-A")
            git("commit", "-q", "-m", "add document reader without refreshing manifest")
            git("checkout", "-q", "-b", "fork-main")
            write(d, DOC, "changed\n")
            git("add", DOC)
            git("commit", "-q", "-m", "document change")
            git("checkout", "-q", "main")
            git("merge", "-q", "--no-ff", "-m", "synthetic pull request merge", "fork-main")
            output = os.path.join(d, "outputs")
            env = dict(os.environ, EVENT="pull_request", REF="refs/pull/7/merge", GITHUB_OUTPUT=output, RUNNER_TEMP=d)
            r = subprocess.run(["bash", "-e", "-o", "pipefail", "-c", ci_step("Select the tests")],
                               cwd=d, env=env, capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            with open(output) as fh:
                selected = fh.read()
            # Only exercise the empty-ARGS branch; never invoke Cargo if selection is repaired.
            if selected == "mode=crates\nownership=false\nargs<<ARGS_EOF\n\nARGS_EOF\n":
                for step in ("Build the selected tests", "Run the selected tests"):
                    run = subprocess.run(["/bin/bash", "-e", "-o", "pipefail", "-c", ci_step(step)],
                                         cwd=d, env=dict(env, ARGS="", PATH="/nonexistent"), capture_output=True, text=True)
                    self.assertEqual((run.returncode, run.stdout, run.stderr), (0, "", ""))
            self.assertTrue(selected.startswith("mode=full\n"), selected + r.stdout)

    def test_real_merge_diff_against_first_parent_covers_fork_changes(self):
        with tempfile.TemporaryDirectory() as d:
            git = git_repo(d)
            write(d, "base.txt", "base")
            git("add", "-A")
            git("commit", "-q", "-m", "base")
            git("checkout", "-q", "-b", "fork-main")
            write(d, C + "practice/src/lib.rs", "pub fn new() {}")
            git("add", "-A")
            git("commit", "-q", "-m", "fork change")
            git("checkout", "-q", "main")
            write(d, "main-only.txt", "main")
            git("add", "-A")
            git("commit", "-q", "-m", "main advanced")
            git("merge", "-q", "--no-ff", "-m", "pull request", "fork-main")
            self.assertEqual(ts.GitRepo(d, "HEAD^1", "HEAD").changes(), [("A", C + "practice/src/lib.rs", None)])


if __name__ == "__main__":
    unittest.main()
