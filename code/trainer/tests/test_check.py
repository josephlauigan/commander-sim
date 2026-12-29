#!/usr/bin/env python3
"""check.py runs clean on the fixture and reports each seeded error.

    python3 -m unittest discover -s code/trainer/tests
"""
import contextlib
import copy
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import check  # noqa: E402

DECK = json.loads((HERE / "fixture_deck.json").read_text())
GUIDE = HERE / "fixture_guide.md"
ORACLE = HERE / "fixture_oracle.json"


def card(deck, name):
    return next(c for c in deck["cards"] if c["name"] == name)


class CheckTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.catalog = check.load_catalog(ORACLE)

    def tearDown(self):
        self.tmp.cleanup()

    def problems(self, change=None, guide=GUIDE, catalog=True):
        deck = copy.deepcopy(DECK)
        if change:
            change(deck)
        path = self.dir / "deck.json"
        path.write_text(json.dumps(deck))
        return check.check(path, guide, self.catalog if catalog else None)

    def assert_caught(self, change, fragment):
        found = self.problems(change)
        self.assertTrue(any(fragment in p for p in found), f"{fragment!r} not in {found}")

    def test_fixture_is_clean(self):
        self.assertEqual(self.problems(), [])

    def test_command_line_exit_codes(self):
        out = io.StringIO()
        args = [str(HERE / "fixture_deck.json"), "--guide", str(GUIDE), "--oracle", str(ORACLE)]
        with contextlib.redirect_stdout(out):
            self.assertEqual(check.main(args), 0)
        bad = self.dir / "bad.json"
        bad.write_text("{not json")
        with contextlib.redirect_stdout(out):
            self.assertEqual(check.main([str(bad)]), 1)
        self.assertIn("cannot read", out.getvalue())

    def test_one_line_per_problem(self):
        deck = copy.deepcopy(DECK)
        deck["hands"][0]["cards"] = ["Nope\nCard"]
        path = self.dir / "deck.json"
        path.write_text(json.dumps(deck))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(check.main([str(path), "--guide", str(GUIDE)]), 1)
        self.assertEqual(len(out.getvalue().strip().splitlines()), len(check.check(path, GUIDE)))

    def test_schema(self):
        self.assert_caught(lambda d: d.pop("summary"), 'missing "summary"')
        self.assert_caught(lambda d: card(d, "Test Rock").pop("role"), 'missing "role"')
        self.assert_caught(lambda d: card(d, "Test Rock").update(quiz="yes"), '"quiz" must be true or false')
        self.assert_caught(lambda d: card(d, "Test Rock").update(mv=True), '"mv" must be a number')
        self.assert_caught(lambda d: d["hands"][0].update(note="x"), 'unknown field "note"')
        self.assert_caught(lambda d: d["third"]["items"][0].update(ok="Test Finisher"), '"ok" must be')
        self.assert_caught(lambda d: d.update(jobs=["x"]), "jobs[0]: must be an object")
        self.assert_caught(lambda d: card(d, "Test Rock").update(cost="1U"), "is not written as")

    def test_land_rule_fields_are_optional_and_checked(self):
        def drop(d):
            del d["checklist"]["lands"]
            del d["checklist"]["no_blue_ok"]
        self.assertEqual(self.problems(drop), [])
        self.assert_caught(lambda d: d["checklist"]["lands"].pop("max"), 'checklist.lands: missing "max"')
        self.assert_caught(lambda d: d["checklist"]["lands"].update(min=6), "needs 0 <= min <= max")
        self.assert_caught(lambda d: d["checklist"].update(no_blue_ok=[[]]), "not empty")
        self.assert_caught(lambda d: d["checklist"].update(no_blue_ok=["Test Wastes"]), "no_blue_ok[0]")
        self.assert_caught(lambda d: d["checklist"].update(no_blue_ok=[["Ghost"]]), "no_blue_ok: unknown card")

    def test_fast_starts(self):
        def start(**more):
            return lambda d: d["checklist"].update(starts=[{"all": ["Test Rock"], **more}])
        self.assertEqual(self.problems(start(any=["Test Island"], keep="Fixture reason.")), [])
        self.assert_caught(start(keep=" "), '"keep" must say why')
        self.assert_caught(start(keep=True), '"keep" must be a string')
        self.assert_caught(start(any=["Ghost"]), 'checklist.starts: unknown card')

    def test_unknown_field_does_not_hide_other_problems(self):
        def change(d):
            d["extra"] = 1
            d["hands"][0]["call"] = "maybe"
        found = self.problems(change)
        self.assertTrue(any('unknown field "extra"' in p for p in found), found)
        self.assertTrue(any("call must be" in p for p in found), found)

    def test_duplicate_ids(self):
        self.assert_caught(lambda d: d["jobs"][1].update(id="mana"), 'job id "mana" appears 2 times')
        self.assert_caught(lambda d: d["hands"][1].update(id="h1"), 'hand id "h1" appears 2 times')
        self.assert_caught(lambda d: d["third"]["items"][1].update(id="t1"), 'third item id "t1"')
        self.assert_caught(lambda d: d["cards"].append(copy.deepcopy(card(d, "Test Rock"))), 'card name "Test Rock"')

    def test_references(self):
        self.assert_caught(lambda d: d["jobs"][0]["feeds"].update(nope="x"), 'feeds unknown job "nope"')
        self.assert_caught(lambda d: card(d, "Test Rock").update(job="nope"), 'unknown job "nope"')
        self.assert_caught(lambda d: card(d, "Test Rock").update(also=["nope"]), 'unknown job "nope"')
        self.assert_caught(lambda d: card(d, "Test Rock").update(also=["mana"]), "repeats its main job")
        self.assert_caught(lambda d: card(d, "Test Rock").update(partners=["Ghost"]), 'unknown card "Ghost"')
        self.assert_caught(lambda d: d["checklist"]["rock"].append("Ghost"), 'checklist.rock: unknown card')
        self.assert_caught(lambda d: d["checklist"]["pairs"][0].update(tutor="Ghost"), "checklist.pairs")
        self.assert_caught(lambda d: d["third"]["items"][0]["board"].append("Ghost"), 'unknown card "Ghost"')
        self.assert_caught(lambda d: d["third"]["items"][0].update(tutor="Ghost"), "tutor: unknown card")
        self.assert_caught(lambda d: d.update(commander="Ghost"), "is not in cards")
        self.assert_caught(
            lambda d: card(d, "Test Rock").update(also=["find", "combo", "finish", "protect"]),
            "fewer than 4 jobs")

    def test_steps_and_reasons(self):
        self.assert_caught(lambda d: d.pop("steps"), 'missing "steps"')
        self.assert_caught(lambda d: d["jobs"][0].update(feeds=["find"]), '"feeds" must be an object')
        self.assert_caught(lambda d: d["jobs"][0]["feeds"].update(find=1), 'every reason in "feeds"')
        self.assert_caught(lambda d: d["jobs"][0]["feeds"].update(find=" "), 'no reason why it feeds "find"')
        self.assert_caught(lambda d: d["jobs"][0]["feeds"].update(mana="x"), "feeds itself")
        self.assert_caught(lambda d: d["steps"][0].update(what=""), '"what" is empty')
        self.assert_caught(lambda d: d["steps"][0].update(jobs=[]), "has no jobs")
        self.assert_caught(lambda d: d["steps"][0].update(jobs=[]), 'job "mana" is in no step')
        self.assert_caught(lambda d: d["steps"][0]["jobs"].append("nope"), 'steps: unknown job "nope"')
        self.assert_caught(lambda d: d["steps"][0]["jobs"].append("find"), 'job in steps "find" appears 2 times')
        self.assert_caught(lambda d: d["steps"][0].update(side=True), "may be a side step")

    def test_cards_match_the_import_list(self):
        self.assert_caught(lambda d: card(d, "Test Island").update(qty=68), "deck file has 68")
        self.assert_caught(lambda d: d["cards"].remove(card(d, "Test Seven")), 'card "Test Seven": deck file has 0')
        found = self.problems(guide=self.dir / "missing.md")
        self.assertTrue(any("guide" in p for p in found), found)

    def test_guide_is_found_by_commander(self):
        (self.dir / "a.md").write_text("# Test Commander \u2014 a theme\n")
        (self.dir / "b.md").write_text("# Other \u2014 mentions Test Commander\n")
        self.assertEqual(check.find_guide("Test Commander", self.dir), [self.dir / "a.md"])
        (self.dir / "c.md").write_text("# Tymna and Esior, Ward \u2014 partners\n")
        self.assertEqual(check.find_guide("Tymna + Esior, Ward", self.dir), [self.dir / "c.md"])
        self.assertEqual(check.find_guide("Nobody", self.dir), [])

    def test_hands(self):
        self.assert_caught(lambda d: d["hands"][0]["cards"].pop(), "has 6 cards")
        self.assert_caught(lambda d: d["hands"][0].update(cards=["Test Rock"] * 7), "7 copies")
        self.assert_caught(lambda d: d["hands"][0]["cards"].__setitem__(0, "Test Commander"), "holds the commander")
        self.assert_caught(lambda d: d["hands"][0]["cards"].__setitem__(0, "Ghost"), 'unknown card "Ghost"')
        self.assert_caught(lambda d: d["hands"][0].update(call="mull"), "call must be")

    def test_third_drill_options(self):
        item = lambda d: d["third"]["items"][0]  # noqa: E731
        self.assert_caught(lambda d: item(d).update(best="Ghost"), 'best "Ghost" is not in options')
        self.assert_caught(lambda d: item(d)["ok"].append("Ghost"), 'ok "Ghost" is not in options')
        self.assert_caught(lambda d: item(d)["wrong"].update(Ghost="x"), 'wrong "Ghost" is not in options')
        self.assert_caught(lambda d: item(d)["wrong"].pop("Test Giant"), 'no reason in wrong for "Test Giant"')
        self.assert_caught(lambda d: item(d)["wrong"].update({"Test Piece B": "x"}), "is listed in wrong")
        self.assert_caught(lambda d: item(d)["options"].append("Test Rock"), "appears 2 times")

    def test_catalog_comparison(self):
        self.assert_caught(lambda d: card(d, "Test Rock").update(cost="{2}"), 'cost is "{2}"')
        self.assert_caught(lambda d: card(d, "Test Rock").update(mv=2), "mv is 2")
        self.assert_caught(lambda d: card(d, "Test Rock").update(type="Creature"), 'type is "Creature"')
        self.assert_caught(lambda d: card(d, "Test Rock").update(text="{T}: Add {C}."), "text is")
        changed = self.problems(lambda d: card(d, "Test Rock").update(text="x"), catalog=False)
        self.assertEqual(changed, [])

    def test_catalog_two_faced_card(self):
        path = self.dir / "catalog.json"
        path.write_text(json.dumps({"meta": {}, "cards": [{
            "name": "Front // Back", "cmc": 1.0, "type_line": "Creature // Creature",
            "card_faces": [{"mana_cost": "{U}", "type_line": "Creature", "oracle_text": "One"},
                           {"mana_cost": "", "type_line": "Creature", "oracle_text": "Two"}]}]}))
        catalog = check.load_catalog(path)
        for name in ("Front", "Front // Back"):
            values = check.catalog_values(catalog[name])
            self.assertIn("{U}", values["cost"])
            self.assertIn("One\n//\nTwo", values["text"])
            self.assertIn("Creature // Creature", values["type"])

    def test_ok_wrong_and_best_do_not_overlap(self):
        item = lambda d: d["third"]["items"][0]  # noqa: E731
        self.assert_caught(lambda d: item(d)["wrong"].update({"Test Finisher": "x"}), "is in both ok and wrong")
        self.assert_caught(lambda d: item(d)["ok"].append("Test Piece B"), "is listed in ok")

    def test_best_already_on_the_table(self):
        item = lambda d: d["third"]["items"][0]  # noqa: E731
        self.assert_caught(lambda d: item(d)["board"].append("Test Piece B"), "already on the board or in hand")
        self.assert_caught(lambda d: item(d)["hand"].append("Test Piece B"), "already on the board or in hand")
        # A card with copies left can still be fetched, and a play from hand has no tutor.
        def spare_copy(d):
            item(d).update(options=["Test Island", "Test Rock"], best="Test Island", ok=[],
                           wrong={"Test Rock": "x"})
        self.assertEqual(self.problems(spare_copy), [])
        def from_hand(d):
            item(d).update(tutor="")
            item(d)["hand"].append("Test Piece B")
        self.assertEqual(self.problems(from_hand), [])

    def test_empty_strings_and_negative_mv(self):
        self.assert_caught(lambda d: d.update(key=""), '"key" is empty')
        self.assert_caught(lambda d: d.update(key="Fix Ture"), "lower-case letters")
        self.assert_caught(lambda d: d["hands"][0].update(why=""), '"why" is empty')
        self.assert_caught(lambda d: d["third"]["items"][0].update(why="  "), '"why" is empty')
        self.assert_caught(lambda d: card(d, "Test Rock").update(role=""), '"role" is empty')
        self.assert_caught(lambda d: d["third"]["items"][0]["wrong"].update({"Test Rock": ""}), "reason is empty")
        self.assert_caught(lambda d: card(d, "Test Rock").update(mv=-1), "mv is negative")

    def test_numbers_the_browser_cannot_read(self):
        text = (HERE / "fixture_deck.json").read_text()
        for field, value in (("mv", "NaN"), ("qty", "NaN"), ("qty", "Infinity"), ("qty", "1e400"),
                             ("mv", "-Infinity")):
            path = self.dir / "deck.json"
            changed = text.replace(f'"{field}": 1,', f'"{field}": {value},', 1)
            self.assertNotEqual(changed, text)
            path.write_text(changed)
            found = check.check(path, GUIDE)
            self.assertTrue(found, f"{field}={value} passed")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(check.main([str(path), "--guide", str(GUIDE)]), 1)

    def test_guide_that_is_not_utf8(self):
        guide = self.dir / "latin.md"
        guide.write_bytes(b"# Test Commander \xe9\n\n## Import list (1)\n```\n1 Caf\xe9\n```\n")
        found = self.problems(guide=guide)
        self.assertEqual(len(found), 1, found)
        self.assertIn("guide", found[0])
        check.find_guide("Test Commander", self.dir)

    def test_new_optional_fields(self):
        def add(d):
            d["checklist"].update(weak_blue=["Test Island"], not_for_one=["Test Rock"])
            d["third"]["items"][1]["situation"] = "Something happened."
        self.assertEqual(self.problems(add), [])
        def drop(d):
            del d["third"]["items"][0]["situation"]
        self.assertEqual(self.problems(drop), [])
        self.assert_caught(lambda d: d["checklist"].update(weak_blue=["Ghost"]), "weak_blue: unknown card")
        self.assert_caught(lambda d: d["checklist"].update(not_for_one="Test Rock"), '"not_for_one" must be')
        self.assert_caught(lambda d: d["third"]["items"][0].update(situation=3), '"situation" must be')

    def test_partner_commanders(self):
        self.assertEqual(self.problems(lambda d: d.update(commander="Test Commander and Test Piece A")), [])
        self.assert_caught(lambda d: d.update(commander="Test Commander and Test Giant"), "holds the commander")
        self.assert_caught(lambda d: d.update(commander="Test Commander and Nobody"), "is not in cards")
        names = ["Alms and Ash", "Bo, the And", "Ash"]
        deck = {"commander": "Bo, the And and Alms and Ash", "cards": [{"name": n} for n in names]}
        self.assertEqual(check.commander_names(deck)[:2], ["Bo, the And", "Alms and Ash"])

    def test_index_matches_the_deck_files(self):
        folder = self.dir / "decks"
        folder.mkdir()
        entry = {"key": "fixture", "name": "Test fixture deck"}
        index = folder / "index.json"
        (folder / "fixture.json").write_text(json.dumps(DECK))

        def found(entries):
            index.write_text(entries if isinstance(entries, str) else json.dumps(entries))
            return check.check_index(folder)

        self.assertEqual(found([entry]), [])
        for entries, fragment in (
                ("nope", "cannot read"), ([], "at least one"), ({}, "at least one"),
                ([{"key": "fixture"}], 'missing "name"'),
                ([entry, entry], "appears 2 times"),
                ([entry, {"key": "gone", "name": "Gone"}], "gone.json: cannot read"),
                ([{"key": "fixture", "name": "Other"}], "name is"),
                ([{"key": "../x", "name": "x"}], "lower-case")):
            self.assertTrue(any(fragment in p for p in found(entries)), (entries, found(entries)))
        (folder / "extra.json").write_text(json.dumps(DECK))
        self.assertIn("extra.json is not listed", found([entry]))
        self.assertTrue(any('key is "fixture"' in p for p in found([entry, {"key": "extra", "name": entry["name"]}])))

    def test_default_run_checks_the_index(self):
        decks = self.dir / "decks"
        decks.mkdir()
        (decks / "fixture.json").write_text(json.dumps(DECK))
        here, check.HERE = check.HERE, self.dir
        try:
            def run():
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    code = check.main(["--guide", str(GUIDE)])
                return code, out.getvalue()
            code, out = run()
            self.assertEqual(code, 1)
            self.assertIn("index.json: cannot read", out)
            (decks / "index.json").write_text(json.dumps([{"key": "fixture", "name": "Test fixture deck"}]))
            self.assertEqual(run(), (0, "fixture.json: ok\nindex.json: ok\n"))
        finally:
            check.HERE = here


if __name__ == "__main__":
    unittest.main()
