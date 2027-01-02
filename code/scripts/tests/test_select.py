"""Tests of code/scripts/test-select: classification (list or full mode), selection, the staleness guard, the runner and the
CI step that calls it.

No cargo, no network, no real repository history: the change, the files and the manifest are small made-up values (a
throwaway `git init` repository for the few tests that need git itself).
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
_loader = importlib.machinery.SourceFileLoader("test_select_tool", os.path.join(HERE, "..", "test-select"))
_spec = importlib.util.spec_from_loader("test_select_tool", _loader)
ts = importlib.util.module_from_spec(_spec)
_loader.exec_module(ts)

CARDS = {"version": 1, "cards": [{"name": "A", "x": 1}, {"name": "B", "x": 2}]}
SCRY = {"a": {"name": "A", "cmc": 1}, "b": {"name": "B", "cmc": 2}}


DECKS = {"version": 1, "formats": {}, "mine": [{"key": "gix", "cards": ["A"]}], "pool": [{"key": "cloud", "cards": ["B"]}]}
HEAD_DEFAULTS = {"code/data/decks.json": json.dumps(DECKS), "code/data/cards.json": json.dumps(CARDS)}


class FakeRepo:
    """changes plus head files; `base` holds old contents of files whose additions-only check is wanted. Without an
    explicit content the catalog files are valid ones and a plan file is valid TOML."""

    def __init__(self, changes, files=(), head=None, base=None, tree_hash="H"):
        self._changes = changes
        self.head = dict(HEAD_DEFAULTS)
        self.head.update(head or {})
        self.base = dict(base or {})
        self.files = list(files) + list(self.head)
        self._tree_hash = tree_hash

    def changes(self):
        return self._changes

    def read_head(self, p):
        if p not in self.head and p.startswith("code/data/plans/") and p.endswith(".toml"):
            return "x = 1\n"
        return self.head.get(p)

    def read_base(self, p):
        return self.base.get(p)

    def head_files(self):
        return self.files

    def rust_sources_head(self):
        return {p: t for p, t in self.head.items() if p.endswith(".rs")}

    def tree_hash(self):
        if isinstance(self._tree_hash, Exception):
            raise self._tree_hash
        return self._tree_hash


def M(*paths):
    return [("M", p, None) for p in paths]


def B(reads=(), uses=(), decks=False, cards=False):
    return {"reads": list(reads), "uses": list(uses), "scans_decks": decks, "scans_cards": cards}


NOREAD = ["code/data/formats.toml"]  # a binary that reads something the tests below never change: not an empty read set

MANIFEST = {
    "version": 2,
    "tree_hash": "H",
    "canaries": ["sim-core/canary"],
    "deck_keys": ["gix", "cloud", "scion"],
    "deps": {"sim-core": [], "practice": ["sim-core"], "cardgen": []},
    "embedded": {"sim-core": ["code/data/plans/", "code/data/plans/gix.toml", "code/data/plans/cloud.toml", "code/data/eval/model.toml"]},
    "binaries": {
        "cardgen/ownership": B(["code/data/decks.json", "code/data/ownership.toml"], decks=True),
        "cardgen/equivalence": B(["code/data/cards.json", "code/data/decks.json"], decks=True, cards=True),
        "cardgen/unrelated": B(["code/rust/crates/cardgen/tests/fixtures/find_oracle.json"]),
        "cardgen/--lib": B(NOREAD),
        "practice/commander_practice_fixture": B(
            ["code/rust/crates/practice/tests/fixtures/commander_practice.json", "code/data/decks.json"], decks=True),
        "sim-core/dirreader": B(["documents/audit/phase4/"]),
        "sim-core/pure_engine": B(NOREAD),
        "sim-core/canary": B(["code/data/decks.json", "code/data/cards.json"]),
        "sim-core/plans_gix": B(["code/data/decks.json"]),
        "sim-core/plays_decks": B(["code/data/my_decks.toml"]),
        "sim-core/names_gix": B(["code/data/decks.json", "code/data/cards.json"], uses=["gix"]),
        "sim-core/names_cloud": B(["code/data/decks.json", "code/data/cards.json"], uses=["cloud"]),
        "sim-core/catalog_only": B(["code/data/decks.json", "code/data/cards.json"]),
        "sim-core/enumerates_cards": B(["code/data/decks.json", "code/data/cards.json"], cards=True),
        "sim-core/enumerates_decks": B(["code/data/decks.json", "code/data/cards.json"], decks=True),
        "sim-core/flaky": B(NOREAD),
        "sim-core/--lib": B(NOREAD),
        "practice/--lib": B(NOREAD),
    },
    "incomplete": ["sim-core/flaky"],
}
TESTS = ["sim-core/dirreader", "sim-core/pure_engine", "sim-core/canary", "sim-core/plans_gix", "sim-core/plays_decks", "sim-core/names_gix",
         "sim-core/names_cloud", "sim-core/catalog_only", "sim-core/enumerates_cards", "sim-core/enumerates_decks",
         "sim-core/flaky", "cardgen/ownership", "cardgen/equivalence", "cardgen/unrelated",
         "practice/commander_practice_fixture"]
TEST_FILES = ["code/rust/crates/%s/tests/%s.rs" % tuple(t.split("/")) for t in TESTS]


def mode(changes, **kw):
    repo = FakeRepo(changes, files=TEST_FILES, **kw)
    return ts.classify(changes, repo)


def pick(changes, manifest=MANIFEST, files=TEST_FILES, **kw):
    repo = FakeRepo(changes, files=files, **kw)
    chosen, universe, ownership = ts.select(manifest, changes, repo)
    return set(chosen), universe, ownership, chosen


class ClassifyList(unittest.TestCase):
    def test_each_allowed_kind_is_list(self):
        for p in ["code/data/decks.json", "code/data/my_decks.toml", "code/data/ownership.toml", "code/data/printings/gix.txt",
                  "code/data/plans/gix.toml", "decklists/JD/gix.md", "decklists/CHANGELOG.md", "documents/audit/gix/FINDINGS.md",
                  "documents/audit/gix/run.log", "code/tests/fixtures/my_decks_parsed.json",
                  "code/rust/crates/practice/tests/fixtures/commander_practice.json",
                  "code/rust/crates/sim-core/tests/enters_census_allow.txt",
                  "code/rust/crates/sim-core/tests/pure_engine.rs", "documents/engine-support.md", "CHANGELOG.md",
                  "code/data/spellbook/garth.json"]:
            with self.subTest(path=p):
                self.assertEqual(mode(M(p))[0], "list", mode(M(p)))

    def test_a_mix_of_allowed_paths_is_list(self):
        self.assertEqual(mode(M("code/data/decks.json", "decklists/CHANGELOG.md", "documents/audit/x/FINDINGS.md"))[0], "list")

    def test_deleted_allowed_data_file_is_list(self):
        self.assertEqual(mode([("D", "code/data/printings/old.txt", None)])[0], "list")

    def test_rename_inside_allow_list_is_list(self):
        self.assertEqual(mode([("R", "decklists/JD/b.md", "decklists/JD/a.md")])[0], "list")


class ClassifyFull(unittest.TestCase):
    def test_each_forced_full_kind(self):
        for p in ["code/rust/crates/sim-core/src/engine/cast.rs", "code/rust/crates/practice/src/lib.rs", "code/rust/Cargo.lock",
                  "code/rust/crates/sim-core/Cargo.toml", "code/rust/rust-toolchain.toml", "code/data/card_overrides.toml",
                  ".github/workflows/ci.yml", "code/scripts/cardgen", "code/scripts/test-select", "code/scripts/tests/run.sh",
                  "CLAUDE.md", "AGENTS.md", "something/unknown.txt", "code/data/formats.toml",
                  "code/data/spellbook/notes.txt", "code/data/spellbook/old/garth.json",
                  "code/data/eval/model.toml", "documents/audit/x/run.sh", "documents/audit/x/summ.awk", "documents/data.json",
                  "code/rust/crates/sim-core/tests/deck_fixture/scion.json",
                  "code/rust/crates/practice/tests/common/mod.rs"]:
            with self.subTest(path=p):
                m, why = mode(M(p))
                self.assertEqual(m, "full")
                self.assertIn(p, why)

    def test_one_engine_path_among_list_paths_is_full_and_named(self):
        m, why = mode(M("code/data/decks.json", "code/rust/crates/sim-core/src/ai/plans.rs", "documents/audit/a.md"))
        self.assertEqual(m, "full")
        self.assertIn("code/rust/crates/sim-core/src/ai/plans.rs", why)
        self.assertIn("engine source", why)

    def test_deleted_or_renamed_outside_allow_list_is_full(self):
        self.assertEqual(mode([("D", "code/rust/crates/sim-core/src/x.rs", None)])[0], "full")
        self.assertEqual(mode([("R", "code/rust/crates/sim-core/src/b.rs", "code/rust/crates/sim-core/src/a.rs")])[0], "full")
        self.assertEqual(mode([("R", "code/scripts/b", "decklists/a.md")])[0], "full")

    def test_deleted_or_renamed_test_file_is_full(self):
        self.assertEqual(mode([("D", "code/rust/crates/sim-core/tests/pure_engine.rs", None)])[0], "full")
        self.assertEqual(mode([("R", "code/rust/crates/sim-core/tests/b.rs", "code/rust/crates/sim-core/tests/a.rs")])[0], "full")

    def test_type_change_is_full(self):
        self.assertEqual(mode([("T", "code/data/decks.json", None)])[0], "full")

    def test_empty_diff_is_full(self):
        self.assertEqual(mode([])[0], "full")


class SharedHelpers(unittest.TestCase):
    def test_named_helper_stem_is_full(self):
        for stem in ["common", "cali_fixture", "session_common", "deck_fixture", "play_common"]:
            with self.subTest(stem=stem):
                m, why = mode(M("code/rust/crates/practice/tests/%s.rs" % stem))
                self.assertEqual(m, "full")
                self.assertIn("shared test helper", why)

    def test_a_file_another_test_includes_with_mod_is_full(self):
        head = {"code/rust/crates/sim-core/tests/user.rs": "mod shared_bits;\n#[test] fn t() {}\n"}
        m, why = mode(M("code/rust/crates/sim-core/tests/shared_bits.rs"), head=head)
        self.assertEqual(m, "full")
        self.assertIn("shared test helper", why)

    def test_a_file_included_by_path_attribute_is_full(self):
        head = {"code/rust/crates/sim-core/tests/user.rs": '#[path = "extras.rs"]\nmod extras_mod;\n'}
        self.assertEqual(mode(M("code/rust/crates/sim-core/tests/extras.rs"), head=head)[0], "full")

    def test_a_standalone_test_file_is_list(self):
        head = {"code/rust/crates/sim-core/tests/user.rs": "mod something_else;\n"}
        self.assertEqual(mode(M("code/rust/crates/sim-core/tests/pure_engine.rs"), head=head)[0], "list")

    def test_a_mention_in_another_crate_counts(self):
        # "anywhere under code/rust/": a false positive only forces full
        head = {"code/rust/crates/practice/tests/user.rs": "mod pure_engine;\n"}
        m, why = mode(M("code/rust/crates/sim-core/tests/pure_engine.rs"), head=head)
        self.assertEqual(m, "full")
        self.assertIn("shared test helper", why)

    def test_include_macro_consumer_is_full(self):
        head = {"code/rust/crates/sim-core/tests/consumer.rs": 'include!("shared_bits.rs");\n#[test] fn t() {}\n'}
        m, why = mode(M("code/rust/crates/sim-core/tests/shared_bits.rs"), head=head)
        self.assertEqual(m, "full")
        self.assertIn("shared test helper", why)

    def test_cross_crate_path_attribute_is_full(self):
        head = {"code/rust/crates/practice/tests/user.rs": '#[path = "../../sim-core/tests/extras.rs"]\nmod ex;\n'}
        self.assertEqual(mode(M("code/rust/crates/sim-core/tests/extras.rs"), head=head)[0], "full")

    def test_directory_style_consumer_is_full(self):
        head = {"code/rust/crates/sim-core/tests/consumer/main.rs": 'include!("../shared_bits.rs");\n'}
        self.assertEqual(mode(M("code/rust/crates/sim-core/tests/shared_bits.rs"), head=head)[0], "full")

    def test_a_mention_in_engine_source_is_full(self):
        head = {"code/rust/crates/sim-core/src/lib.rs": "#[cfg(test)] mod pure_engine { }\n"}
        self.assertEqual(mode(M("code/rust/crates/sim-core/tests/pure_engine.rs"), head=head)[0], "full")

    def test_a_longer_name_around_the_stem_still_counts(self):
        # plain substring: `mod pure_engine_extra` and `my_pure_engine.rs` both contain the stem's text
        for text in ("mod pure_engine_extra;", 'include!("my_pure_engine.rs");'):
            with self.subTest(text=text):
                head = {"code/rust/crates/sim-core/tests/user.rs": text}
                self.assertEqual(mode(M("code/rust/crates/sim-core/tests/pure_engine.rs"), head=head)[0], "full")

    def test_a_files_own_mention_does_not_count(self):
        head = {"code/rust/crates/sim-core/tests/pure_engine.rs": "// pure_engine.rs: the pure engine\nmod pure_engine {}\n"}
        self.assertEqual(mode(M("code/rust/crates/sim-core/tests/pure_engine.rs"), head=head)[0], "list")

    def test_a_full_line_comment_is_not_a_mention(self):
        for text in ("// see code/tests/pure_engine.rs\nfn f() {}\n", "  /// the probe in pure_engine.rs\n",
                     "//! code/tests/pure_engine.rs and mod pure_engine\n", "\t// mod pure_engine;\n",
                     "fn f() {}\n// include!(\"pure_engine.rs\");\n"):
            with self.subTest(text=text):
                head = {"code/rust/crates/sim-core/src/human/model_gaps.rs": text}
                self.assertEqual(mode(M("code/rust/crates/sim-core/tests/pure_engine.rs"), head=head)[0], "list")

    def test_code_and_string_mentions_still_count(self):
        for text in ("mod pure_engine;\n", 'include!("pure_engine.rs");\n', '#[path = "pure_engine.rs"]\nmod x;\n',
                     'let p = "code/tests/pure_engine.rs";\n', 'include_str!("../tests/pure_engine.rs")\n',
                     "// note\nmod pure_engine;\n"):
            with self.subTest(text=text):
                head = {"code/rust/crates/sim-core/src/lib.rs": text}
                self.assertEqual(mode(M("code/rust/crates/sim-core/tests/pure_engine.rs"), head=head)[0], "full")

    def test_a_mention_after_code_on_the_same_line_is_not_a_full_line_comment(self):
        for text in ("let x = 1; // pure_engine.rs\n", "mod pure_engine; // the engine\n", "fn f() {} /// pure_engine.rs\n"):
            with self.subTest(text=text):
                head = {"code/rust/crates/sim-core/src/lib.rs": text}
                self.assertEqual(mode(M("code/rust/crates/sim-core/tests/pure_engine.rs"), head=head)[0], "full")

    def test_a_block_comment_mention_is_still_conservative(self):
        head = {"code/rust/crates/sim-core/src/lib.rs": "/* the probe pure_engine.rs\n   explains it */\n"}
        self.assertEqual(mode(M("code/rust/crates/sim-core/tests/pure_engine.rs"), head=head)[0], "full")

    def test_a_standalone_test_is_in_the_hash_with_or_without_a_mention(self):
        # test sources are hashed whether or not a helper rule fires, so a comment mention cannot change the answer
        entries = dict(StalenessGuard.ENTRIES)
        edited = dict(entries, **{"code/rust/crates/sim-core/tests/pure_engine.rs": "changed"})
        for sources in ({}, {"code/rust/crates/sim-core/src/lib.rs": "//! code/tests/pure_engine.rs\n"}):
            with self.subTest(sources=sources):
                self.assertNotEqual(ts.tree_hash(edited, sources), ts.tree_hash(entries, sources))

    def test_an_unusual_file_name_uses_the_plain_substring_search(self):
        head = {"code/rust/crates/sim-core/tests/user.rs": "mod odd-name;\n"}
        self.assertEqual(mode(M("code/rust/crates/sim-core/tests/odd-name.rs"), head=head)[0], "full")
        self.assertEqual(mode(M("code/rust/crates/sim-core/tests/odd-name.rs"), head={})[0], "list")


SHARED = "code/rust/crates/sim-core/tests/shared_bits.rs"
CONSUMER = "code/rust/crates/sim-core/tests/consumer.rs"


class HiddenHelperMentions(unittest.TestCase):
    """Rust spellings that name a shared test file without `X.rs` or `mod X` on one line (second adversarial review)"""

    def helper_mode(self, text, path=SHARED):
        return mode(M(path), head={CONSUMER: text})

    def test_a_string_continued_onto_a_comment_looking_line_is_still_a_mention(self):
        # Rust reads this as include!("../tests///shared_bits.rs"): the second line is inside the string
        m, why = self.helper_mode('include!("../tests/\\\n//shared_bits.rs");\n')
        self.assertEqual(m, "full")
        self.assertIn("shared test helper", why)

    def test_a_comment_line_after_a_closed_string_is_still_a_comment(self):
        for text in ('let a = "x";\n// shared_bits.rs\n', 'let a = "x\\\ny";\n// shared_bits.rs\n',
                     'let c = \'"\';\n// shared_bits.rs\n', 'let r = r#"a"#;\n// shared_bits.rs\n',
                     '/* c */\n// shared_bits.rs\n', 'let a = "//";\n// shared_bits.rs\n'):
            with self.subTest(text=text):
                self.assertEqual(self.helper_mode(text)[0], "list")

    def test_a_quoted_double_slash_path_is_not_a_comment(self):
        # a quoted `//` must never hide the path after it (a mutation that blanked quoted `//...` strings survived)
        for text in ('include!("a//shared_bits.rs");\n', 'let p = "//shared_bits.rs";\n',
                     'const P: &[&str] = &[\n    "//shared_bits.rs",\n];\n', 'let p = "x"; let q = "//shared_bits.rs";\n'):
            with self.subTest(text=text):
                self.assertEqual(self.helper_mode(text)[0], "full")

    def test_a_double_slash_line_inside_a_block_comment_or_string_is_kept(self):
        for text in ('/*\n// shared_bits.rs\n*/\n', 'let s = "\n// shared_bits.rs\n";\n', 'let s = r"\n// shared_bits.rs\n";\n'):
            with self.subTest(text=text):
                self.assertEqual(self.helper_mode(text)[0], "full")

    def test_a_file_that_cannot_be_read_as_rust_strips_nothing(self):
        text = 'let s = "unterminated;\n// shared_bits.rs\n'
        self.assertIsNone(ts.lex(text))
        self.assertEqual(ts.strip_comment_lines(text), text)
        self.assertEqual(self.helper_mode(text)[0], "full")
        self.assertEqual(ts.strip_comment_lines("/* open\n// x\n"), "/* open\n// x\n")

    def test_mod_followed_by_any_whitespace_or_comments_is_a_mention(self):
        for text in ("mod\tshared_bits;\n", "mod  shared_bits;\n", "mod\nshared_bits;\n", "mod\r\n  shared_bits;\n",
                     "pub mod\t\tshared_bits;\n", "mod /* c */ shared_bits;\n", "mod // c\nshared_bits;\n"):
            with self.subTest(text=text):
                self.assertEqual(self.helper_mode(text)[0], "full")

    def test_an_unusual_file_name_with_tabs_is_found_too(self):
        path = "code/rust/crates/sim-core/tests/odd-name.rs"
        self.assertEqual(self.helper_mode("mod\todd-name;\n", path)[0], "full")

    def test_the_lexer_reads_literals(self):
        text = "let a = 'x'; let b = '\\''; let c = '\"'; fn f<'a>(x: &'a str) {} let s = \"a\\\"b\"; // end\n"
        kinds = [k for k, _, _ in ts.lex(text)]
        self.assertEqual(kinds, ["chr", "chr", "chr", "str", "lc"])
        self.assertEqual([k for k, _, _ in ts.lex('/* a /* nested */ still */ x')], ["bc"])


class ComputedIncludes(unittest.TestCase):
    """An include whose argument is not one plain string literal names a file the text cannot give: list mode is off"""

    def classify(self, text, path="code/data/ownership.toml", crate_file=CONSUMER):
        return mode(M(path), head={crate_file: text})

    def test_computed_arguments_force_full_for_any_change(self):
        for text in ('include!(concat!("shared_", "bits", ".rs"));\n',
                     'include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/x.txt"));\n',
                     'let s = include_str!(env!("X"));\n',
                     'macro_rules! inc { ($p:expr) => { include_str!($p) }; }\n',
                     'include_bytes!(r"x.bin");\n', 'include!("a\\x.rs");\n', 'include!(NAME);\n',
                     'include ! ( concat ! ( "a", "b" ) );\n',
                     '#[path = concat!("a", ".rs")]\nmod m;\n', '#[cfg_attr(unix, path = NAME)]\nmod m;\n',
                     'include!("/abs/x.rs");\n'):
            with self.subTest(text=text):
                m, why = self.classify(text)
                self.assertEqual(m, "full")
                self.assertIn("computed argument", why)

    def test_a_guide_only_change_is_full_while_a_computed_include_exists(self):
        self.assertEqual(self.classify('include!(concat!("a", "b"));\n', path="decklists/JD/x.md")[0], "full")

    def test_the_computed_include_can_sit_in_any_file_under_rust(self):
        for f in ("code/rust/crates/sim-core/src/lib.rs", "code/rust/crates/sim-core/build.rs", "code/rust/crates/practice/tests/common/mod.rs"):
            with self.subTest(file=f):
                self.assertEqual(self.classify('include!(concat!("a", "b"));\n', crate_file=f)[0], "full")

    def test_plain_literals_and_lookalikes_are_not_computed(self):
        for text in ('include_str!("../../../../data/ownership.toml");\n', 'include!("shared.rs");\n',
                     '#[path = "session_common/mod.rs"]\nmod common;\n', '#[cfg_attr(unix, path = "x.rs")]\nmod m;\n',
                     'let s = "include!(concat!(a, b))";\n', '// include!(concat!(a, b));\n', '/* include!(x) */\n',
                     'writeln!(out, "include_str!({:?})", p);\n', '#[derive(Debug)]\nstruct S { path: String }\n',
                     'let include = 1; let path = 2;\n'):
            with self.subTest(text=text):
                self.assertEqual(self.classify(text)[0], "list")

    def test_the_build_script_output_include_is_recognised(self):
        text = 'include!(concat!(env!("OUT_DIR"), "/plan_files.rs"));\n'
        self.assertEqual(self.classify(text)[0], "list")
        self.assertEqual(self.classify('include!(concat!(env!("OTHER"), "/plan_files.rs"));\n')[0], "full")

    def test_while_one_exists_every_test_file_counts_as_shared(self):
        sources = {CONSUMER: 'include!(concat!("shared_", "bits", ".rs"));\n', SHARED: "pub fn value() -> i32 { 1 }\n"}
        is_helper = ts.helper_checker(lambda: sources)
        self.assertTrue(is_helper(SHARED))
        self.assertTrue(is_helper("code/rust/crates/sim-core/tests/anything_else.rs"))
        self.assertFalse(ts.helper_checker(lambda: {SHARED: "pub fn v() {}\n"})(SHARED))

    def test_the_scan_reports_where(self):
        scan = ts.include_scan({CONSUMER: "fn a() {}\ninclude!(concat!(\"a\", \"b\"));\n"})
        self.assertEqual(scan.unresolved, [CONSUMER + ":2"])


class SourceUnderDataPaths(unittest.TestCase):
    """Rust source can be compiled into a test from any directory with #[path] or include!: it is never list data"""

    def test_a_rust_file_under_a_fixture_or_data_path_is_full(self):
        for p in ("code/tests/fixtures/shared_bits.rs", "code/rust/crates/sim-core/tests/fixtures/shared_bits.rs",
                  "code/rust/crates/sim-core/tests/fixtures/deep/er/x.rs", "code/data/printings/x.rs", "decklists/JD/x.rs",
                  "documents/x.rs", "documents/audit/x/y.rs", "code/data/plans/x.rs"):
            with self.subTest(path=p):
                self.assertEqual(mode(M(p))[0], "full")
                self.assertIsNotNone(ts.path_allowed(p, lambda _: False))

    def test_other_files_under_the_same_directories_stay_list(self):
        for p in ("code/tests/fixtures/x.json", "code/rust/crates/sim-core/tests/fixtures/x.json", "code/data/printings/x.txt"):
            with self.subTest(path=p):
                self.assertEqual(mode(M(p))[0], "list")

    def test_an_added_renamed_or_deleted_fixture_source_is_full_too(self):
        for ch in (("A", "code/tests/fixtures/x.rs", None), ("D", "code/tests/fixtures/x.rs", None), ("R", "code/tests/fixtures/y.txt", "code/tests/fixtures/x.rs")):
            with self.subTest(change=ch):
                self.assertEqual(mode([ch])[0], "full")


