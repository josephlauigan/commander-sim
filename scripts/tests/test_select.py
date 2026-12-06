"""Tests of scripts/test-select: classification (list or full mode), selection and the manifest fallback.

No cargo, no network, no real repository history: the change, the files and the manifest are small made-up values.
Run from the repository root:  python3 -m unittest scripts/tests/test_select.py
"""
import importlib.machinery
import importlib.util
import json
import os
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
_loader = importlib.machinery.SourceFileLoader("test_select_tool", os.path.join(HERE, "..", "test-select"))
_spec = importlib.util.spec_from_loader("test_select_tool", _loader)
ts = importlib.util.module_from_spec(_spec)
_loader.exec_module(ts)

CARDS = {"version": 1, "cards": [{"name": "A", "x": 1}, {"name": "B", "x": 2}]}
SCRY = {"a": {"name": "A", "cmc": 1}, "b": {"name": "B", "cmc": 2}}


class FakeRepo:
    """changes plus head files; `base` holds old contents of files whose additions-only check is wanted"""

    def __init__(self, changes, files=(), head=None, base=None):
        self._changes = changes
        self.head = dict(head or {})
        self.base = dict(base or {})
        self.files = list(files) + list(self.head)

    def changes(self):
        return self._changes

    def read_head(self, p):
        return self.head.get(p)

    def read_base(self, p):
        return self.base.get(p)

    def head_files(self):
        return self.files


def M(*paths):
    return [("M", p, None) for p in paths]


def B(reads=(), uses=(), decks=False, cards=False):
    return {"reads": list(reads), "uses": list(uses), "scans_decks": decks, "scans_cards": cards}


MANIFEST = {
    "version": 1,
    "deck_keys": ["gix", "cloud", "urdragon"],
    "deps": {"sim-core": [], "practice": ["sim-core"], "cardgen": []},
    "embedded": {"sim-core": ["data/plans/", "data/plans/gix.toml", "data/plans/cloud.toml", "data/eval/model.toml"]},
    "binaries": {
        "cardgen/ownership": B(["data/decks.json", "data/ownership.toml"], decks=True),
        "cardgen/equivalence": B(["data/cards.json", "data/decks.json"], decks=True, cards=True),
        "cardgen/unrelated": B(["rust/crates/cardgen/tests/fixtures/find_oracle.json"]),
        "cardgen/--lib": B(),
        "practice/commander_practice_fixture": B(
            ["rust/crates/practice/tests/fixtures/commander_practice.json", "data/decks.json"], decks=True),
        "sim-core/dirreader": B(["audit/phase4/"]),
        "sim-core/pure_engine": B(),
        "sim-core/plays_decks": B(["data/my_decks.toml"]),
        "sim-core/names_gix": B(["data/decks.json", "data/cards.json"], uses=["gix"]),
        "sim-core/names_cloud": B(["data/decks.json", "data/cards.json"], uses=["cloud"]),
        "sim-core/catalog_only": B(["data/decks.json", "data/cards.json"]),
        "sim-core/enumerates_cards": B(["data/decks.json", "data/cards.json"], cards=True),
        "sim-core/enumerates_decks": B(["data/decks.json", "data/cards.json"], decks=True),
        "sim-core/flaky": B(),
        "sim-core/--lib": B(),
        "practice/--lib": B(),
    },
    "incomplete": ["sim-core/flaky"],
}
TESTS = ["sim-core/dirreader", "sim-core/pure_engine", "sim-core/plays_decks", "sim-core/names_gix",
         "sim-core/names_cloud", "sim-core/catalog_only", "sim-core/enumerates_cards", "sim-core/enumerates_decks",
         "sim-core/flaky", "cardgen/ownership", "cardgen/equivalence", "cardgen/unrelated",
         "practice/commander_practice_fixture"]
TEST_FILES = ["rust/crates/%s/tests/%s.rs" % tuple(t.split("/")) for t in TESTS]


def mode(changes, **kw):
    repo = FakeRepo(changes, files=TEST_FILES, **kw)
    return ts.classify(changes, repo)


def pick(changes, manifest=MANIFEST, files=TEST_FILES, **kw):
    repo = FakeRepo(changes, files=files, **kw)
    chosen, universe, ownership = ts.select(manifest, changes, repo)
    return set(chosen), universe, ownership, chosen


