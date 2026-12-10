"""The Python and shell resolvers agree for split checkouts, flat bundles and symlinks."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import layout


class LayoutTests(unittest.TestCase):
    def shell(self, function, *args):
        return Path(subprocess.check_output(
            ["sh", "-c", '. "$1"; shift; "$@"', "sh", str(SCRIPTS / "layout.sh"), function, *map(str, args)],
            text=True).strip())

    def test_split_flat_and_symlinked_code_root(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for split in (False, True):
                repo = root / ("split" if split else "flat")
                code = repo / "code" if split else repo
                for directory in (code / "data", repo / "decklists", repo / "documents", repo / ("documents/audit" if split else "audit")):
                    directory.mkdir(parents=True, exist_ok=True)
                nested = code / "rust/crates"
                nested.mkdir(parents=True)
                link = root / ("split-link" if split else "flat-link")
                link.symlink_to(code)
                for start in (repo, code, link):
                    self.assertEqual(layout.code_root(start), code)
                    self.assertEqual(self.shell("layout_code_root", start), code)
                    self.assertEqual(layout.repo_root(start), repo)
                    self.assertEqual(self.shell("layout_repo_root", start), repo)
                    for name in ("decklists", "audit", "documents"):
                        self.assertEqual(self.shell("layout_sibling", start, name), layout.sibling(start, name))
                self.assertEqual(layout.discover(nested), code)
                self.assertEqual(self.shell("layout_discover", nested), code)
            scratch = root / "scratch"
            scratch.mkdir()
            (scratch / "data").symlink_to(root / "split/code/data")
            (scratch / "decklists").mkdir()
            self.assertEqual(layout.code_root(scratch), scratch)
            self.assertEqual(self.shell("layout_code_root", scratch), scratch)

    def test_sparse_flat_trees_agree_in_python_shell_and_rust_rule(self):
        # flat when any of decklists, audit, documents sits in C (the rule in sim_core::layout::repo_root)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for only in ("decklists", "audit", "documents"):
                tree = root / only
                (tree / "data").mkdir(parents=True)
                (tree / only).mkdir()
                self.assertEqual(layout.repo_root(tree), tree)
                self.assertEqual(self.shell("layout_repo_root", tree), tree)
            bare = root / "bare"
            (bare / "data").mkdir(parents=True)
            self.assertEqual(layout.repo_root(bare), root)
            self.assertEqual(self.shell("layout_repo_root", bare), root)
            # a flat tree with decklists but no audit yet still keeps audit inside itself
            flat = root / "decklists"
            self.assertEqual(layout.sibling(flat, "audit"), flat / "audit")
            self.assertEqual(self.shell("layout_sibling", flat, "audit"), flat / "audit")
            # a split checkout without documents/audit yet names the split place
            split = root / "split"
            (split / "code/data").mkdir(parents=True)
            (split / "decklists").mkdir()
            self.assertEqual(layout.sibling(split, "audit"), split / "documents/audit")
            self.assertEqual(self.shell("layout_sibling", split, "audit"), split / "documents/audit")

    def test_a_stray_audit_folder_in_code_does_not_flip_a_split_checkout_to_flat(self):
        with tempfile.TemporaryDirectory() as tmp:
            split = Path(tmp) / "split"
            (split / "code/data").mkdir(parents=True)
            (split / "decklists").mkdir()
            for stray in ("audit", "documents", "decklists"):
                (split / "code" / stray).mkdir()
            code = split / "code"
            self.assertEqual(layout.repo_root(split), split)
            self.assertEqual(self.shell("layout_repo_root", split), split)
            self.assertEqual(layout.sibling(split, "audit"), split / "documents/audit")
            self.assertEqual(self.shell("layout_sibling", split, "audit"), split / "documents/audit")
            self.assertEqual(layout.code_root(code), code)

    def test_empty_path_is_refused_by_the_shell_resolver(self):
        for function in ("layout_code_root", "layout_repo_root"):
            self.assertNotEqual(subprocess.run(
                ["sh", "-c", '. "$1"; "$2" ""', "sh", str(SCRIPTS / "layout.sh"), function],
                capture_output=True).returncode, 0)

    def test_weekly_reset_resolves_clone_and_parent_stage_state(self):
        for split, override in ((False, ""), (True, ""), (True, "target"), (True, "binary")):
            with self.subTest(split=split, override=override), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                env = dict(os.environ, KNOWLEDGE_MAIN=str(root / "main"), KNOWLEDGE_CACHE=str(root / "cache"),
                           KNOWLEDGE_REPO=str(root / "clone"), KNOWLEDGE_REPO_URL="fixture", KNOWLEDGE_NO_SCOPE="1",
                           FIXTURE_CODE="code" if split else ".", FIXTURE_TMP=tmp)
                env.pop("CARGO_TARGET_DIR", None)
                env.pop("KNOWLEDGE_CARDGEN", None)
                if override == "target":
                    env["CARGO_TARGET_DIR"] = str(root / "custom-target")
                if override == "binary":
                    binary = root / "prebuilt"
                    binary.write_text("#!/bin/sh\nexit 0\n")
                    binary.chmod(0o755)
                    env["KNOWLEDGE_CARDGEN"] = str(binary)
                script = r'''
source "$1/knowledge-weekly.sh"
RUN_DIR=$FIXTURE_TMP/run
mkdir -p "$RUN_DIR"
STAGES_FILE=$RUN_DIR/stages.tsv
# A no-checkout clone has no code/data until reset. No real git, cargo, flock or build runs.
git() {
  if [[ $1 == clone ]]; then mkdir -p "$REPO/.git"; return; fi
  if [[ $3 == reset ]]; then mkdir -p "$REPO/$FIXTURE_CODE/data" "$REPO/$FIXTURE_CODE/rust"; fi
  if [[ $3 == rev-parse ]]; then echo fixture; fi
  if [[ $3 == fetch && ${FAIL_FETCH:-0} == 1 ]]; then return 1; fi
  return 0
}
flock() { shift 5; "$@"; }
cargo() {
  [[ $PWD == "$(cd "$REPO/$FIXTURE_CODE/rust" && pwd)" ]] || return 91
  mkdir -p "$CARGO_TARGET_DIR/release"
  printf '#!/bin/sh\nexit 0\n' >"$CARGO_TARGET_DIR/release/cardgen"
  chmod +x "$CARGO_TARGET_DIR/release/cardgen"
}
run_stage 1 fetch-build stage_fetch_build
[[ $RUN_STATUS == ok ]]
[[ $REPO_CODE == "$(cd "$REPO/$FIXTURE_CODE" && pwd)" ]]
[[ $CARDGEN == "${KNOWLEDGE_CARDGEN:-$CARGO_TARGET_DIR/release/cardgen}" ]]
need_cardgen
FAIL_FETCH=1
run_stage 1 fetch-build stage_fetch_build
[[ $RUN_STATUS == fail ]]
need_cardgen
'''
                result = subprocess.run(["bash", "-c", script, "bash", str(SCRIPTS)], env=env,
                                        text=True, capture_output=True)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