class BigJson(unittest.TestCase):
    def repo_mode(self, new_cards, deck=True, old_cards=CARDS, status="M"):
        changes = [(status, "code/data/cards.json", None)] + (M("code/data/decks.json") if deck else [])
        base = {"code/data/cards.json": json.dumps(old_cards)}
        head = {"code/data/cards.json": json.dumps(new_cards)}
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
        self.assertIn("code/data/cards.json", why)

    def test_a_removed_entry_is_full(self):
        self.assertEqual(self.repo_mode({"version": 1, "cards": [CARDS["cards"][0]]})[0], "full")

    def test_additions_without_a_deck_change_is_full(self):
        new = {"version": 1, "cards": CARDS["cards"] + [{"name": "C", "x": 3}]}
        m, why = self.repo_mode(new, deck=False)
        self.assertEqual(m, "full")
        self.assertIn("without a deck list change", why)

    def test_a_printings_change_counts_as_a_deck_change(self):
        new = {"version": 1, "cards": CARDS["cards"] + [{"name": "C", "x": 3}]}
        changes = [("M", "code/data/cards.json", None), ("M", "code/data/printings/gix.txt", None)]
        repo = FakeRepo(changes, head={"code/data/cards.json": json.dumps(new)}, base={"code/data/cards.json": json.dumps(CARDS)})
        self.assertEqual(ts.classify(changes, repo)[0], "list")

    def test_version_changed_is_full(self):
        new = {"version": 2, "cards": CARDS["cards"] + [{"name": "C", "x": 3}]}
        self.assertEqual(self.repo_mode(new)[0], "full")

    def test_scryfall_cache_additions_with_deck_change_is_list(self):
        changes = [("M", "code/data/scryfall_cache.json", None), ("M", "code/data/decks.json", None)]
        new = dict(SCRY, c={"name": "C", "cmc": 3})
        repo = FakeRepo(changes, head={"code/data/scryfall_cache.json": json.dumps(new)},
                        base={"code/data/scryfall_cache.json": json.dumps(SCRY)})
        self.assertEqual(ts.classify(changes, repo)[0], "list")

    def test_scryfall_cache_edited_entry_is_full(self):
        changes = [("M", "code/data/scryfall_cache.json", None), ("M", "code/data/decks.json", None)]
        new = dict(SCRY, a={"name": "A", "cmc": 7})
        repo = FakeRepo(changes, head={"code/data/scryfall_cache.json": json.dumps(new)},
                        base={"code/data/scryfall_cache.json": json.dumps(SCRY)})
        self.assertEqual(ts.classify(changes, repo)[0], "full")

    def test_invalid_json_is_full(self):
        changes = [("M", "code/data/cards.json", None), ("M", "code/data/decks.json", None)]
        repo = FakeRepo(changes, head={"code/data/cards.json": "{nope"}, base={"code/data/cards.json": json.dumps(CARDS)})
        self.assertEqual(ts.classify(changes, repo)[0], "full")

    def test_new_or_deleted_cards_file_is_full(self):
        self.assertEqual(self.repo_mode(CARDS, status="A")[0], "full")
        self.assertEqual(self.repo_mode(CARDS, status="D")[0], "full")