class ClassifyList(unittest.TestCase):
    def test_each_allowed_kind_is_list(self):
        for p in ["data/decks.json", "data/my_decks.toml", "data/ownership.toml", "data/printings/gix.txt",
                  "data/plans/gix.toml", "decklists/JD/gix.md", "decklists/CHANGELOG.md", "audit/gix/FINDINGS.md",
                  "audit/gix/run.log", "tests/fixtures/my_decks_parsed.json",
                  "rust/crates/practice/tests/fixtures/commander_practice.json",
                  "rust/crates/sim-core/tests/enters_census_allow.txt",
                  "rust/crates/sim-core/tests/pure_engine.rs", "documents/engine-support.md", "CHANGELOG.md"]:
            with self.subTest(path=p):
                self.assertEqual(mode(M(p))[0], "list", mode(M(p)))

    def test_a_mix_of_allowed_paths_is_list(self):
        self.assertEqual(mode(M("data/decks.json", "decklists/CHANGELOG.md", "audit/x/FINDINGS.md"))[0], "list")

    def test_deleted_allowed_data_file_is_list(self):
        self.assertEqual(mode([("D", "data/printings/old.txt", None)])[0], "list")

    def test_rename_inside_allow_list_is_list(self):
        self.assertEqual(mode([("R", "decklists/JD/b.md", "decklists/JD/a.md")])[0], "list")


class ClassifyFull(unittest.TestCase):
    def test_each_forced_full_kind(self):
        for p in ["rust/crates/sim-core/src/engine/cast.rs", "rust/crates/practice/src/lib.rs", "rust/Cargo.lock",
                  "rust/crates/sim-core/Cargo.toml", "rust/rust-toolchain.toml", "data/card_overrides.toml",
                  ".github/workflows/ci.yml", "scripts/cardgen", "scripts/test-select", "scripts/tests/run.sh",
                  "CLAUDE.md", "AGENTS.md", "something/unknown.txt", "data/formats.toml",
                  "data/eval/model.toml", "audit/x/run.sh", "audit/x/summ.awk", "documents/data.json",
                  "rust/crates/sim-core/tests/deck_fixture/urdragon.json",
                  "rust/crates/practice/tests/common/mod.rs"]:
            with self.subTest(path=p):
                m, why = mode(M(p))
                self.assertEqual(m, "full")
                self.assertIn(p, why)

    def test_one_engine_path_among_list_paths_is_full_and_named(self):
        m, why = mode(M("data/decks.json", "rust/crates/sim-core/src/ai/plans.rs", "audit/a.md"))
        self.assertEqual(m, "full")
        self.assertIn("rust/crates/sim-core/src/ai/plans.rs", why)
        self.assertIn("engine source", why)

    def test_deleted_or_renamed_outside_allow_list_is_full(self):
        self.assertEqual(mode([("D", "rust/crates/sim-core/src/x.rs", None)])[0], "full")
        self.assertEqual(mode([("R", "rust/crates/sim-core/src/b.rs", "rust/crates/sim-core/src/a.rs")])[0], "full")
        self.assertEqual(mode([("R", "scripts/b", "decklists/a.md")])[0], "full")

    def test_deleted_or_renamed_test_file_is_full(self):
        self.assertEqual(mode([("D", "rust/crates/sim-core/tests/pure_engine.rs", None)])[0], "full")
        self.assertEqual(mode([("R", "rust/crates/sim-core/tests/b.rs", "rust/crates/sim-core/tests/a.rs")])[0], "full")

    def test_type_change_is_full(self):
        self.assertEqual(mode([("T", "data/decks.json", None)])[0], "full")

    def test_empty_diff_is_full(self):
        self.assertEqual(mode([])[0], "full")


class SharedHelpers(unittest.TestCase):
    def test_named_helper_stem_is_full(self):
        for stem in ["common", "cali_fixture", "session_common", "deck_fixture", "play_common"]:
            with self.subTest(stem=stem):
                m, why = mode(M("rust/crates/practice/tests/%s.rs" % stem))
                self.assertEqual(m, "full")
                self.assertIn("shared test helper", why)

    def test_a_file_another_test_includes_with_mod_is_full(self):
        head = {"rust/crates/sim-core/tests/user.rs": "mod shared_bits;\n#[test] fn t() {}\n"}
        m, why = mode(M("rust/crates/sim-core/tests/shared_bits.rs"), head=head)
        self.assertEqual(m, "full")
        self.assertIn("shared test helper", why)

    def test_a_file_included_by_path_attribute_is_full(self):
        head = {"rust/crates/sim-core/tests/user.rs": '#[path = "extras.rs"]\nmod extras_mod;\n'}
        self.assertEqual(mode(M("rust/crates/sim-core/tests/extras.rs"), head=head)[0], "full")

    def test_a_standalone_test_file_is_list(self):
        head = {"rust/crates/sim-core/tests/user.rs": "mod something_else;\n"}
        self.assertEqual(mode(M("rust/crates/sim-core/tests/pure_engine.rs"), head=head)[0], "list")

    def test_mod_in_another_crate_does_not_count(self):
        head = {"rust/crates/practice/tests/user.rs": "mod pure_engine;\n"}
        self.assertEqual(mode(M("rust/crates/sim-core/tests/pure_engine.rs"), head=head)[0], "list")


