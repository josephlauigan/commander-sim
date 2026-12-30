#!/usr/bin/env python3
"""Checks the trainer's deck files. One line per problem; exit 1 if there is any.

    code/trainer/check.py [DECK.json ...] [--guide GUIDE.md] [--oracle CATALOG.json]

With no deck named, every deck file in code/trainer/decks/ is checked, and that the folder's
index.json lists exactly those files. The guide whose "## Import list" the cards must match is
--guide, or the file in decklists/JD/ titled with the deck's commander.
"""
import argparse
import json
import math
import re
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
GUIDES = HERE.parent.parent / "decklists" / "JD"
HAND_SIZE = 7
JOB_OPTIONS = 4
COST = re.compile(r"^(\{[^{}]+\})*( // (\{[^{}]+\})*)?$")
KEY = re.compile(r"^[a-z0-9_]+$")          # a file name, and with "-" for "_" the address hash
INDEX = "index.json"

STR, NUM, BOOL, LIST, DICT = "a string", "a number", "true or false", "a list", "an object"
NAMES = "a list of strings"

DECK = {"key": STR, "name": STR, "commander": STR, "summary": STR, "jobs": LIST, "steps": LIST, "cards": LIST,
        "checklist": DICT, "hands": LIST, "third": DICT}
JOB = {"id": STR, "name": STR, "what": STR, "feeds": DICT}
STEP = {"name": STR, "what": STR, "jobs": NAMES}
STEP_OPTIONAL = {"side": BOOL}
CARD = {"name": STR, "qty": NUM, "cost": STR, "mv": NUM, "type": STR, "text": STR, "job": STR,
        "also": NAMES, "quiz": BOOL, "role": STR, "partners": NAMES, "bad": STR, "without": STR}
CHECKLIST = {"blue": NAMES, "blue_label": STR, "rock": NAMES, "tutor": NAMES, "engine": NAMES,
             "combo": NAMES, "pairs": LIST, "note": STR}
CHECKLIST_OPTIONAL = {"lands": DICT, "no_blue_ok": LIST, "weak_blue": NAMES, "not_for_one": NAMES,
                      "dead_lands": NAMES, "also_lands": NAMES, "check_mana": BOOL, "second": DICT, "starts": LIST}
SECOND = {"label": STR, "names": NAMES}
START = {"all": NAMES}
LANDS = {"min": NUM, "rocks_for_one": NUM, "max": NUM}
PAIR = {"piece": STR, "tutor": STR}
HAND = {"id": STR, "cards": NAMES, "call": STR, "plan": STR, "why": STR, "open": BOOL}
THIRD = {"title": STR, "intro": STR, "items": LIST}
ITEM = {"id": STR, "board": NAMES, "hand": NAMES, "mana": STR, "tutor": STR, "question": STR,
        "options": NAMES, "best": STR, "ok": NAMES, "why": STR, "wrong": DICT, "open": BOOL}
ITEM_OPTIONAL = {"situation": STR}
ENTRY = {"key": STR, "name": STR}

# Strings that may not be empty: an empty one leaves a blank on the screen or breaks a file name.
FILLED = {"deck": ("key", "name", "commander", "summary"), "job": ("id", "name", "what"),
          "step": ("name", "what"),
          "card": ("name", "type", "role", "bad", "without"), "checklist": ("blue_label",),
          "hand": ("id", "plan", "why"), "third": ("title", "intro"), "item": ("id", "question", "why")}


def is_kind(value, kind):
    if kind == STR:
        return isinstance(value, str)
    if kind == NUM:
        return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)
    if kind == BOOL:
        return isinstance(value, bool)
    if kind == LIST:
        return isinstance(value, list)
    if kind == DICT:
        return isinstance(value, dict)
    return isinstance(value, list) and all(isinstance(v, str) for v in value)


def shape(obj, fields, where, problems, optional=None):
    """Reports missing, mistyped and unknown fields. True when every field is usable."""
    if not isinstance(obj, dict):
        problems.append(f"{where}: must be an object")
        return False
    optional = optional or {}
    ok = True
    for name, kind in {**fields, **optional}.items():
        if name not in obj:
            if name in fields:
                problems.append(f"{where}: missing \"{name}\"")
                ok = False
        elif not is_kind(obj[name], kind):
            problems.append(f"{where}: \"{name}\" must be {kind}")
            ok = False
    for name in obj:
        if name not in fields and name not in optional:
            problems.append(f"{where}: unknown field \"{name}\"")
    return ok


