#!/usr/bin/env python3
"""Rewrites the fixture deck, its guide and its catalog. Every card here is made up."""
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent

JOBS = [
    ("mana", "Test mana", "Fixture job: makes mana. Test Rock is one.", {"find": "Test Rock pays for Test Tutor.", "beat": "Fixture reason: mana casts Test Giant."}),
    ("find", "Test finding", "Fixture job: finds pieces.",
     {"combo": "Fixture reason: Test Tutor finds a test piece."}),
    ("combo", "Test combo", "Fixture job: the two test pieces.",
     {"finish": "Fixture reason: the pieces make {X}."}),
    ("finish", "Test finishers", "Fixture job: spends {X} mana.", {}),
    ("protect", "Test protection", "Fixture job: protects the turn.",
     {"combo": "Fixture reason: a counter protects it.", "finish": "Fixture reason: a counter protects this too."}),
    ("cards", "Test cards and sinks", "Fixture job: uses spare mana.",
     {"find": "Fixture reason: more cards."}),
    ("beat", "Test beatdown", "Fixture job: attacks.", {}),
]

STEPS = [
    {"name": "Test the start", "what": "Fixture step: make mana.", "jobs": ["mana"]},
    {"name": "Test the search", "what": "Fixture step: find the pieces.", "jobs": ["find", "cards"]},
    {"name": "Test the win", "what": "Fixture step: finish.", "jobs": ["combo", "finish", "beat"]},
    {"name": "Test the side", "what": "Fixture step: at any time.", "jobs": ["protect"], "side": True},
]

# name, qty, cost, mv, type, text, job, also, quiz
CARDS = [
    ("Test Commander", 1, "{5}{U}{U}", 7, "Legendary Creature \u2014 Fixture",
     "Whenever you test, copy that test.", "cards", [], True),
    ("Test Island", 69, "", 0, "Basic Land \u2014 Island", "({T}: Add {U}.)", "mana", [], False),
    ("Test Wastes", 20, "", 0, "Land", "{T}: Add {C}.", "mana", [], False),
    ("Test Rock", 1, "{1}", 1, "Artifact", "{T}: Add {C}{C}.", "mana", [], True),
    ("Test Tutor", 1, "{2}{U}", 3, "Sorcery",
     "Search your library for a test card, put it into your hand, then shuffle.", "find", [], True),
    ("Test Engine", 1, "{3}", 3, "Artifact", "{2}, {T}: Draw a card.\n{T}: Add {C}.",
     "cards", ["mana"], True),
    ("Test Piece A", 1, "{3}", 3, "Artifact", "{3}: Untap Test Piece A. (Only in tests.)", "combo", [], True),
    ("Test Piece B", 1, "{5}", 5, "Artifact", "Whenever you untap, copy it.", "combo", ["cards"], True),
    ("Test Finisher", 1, "{X}{X}", 0, "Artifact Creature \u2014 Construct",
     "{4}: Put a counter on this creature.\nRemove a counter: It deals 1 damage to any target.",
     "finish", ["combo", "beat"], True),
    ("Test Counter", 1, "{U}{U}", 2, "Instant", "Counter target test.", "protect", [], True),
    ("Test Giant", 1, "{12}", 12, "Artifact Creature \u2014 Golem", "Trample, infect, indestructible",
     "beat", [], True),
    ("Test Very Long Card Name, the Extraordinarily Verbose Fixture", 1, "{4}{U}{U}", 6,
     "Legendary Artifact Creature \u2014 Phyrexian Construct Fixture",
     "Flying, vigilance, and a deliberately long line of rules text that has to wrap on a narrow phone screen.",
     "beat", ["cards"], True),
    ("Test Seven", 1, "{7}", 7, "Planeswalker", "+1: Test.\n\u22123: Test again.", "beat", [], True),
]