class BigJson(unittest.TestCase):
    def repo_mode(self, new_cards, deck=True, old_cards=CARDS, status="M"):
        changes = [(status, "data/cards.json", None)] + (M("data/decks.json") if deck else [])
        base = {"data/cards.json": json.dumps(old_cards)}
        head = {"data/cards.json": json.dumps(new_cards)}
        return ts.classify(changes, FakeRepo(changes, head=head, base=base))

    def test_additions_with_a_deck_change_is_list(self):
        new = {"version": 1, "cards": CARDS["cards"] + [{"name": "C", "x": 3}]}
        self.assertEqual(self.repo_mode(new)[0], "list")

    def test_same_cards_reordered_plus_one_added_is_list(self):
        new = {"version": 1, "cards": [{"name": "C", "x": 3}] + CARDS["cards"][::-1]}
        self.assertEqual(self.repo_mode(new)[0], "list")

    def test_an_edited_entry_is_full(self):
        new = {"version": 1, "cards": [{"name": "A", "x": 99}, {"name": "B", "x": 2}, {"name": "C", "x": 3}]}
        m, why = self.repo_mode(new)
        self.assertEqual(m, "full")
        self.assertIn("data/cards.json", why)

    def test_a_removed_entry_is_full(self):
        self.assertEqual(self.repo_mode({"version": 1, "cards": [CARDS["cards"][0]]})[0], "full")

    def test_additions_without_a_deck_change_is_full(self):
        new = {"version": 1, "cards": CARDS["cards"] + [{"name": "C", "x": 3}]}
        m, why = self.repo_mode(new, deck=False)
        self.assertEqual(m, "full")
        self.assertIn("without a deck list change", why)

    def test_a_printings_change_counts_as_a_deck_change(self):
        new = {"version": 1, "cards": CARDS["cards"] + [{"name": "C", "x": 3}]}
        changes = [("M", "data/cards.json", None), ("M", "data/printings/gix.txt", None)]
        repo = FakeRepo(changes, head={"data/cards.json": json.dumps(new)}, base={"data/cards.json": json.dumps(CARDS)})
        self.assertEqual(ts.classify(changes, repo)[0], "list")

    def test_version_changed_is_full(self):
        new = {"version": 2, "cards": CARDS["cards"] + [{"name": "C", "x": 3}]}
        self.assertEqual(self.repo_mode(new)[0], "full")

    def test_scryfall_cache_additions_with_deck_change_is_list(self):
        changes = [("M", "data/scryfall_cache.json", None), ("M", "data/decks.json", None)]
        new = dict(SCRY, c={"name": "C", "cmc": 3})
        repo = FakeRepo(changes, head={"data/scryfall_cache.json": json.dumps(new)},
                        base={"data/scryfall_cache.json": json.dumps(SCRY)})
        self.assertEqual(ts.classify(changes, repo)[0], "list")

    def test_scryfall_cache_edited_entry_is_full(self):
        changes = [("M", "data/scryfall_cache.json", None), ("M", "data/decks.json", None)]
        new = dict(SCRY, a={"name": "A", "cmc": 7})
        repo = FakeRepo(changes, head={"data/scryfall_cache.json": json.dumps(new)},
                        base={"data/scryfall_cache.json": json.dumps(SCRY)})
        self.assertEqual(ts.classify(changes, repo)[0], "full")

    def test_invalid_json_is_full(self):
        changes = [("M", "data/cards.json", None), ("M", "data/decks.json", None)]
        repo = FakeRepo(changes, head={"data/cards.json": "{nope"}, base={"data/cards.json": json.dumps(CARDS)})
        self.assertEqual(ts.classify(changes, repo)[0], "full")

    def test_new_or_deleted_cards_file_is_full(self):
        self.assertEqual(self.repo_mode(CARDS, status="A")[0], "full")
        self.assertEqual(self.repo_mode(CARDS, status="D")[0], "full")