def unique(values, what, problems):
    for value, count in Counter(values).items():
        if count > 1:
            problems.append(f"{what} \"{value}\" appears {count} times")


def load_json(path):
    """json.loads, refusing NaN and Infinity, which the browser cannot read."""
    def refuse(name):
        raise ValueError(f"{name} is not JSON")
    return json.loads(Path(path).read_text(encoding="utf-8"), parse_constant=refuse)


def filled(obj, kind, where, problems):
    for name in FILLED[kind]:
        if isinstance(obj.get(name), str) and not obj[name].strip():
            problems.append(f"{where}: \"{name}\" is empty")


def structure(deck, problems):
    """Schema check. Returns False when the deck is too broken for the other checks."""
    if not shape(deck, DECK, "deck", problems):
        return False
    usable = [shape(job, JOB, f"jobs[{i}]", problems) for i, job in enumerate(deck["jobs"])]
    for i, job in enumerate(deck["jobs"]):
        if usable[i] and not all(isinstance(v, str) for v in job["feeds"].values()):
            problems.append(f"jobs[{i}]: every reason in \"feeds\" must be a string")
            usable[i] = False
    usable += [shape(s, STEP, f"steps[{i}]", problems, STEP_OPTIONAL) for i, s in enumerate(deck["steps"])]
    for i, card in enumerate(deck["cards"]):
        label = card.get("name", i) if isinstance(card, dict) else i
        usable.append(shape(card, CARD, f"card \"{label}\"", problems))
    checklist = deck["checklist"]
    usable.append(shape(checklist, CHECKLIST, "checklist", problems, CHECKLIST_OPTIONAL))
    if usable[-1]:
        usable += [shape(p, PAIR, f"checklist.pairs[{i}]", problems) for i, p in enumerate(checklist["pairs"])]
        if "lands" in checklist:
            usable.append(shape(checklist["lands"], LANDS, "checklist.lands", problems))
        if "second" in checklist:
            usable.append(shape(checklist["second"], SECOND, "checklist.second", problems))
        for i, start in enumerate(checklist.get("starts", [])):
            usable.append(shape(start, START, f"checklist.starts[{i}]", problems, {"any": NAMES, "keep": STR}))
        for i, group in enumerate(checklist.get("no_blue_ok", [])):
            if not is_kind(group, NAMES) or not group:
                problems.append(f"checklist.no_blue_ok[{i}]: must be a list of card names, not empty")
                usable.append(False)
    usable += [shape(hand, HAND, f"hands[{i}]", problems) for i, hand in enumerate(deck["hands"])]
    usable.append(shape(deck["third"], THIRD, "third", problems))
    if usable[-1]:
        for i, item in enumerate(deck["third"]["items"]):
            usable.append(shape(item, ITEM, f"third.items[{i}]", problems, ITEM_OPTIONAL))
            if usable[-1] and not all(isinstance(v, str) for v in item["wrong"].values()):
                problems.append(f"third.items[{i}]: every reason in \"wrong\" must be a string")
    # Unknown fields are reported but do not stop the remaining checks.
    return all(usable)