HANDS = [
    {"id": "h1", "cards": ["Test Island", "Test Island", "Test Wastes", "Test Rock", "Test Tutor",
                           "Test Giant", "Test Counter"],
     "call": "keep", "plan": "Fixture plan: Test Rock then Test Tutor.", "why": "Fixture reason.",
     "open": False},
    {"id": "h2", "cards": ["Test Wastes"] * 6 + ["Test Seven"], "call": "ship",
     "plan": "Fixture plan.", "why": "Fixture reason: no {U}.", "open": False},
    {"id": "h3", "cards": ["Test Island"] * 4 + ["Test Piece B", "Test Giant", "Test Engine"],
     "call": "keep", "plan": "Fixture plan.", "why": "Fixture reason.", "open": True},
]

THIRD = {
    "title": "Find the test line",
    "intro": "Fixture intro: pick what to fetch.",
    "items": [
        {"id": "t1", "board": ["Test Commander", "Test Island", "Test Island", "Test Piece A"],
         "hand": ["Test Tutor"], "mana": "{U} and {3} open", "tutor": "Test Tutor",
         "question": "What do you fetch with Test Tutor?",
         "situation": "Fixture situation: it is your turn and Test Counter is in the graveyard.",
         "options": ["Test Piece B", "Test Rock", "Test Giant", "Test Finisher"],
         "best": "Test Piece B", "ok": ["Test Finisher"], "why": "Fixture: it completes the line.",
         "wrong": {"Test Rock": "Fixture: mana is not the problem.", "Test Giant": "Fixture: too slow."},
         "open": False},
        {"id": "t2", "board": [], "hand": ["Test Counter", "Test Engine"], "mana": "{C}{C}", "tutor": "",
         "question": "What is the play?",
         "options": ["Cast the engine", "Hold up {U}{U}", "Pass the turn"],
         "best": "Cast the engine", "ok": [], "why": "Fixture: use the mana.",
         "wrong": {"Hold up {U}{U}": "Fixture: only colorless mana.", "Pass the turn": "Fixture: wasteful."},
         "open": True},
    ],
}


def deck():
    cards = [
        {"name": n, "qty": q, "cost": c, "mv": mv, "type": t, "text": text, "job": job, "also": also,
         "quiz": quiz, "role": "Fixture role of this test card.",
         "partners": ["Test Rock"] if n != "Test Rock" else ["Test Tutor"],
         "bad": "Fixture: when it is bad.", "without": "Fixture: what is lost."}
        for n, q, c, mv, t, text, job, also, quiz in CARDS
    ]
    return {
        "key": "fixture", "name": "Test fixture deck", "commander": "Test Commander",
        "summary": "A made-up deck for tests. Test Rock makes mana and Test Tutor finds things.",
        "jobs": [{"id": i, "name": n, "what": w, "feeds": f} for i, n, w, f in JOBS],
        "steps": STEPS,
        "cards": cards,
        "checklist": {
            "blue": ["Test Island"], "blue_label": "Blue source", "rock": ["Test Rock"],
            "tutor": ["Test Tutor"], "engine": ["Test Engine"],
            "combo": ["Test Piece A", "Test Piece B", "Test Finisher"],
            "pairs": [{"piece": "Test Piece A", "tutor": "Test Tutor"}],
            "lands": {"min": 2, "rocks_for_one": 2, "max": 5},
            "no_blue_ok": [["Test Wastes", "Test Seven"]],
            "note": "Fixture note under the checklist.",
        },
        "hands": HANDS,
        "third": THIRD,
    }


def main():
    d = deck()
    (HERE / "fixture_deck.json").write_text(json.dumps(d, indent=1) + "\n")
    lines = "".join(f"{c['qty']} {c['name']}\n" for c in d["cards"])
    (HERE / "fixture_guide.md").write_text(
        "# Test Commander \u2014 fixture guide (made-up cards, for tests only)\n\n"
        "## Import list (100)\n\n```\n" + lines + "```\n")
    catalog = [{"name": c["name"], "mana_cost": c["cost"], "cmc": float(c["mv"]), "type_line": c["type"],
                "oracle_text": c["text"]} for c in d["cards"]]
    (HERE / "fixture_oracle.json").write_text(
        json.dumps({"meta": {"fixture": True}, "cards": catalog}, indent=1) + "\n")


if __name__ == "__main__":
    main()