class Selection(unittest.TestCase):
    def test_exact_file_read(self):
        got, _, own, _ = pick(M("data/ownership.toml"))
        self.assertIn("cardgen/ownership", got)
        self.assertNotIn("cardgen/equivalence", got)
        self.assertTrue(own)

    def test_decks_json_selects_scanners_and_readers_naming_the_changed_deck(self):
        decks = lambda *keys: json.dumps({"version": 1, "formats": {}, "mine": [{"key": k, "cards": [k]} for k in keys], "pool": []})
        base = {"data/decks.json": decks("gix", "cloud")}
        head = {"data/decks.json": decks("gix", "cloud").replace('["gix"]', '["gix", "x"]')}
        got, _, own, why = pick(M("data/decks.json"), head=head, base=base)
        self.assertTrue({"cardgen/ownership", "cardgen/equivalence", "practice/commander_practice_fixture",
                         "sim-core/enumerates_decks", "sim-core/names_gix"} <= got)
        self.assertNotIn("sim-core/names_cloud", got)      # names another deck
        self.assertNotIn("sim-core/catalog_only", got)     # only looks cards up
        self.assertNotIn("sim-core/enumerates_cards", got) # scans cards, not decks
        self.assertNotIn("cardgen/unrelated", got)
        self.assertNotIn("sim-core/pure_engine", got)
        self.assertTrue(own)

    def test_decks_json_with_an_unknown_or_unparsable_change_selects_every_reader(self):
        decks = lambda *keys: json.dumps({"version": 1, "mine": [{"key": k} for k in keys], "pool": []})
        got, _, _, _ = pick(M("data/decks.json"), head={"data/decks.json": decks("gix", "newdeck")},
                            base={"data/decks.json": decks("gix")})
        self.assertIn("sim-core/catalog_only", got)        # newdeck is not in the manifest's deck_keys
        got, _, _, _ = pick(M("data/decks.json"), head={"data/decks.json": "{broken"}, base={"data/decks.json": "{}"})
        self.assertIn("sim-core/catalog_only", got)
        formats = lambda f: json.dumps({"version": 1, "formats": f, "mine": [], "pool": []})
        got, _, _, _ = pick(M("data/decks.json"), head={"data/decks.json": formats({"a": 1})}, base={"data/decks.json": formats({})})
        self.assertIn("sim-core/catalog_only", got)        # formats changed: not a list change

    def test_cards_json_selects_card_scanners_only(self):
        got, _, _, _ = pick(M("data/cards.json"))
        self.assertTrue({"cardgen/equivalence", "sim-core/enumerates_cards"} <= got)
        self.assertNotIn("sim-core/catalog_only", got)
        self.assertNotIn("sim-core/names_gix", got)
        self.assertNotIn("sim-core/enumerates_decks", got)

    def test_strict_mode_selects_every_reader(self):
        repo = FakeRepo(M("data/decks.json"), files=TEST_FILES)
        chosen, _, _ = ts.select(MANIFEST, M("data/decks.json"), repo, strict=True)
        self.assertIn("sim-core/catalog_only", chosen)
        self.assertIn("sim-core/names_cloud", chosen)

    def test_ownership_check_only_for_ownership_or_decks(self):
        self.assertFalse(pick(M("audit/x/FINDINGS.md"))[2])
        self.assertTrue(pick(M("data/ownership.toml"))[2])

    def test_directory_prefix_read(self):
        got, _, _, why = pick(M("audit/phase4/notes.md"))
        self.assertIn("sim-core/dirreader", got)
        self.assertNotIn("cardgen/ownership", got)

    def test_a_changed_directory_containing_a_read_file(self):
        got, _, _, _ = pick(M("rust/crates/cardgen/tests/fixtures"))
        self.assertIn("cardgen/unrelated", got)

    def test_changed_test_file_selects_its_binary_in_its_crate(self):
        got, _, _, why = pick(M("rust/crates/sim-core/tests/pure_engine.rs"))
        self.assertIn("sim-core/pure_engine", got)
        self.assertEqual(why["sim-core/pure_engine"], "its test file changed")
        self.assertNotIn("cardgen/pure_engine", got)

    def test_new_binary_not_in_the_manifest_is_selected(self):
        files = TEST_FILES + ["rust/crates/sim-core/tests/brand_new.rs", "rust/crates/practice/tests/fresh/main.rs"]
        got, universe, _, why = pick(M("audit/x/FINDINGS.md"), files=files)
        self.assertIn("sim-core/brand_new", got)
        self.assertIn("practice/fresh", got)
        self.assertIn("not in the manifest", why["sim-core/brand_new"])
        self.assertIn("sim-core/brand_new", universe)

    def test_incomplete_binary_is_always_selected(self):
        got, _, _, _ = pick(M("audit/x/FINDINGS.md"))
        self.assertIn("sim-core/flaky", got)

    def test_irrelevant_binaries_are_skipped(self):
        got, universe, _, _ = pick(M("audit/x/FINDINGS.md"))
        self.assertEqual(got, {"sim-core/flaky"})
        self.assertGreater(len(universe), len(got))

    def test_manifest_test_missing_from_the_tree_is_not_counted(self):
        files = [f for f in TEST_FILES if not f.endswith("/names_gix.rs")]
        _, universe, _, _ = pick(M("data/decks.json"), files=files)
        self.assertNotIn("sim-core/names_gix", universe)
        self.assertIn("sim-core/--lib", universe)

    def test_rename_selects_by_both_paths(self):
        got, _, _, _ = pick([("R", "data/printings/new.txt", "data/ownership.toml")])
        self.assertIn("cardgen/ownership", got)

    def test_embedded_plan_change_selects_deck_players_and_mentions_and_libs(self):
        got, _, _, _ = pick(M("data/plans/gix.toml"))
        self.assertIn("sim-core/names_gix", got)
        self.assertIn("sim-core/enumerates_decks", got)
        self.assertIn("sim-core/--lib", got)
        self.assertIn("practice/--lib", got)  # practice depends on sim-core
        self.assertIn("practice/commander_practice_fixture", got)  # may scan every deck
        self.assertNotIn("sim-core/names_cloud", got)
        self.assertNotIn("sim-core/catalog_only", got)
        self.assertNotIn("sim-core/pure_engine", got)
        self.assertNotIn("cardgen/ownership", got)  # cardgen does not depend on sim-core

    def test_embedded_non_plan_data_selects_the_crate_and_its_dependents(self):
        got, _, _, _ = pick(M("data/eval/model.toml"))
        self.assertIn("sim-core/pure_engine", got)
        self.assertIn("practice/commander_practice_fixture", got)
        self.assertNotIn("cardgen/unrelated", got)

    def test_dependents_closure(self):
        r = ts.reverse_deps({"a": [], "b": ["a"], "c": ["b"], "d": []})
        self.assertEqual(r["a"], {"a", "b", "c"})
        self.assertEqual(r["d"], {"d"})