def contents(deck, problems):
    filled(deck, "deck", "deck", problems)
    filled(deck["checklist"], "checklist", "checklist", problems)
    filled(deck["third"], "third", "third", problems)
    for job in deck["jobs"]:
        filled(job, "job", f"job \"{job['id']}\"", problems)
    for card in deck["cards"]:
        filled(card, "card", f"card \"{card['name']}\"", problems)
    for hand in deck["hands"]:
        filled(hand, "hand", f"hand \"{hand['id']}\"", problems)
    for item in deck["third"]["items"]:
        where = f"third item \"{item['id']}\""
        filled(item, "item", where, problems)
        if any(not v.strip() for v in [*item["options"], *item["wrong"].values()]):
            problems.append(f"{where}: an option or reason is empty")
    if not KEY.match(deck["key"]):
        problems.append(f"deck key \"{deck['key']}\" must be lower-case letters, digits and _")

    unique([j["id"] for j in deck["jobs"]], "job id", problems)
    unique([c["name"] for c in deck["cards"]], "card name", problems)
    unique([h["id"] for h in deck["hands"]], "hand id", problems)
    unique([t["id"] for t in deck["third"]["items"]], "third item id", problems)

    jobs = {j["id"] for j in deck["jobs"]}
    cards = {c["name"]: c for c in deck["cards"]}

    def known(name, where):
        if name not in cards:
            problems.append(f"{where}: unknown card \"{name}\"")

    for job in deck["jobs"]:
        for target, reason in job["feeds"].items():
            if target not in jobs:
                problems.append(f"job \"{job['id']}\": feeds unknown job \"{target}\"")
            if target == job["id"]:
                problems.append(f"job \"{job['id']}\": feeds itself")
            if not reason.strip():
                problems.append(f"job \"{job['id']}\": no reason why it feeds \"{target}\"")

    # The engine map: every job is in exactly one step, and only the last step may be a side one.
    placed = [job for step in deck["steps"] for job in step["jobs"]]
    unique(placed, "job in steps", problems)
    for i, step in enumerate(deck["steps"]):
        where = f"step \"{step['name']}\""
        filled(step, "step", where, problems)
        if not step["jobs"]:
            problems.append(f"{where}: has no jobs")
        if step.get("side") and (i == 0 or i != len(deck["steps"]) - 1):
            problems.append(f"{where}: only the last of several steps may be a side step")
    for job in sorted(set(placed) - jobs):
        problems.append(f"steps: unknown job \"{job}\"")
    for job in sorted(jobs - set(placed)):
        problems.append(f"steps: job \"{job}\" is in no step")

    for card in deck["cards"]:
        where = f"card \"{card['name']}\""
        for job in [card["job"], *card["also"]]:
            if job not in jobs:
                problems.append(f"{where}: unknown job \"{job}\"")
        if card["job"] in card["also"]:
            problems.append(f"{where}: \"also\" repeats its main job")
        if card["quiz"] and len(jobs - {card["job"], *card["also"]}) < JOB_OPTIONS - 1:
            problems.append(f"{where}: fewer than {JOB_OPTIONS} jobs are left to offer")
        for partner in card["partners"]:
            known(partner, f"{where} partners")
        if card["qty"] < 1 or card["qty"] != int(card["qty"]):
            problems.append(f"{where}: qty must be a whole number of at least 1")
        if card["mv"] < 0:
            problems.append(f"{where}: mv is negative")
        if not COST.match(card["cost"]):
            problems.append(f"{where}: cost \"{card['cost']}\" is not written as {{2}}{{U}}")

    commanders = commander_names(deck)
    rest = deck["commander"]
    for name in sorted(commanders, key=len, reverse=True):
        rest = rest.replace(name, "", 1)
    if not commanders or re.sub(r"\s|\band\b|[+&]", "", rest):
        problems.append(f"commander \"{deck['commander']}\" is not in cards")

    checklist = deck["checklist"]
    for key in ("blue", "rock", "tutor", "engine", "combo", "weak_blue", "not_for_one", "dead_lands",
                "also_lands"):
        for name in checklist.get(key, []):
            known(name, f"checklist.{key}")
    for pair in checklist["pairs"]:
        known(pair["piece"], "checklist.pairs")
        known(pair["tutor"], "checklist.pairs")
    for group in checklist.get("no_blue_ok", []):
        for name in group:
            known(name, "checklist.no_blue_ok")
    for name in checklist.get("second", {}).get("names", []):
        known(name, "checklist.second")
    for start in checklist.get("starts", []):
        if not start["all"]:
            problems.append("checklist.starts: \"all\" must not be empty")
        if not start.get("keep", "x").strip():
            problems.append("checklist.starts: \"keep\" must say why")
        for name in start["all"] + start.get("any", []):
            known(name, "checklist.starts")
    limits = checklist.get("lands")
    if limits and not 0 <= limits["min"] <= limits["max"] <= HAND_SIZE:
        problems.append(f"checklist.lands: needs 0 <= min <= max <= {HAND_SIZE}")

    for hand in deck["hands"]:
        where = f"hand \"{hand['id']}\""
        if len(hand["cards"]) != HAND_SIZE:
            problems.append(f"{where}: has {len(hand['cards'])} cards, not {HAND_SIZE}")
        if hand["call"] not in ("keep", "ship"):
            problems.append(f"{where}: call must be \"keep\" or \"ship\"")
        legal(hand["cards"], where, cards, problems)
        for name in set(hand["cards"]) & set(commanders):
            problems.append(f"{where}: holds the commander \"{name}\"")

    for item in deck["third"]["items"]:
        where = f"third item \"{item['id']}\""
        legal(item["board"] + item["hand"], where, cards, problems)
        if item["tutor"]:
            known(item["tutor"], f"{where} tutor")
        options = item["options"]
        unique(options, f"{where}: option", problems)
        if len(options) < 2:
            problems.append(f"{where}: needs at least two options")
        if item["best"] not in options:
            problems.append(f"{where}: best \"{item['best']}\" is not in options")
        for name in item["ok"]:
            if name not in options:
                problems.append(f"{where}: ok \"{name}\" is not in options")
        for name in item["wrong"]:
            if name not in options:
                problems.append(f"{where}: wrong \"{name}\" is not in options")
        if item["best"] in item["wrong"]:
            problems.append(f"{where}: best \"{item['best']}\" is listed in wrong")
        if item["best"] in item["ok"]:
            problems.append(f"{where}: best \"{item['best']}\" is listed in ok")
        for name in item["ok"]:
            if name in item["wrong"]:
                problems.append(f"{where}: \"{name}\" is in both ok and wrong")
        # A tutor cannot be asked for a card that is already on the table with no copy left.
        best = cards.get(item["best"])
        if item["tutor"] and best and (item["board"] + item["hand"]).count(item["best"]) >= best["qty"]:
            problems.append(f"{where}: best \"{item['best']}\" is already on the board or in hand")
        for name in options:
            if name != item["best"] and name not in item["ok"] and name not in item["wrong"]:
                problems.append(f"{where}: no reason in wrong for \"{name}\"")


