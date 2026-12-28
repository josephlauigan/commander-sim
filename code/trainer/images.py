#!/usr/bin/env python3
"""Fetches the card pictures the trainer shows, in the printings the decks use.

    code/trainer/images.py [DECK_KEY ...] [--printings DIR] [--out DIR]

For each deck in decks/index.json (or the named ones) it reads the printings from
code/data/printings/<key>.txt ("1 Sol Ring (msc) 211"), finds them on Scryfall and writes
images/<key>.json, { card name: [pictures as data: addresses, front first] }: one file per deck,
because the page's host limits how many files a page may have. The pictures themselves are kept
in images/cards/ and not fetched twice. A card with no printing listed is looked up by name.
The folder is not in git, and the page works without it. Exit 1 if any card has no picture.
"""
import argparse
import base64
import io
import json
import re
import sys
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
PRINTINGS = HERE.parent / "data" / "printings"
API = "https://api.scryfall.com/cards/collection"
HEADERS = {"User-Agent": "card-picture-fetch/1.0", "Accept": "application/json;q=0.9,*/*;q=0.8"}
BATCH = 75                  # the most cards one lookup may name
PAUSE = 0.12                # seconds before each picture
LOOKUP_PAUSE = 1.0          # and before each lookup, which Scryfall limits more strictly
TOO_MANY_PAUSE = 60         # after "429 Too Many Requests"
KEPT_QUALITY = 82
PAGE_QUALITY = 50           # about 5 MB for a deck
LINE = re.compile(r"^\d+ (.+) \((\w+)\) (\S+)$")


def front(name):
    return name.split(" // ")[0].strip()


def read_printings(text):
    """{front name: (set, collector number)}; the first printing listed stands for the card."""
    found = {}
    for line in text.splitlines():
        m = LINE.match(line.strip())
        if m:
            found.setdefault(front(m[1]), (m[2].lower(), m[3]))
    return found


def request(url, body=None):
    headers = dict(HEADERS)
    if body is not None:
        headers["Content-Type"] = "application/json"
        body = json.dumps(body).encode()
    wait = PAUSE if body is None else LOOKUP_PAUSE
    for attempt in range(3):
        time.sleep(wait)
        try:
            with urllib.request.urlopen(urllib.request.Request(url, body, headers), timeout=30) as r:
                return r.read()
        except (urllib.error.URLError, TimeoutError) as e:
            if attempt == 2:
                raise
            wait = TOO_MANY_PAUSE if getattr(e, "code", None) == 429 else 2


def lookup(identifiers):
    cards = []
    for i in range(0, len(identifiers), BATCH):
        cards += json.loads(request(API, {"identifiers": identifiers[i:i + BATCH]}))["data"]
    return cards


def urls(card):
    """The picture of each face; a card with both halves on one side has one picture."""
    if "image_uris" in card:
        return [card["image_uris"]["normal"]]
    return [f["image_uris"]["normal"] for f in card.get("card_faces", []) if "image_uris" in f]


def file_name(card, side):
    """"msc-211.webp", and "neo-141-1.webp" for a back; Scryfall's few signs become letters."""
    number = card["collector_number"].replace("\u2605", "star").replace("\u2020", "dagger")
    return re.sub(r"[^\w-]", "_", f"{card['set']}-{number}") + (f"-{side}" if side else "") + ".webp"


def to_webp(data, quality=KEPT_QUALITY):
    from PIL import Image
    out = io.BytesIO()
    Image.open(io.BytesIO(data)).convert("RGB").save(out, "WEBP", quality=quality, method=6)
    return out.getvalue()


def address(path):
    return "data:image/webp;base64," + base64.b64encode(to_webp(path.read_bytes(), PAGE_QUALITY)).decode()


def find(names, printings, look=lookup):
    """{card name: Scryfall card}, by printing where one is listed, else by name."""
    printed = {n: printings[front(n)] for n in names if front(n) in printings}
    ids = [{"set": s, "collector_number": c} for s, c in sorted(set(printed.values()))]
    ids += [{"name": front(n)} for n in names if n not in printed]
    cards = look(ids) if ids else []
    by_print = {(c["set"], c["collector_number"]): c for c in cards}
    by_name = {front(c["name"]): c for c in cards}
    found = {}
    for n in names:
        card = by_print.get(printed[n]) if n in printed else by_name.get(front(n))
        # A wrong number in the list must not put another card's picture on this one.
        if card and front(card["name"]) == front(n):
            found[n] = card
    return found


def fetch_deck(key, printings, out, look=lookup, get=request, convert=to_webp, embed=address):
    """Writes the deck's picture file; returns the names left without one."""
    deck = json.loads((HERE / "decks" / f"{key}.json").read_text(encoding="utf-8"))
    names = [c["name"] for c in deck["cards"]]
    found = find(names, printings, look)
    kept = out / "cards"
    kept.mkdir(parents=True, exist_ok=True)
    pictures = {}
    for name in names:
        if name not in found:
            continue
        files = []
        for i, url in enumerate(urls(found[name])):
            file = file_name(found[name], i)
            if not (kept / file).is_file():
                (kept / file).write_bytes(convert(get(url)))
            files.append(file)
        if files:
            pictures[name] = files
    used = sorted({f for files in pictures.values() for f in files})
    with ThreadPoolExecutor(8) as pool:
        embedded = dict(zip(used, pool.map(lambda f: embed(kept / f), used)))
    text = json.dumps({n: [embedded[f] for f in files] for n, files in pictures.items()},
                      indent=0, ensure_ascii=False) + "\n"
    (out / f"{key}.json").write_text(text, encoding="utf-8")
    return [n for n in names if n not in pictures]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("decks", nargs="*")
    parser.add_argument("--printings", type=Path, default=PRINTINGS)
    parser.add_argument("--out", type=Path, default=HERE / "images")
    args = parser.parse_args(argv)
    keys = args.decks or [d["key"] for d in json.loads((HERE / "decks" / "index.json").read_text(encoding="utf-8"))]
    failed = False
    for key in keys:
        listed = args.printings / f"{key}.txt"
        missing = fetch_deck(key, read_printings(listed.read_text(encoding="utf-8")) if listed.is_file() else {},
                             args.out)
        failed = failed or bool(missing)
        print(f"{key}: " + ("ok" if not missing else "no picture for " + ", ".join(missing)), flush=True)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