class Selection(unittest.TestCase):
    def test_exact_file_read(self):
        got, _, own, _ = pick(M("code/data/ownership.toml"))
        self.assertIn("cardgen/ownership", got)
        self.assertNotIn("cardgen/equivalence", got)
        self.assertTrue(own)

    def test_decks_json_selects_scanners_and_readers_naming_the_changed_deck(self):
        decks = lambda *keys: json.dumps({"version": 1, "formats": {}, "mine": [{"key": k, "cards": [k]} for k in keys], "pool": []})
        base = {"code/data/decks.json": decks("gix", "cloud")}
        head = {"code/data/decks.json": decks("gix", "cloud").replace('["gix"]', '["gix", "x"]')}
        got, _, own, why = pick(M("code/data/decks.json"), head=head, base=base)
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
        got, _, _, _ = pick(M("code/data/decks.json"), head={"code/data/decks.json": decks("gix", "newdeck")},
                            base={"code/data/decks.json": decks("gix")})
        self.assertIn("sim-core/catalog_only", got)        # newdeck is not in the manifest's deck_keys
        got, _, _, _ = pick(M("code/data/decks.json"), head={"code/data/decks.json": "{broken"}, base={"code/data/decks.json": "{}"})
        self.assertIn("sim-core/catalog_only", got)
        formats = lambda f: json.dumps({"version": 1, "formats": f, "mine": [], "pool": []})
        got, _, _, _ = pick(M("code/data/decks.json"), head={"code/data/decks.json": formats({"a": 1})}, base={"code/data/decks.json": formats({})})
        self.assertIn("sim-core/catalog_only", got)        # formats changed: not a list change

    def test_cards_json_selects_card_scanners_only(self):
        got, _, _, _ = pick(M("code/data/cards.json"))
        self.assertTrue({"cardgen/equivalence", "sim-core/enumerates_cards"} <= got)
        self.assertNotIn("sim-core/catalog_only", got)
        self.assertNotIn("sim-core/names_gix", got)
        self.assertNotIn("sim-core/enumerates_decks", got)

    def test_strict_mode_selects_every_reader(self):
        repo = FakeRepo(M("code/data/decks.json"), files=TEST_FILES)
        chosen, _, _ = ts.select(MANIFEST, M("code/data/decks.json"), repo, strict=True)
        self.assertIn("sim-core/catalog_only", chosen)
        self.assertIn("sim-core/names_cloud", chosen)

    def test_ownership_check_only_for_ownership_or_decks(self):
        self.assertFalse(pick(M("documents/audit/x/FINDINGS.md"))[2])
        self.assertTrue(pick(M("code/data/ownership.toml"))[2])

    def test_directory_prefix_read(self):
        got, _, _, why = pick(M("documents/audit/phase4/notes.md"))
        self.assertIn("sim-core/dirreader", got)
        self.assertNotIn("cardgen/ownership", got)

    def test_a_changed_directory_containing_a_read_file(self):
        got, _, _, _ = pick(M("code/rust/crates/cardgen/tests/fixtures"))
        self.assertIn("cardgen/unrelated", got)

    def test_changed_test_file_selects_its_binary_in_its_crate(self):
        got, _, _, why = pick(M("code/rust/crates/sim-core/tests/pure_engine.rs"))
        self.assertIn("sim-core/pure_engine", got)
        self.assertEqual(why["sim-core/pure_engine"], "its test file changed")
        self.assertNotIn("cardgen/pure_engine", got)

    def test_new_binary_not_in_the_manifest_is_selected(self):
        files = TEST_FILES + ["code/rust/crates/sim-core/tests/brand_new.rs", "code/rust/crates/practice/tests/fresh/main.rs"]
        got, universe, _, why = pick(M("documents/audit/x/FINDINGS.md"), files=files)
        self.assertIn("sim-core/brand_new", got)
        self.assertIn("practice/fresh", got)
        self.assertIn("not in the manifest", why["sim-core/brand_new"])
        self.assertIn("sim-core/brand_new", universe)

    def test_incomplete_binary_is_always_selected(self):
        got, _, _, _ = pick(M("documents/audit/x/FINDINGS.md"))
        self.assertIn("sim-core/flaky", got)

    def test_irrelevant_binaries_are_skipped(self):
        got, universe, _, _ = pick(M("documents/audit/x/FINDINGS.md"))
        self.assertEqual(got, {"sim-core/flaky"})
        self.assertGreater(len(universe), len(got))

    def test_manifest_test_missing_from_the_tree_is_not_counted(self):
        files = [f for f in TEST_FILES if not f.endswith("/names_gix.rs")]
        _, universe, _, _ = pick(M("code/data/decks.json"), files=files)
        self.assertNotIn("sim-core/names_gix", universe)
        self.assertIn("sim-core/--lib", universe)

    def test_rename_selects_by_both_paths(self):
        got, _, _, _ = pick([("R", "code/data/printings/new.txt", "code/data/ownership.toml")])
        self.assertIn("cardgen/ownership", got)

    def test_embedded_plan_change_selects_deck_players_and_mentions_and_libs(self):
        got, _, _, _ = pick(M("code/data/plans/gix.toml"))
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
        got, _, _, _ = pick(M("code/data/eval/model.toml"))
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
        p = self.plan(M("code/data/decks.json"))
        self.assertEqual(p["mode"], "list")
        cmds = [" ".join(c) for c in p["commands"]]
        self.assertIn("cargo test --release --no-fail-fast -p cardgen --test equivalence --test ownership", cmds)
        # no head/base contents here, so the deck diff cannot be read and every decks.json reader counts
        self.assertTrue(any(c.startswith("cargo test --release --no-fail-fast -p sim-core --test canary --test catalog_only")
                            and "--test flaky" in c for c in cmds), cmds)
        self.assertIn("code/scripts/cardgen ownership --check", cmds)
        self.assertLess(cmds.index("cargo build --release -p cardgen"), cmds.index("code/scripts/cardgen ownership --check"))
        self.assertEqual(p["counts"]["total"], len(TESTS) + 3)  # plus the two --lib and cardgen --lib binaries

    def test_lib_flag_when_the_lib_binary_is_selected(self):
        p = self.plan(M("code/data/plans/gix.toml"))
        self.assertTrue(p["selected"]["sim-core"]["lib"])
        self.assertTrue(any(a.startswith("-p sim-core --lib --test") for a in p["args"]))

    def test_full_mode_runs_the_whole_suite(self):
        p = self.plan(M("code/rust/crates/sim-core/src/a.rs"))
        self.assertEqual(p["mode"], "full")
        self.assertEqual(p["commands"], [["cargo", "test", "--release", "--no-fail-fast"]])
        self.assertEqual(p["args"], [])

    def test_output_is_deterministic(self):
        a = json.dumps(self.plan(M("code/data/decks.json", "documents/audit/a.md")), sort_keys=True)
        b = json.dumps(self.plan(M("documents/audit/a.md", "code/data/decks.json")[::-1]), sort_keys=True)
        # the changed list keeps its input order; everything the selection decides is order-independent
        pa, pb = json.loads(a), json.loads(b)
        for k in ("mode", "selected", "args", "commands", "counts", "why"):
            self.assertEqual(pa[k], pb[k], k)
        self.assertEqual(a, json.dumps(self.plan(M("code/data/decks.json", "documents/audit/a.md")), sort_keys=True))

    def test_render_names_mode_reason_counts_and_commands(self):
        text = ts.render(self.plan(M("code/data/decks.json")))
        for needle in ("mode: list", "reason:", "selected: ", " of ", "commands:", "cargo test --release"):
            self.assertIn(needle, text)