def legal(names, where, cards, problems):
    for name, count in Counter(names).items():
        if name not in cards:
            problems.append(f"{where}: unknown card \"{name}\"")
        elif count > cards[name]["qty"]:
            problems.append(f"{where}: {count} copies of \"{name}\", the deck has {int(cards[name]['qty'])}")


def commander_names(deck):
    """One commander, or partners joined by " and ", " + " or " & " (as core.js reads it)."""
    names = [c["name"] for c in deck["cards"]]
    whole = deck["commander"]
    if whole in names:
        return [whole]
    seps = (" and ", " + ", " & ")

    def found(n):
        return any(whole.startswith(n + a) or whole.endswith(a + n) or any(a + n + b in whole for b in seps)
                   for a in seps)
    return sorted((n for n in names if found(n)), key=whole.index)


def normal(text):
    text = text.replace(" + ", " and ").replace(" & ", " and ")
    return " ".join(re.sub(r"[^\w\s]", " ", text).casefold().split())


def find_guide(commander, folder=GUIDES):
    """The guides whose title, up to the dash, is the commander."""
    found = []
    for path in sorted(folder.glob("*.md")):
        # A guide with bad bytes is still found by its title; reading its list then reports it.
        title = path.read_text(encoding="utf-8", errors="replace").split("\n", 1)[0].lstrip("# ")
        if normal(title.split("\u2014")[0]) == normal(commander):
            found.append(path)
    return found


def import_list(path):
    """Counter of the "## Import list" block, or None when the guide has none."""
    lines = path.read_text(encoding="utf-8").splitlines()
    start = next((i for i, line in enumerate(lines) if line.startswith("## Import list")), None)
    if start is None:
        return None
    wanted = Counter()
    fenced = False
    for line in lines[start + 1:]:
        line = line.strip()
        if line.startswith("```"):
            if fenced:
                break
            fenced = True
        elif fenced:
            match = re.match(r"(\d+)x? (.+)$", line)
            if match:
                wanted[match.group(2).strip()] += int(match.group(1))
        elif line.startswith("## "):
            break
    return wanted or None


def against_guide(deck, guide, problems):
    if guide is None:
        found = find_guide(deck["commander"])
        if len(found) != 1:
            problems.append(f"{len(found)} guides in {GUIDES} are titled with \"{deck['commander']}\"; use --guide")
            return
        guide = found[0]
    try:
        wanted = import_list(guide)
    except (OSError, UnicodeError) as error:
        problems.append(f"guide {guide}: {error}")
        return
    if wanted is None:
        problems.append(f"guide {guide}: no import list")
        return
    have = Counter()
    for card in deck["cards"]:
        have[card["name"]] += int(card["qty"])
    for name in sorted(set(wanted) | set(have)):
        if wanted[name] != have[name]:
            problems.append(f"card \"{name}\": deck file has {have[name]}, {guide.name} lists {wanted[name]}")