class PlanOutput(unittest.TestCase):
    def plan(self, changes, manifest=MANIFEST, **kw):
        repo = FakeRepo(changes, files=TEST_FILES, **kw)
        return ts.build_plan(*ts.classify(changes, repo), changes, repo, manifest, cap=False)

    def test_commands_group_by_crate_with_lib_and_tests(self):
        p = self.plan(M("data/decks.json"))
        self.assertEqual(p["mode"], "list")
        cmds = [" ".join(c) for c in p["commands"]]
        self.assertIn("cargo test --release --no-fail-fast -p cardgen --test equivalence --test ownership", cmds)
        # no head/base contents here, so the deck diff cannot be read and every decks.json reader counts
        self.assertTrue(any(c.startswith("cargo test --release --no-fail-fast -p sim-core --test catalog_only") and
                            "--test flaky" in c for c in cmds), cmds)
        self.assertIn("scripts/cardgen ownership --check", cmds)
        self.assertLess(cmds.index("cargo build --release -p cardgen"), cmds.index("scripts/cardgen ownership --check"))
        self.assertEqual(p["counts"]["total"], len(TESTS) + 3)  # plus the two --lib and cardgen --lib binaries

    def test_lib_flag_when_the_lib_binary_is_selected(self):
        p = self.plan(M("data/plans/gix.toml"))
        self.assertTrue(p["selected"]["sim-core"]["lib"])
        self.assertTrue(any(a.startswith("-p sim-core --lib --test") for a in p["args"]))

    def test_full_mode_runs_the_whole_suite(self):
        p = self.plan(M("rust/crates/sim-core/src/a.rs"))
        self.assertEqual(p["mode"], "full")
        self.assertEqual(p["commands"], [["cargo", "test", "--release"]])
        self.assertEqual(p["args"], [])

    def test_output_is_deterministic(self):
        a = json.dumps(self.plan(M("data/decks.json", "audit/a.md")), sort_keys=True)
        b = json.dumps(self.plan(M("audit/a.md", "data/decks.json")[::-1]), sort_keys=True)
        # the changed list keeps its input order; everything the selection decides is order-independent
        pa, pb = json.loads(a), json.loads(b)
        for k in ("mode", "selected", "args", "commands", "counts", "why"):
            self.assertEqual(pa[k], pb[k], k)
        self.assertEqual(a, json.dumps(self.plan(M("data/decks.json", "audit/a.md")), sort_keys=True))

    def test_render_names_mode_reason_counts_and_commands(self):
        text = ts.render(self.plan(M("data/decks.json")))
        for needle in ("mode: list", "reason:", "selected: ", " of ", "commands:", "cargo test --release"):
            self.assertIn(needle, text)