class CratesMode(unittest.TestCase):
    """a change that is not list-only but can reach only some crates"""

    CARGO = {"sim-core": "", "practice": 'sim-core = { path = "../sim-core" }', "cardgen": 'sim-core = { path = "../sim-core" }',
             "sim-cli": 'cardgen = { path = "../cardgen" }\nsim-core = { path = "../sim-core" }'}
    C = "code/rust/crates/"

    def decide(self, changes, extra=None, cargo=None, manifest=MANIFEST, tree_hash="H"):
        head = {self.C + c + "/Cargo.toml": '[package]\nname = "%s"\n[dependencies]\n%s\n' % (c, d)
                for c, d in {**self.CARGO, **(cargo or {})}.items()}
        head.update(extra or {})
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "m.json")
            with open(path, "w") as fh:
                json.dump(manifest, fh)
            return ts.decide(FakeRepo(changes, files=TEST_FILES, head=head, tree_hash=tree_hash), path, cap=False)

    def crates(self, *paths, **kw):
        p = self.decide(M(*paths), **kw)
        return p["crates"] if p["mode"] == "crates" else p["mode"]

    def test_a_crate_and_everything_that_depends_on_it(self):
        self.assertEqual(self.crates(self.C + "cardgen/src/roles.rs"), ["cardgen", "sim-cli"])
        self.assertEqual(self.crates(self.C + "practice/src/lib.rs"), ["practice"])
        self.assertEqual(self.crates(self.C + "sim-cli/src/main.rs"), ["sim-cli"])
        self.assertEqual(self.crates(self.C + "practice/src/a.rs", self.C + "sim-cli/src/b.rs"), ["practice", "sim-cli"])

    def test_the_engine_reaches_everything(self):
        self.assertEqual(self.crates(self.C + "sim-core/src/a.rs"), "full")
        self.assertEqual(self.crates(self.C + "sim-core/src/a.rs", self.C + "cardgen/src/roles.rs"), "full")

    def test_the_output_is_one_cargo_call(self):
        p = self.decide(M(self.C + "cardgen/src/roles.rs"))
        self.assertEqual(p["args"], ["-p cardgen -p sim-cli"])
        self.assertEqual(p["commands"], [["cargo", "test", "--release", "--no-fail-fast", "-p", "cardgen", "-p", "sim-cli"]])
        self.assertFalse(p["ownership_check"])
        self.assertIn("selected: every test of cardgen, sim-cli", ts.render(p))

    def test_dependencies_are_read_from_the_cargo_files(self):
        for dep in ('[dev-dependencies]\npractice = { path = "../practice" }', '[build-dependencies]\npractice = { path = "../practice" }',
                    '[target."cfg(unix)".dependencies]\npractice = { path = "../practice" }',
                    '[dependencies.other]\npackage = "practice"\npath = "../practice"'):
            with self.subTest(dep=dep):
                self.assertEqual(self.crates(self.C + "practice/src/a.rs", cargo={"cardgen": dep}), ["cardgen", "practice", "sim-cli"])

    def test_an_inherited_dependency_the_workspace_does_not_define_is_full(self):
        self.assertEqual(self.crates(self.C + "practice/src/a.rs", cargo={"cardgen": "ui.workspace = true"}), "full")

    def test_how_a_document_can_be_opened(self):
        doc = "documents/sub/notes.md"
        for text in ('"documents/sub/notes.md"', '"documents/"', '"documents/sub/"', 'format!("documents/{name}")', '.join("documents")',
                     'layout::documents(&code)', 'layout::documents(&code).join("sub")', 'p.documents().join(name)', '"notes.md"'):
            with self.subTest(text=text):
                self.assertTrue(ts.may_read_document(text, doc))
        for text in ('"documents/audit/"', '"documents/other.md"', 'layout::documents(&code).join("other.md")', "my_documents", "documentsX"):
            with self.subTest(text=text):
                self.assertFalse(ts.may_read_document(text, doc))

    def test_a_stale_manifest_still_allows_a_document_nobody_opens(self):
        self.assertEqual(self.crates("documents/notes.md", tree_hash="other"), [])
        self.assertEqual(self.crates("documents/notes.md", tree_hash=RuntimeError("no tree")), "full")

    def test_a_crate_whose_source_names_the_changed_crate_is_added(self):
        for text in ('let p = root().join("code/rust/crates/sim-cli/src/decks.rs");', '#[path = "../../sim-cli/tests/x.rs"]\nmod x;'):
            with self.subTest(text=text):
                got = self.crates(self.C + "sim-cli/src/decks.rs", extra={self.C + "cardgen/tests/deck_names.rs": text})
                self.assertEqual(got, ["cardgen", "sim-cli"])

    def test_a_comment_or_a_longer_name_is_not_a_mention(self):
        for text in ("// see code/rust/crates/sim-cli/src/decks.rs\n", 'let p = "crates/sim-cli-old/x";'):
            with self.subTest(text=text):
                self.assertEqual(self.crates(self.C + "sim-cli/src/a.rs", extra={self.C + "practice/tests/a.rs": text}), ["sim-cli"])

    def test_knowledge_data_belongs_to_cardgen_and_to_whoever_names_it(self):
        path = "code/data/knowledge/roles.toml"
        self.assertEqual(self.crates(path), ["cardgen", "sim-cli"])
        self.assertEqual(self.crates(path, extra={self.C + "practice/src/a.rs": 'open("data/knowledge/roles.toml")'}),
                         ["cardgen", "practice", "sim-cli"])
        self.assertEqual(self.crates(path, extra={self.C + "sim-core/src/a.rs": 'include_str!("../../../../data/knowledge/roles.toml")'}), "full")

    def test_rule_files_alone_run_nothing(self):
        p = self.decide(M("AGENTS.md", "CLAUDE.md"))
        self.assertEqual((p["mode"], p["crates"], p["args"], p["commands"]), ("crates", [], [], []))
        self.assertIn("selected: no tests", ts.render(p))
        self.assertEqual(self.crates("CLAUDE.md", self.C + "practice/src/a.rs"), ["practice"])

    def test_a_document_counts_for_the_crates_that_read_or_name_it(self):
        code = self.C + "practice/src/a.rs"
        self.assertEqual(self.crates(code, "documents/notes.md"), ["practice"])
        self.assertEqual(self.crates(code, "documents/notes.md", extra={self.C + "cardgen/tests/a.rs": 'read("notes.md")'}),
                         ["cardgen", "practice", "sim-cli"])
        m = dict(MANIFEST, binaries=dict(MANIFEST["binaries"], **{"cardgen/doc": B(["documents/notes.md"])}))
        self.assertEqual(self.crates(code, "documents/notes.md", manifest=m), ["cardgen", "practice", "sim-cli"])
        m = dict(MANIFEST, binaries=dict(MANIFEST["binaries"], **{"cardgen/weekly_script": B(["documents/notes.md"])}))
        self.assertEqual(self.crates(code, "documents/notes.md", manifest=m), ["practice"])
        self.assertEqual(self.crates(code, "documents/notes.md", manifest={}), "full")

    def test_everything_else_is_full(self):
        code = self.C + "cardgen/src/roles.rs"
        for p in ("code/rust/Cargo.toml", "code/rust/Cargo.lock", self.C + "cardgen/Cargo.toml", self.C + "new/src/a.rs", "code/scripts/cardgen",
                  ".github/workflows/ci.yml", "Makefile", "code/data/card_overrides.toml", "code/data/decks.json", "code/data/knowledge/x.rs",
                  "documents/audit/gix/FINDINGS.md", "documents/run.sh", "decklists/a.md", "README.md"):
            with self.subTest(path=p):
                self.assertEqual(self.crates(code, p), "full")

    def test_renames_count_on_both_sides_and_type_changes_are_full(self):
        a, b = self.C + "practice/src/a.rs", self.C + "sim-cli/src/a.rs"
        self.assertEqual(self.decide([("R", a, b)])["crates"], ["practice", "sim-cli"])
        self.assertEqual(self.decide([("R", a, "code/scripts/a.rs")])["mode"], "full")
        self.assertEqual(self.decide([("D", a, None)])["crates"], ["practice"])
        self.assertEqual(self.decide([("T", a, None)])["mode"], "full")

    def test_a_computed_include_is_full(self):
        self.assertEqual(self.crates(self.C + "practice/src/a.rs", extra={self.C + "practice/src/b.rs": "include!(concat!(\"a\", \"b\"));"}), "full")

    def test_unreadable_cargo_files_are_full_with_the_first_reason(self):
        for text in ("not toml [", '[package]\nname = "other"\n'):
            with self.subTest(text=text):
                p = self.decide(M(self.C + "practice/src/a.rs"), extra={self.C + "cardgen/Cargo.toml": text})
                self.assertEqual(p["mode"], "full")
                self.assertIn("engine source", p["reason"])

    def test_list_changes_keep_list_mode_and_a_stale_manifest_keeps_its_reason(self):
        self.assertEqual(self.crates("code/data/decks.json"), "list")
        p = self.decide(M("code/data/decks.json"), tree_hash="other")
        self.assertEqual((p["mode"], p["reason"]), ("full", ts.STALE))

    def test_code_changes_do_not_need_a_fresh_manifest(self):
        self.assertEqual(self.crates(self.C + "practice/src/a.rs", tree_hash="other"), ["practice"])


class ManifestFallback(unittest.TestCase):
    def decide(self, manifest_text):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "m.json")
            if manifest_text is not None:
                with open(path, "w") as fh:
                    fh.write(manifest_text)
            changes = M("code/data/decks.json")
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
            repo = FakeRepo(M("code/rust/crates/sim-core/src/a.rs"), files=TEST_FILES)
            self.assertEqual(ts.decide(repo, os.path.join(d, "none.json"), cap=False)["mode"], "full")