def load_catalog(path):
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    cards = data["cards"]
    cards = list(cards.values()) if isinstance(cards, dict) else cards
    by_name = {}
    for card in cards:
        if " // " in card["name"]:
            by_name.setdefault(card["name"].split(" // ")[0], card)
    by_name.update({card["name"]: card for card in cards})
    return by_name


def catalog_values(card):
    """Accepted values of cost, mv, type and text for one catalog card."""
    faces = card.get("card_faces") or []
    front = faces[0] if faces else {}
    cost = {v for v in (card.get("mana_cost"), front.get("mana_cost")) if v is not None}
    kind = {v for v in (card.get("type_line"), front.get("type_line")) if v is not None}
    text = {v for v in (card.get("oracle_text"), front.get("oracle_text")) if v is not None}
    if faces:
        all_faces = [f.get("oracle_text", "") for f in faces]
        text |= {"\n//\n".join(all_faces), "\n".join(all_faces)}
    return {"cost": cost or {""}, "mv": {card.get("cmc", 0)}, "type": kind or {""}, "text": text or {""}}


def against_catalog(deck, catalog, problems):
    for card in deck["cards"]:
        entry = catalog.get(card["name"])
        if entry is None:
            problems.append(f"card \"{card['name']}\": not in the catalog")
            continue
        for field, accepted in catalog_values(entry).items():
            if card[field] not in accepted:
                shown = " or ".join(json.dumps(v, ensure_ascii=False) for v in sorted(accepted))
                problems.append(f"card \"{card['name']}\": {field} is {json.dumps(card[field], ensure_ascii=False)},"
                                f" catalog has {shown}")


def check(path, guide=None, catalog=None):
    """Problems of one deck file, as a list of lines without the file name."""
    try:
        deck = load_json(path)
    except (OSError, ValueError) as error:
        return [f"cannot read: {error}"]
    problems = []
    if not structure(deck, problems):
        return problems
    contents(deck, problems)
    against_guide(deck, guide, problems)
    if catalog is not None:
        against_catalog(deck, catalog, problems)
    return problems


def check_index(folder):
    """Problems of the deck picker's list: it must name exactly the deck files beside it."""
    try:
        entries = load_json(folder / INDEX)
    except (OSError, ValueError) as error:
        return [f"cannot read: {error}"]
    if not isinstance(entries, list) or not entries:
        return ["must be a list with at least one deck"]
    problems = []
    usable = [shape(e, ENTRY, f"entry {i}", problems) for i, e in enumerate(entries)]
    entries = [e for e, ok in zip(entries, usable) if ok]
    unique([e["key"] for e in entries], "deck key", problems)
    for entry in entries:
        key, name = entry["key"], entry["name"]
        if not KEY.match(key) or not name.strip():
            problems.append(f"entry \"{key}\": needs a key of lower-case letters, digits and _, and a name")
            continue
        try:
            deck = load_json(folder / f"{key}.json")
            found = (deck["key"], deck["name"])
        except (OSError, ValueError, KeyError, TypeError) as error:
            problems.append(f"{key}.json: cannot read: {error}")
            continue
        for field, wanted, got in (("key", key, found[0]), ("name", name, found[1])):
            if wanted != got:
                problems.append(f"{key}.json: {field} is \"{got}\", the index says \"{wanted}\"")
    listed = {e["key"] for e in entries}
    for path in sorted(folder.glob("*.json")):
        if path.name != INDEX and path.stem not in listed:
            problems.append(f"{path.name} is not listed")
    return problems


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("decks", nargs="*", type=Path, help="deck files (default: decks/*.json)")
    parser.add_argument("--guide", type=Path, help="guide with the import list")
    parser.add_argument("--oracle", type=Path, help="card catalog to compare cost, mv, type and text with")
    args = parser.parse_args(argv)

    paths = args.decks
    if not paths:
        folder = HERE / "decks"
        paths = sorted(p for p in folder.glob("*.json") if p.name != INDEX)
        if not paths:
            print(f"no deck files in {folder}")
            return 1
        paths.append(folder / INDEX)
    catalog = None
    if args.oracle:
        try:
            catalog = load_catalog(args.oracle)
        except (OSError, ValueError, KeyError, TypeError) as error:
            print(f"cannot read catalog {args.oracle}: {error}")
            return 1
    failed = False
    for path in paths:
        problems = check_index(path.parent) if path.name == INDEX else check(path, args.guide, catalog)
        for problem in problems:
            print(f"{path.name}: {' '.join(problem.splitlines())}")
        if problems:
            failed = True
        else:
            print(f"{path.name}: ok")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