class ManifestFallback(unittest.TestCase):
    def decide(self, manifest_text):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "m.json")
            if manifest_text is not None:
                with open(path, "w") as fh:
                    fh.write(manifest_text)
            changes = M("data/decks.json")
            repo = FakeRepo(changes, files=TEST_FILES)
            return ts.decide(repo, path, cap=False)

    def test_missing_manifest_is_full(self):
        p = self.decide(None)
        self.assertEqual(p["mode"], "full")
        self.assertIn("manifest", p["reason"])

    def test_unparsable_manifest_is_full(self):
        self.assertEqual(self.decide("{not json")["mode"], "full")

    def test_manifest_without_binaries_is_full(self):
        self.assertEqual(self.decide('{"version": 1}')["mode"], "full")

    def test_good_manifest_is_list(self):
        self.assertEqual(self.decide(json.dumps(MANIFEST))["mode"], "list")

    def test_a_git_failure_is_full(self):
        class Broken(FakeRepo):
            def changes(self):
                raise RuntimeError("bad ref")
        p = ts.decide(Broken([]), "/nonexistent", cap=False)
        self.assertEqual(p["mode"], "full")
        self.assertIn("bad ref", p["reason"])

    def test_engine_change_is_full_even_without_a_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            repo = FakeRepo(M("rust/crates/sim-core/src/a.rs"), files=TEST_FILES)
            self.assertEqual(ts.decide(repo, os.path.join(d, "none.json"), cap=False)["mode"], "full")


class RealGit(unittest.TestCase):
    """GitRepo against a throwaway repository made here (no network, no project history)"""

    def test_changes_and_contents(self):
        import subprocess
        with tempfile.TemporaryDirectory() as d:
            def git(*a):
                subprocess.run(["git", "-C", d, "-c", "user.name=t", "-c", "user.email=t@t", *a], check=True,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            git("init", "-q")
            os.makedirs(os.path.join(d, "data"))
            os.makedirs(os.path.join(d, "rust/crates/sim-core/tests"))
            for p, t in [("data/decks.json", "{}"), ("rust/crates/sim-core/tests/a.rs", "fn a(){}")]:
                with open(os.path.join(d, p), "w") as fh:
                    fh.write(t)
            git("add", "-A")
            git("commit", "-q", "-m", "base")
            git("tag", "base")
            with open(os.path.join(d, "data/decks.json"), "w") as fh:
                fh.write('{"x": 1}')
            git("commit", "-q", "-am", "list change")
            repo = ts.GitRepo(d, "base", "HEAD")
            self.assertEqual(repo.changes(), [("M", "data/decks.json", None)])
            self.assertEqual(repo.read_head("data/decks.json"), '{"x": 1}')
            self.assertEqual(repo.read_base("data/decks.json"), "{}")
            self.assertIn("rust/crates/sim-core/tests/a.rs", repo.head_files())
            with open(os.path.join(d, "data/new.txt"), "w") as fh:  # untracked: part of a work-tree diff
                fh.write("x")
            self.assertIn(("A", "data/new.txt", None), ts.GitRepo(d, "base").changes())
            self.assertEqual(ts.decide(ts.GitRepo(d, "no-such-ref"), "/nonexistent", cap=False)["mode"], "full")


if __name__ == "__main__":
    unittest.main()