class CatalogChecks(unittest.TestCase):
    """duplicate keys and names, unreadable files and bad plan files at head mean full (and never collapse silently)"""

    def decks(self, mine, pool=()):
        return json.dumps({"version": 1, "formats": {}, "mine": [{"key": k, "cards": []} for k in mine],
                           "pool": [{"key": k, "cards": []} for k in pool]})

    def test_a_duplicate_deck_key_at_head_is_full(self):
        for mine, pool in ((["gix", "gix"], []), (["gix"], ["gix"]), ([], ["cloud", "cloud"])):
            with self.subTest(mine=mine, pool=pool):
                m, why = mode(M("code/data/decks.json"), head={"code/data/decks.json": self.decks(mine, pool)})
                self.assertEqual(m, "full")
                self.assertIn("deck key defined twice", why)

    def test_a_duplicate_card_name_at_head_is_full(self):
        dup = {"version": 1, "cards": CARDS["cards"] + [{"name": "A", "x": 9}]}
        changes = [("M", "code/data/cards.json", None), ("M", "code/data/decks.json", None)]
        repo = FakeRepo(changes, head={"code/data/cards.json": json.dumps(dup)}, base={"code/data/cards.json": json.dumps(CARDS)})
        m, why = ts.classify(changes, repo)
        self.assertEqual(m, "full")
        self.assertIn("card name defined twice", why)

    def test_a_catalog_that_is_not_the_expected_json_is_full(self):
        for text in ("{nope", "[]", '{"mine": 5}'):
            with self.subTest(text=text):
                self.assertEqual(mode(M("code/data/decks.json"), head={"code/data/decks.json": text})[0], "full")

    def test_a_deleted_decks_file_is_judged_by_the_other_rules_only(self):
        self.assertEqual(mode([("D", "code/data/decks.json", None)])[0], "list")

    def test_changed_deck_keys_does_not_collapse_a_duplicate(self):
        one = self.decks(["gix", "cloud"])
        for old, new in ((one, self.decks(["gix", "gix", "cloud"])), (self.decks(["gix", "gix"]), one)):
            with self.subTest(new=new):
                self.assertIsNone(ts.changed_deck_keys(FakeRepo([], head={"code/data/decks.json": new}, base={"code/data/decks.json": old})))

    def test_a_duplicate_selects_every_reader(self):
        one = self.decks(["gix", "cloud"])
        got, _, _, _ = pick(M("code/data/decks.json"), head={"code/data/decks.json": self.decks(["gix", "gix", "cloud"])},
                            base={"code/data/decks.json": one})
        self.assertIn("sim-core/catalog_only", got)

    def test_without_a_duplicate_a_change_is_narrow(self):
        one = self.decks(["gix", "cloud"])
        two = one.replace('"key": "gix", "cards": []', '"key": "gix", "cards": ["Z"]')
        self.assertEqual(ts.changed_deck_keys(FakeRepo([], head={"code/data/decks.json": two}, base={"code/data/decks.json": one})), {"gix"})

    @unittest.skipIf(ts.tomllib is None, "tomllib needs python 3.11")
    def test_an_invalid_plan_file_is_full(self):
        m, why = mode(M("code/data/plans/gix.toml"), head={"code/data/plans/gix.toml": "key = = 1\n"})
        self.assertEqual(m, "full")
        self.assertIn("code/data/plans/gix.toml: not valid TOML", why)

    def test_a_valid_plan_file_is_list_and_a_deleted_one_is_not_parsed(self):
        self.assertEqual(mode(M("code/data/plans/gix.toml"), head={"code/data/plans/gix.toml": '[a]\nb = "c"\n'})[0], "list")
        self.assertEqual(mode([("D", "code/data/plans/old.toml", None)])[0], "list")

    def test_an_unreadable_plan_file_is_full(self):
        class NoRead(FakeRepo):
            def read_head(self, p):
                return None
        changes = M("code/data/plans/gix.toml")
        self.assertEqual(ts.classify(changes, NoRead(changes))[0], "full")


class Canaries(unittest.TestCase):
    def test_a_catalog_change_selects_the_canaries(self):
        for p in ("code/data/decks.json", "code/data/cards.json", "code/data/scryfall_cache.json"):
            with self.subTest(path=p):
                got, _, _, _ = pick(M(p))
                self.assertIn("sim-core/canary", got)

    def test_the_canary_reason_names_the_catalog_file(self):
        _, _, _, why = pick(M("code/data/scryfall_cache.json"))  # the canary does not read this file: only the canary rule picks it
        self.assertEqual(why["sim-core/canary"], "canary: a catalog file changed (code/data/scryfall_cache.json)")

    def test_the_canaries_stay_when_the_deck_refinement_would_drop_them(self):
        # a deck change naming only `cloud`: `canary` names no deck and scans none, so the refinement alone skips it
        old = json.dumps({"version": 1, "mine": [{"key": "cloud", "cards": []}], "pool": []})
        new = json.dumps({"version": 1, "mine": [{"key": "cloud", "cards": ["Z"]}], "pool": []})
        got, _, _, why = pick(M("code/data/decks.json"), head={"code/data/decks.json": new}, base={"code/data/decks.json": old})
        self.assertIn("sim-core/canary", got)
        self.assertTrue(why["sim-core/canary"].startswith("canary"), why["sim-core/canary"])

    def test_a_plan_change_selects_the_canaries_and_every_plans_test(self):
        got, _, _, why = pick(M("code/data/plans/cloud.toml"))
        self.assertIn("sim-core/canary", got)
        self.assertIn("sim-core/plans_gix", got)  # a plan for another deck: any plan can fail the shared loader
        self.assertEqual(why["sim-core/plans_gix"], "embeds code/data/plans/cloud.toml and tests plans")

    def test_strict_mode_plan_change_selects_every_binary_of_the_crates(self):
        repo = FakeRepo(M("code/data/plans/gix.toml"), files=TEST_FILES)
        chosen, universe, _ = ts.select(MANIFEST, M("code/data/plans/gix.toml"), repo, strict=True)
        for k in ("sim-core/pure_engine", "sim-core/catalog_only", "sim-core/names_cloud", "practice/--lib",
                  "practice/commander_practice_fixture"):
            self.assertIn(k, chosen)
        self.assertNotIn("cardgen/unrelated", chosen)  # cardgen does not depend on sim-core

    def test_a_listing_change_does_not_select_them(self):
        got, _, _, _ = pick(M("documents/audit/x/FINDINGS.md"))
        self.assertNotIn("sim-core/canary", got)

    def test_a_binary_that_reads_nothing_is_always_selected(self):
        manifest = json.loads(json.dumps(MANIFEST))
        manifest["binaries"]["sim-core/http_like"] = B()
        files = TEST_FILES + ["code/rust/crates/sim-core/tests/http_like.rs"]
        got, _, _, why = pick(M("documents/audit/x/FINDINGS.md"), manifest=manifest, files=files)
        self.assertIn("sim-core/http_like", got)
        self.assertIn("reads nothing", why["sim-core/http_like"])
        self.assertNotIn("sim-core/pure_engine", got)

    def test_a_canary_missing_from_the_tree_is_ignored(self):
        manifest = dict(MANIFEST, canaries=["sim-core/gone"])
        got, _, _, _ = pick(M("code/data/decks.json"), manifest=manifest)
        self.assertNotIn("sim-core/gone", got)


class StalenessGuard(unittest.TestCase):
    ENTRIES = {"code/rust/crates/sim-core/src/a.rs": "b1", "code/rust/Cargo.lock": "b2", "decklists/JD/x.md": "b3",
               "code/data/decks.json": "b4", "code/data/cards.json": "b5", "code/rust/crates/sim-core/tests/pure_engine.rs": "b6",
               "code/rust/crates/sim-core/tests/common/mod.rs": "b7", ".github/workflows/ci.yml": "b8",
               "code/scripts/test-impact.json": "b9", "code/scripts/test-select": "ba", "code/scripts/tests/test_select.py": "bb",
               "CLAUDE.md": "bc", "code/data/my_decks.toml": "bd", "code/rust/crates/sim-core/tests/fixtures/f.json": "be",
               "code/rust/crates/practice/tests/common.rs": "bf"}

    def h(self, sources=None, **changed):
        e = dict(self.ENTRIES)
        for k, v in changed.items():
            e[k.replace("__", "/").replace("_dot_", ".")] = v
        return ts.tree_hash(e, sources or {})

    def edited(self, path, sources=None):
        e = dict(self.ENTRIES)
        e[path] = "changed"
        return ts.tree_hash(e, sources or {})

    def test_list_only_paths_do_not_change_it(self):
        base = ts.tree_hash(self.ENTRIES, {})
        for p in ("decklists/JD/x.md", "code/data/decks.json", "code/data/cards.json", "code/data/my_decks.toml",
                  "code/rust/crates/sim-core/tests/practice_trigger_probe.rs", "code/rust/crates/sim-core/tests/fixtures/f.json",
                  "code/scripts/test-impact.json", "code/scripts/test-select", "code/scripts/tests/test_select.py"):
            with self.subTest(path=p):
                self.assertEqual(self.edited(p), base)

    def test_rule_and_ci_files_are_in_the_hash_and_still_force_full(self):
        # the manifest shows cardgen/weekly_script reading them (see test_impact_gen.CommittedManifest)
        base = ts.tree_hash(self.ENTRIES, {})
        for p in ("CLAUDE.md", "AGENTS.md", ".github/workflows/ci.yml"):
            with self.subTest(path=p):
                self.assertNotEqual(self.edited(p), base)
                self.assertEqual(mode(M(p))[0], "full")

    def test_a_new_list_only_path_does_not_change_it(self):
        e = dict(self.ENTRIES, **{"decklists/JD/new.md": "z", "documents/audit/x/FINDINGS.md": "z"})
        self.assertEqual(ts.tree_hash(e, {}), ts.tree_hash(self.ENTRIES, {}))

    def test_everything_that_forces_full_changes_it(self):
        base = ts.tree_hash(self.ENTRIES, {})
        for p in ("code/rust/crates/sim-core/src/a.rs", "code/rust/Cargo.lock", "code/rust/crates/sim-core/tests/common/mod.rs",
                  "code/rust/crates/sim-core/tests/pure_engine.rs",
                  "code/rust/crates/practice/tests/common.rs", "code/scripts/cardgen", "code/data/card_overrides.toml",
                  "CLAUDE.md", "AGENTS.md", ".github/workflows/ci.yml"):
            with self.subTest(path=p):
                self.assertNotEqual(self.edited(p), base)

    def test_new_and_removed_engine_paths_change_it(self):
        base = ts.tree_hash(self.ENTRIES, {})
        self.assertNotEqual(ts.tree_hash(dict(self.ENTRIES, **{"code/rust/crates/sim-core/src/b.rs": "z"}), {}), base)
        self.assertNotEqual(ts.tree_hash(dict(self.ENTRIES, **{"code/data/card_overrides.toml": "z"}), {}), base)
        gone = dict(self.ENTRIES)
        del gone["code/rust/crates/sim-core/src/a.rs"]
        self.assertNotEqual(ts.tree_hash(gone, {}), base)

    def test_a_standalone_test_file_that_another_file_includes_is_covered(self):
        sources = {"code/rust/crates/sim-core/tests/user.rs": "mod pure_engine;\n"}
        self.assertNotEqual(self.edited("code/rust/crates/sim-core/tests/pure_engine.rs", sources), ts.tree_hash(self.ENTRIES, sources))

    def test_the_hash_is_a_function_of_the_entries_only(self):
        self.assertEqual(ts.tree_hash(dict(reversed(list(self.ENTRIES.items()))), {}), ts.tree_hash(self.ENTRIES, {}))
        self.assertEqual(len(ts.tree_hash(self.ENTRIES, {})), 64)

    def decide(self, manifest, **kw):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "m.json")
            with open(path, "w") as fh:
                json.dump(manifest, fh)
            repo = FakeRepo(M("code/data/decks.json"), files=TEST_FILES, tree_hash=kw.pop("tree_hash", "H"))
            return ts.decide(repo, path, cap=False, **kw)

    def test_a_fresh_manifest_is_list(self):
        self.assertEqual(self.decide(MANIFEST)["mode"], "list")

    def test_a_stale_manifest_is_full_with_the_reason(self):
        p = self.decide(MANIFEST, tree_hash="other")
        self.assertEqual(p["mode"], "full")
        self.assertEqual(p["reason"], "manifest stale: run code/scripts/test-impact-gen")

    def test_a_manifest_without_a_hash_or_with_an_old_version_is_stale(self):
        no_hash = {k: v for k, v in MANIFEST.items() if k != "tree_hash"}
        self.assertIn("manifest stale", self.decide(no_hash)["reason"])
        self.assertIn("manifest stale", self.decide(dict(MANIFEST, version=1))["reason"])

    def test_a_hash_that_cannot_be_computed_is_full(self):
        p = self.decide(MANIFEST, tree_hash=RuntimeError("no such ref"))
        self.assertEqual(p["mode"], "full")
        self.assertIn("could not be checked", p["reason"])

    def test_the_check_can_be_skipped_for_a_replay(self):
        self.assertEqual(self.decide(MANIFEST, tree_hash="other", check_stale=False)["mode"], "list")

    def test_an_engine_change_is_full_whatever_the_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            repo = FakeRepo(M("code/rust/crates/sim-core/src/a.rs"), files=TEST_FILES)
            self.assertEqual(ts.decide(repo, os.path.join(d, "none.json"), cap=False)["mode"], "full")


