#!/usr/bin/env python3
"""images.py picks the listed printing and never shows another card's picture. No network.

    python3 -m unittest discover -s code/trainer/tests
"""
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import images  # noqa: E402


def scryfall(name, set_code, number, faces=None):
    card = {"id": f"{set_code}-{number}", "name": name, "set": set_code, "collector_number": number}
    if faces:
        card["card_faces"] = [{"image_uris": {"normal": f"u/{card['id']}/{f}"}} for f in faces]
    else:
        card["image_uris"] = {"normal": f"u/{card['id']}"}
    return card


class ImagesTest(unittest.TestCase):
    def test_reads_printings(self):
        text = "1 Sol Ring (MSC) 211\n2 Fable // Reflection (neo) 141\n\n1 Arcane Denial (all) 22a\nnot a line\n"
        self.assertEqual(images.read_printings(text), {
            "Sol Ring": ("msc", "211"), "Fable": ("neo", "141"), "Arcane Denial": ("all", "22a")})

    def test_finds_by_printing_then_name(self):
        asked = []

        def look(ids):
            asked.extend(ids)
            return [scryfall("Sol Ring", "msc", "211"), scryfall("Ray", "ice", "1"), scryfall("Other", "neo", "5")]

        found = images.find(["Sol Ring", "Ray", "Wrong Number", "Absent"],
                            {"Sol Ring": ("msc", "211"), "Wrong Number": ("neo", "5")}, look)
        self.assertEqual({n: c["id"] for n, c in found.items()}, {"Sol Ring": "msc-211", "Ray": "ice-1"})
        self.assertIn({"set": "msc", "collector_number": "211"}, asked)
        self.assertIn({"name": "Ray"}, asked)
        self.assertNotIn({"name": "Sol Ring"}, asked)

    def test_file_names(self):
        self.assertEqual(images.file_name(scryfall("A", "msc", "211"), 0), "msc-211.webp")
        self.assertEqual(images.file_name(scryfall("A", "pmei", "7\u2605"), 1), "pmei-7star-1.webp")

    def test_writes_both_faces_once_and_names_the_missing(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "decks").mkdir()
            (root / "decks" / "d.json").write_text(json.dumps(
                {"cards": [{"name": "Day // Night"}, {"name": "Absent"}]}))
            out = root / "images"
            got = []

            def get(url):
                got.append(url)
                return url.encode()

            def look(_):
                return [scryfall("Day // Night", "neo", "1", ["a", "b"])]

            with mock.patch.object(images, "HERE", root):
                for _ in range(2):
                    missing = images.fetch_deck("d", {"Day": ("neo", "1")}, out, look, get, lambda b: b,
                                                lambda path: "data:" + path.name)
                    self.assertEqual(missing, ["Absent"])
            self.assertEqual(got, ["u/neo-1/a", "u/neo-1/b"], "nothing is fetched twice")
            self.assertEqual(json.loads((out / "d.json").read_text()),
                             {"Day // Night": ["data:neo-1.webp", "data:neo-1-1.webp"]})


if __name__ == "__main__":
    unittest.main()