class HashCoversWhatTestsReadFrom(unittest.TestCase):
    """The staleness hash also covers git modes, standalone test sources and data that library code includes"""
    E = {"code/rust/crates/sim-core/src/lib.rs": ("100644", "b1"), "code/scripts/behavior": ("100644", "b2"),
         "code/rust/crates/sim-core/tests/consumer.rs": ("100644", "b3"), "decklists/pool/retired/x.md": ("100644", "b4"),
         "code/rust/crates/sim-core/tests/practice_trigger_probe.rs": ("100644", "b5"), "code/data/ownership.toml": ("100644", "b6")}

    def test_an_executable_bit_changes_the_hash(self):
        # a test that runs code/scripts/behavior reads a different file once the script is executable (mode_switch)
        base = ts.tree_hash(self.E, {})
        self.assertNotEqual(ts.tree_hash(dict(self.E, **{"code/scripts/behavior": ("100755", "b2")}), {}), base)
        self.assertNotEqual(ts.tree_hash(dict(self.E, **{"code/scripts/behavior": ("120000", "b2")}), {}), base)

    def test_a_bare_blob_id_means_a_regular_file(self):
        flat = {k: v[1] for k, v in self.E.items()}
        self.assertEqual(ts.tree_hash(flat, {}), ts.tree_hash(self.E, {}))

    def test_a_standalone_test_source_is_in_the_hash(self):
        # a test_read_change: the test now opens another list file, and only the source says so
        base = ts.tree_hash(self.E, {})
        self.assertNotEqual(ts.tree_hash(dict(self.E, **{"code/rust/crates/sim-core/tests/consumer.rs": ("100644", "new")}), {}), base)
        gone = {k: v for k, v in self.E.items() if k != "code/rust/crates/sim-core/tests/consumer.rs"}
        self.assertNotEqual(ts.tree_hash(gone, {}), base)

    def test_the_probe_list_tests_are_left_out_so_list_prs_keep_the_manifest_fresh(self):
        base = ts.tree_hash(self.E, {})
        edited = dict(self.E, **{"code/rust/crates/sim-core/tests/practice_trigger_probe.rs": ("100644", "new")})
        self.assertEqual(ts.tree_hash(edited, {}), base)
        other = dict(self.E, **{"code/rust/crates/sim-core/tests/practice_ability_probe.rs": ("100644", "new")})
        self.assertEqual(ts.tree_hash(other, {}), base)
        self.assertFalse(ts.RE_LIST_EDITED_TEST.match("code/rust/crates/sim-core/tests/adv_stage2_filters.rs"))
        self.assertFalse(ts.RE_LIST_EDITED_TEST.match("code/rust/crates/practice/tests/practice_x_probe.rs"))

    def test_a_data_file_library_code_includes_is_in_the_hash(self):
        # embedded_new_input: a config the library embeds picks the file it reads, so editing it must make the manifest stale
        sources = {"code/rust/crates/sim-core/src/lib.rs": 'const C: &str = include_str!("../../../../../decklists/pool/retired/x.md");\n'}
        base = ts.tree_hash(self.E, sources)
        edited = dict(self.E, **{"decklists/pool/retired/x.md": ("100644", "new")})
        self.assertNotEqual(ts.tree_hash(edited, sources), base)
        self.assertEqual(ts.tree_hash(edited, {}), ts.tree_hash(self.E, {}))  # not included: a plain list file

    def test_a_data_file_only_a_test_includes_is_not_in_the_hash(self):
        sources = {"code/rust/crates/sim-core/tests/consumer.rs": 'const C: &str = include_str!("../../../../data/ownership.toml");\n'}
        edited = dict(self.E, **{"code/data/ownership.toml": ("100644", "new")})
        self.assertEqual(ts.tree_hash(edited, sources), ts.tree_hash(self.E, sources))


class IncludedDataSelection(unittest.TestCase):
    """A data file library code includes selects every binary that links the library, and the canaries"""
    LIB = {"code/rust/crates/sim-core/src/testkit.rs": 'let g = include_str!("../../../../../decklists/pool/retired/x.md");\n',
           "code/rust/crates/practice/src/main.rs": 'const T: &str = include_str!("../../../../tests/fixtures/cfg.txt");\n',
           "code/rust/crates/practice/tests/uses.rs": 'let a = include_str!("../../../../../decklists/JD/guide.md");\n'}

    def test_a_library_include_selects_the_crate_its_dependents_and_the_canaries(self):
        got, _, _, why = pick(M("decklists/pool/retired/x.md"), head=self.LIB)
        self.assertEqual({k for k in got if k.startswith(("sim-core/", "practice/")) and k != "practice/uses"},
                         {k for k in MANIFEST["binaries"] if k.startswith(("sim-core/", "practice/"))})
        self.assertIn("sim-core/canary", got)
        self.assertIn("includes decklists/pool/retired/x.md", why["sim-core/pure_engine"])
        self.assertNotIn("cardgen/unrelated", got)

    def test_a_binary_crate_include_reaches_only_its_own_crate(self):
        got, _, _, _ = pick(M("code/tests/fixtures/cfg.txt"), head=self.LIB)
        self.assertIn("practice/commander_practice_fixture", got)
        self.assertNotIn("sim-core/pure_engine", got)

    def test_a_test_files_include_does_not_widen_the_selection(self):
        # that binary's reads already name the file; a crate-wide run for every guide edit would end the saving
        got, _, _, _ = pick(M("decklists/JD/guide.md"), head=self.LIB)
        self.assertNotIn("sim-core/pure_engine", got)
        self.assertNotIn("sim-core/canary", got)

    def test_the_strict_mode_selects_the_same_binaries(self):
        repo = FakeRepo(M("decklists/pool/retired/x.md"), files=TEST_FILES, head=self.LIB)
        chosen, _, _ = ts.select(MANIFEST, M("decklists/pool/retired/x.md"), repo, strict=True)
        self.assertIn("sim-core/pure_engine", chosen)


class Runner(unittest.TestCase):
    def fake_run(self, codes, calls):
        def run(cmd, cwd=None, **kw):
            calls.append((cmd, cwd))
            return mock.Mock(returncode=codes.get(cmd[0], 0))
        return run

    def run_plan(self, codes, commands):
        calls = []
        with mock.patch.object(ts.subprocess, "run", self.fake_run(codes, calls)), contextlib.redirect_stdout(io.StringIO()):
            rc = ts.run_commands({"commands": commands})
        return rc, calls

    def test_a_failing_command_does_not_stop_the_others_and_the_result_is_nonzero(self):
        rc, calls = self.run_plan({"first": 3}, [["first"], ["second"], ["code/scripts/cardgen", "ownership", "--check"]])
        self.assertEqual(rc, 3)
        self.assertEqual([c[0][0] for c in calls], ["first", "second", "code/scripts/cardgen"])
        self.assertEqual(calls[0][1], os.path.join(ts.ROOT, "code", "rust"))
        self.assertEqual(calls[2][1], ts.ROOT)  # the ownership check runs from the repository root

    def test_a_late_failure_is_still_nonzero(self):
        rc, calls = self.run_plan({"third": 1}, [["first"], ["second"], ["third"]])
        self.assertEqual((rc, len(calls)), (1, 3))

    def test_a_command_killed_by_a_signal_is_nonzero(self):
        self.assertNotEqual(self.run_plan({"first": -9}, [["first"], ["second"]])[0], 0)

    def test_all_commands_passing_is_zero(self):
        self.assertEqual(self.run_plan({}, [["first"], ["second"]])[0], 0)

    def test_main_returns_the_runners_exit_status(self):
        plan = {"mode": "list", "reason": "r", "changed": [], "counts": {"selected": 1, "total": 2}, "selected": {},
                "ownership_check": False, "commands": [["first"]]}
        with mock.patch.object(ts, "decide", return_value=plan), mock.patch.object(ts, "default_base", return_value="B"), \
                mock.patch.object(ts.subprocess, "run", self.fake_run({"first": 5}, [])), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(ts.main(["--run"]), 5)


class Cli(unittest.TestCase):
    PLAN = {"mode": "full", "reason": "r", "changed": [], "counts": {"selected": None, "total": None},
            "selected": {}, "ownership_check": False, "commands": [["cargo", "test"]]}

    def test_run_refuses_head(self):
        err = io.StringIO()
        with mock.patch.object(ts, "decide") as decide, contextlib.redirect_stderr(err), self.assertRaises(SystemExit) as cm:
            ts.main(["--run", "--head", "HEAD"])
        self.assertEqual(cm.exception.code, 2)
        self.assertIn("--head", err.getvalue())
        decide.assert_not_called()

    def test_print_and_dry_run_take_head(self):
        for flag in ("--print", "--dry-run"):
            with self.subTest(flag=flag):
                with mock.patch.object(ts, "decide", return_value=self.PLAN) as decide, \
                        mock.patch.object(ts, "default_base", return_value="B"), contextlib.redirect_stdout(io.StringIO()):
                    self.assertEqual(ts.main([flag, "--head", "HEAD"]), 0)
                self.assertEqual(decide.call_args[0][0].head, "HEAD")

    def test_the_default_base_is_the_merge_base_and_an_explicit_base_is_kept(self):
        with mock.patch.object(ts, "decide", return_value=self.PLAN) as decide, \
                mock.patch.object(ts, "default_base", return_value="MERGEBASE"), contextlib.redirect_stdout(io.StringIO()):
            ts.main([])
            self.assertEqual(decide.call_args[0][0].base, "MERGEBASE")
            ts.main(["--base", "abc123"])
            self.assertEqual(decide.call_args[0][0].base, "abc123")

    def test_no_stale_check_flag_reaches_decide(self):
        with mock.patch.object(ts, "decide", return_value=self.PLAN) as decide, \
                mock.patch.object(ts, "default_base", return_value="B"), contextlib.redirect_stdout(io.StringIO()):
            ts.main([])
            self.assertTrue(decide.call_args[1]["check_stale"])
            ts.main(["--no-stale-check"])
            self.assertFalse(decide.call_args[1]["check_stale"])


def git_repo(d):
    """a throwaway repository in d with a `git` helper; no network, no project history"""
    def git(*a):
        return subprocess.run(["git", "-C", d, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", *a],
                              check=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout.decode().strip()
    git("init", "-q", "-b", "main")
    return git


def write(d, path, text):
    full = os.path.join(d, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w") as fh:
        fh.write(text)


class RealGit(unittest.TestCase):
    """GitRepo against a throwaway repository made here (no network, no project history)"""

    def test_changes_and_contents(self):
        with tempfile.TemporaryDirectory() as d:
            git = git_repo(d)
            for p, t in [("code/data/decks.json", "{}"), ("code/rust/crates/sim-core/tests/a.rs", "fn a(){}")]:
                write(d, p, t)
            git("add", "-A")
            git("commit", "-q", "-m", "base")
            git("tag", "base")
            write(d, "code/data/decks.json", '{"x": 1}')
            git("commit", "-q", "-am", "list change")
            repo = ts.GitRepo(d, "base", "HEAD")
            self.assertEqual(repo.changes(), [("M", "code/data/decks.json", None)])
            self.assertEqual(repo.read_head("code/data/decks.json"), '{"x": 1}')
            self.assertEqual(repo.read_base("code/data/decks.json"), "{}")
            self.assertIn("code/rust/crates/sim-core/tests/a.rs", repo.head_files())
            write(d, "code/data/new.txt", "x")  # untracked: part of a work-tree diff
            self.assertIn(("A", "code/data/new.txt", None), ts.GitRepo(d, "base").changes())
            self.assertEqual(ts.decide(ts.GitRepo(d, "no-such-ref"), "/nonexistent", cap=False)["mode"], "full")

    def test_rust_sources_at_a_ref_and_in_the_working_tree(self):
        with tempfile.TemporaryDirectory() as d:
            git = git_repo(d)
            write(d, "code/rust/crates/sim-core/tests/user.rs", "include!(\"shared.rs\");\n")
            write(d, "code/rust/crates/sim-core/tests/shared.rs", "pub fn v() -> i32 { 1 }\n")
            write(d, "code/rust/target/junk.rs", "mod junk;\n")
            write(d, "code/data/x.rs", "not under rust\n")
            git("add", "code/rust/crates", "code/data")
            git("commit", "-q", "-m", "base")
            write(d, "code/rust/crates/sim-core/tests/untracked.rs", "mod shared;\n")
            at_ref = ts.GitRepo(d, "HEAD", "HEAD").rust_sources_head()
            self.assertEqual(sorted(at_ref), ["code/rust/crates/sim-core/tests/shared.rs", "code/rust/crates/sim-core/tests/user.rs"])
            self.assertEqual(at_ref["code/rust/crates/sim-core/tests/user.rs"], "include!(\"shared.rs\");\n")
            tree = ts.GitRepo(d, "HEAD").rust_sources_head()
            self.assertIn("code/rust/crates/sim-core/tests/untracked.rs", tree)
            self.assertNotIn("code/rust/target/junk.rs", tree)

    def test_a_changed_included_file_is_full_through_real_git(self):
        with tempfile.TemporaryDirectory() as d:
            git = git_repo(d)
            write(d, "code/rust/crates/sim-core/tests/consumer.rs", "include!(\"shared_bits.rs\");\n")
            write(d, "code/rust/crates/sim-core/tests/shared_bits.rs", "pub fn v() -> i32 { 1 }\n")
            write(d, "code/rust/crates/sim-core/tests/standalone.rs", "#[test] fn t() {}\n")
            git("add", "-A")
            git("commit", "-q", "-m", "base")
            write(d, "code/rust/crates/sim-core/tests/shared_bits.rs", "pub fn v() -> i32 { 2 }\n")
            write(d, "code/rust/crates/sim-core/tests/standalone.rs", "#[test] fn t() { }\n")
            m, why = ts.classify(ts.GitRepo(d, "HEAD").changes(), ts.GitRepo(d, "HEAD"))
            self.assertEqual(m, "full")
            self.assertIn("shared_bits.rs", why)
            git("checkout", "--", "code/rust/crates/sim-core/tests/shared_bits.rs")
            self.assertEqual(ts.classify(ts.GitRepo(d, "HEAD").changes(), ts.GitRepo(d, "HEAD"))[0], "list")

    def test_tree_hash_follows_the_engine_and_ignores_list_changes(self):
        with tempfile.TemporaryDirectory() as d:
            git = git_repo(d)
            write(d, "code/rust/crates/sim-core/src/lib.rs", "pub fn a() {}\n")
            write(d, "code/rust/crates/sim-core/tests/practice_x_probe.rs", "#[test] fn t() {}\n")
            write(d, "code/data/decks.json", "{}")
            write(d, "decklists/x.md", "x\n")
            git("add", "-A")
            git("commit", "-q", "-m", "base")
            base = ts.GitRepo(d, "HEAD").tree_hash()
            write(d, "code/data/decks.json", '{"a": 1}')
            write(d, "decklists/x.md", "y\n")
            write(d, "code/rust/crates/sim-core/tests/practice_x_probe.rs", "#[test] fn t() { }\n")
            git("commit", "-q", "-am", "list change")
            self.assertEqual(ts.GitRepo(d, "HEAD").tree_hash(), base)
            write(d, "code/rust/crates/sim-core/src/lib.rs", "pub fn a() { }\n")
            git("commit", "-q", "-am", "engine change")
            self.assertNotEqual(ts.GitRepo(d, "HEAD").tree_hash(), base)

    def test_tree_hash_follows_git_modes_and_standalone_test_sources(self):
        with tempfile.TemporaryDirectory() as d:
            git = git_repo(d)
            write(d, "code/rust/crates/sim-core/src/lib.rs", "pub fn a() {}\n")
            write(d, "code/rust/crates/sim-core/tests/t.rs", "#[test] fn t() {}\n")
            write(d, "code/scripts/behavior", "#!/bin/sh\n")
            git("add", "-A")
            git("commit", "-q", "-m", "base")
            base = ts.GitRepo(d, "HEAD").tree_hash()
            git("update-index", "--chmod=+x", "code/scripts/behavior")
            git("commit", "-q", "-m", "mode only")
            moded = ts.GitRepo(d, "HEAD").tree_hash()
            self.assertNotEqual(moded, base)
            write(d, "code/rust/crates/sim-core/tests/t.rs", "#[test] fn t() { }\n")
            git("commit", "-q", "-am", "the test now reads more")
            self.assertNotEqual(ts.GitRepo(d, "HEAD").tree_hash(), moded)

    def test_the_default_base_is_the_merge_base(self):
        with tempfile.TemporaryDirectory() as d:
            git = git_repo(d)
            write(d, "code/data/a.txt", "a")
            git("add", "-A")
            git("commit", "-q", "-m", "A")
            point = git("rev-parse", "HEAD")
            write(d, "code/data/main-only.txt", "m")
            git("add", "-A")
            git("commit", "-q", "-m", "main moves on")
            git("update-ref", "refs/remotes/origin/main", "HEAD")
            git("checkout", "-q", "-b", "topic", point)
            write(d, "decklists/mine.md", "mine\n")
            git("add", "-A")
            git("commit", "-q", "-m", "topic work")
            self.assertEqual(ts.default_base(d), point)
            # a two-dot diff against origin/main would list main's own file, reversed
            self.assertEqual(ts.GitRepo(d, ts.default_base(d)).changes(), [("A", "decklists/mine.md", None)])
            self.assertEqual([c[1] for c in ts.GitRepo(d, "origin/main").changes()], ["code/data/main-only.txt", "decklists/mine.md"])

    def test_the_default_base_without_origin_main_falls_back_to_the_ref_name(self):
        with tempfile.TemporaryDirectory() as d:
            git = git_repo(d)
            write(d, "a", "a")
            git("add", "-A")
            git("commit", "-q", "-m", "A")
            self.assertEqual(ts.default_base(d), "origin/main")


CI_FILE = os.path.join(HERE, "..", "..", "..", ".github", "workflows", "ci.yml")
FAKE_PYTHON = """#!%(py)s
import json, os, sys
if len(sys.argv) > 1 and sys.argv[1] == "code/scripts/test-select":
    with open(os.environ["CALLS"], "a") as f:
        f.write(" ".join(sys.argv[2:]) + "\\n")
    fake = os.environ.get("FAKE", "")
    if "--json" in sys.argv:
        if fake == "json-fails":
            sys.exit(1)
        if fake == "not-json":
            print("oops")
        else:
            print(json.dumps({"mode": os.environ.get("FAKE_MODE", "list"), "ownership_check": True,
                              "reason": os.environ.get("FAKE_REASON", "every changed path is a list-only path (1 paths)"),
                              "args": json.loads(os.environ.get("FAKE_ARGS", '["-p cardgen --test ownership", "-p sim-core --lib --test a"]'))}))
    else:
        if fake == "display-fails":
            sys.exit(2)
        print("fake selection")
else:
    os.execv("%(py)s", ["python3"] + sys.argv[1:])
"""


def ci_step(name):
    """the `run: |` script of the named step of ci.yml, read without a yaml parser"""
    with open(CI_FILE) as fh:
        lines = fh.read().split("\n")
    i = next(n for n, line in enumerate(lines) if line.strip() == "- name: " + name)
    j = next(n for n in range(i, len(lines)) if lines[n].strip() == "run: |")
    indent = len(lines[j]) - len(lines[j].lstrip())
    body = []
    for line in lines[j + 1:]:
        if line.strip() and len(line) - len(line.lstrip()) <= indent:
            break
        body.append(line[indent + 2:] if line.strip() else "")
    return "\n".join(body)


class CiSelectStep(unittest.TestCase):
    """the `select` step of ci.yml, run by bash -e with a fake test-select, in a throwaway repository with a pull
    request's merge commit and a branch that main has moved past"""

    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        d = cls.repo = cls.tmp.name
        git = git_repo(d)
        write(d, "a.txt", "a")
        git("add", "-A")
        git("commit", "-q", "-m", "M0")
        cls.m0 = git("rev-parse", "HEAD")
        git("checkout", "-q", "-b", "feature")
        write(d, "decklists/x.md", "x")
        git("add", "-A")
        git("commit", "-q", "-m", "F1")
        cls.f1 = git("rev-parse", "HEAD")
        git("checkout", "-q", "main")
        write(d, "b.txt", "b")
        git("add", "-A")
        git("commit", "-q", "-m", "M1")
        cls.m1 = git("rev-parse", "HEAD")
        git("update-ref", "refs/remotes/origin/main", cls.m1)
        git("checkout", "-q", "-b", "tool-scripts", cls.m0)
        write(d, "code/scripts/test-select", "# edited\n")
        git("add", "-A")
        git("commit", "-q", "-m", "T1")
        cls.t_scripts = git("rev-parse", "HEAD")
        git("checkout", "-q", "-b", "tool-ci", cls.m0)
        write(d, ".github/workflows/ci.yml", "# edited\n")
        git("add", "-A")
        git("commit", "-q", "-m", "T2")
        cls.t_ci = git("rev-parse", "HEAD")
        git("checkout", "-q", "main")
        git("checkout", "-q", "-b", "pr", cls.m1)
        git("merge", "-q", "--no-ff", "-m", "merge", "feature")
        cls.merge = git("rev-parse", "HEAD")
        cls.git = staticmethod(git)
        cls.bin = os.path.join(d, ".fakebin")
        os.makedirs(cls.bin)
        with open(os.path.join(cls.bin, "python3"), "w") as fh:
            fh.write(FAKE_PYTHON % {"py": sys.executable})
        os.chmod(os.path.join(cls.bin, "python3"), 0o755)
        cls.script = ci_step("Select the tests")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_step(self, checkout, event, ref, **env):
        self.git("checkout", "-q", "--detach", checkout)
        out = os.path.join(self.repo, ".github_output")
        calls = os.path.join(self.repo, ".calls")
        for f in (out, calls):
            open(f, "w").close()
        full_env = dict(os.environ, EVENT=event, REF=ref, GITHUB_OUTPUT=out, CALLS=calls, RUNNER_TEMP=self.repo,
                        PATH=self.bin + os.pathsep + os.environ["PATH"])
        full_env.update(env)
        r = subprocess.run(["bash", "--noprofile", "--norc", "-e", "-o", "pipefail", "-c", self.script], cwd=self.repo,
                           env=full_env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        with open(out) as fh:
            output = fh.read()
        with open(calls) as fh:
            called = fh.read().splitlines()
        return r, output, called

    def assert_full(self, output):
        self.assertTrue(output.startswith("mode=full\nownership=false\nargs<<ARGS_EOF\n"), output)

    def test_a_pull_request_is_measured_against_the_merge_commits_first_parent(self):
        r, output, calls = self.run_step(self.merge, "pull_request", "refs/pull/7/merge")
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assertEqual(calls[0], "--base %s --head HEAD --json" % self.m1)
        self.assertEqual(output, "mode=list\nownership=true\nargs<<ARGS_EOF\n-p cardgen --test ownership\n"
                                 "-p sim-core --lib --test a\nARGS_EOF\n")

    def test_crates_mode_reaches_the_test_job(self):
        for args, body in (('["-p cardgen -p sim-cli"]', "-p cardgen -p sim-cli\n"), ("[]", "\n")):
            with self.subTest(args=args):
                r, output, _ = self.run_step(self.merge, "pull_request", "refs/pull/7/merge", FAKE_MODE="crates", FAKE_ARGS=args)
                self.assertEqual(r.returncode, 0, r.stdout)
                self.assertEqual(output, "mode=crates\nownership=true\nargs<<ARGS_EOF\n%sARGS_EOF\n" % body)

    def test_an_unknown_mode_is_full(self):
        r, output, _ = self.run_step(self.merge, "pull_request", "refs/pull/7/merge", FAKE_MODE="other")
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assert_full(output)

    def test_no_selected_tests_runs_no_cargo_and_passes(self):
        for name in ("Build the selected tests", "Run the selected tests"):
            r = subprocess.run(["bash", "-e", "-o", "pipefail", "-c", ci_step(name)], env=dict(os.environ, ARGS="", PATH="/nonexistent"),
                               executable=shutil.which("bash"), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            self.assertEqual((r.returncode, r.stdout), (0, ""))

    def test_a_pull_request_is_tested_once(self):
        with open(CI_FILE) as fh:
            text = fh.read()
        self.assertIn("  push:\n    branches: [main]\n  pull_request:\n", text)

    def test_a_pull_request_without_a_merge_commit_is_full(self):
        r, output, calls = self.run_step(self.f1, "pull_request", "refs/pull/7/merge")
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assert_full(output)
        self.assertEqual(calls, [])

    def test_a_branch_push_is_measured_against_the_merge_base_not_the_previous_push(self):
        r, output, calls = self.run_step(self.f1, "push", "refs/heads/topic", PUSH_BEFORE="0" * 40)
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assertEqual(calls[0], "--base %s --head HEAD --json" % self.m0)  # not m1, not github.event.before
        self.assertTrue(output.startswith("mode=list\n"))

    def test_a_push_to_main_is_always_full_and_never_asks_the_selector(self):
        r, output, calls = self.run_step(self.m1, "push", "refs/heads/main")
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assert_full(output)
        self.assertEqual(calls, [])

    def test_the_selector_saying_full_is_full(self):
        r, output, _ = self.run_step(self.f1, "push", "refs/heads/topic", FAKE_MODE="full")
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assert_full(output)

    def test_a_failing_selector_is_full(self):
        r, output, calls = self.run_step(self.f1, "push", "refs/heads/topic", FAKE="json-fails")
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assert_full(output)
        self.assertEqual(len(calls), 1)

    def test_an_answer_that_cannot_be_read_is_full(self):
        r, output, _ = self.run_step(self.f1, "push", "refs/heads/topic", FAKE="not-json")
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assert_full(output)

    def test_a_late_failure_of_the_display_call_does_not_fail_the_step_or_change_the_answer(self):
        # Review finding: the human-readable call came after mode=list was written and, under bash -e, failed the step
        # while the output kept mode=list.
        r, output, calls = self.run_step(self.f1, "push", "refs/heads/topic", FAKE="display-fails")
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assertTrue(output.startswith("mode=list\n"))
        self.assertEqual(len(calls), 2)  # the --json call and the display call that failed

    def test_a_missing_origin_main_is_full(self):
        self.git("update-ref", "-d", "refs/remotes/origin/main")
        try:
            r, output, calls = self.run_step(self.f1, "push", "refs/heads/topic")
        finally:
            self.git("update-ref", "refs/remotes/origin/main", self.m1)
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assert_full(output)
        self.assertEqual(calls, [])

    def test_the_outputs_are_written_once_and_last(self):
        _, output, _ = self.run_step(self.f1, "push", "refs/heads/topic")
        self.assertEqual(output.count("mode="), 1)
        self.assertTrue(output.rstrip().endswith("ARGS_EOF"))

    def test_the_reason_is_always_shown_in_list_mode_and_in_full_mode(self):
        r, _, _ = self.run_step(self.f1, "push", "refs/heads/topic")
        self.assertIn("reason: every changed path is a list-only path (1 paths)", r.stdout)
        r, output, _ = self.run_step(self.f1, "push", "refs/heads/topic", FAKE_MODE="full", FAKE_REASON="code/rust/crates/x/src/a.rs: engine source")
        self.assertIn("mode: full\nreason: code/rust/crates/x/src/a.rs: engine source", r.stdout)
        self.assert_full(output)

    def test_a_stale_manifest_is_annotated_as_a_warning(self):
        stale = "manifest stale: run code/scripts/test-impact-gen"
        r, output, _ = self.run_step(self.f1, "push", "refs/heads/topic", FAKE_MODE="full", FAKE_REASON=stale)
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assertIn("reason: " + stale, r.stdout)
        self.assertIn("::warning::list mode is off, the whole suite runs: " + stale, r.stdout)
        self.assert_full(output)

    def test_other_reasons_are_not_warnings(self):
        for reason in ("code/rust/crates/x/src/a.rs: engine source", "empty diff", "every changed path is a list-only path (1 paths)"):
            with self.subTest(reason=reason):
                r, _, _ = self.run_step(self.f1, "push", "refs/heads/topic", FAKE_REASON=reason)
                self.assertNotIn("::warning::", r.stdout)

    def test_a_manifest_that_could_not_be_checked_is_not_called_stale(self):
        r, _, _ = self.run_step(self.f1, "push", "refs/heads/topic", FAKE_MODE="full",
                                FAKE_REASON="manifest freshness could not be checked (no such ref)")
        self.assertNotIn("::warning::", r.stdout)

    def test_the_reason_when_there_is_no_base_or_the_selector_fails(self):
        r, _, _ = self.run_step(self.m1, "push", "refs/heads/main")
        self.assertIn("reason: no comparison base", r.stdout)
        r, _, _ = self.run_step(self.f1, "push", "refs/heads/topic", FAKE="json-fails")
        self.assertIn("reason: the selector failed", r.stdout)

    def test_a_change_to_scripts_or_ci_is_full_without_asking_the_selector(self):
        # the selector cannot judge a change to itself: this guard is shell, independent of the Python
        for commit in (self.t_scripts, self.t_ci):
            with self.subTest(commit=commit):
                r, output, calls = self.run_step(commit, "push", "refs/heads/topic")
                self.assertEqual(r.returncode, 0, r.stdout)
                self.assert_full(output)
                self.assertEqual(calls, [])
                self.assertIn("reason: tooling or CI changed", r.stdout)

    def test_a_change_to_the_tooling_is_full_even_when_the_selector_would_say_list(self):
        r, output, calls = self.run_step(self.t_scripts, "push", "refs/heads/topic", FAKE_MODE="list")
        self.assertTrue(output.startswith("mode=full\n"), output)
        self.assertEqual(calls, [])

    def test_a_pull_request_that_changes_the_tooling_is_full(self):
        git = self.git
        git("checkout", "-q", "-B", "pr-tool", self.m1)
        git("merge", "-q", "--no-ff", "-m", "merge tool", self.t_scripts)
        merge = git("rev-parse", "HEAD")
        r, output, calls = self.run_step(merge, "pull_request", "refs/pull/8/merge")
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assert_full(output)
        self.assertEqual(calls, [])
        self.assertIn("reason: tooling or CI changed", r.stdout)

    def test_a_failing_git_diff_is_full_too(self):
        real_git = shutil.which("git")
        wrapper = os.path.join(self.bin, "git")
        with open(wrapper, "w") as fh:
            fh.write('#!/bin/sh\nif [ "$1" = diff ]; then exit 128; fi\nexec %s "$@"\n' % real_git)
        os.chmod(wrapper, 0o755)
        try:
            r, output, calls = self.run_step(self.f1, "push", "refs/heads/topic")
        finally:
            os.remove(wrapper)
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assert_full(output)
        self.assertEqual(calls, [])

    def test_the_workflow_wires_the_results_into_the_test_job(self):
        with open(CI_FILE) as fh:
            text = fh.read()
        self.assertIn("MODE: ${{ needs.select.result == 'success' && needs.select.outputs.mode || 'full' }}", text)
        self.assertIn("if: ${{ !cancelled() }}", text)
        self.assertIn("  test:\n", text)  # the job keeps its name
        self.assertNotIn("github.event.before", text)
        self.assertNotIn("pull_request.base.sha", text)
        self.assertNotIn("branch protection matches", text)
        self.assertIn("no required status checks", text)
        self.assertIn("discover -s code/scripts/tests", text)

    def test_the_workflow_is_valid_yaml(self):
        try:
            import yaml
        except ImportError:
            self.skipTest("PyYAML is not installed")
        with open(CI_FILE) as fh:
            doc = yaml.safe_load(fh)
        self.assertEqual(set(doc["jobs"]), {"select", "full", "test"})
        self.assertEqual(doc["jobs"]["full"]["needs"], "select")
        self.assertEqual(doc["jobs"]["test"]["needs"], ["select", "full"])

    def test_the_test_job_fails_unless_every_part_of_the_full_suite_passed(self):
        step = ci_step("Every part of the full suite passed")
        for result, code in (("success", 0), ("failure", 1), ("cancelled", 1), ("skipped", 1), ("", 1)):
            with self.subTest(result=result):
                script = step.replace("${{ needs.full.result }}", result)
                r = subprocess.run(["bash", "-e", "-c", script], stdout=subprocess.DEVNULL)
                self.assertEqual(r.returncode, code)


if __name__ == "__main__":
    unittest.main()
