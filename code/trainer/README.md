# Piloting trainer

Short repeated drills for piloting one deck: name a card's job, keep or ship an opening hand, a third drill taken
from the deck's own strategy, and an engine map: the deck's plan in steps, and why each job helps another. A static page: no build step, no
libraries.

## Run it

    python3 -m http.server -d code/trainer 8000

then open <http://localhost:8000>. Opening `index.html` as a file does not work, because the page fetches its deck.
Progress is kept in the browser (`localStorage`, one key per deck). The start page lets you switch decks when the
index lists more than one, and remembers the last one. `#molecule-man` (the key, with `-` for `_`) opens a deck.

## Files

| File | What it holds |
| --- | --- |
| `index.html`, `trainer.css`, `trainer.js` | the screens |
| `core.js` | dealing, the rule of thumb, scheduling, sessions; no DOM |
| `decks/index.json` | the decks in picker order: `[{ "key", "name" }]` |
| `decks/<key>.json` | everything about one deck; the page has no card knowledge of its own |
| `check.py` | checks the deck files and the index |
| `images.py` | fetches the card pictures into `images/` (not in git) |

The page loads the index and then only the chosen deck's file. To add a deck, write `decks/<key>.json` and add its
key and name to the index; `check.py` fails when the two do not match.

## Card pictures

    code/trainer/images.py                 # every deck in the index; needs Pillow and the network

The page shows each deck's own printings, read from `code/data/printings/<key>.txt`; a card not listed there is found
by name. `images/<key>.json` holds one deck's pictures (about 5 MB), by card name, front first: one file per deck,
because the page's host allows at most 512 files. `images/cards/` keeps the pictures so that a later run fetches only
new ones; the page does not use it. Without the folder, for a card without a picture, or when the pictures take more
than a few seconds, the page draws cards as text.

## Deck file

    { "key", "name", "commander", "summary",
      "jobs":  [{ "id", "name", "what", "feeds": { job id: reason } }],
      "steps": [{ "name", "what", "jobs": [job ids], "side" }],          "side" optional
      "cards": [{ "name", "qty", "cost", "mv", "type", "text", "job", "also": [job ids], "quiz",
                  "role", "partners": [names], "bad", "without" }],
      "checklist": { "blue": [names], "blue_label", "rock", "tutor", "engine", "combo",
                     "pairs": [{ "piece", "tutor" }], "note",
                     "lands": { "min", "rocks_for_one", "max" },     optional
                     "no_blue_ok": [[names]],                        optional
                     "weak_blue": [names], "not_for_one": [names],   optional
                     "dead_lands": [names], "also_lands": [names],   optional
                     "check_mana": true,                             optional
                     "second": { "label", "names" },                 optional
                     "starts": [{ "all": [names], "any": [names], "keep" }] }, optional
      "hands": [{ "id", "cards": [7 names], "call": "keep"|"ship", "plan", "why", "open" }],
      "third": { "title", "intro", "items": [{ "id", "board", "hand", "mana", "tutor", "question",
                 "options", "best", "ok", "why", "wrong": { option: reason }, "open",
                 "situation" }] } }                                  "situation" optional

`cost` is written `{2}{U}` (empty for a land); `text` has a newline between abilities. `steps` is the engine map from top to bottom:
every job is in one step, and a last step with `"side": true` holds the jobs for any time. A reason in `feeds` is one
sentence shown on both jobs, so it must read well from either side. `"quiz": false` keeps a card
out of the job drill. `"open": true` marks a hand or question the guide does not settle. `situation` is text shown
above the board. Partner commanders are written `"A and B"`. `key` is lower-case letters, digits and `_`, and is the
file name.

    code/trainer/check.py                                   # every file in decks/, and the index
    code/trainer/check.py --oracle code/data/knowledge/oracle.json

The card names and counts must match the "## Import list" of the guide in `decklists/JD/` titled with the
commander (or `--guide PATH`). `--oracle` also compares cost, mana value, type and text with the catalog.

## Rules of the drills

- **Session**: 10 questions, due ones first, then new ones, then (to make up ten) those due soonest; the drills take
  turns. A miss returns three questions later, as an extra.
- **Boxes**: a miss goes to box 0 and is due at once. A right answer on a due or new item moves it up a box, due in
  1, 3, 7 or 16 days. A right answer before the due day changes nothing, so extra practice does not skip the spacing.
- **Open items**: a different answer is not a miss and does not come back in the same session.
- **Cards before the answer**: a card opened while a question is unanswered shows its face only, not its job notes,
  and the engine map link is hidden.
- **Saving**: the drill session and the random hand are kept side by side. Item records are merged one by one, so
  two open tabs do not undo each other; the unfinished session itself is from whichever tab saved last. Damaged
  records and sessions are dropped.
- **Random sevens**: dealt from the 99, never scheduled. The page applies the rule of thumb, in this order.
  Ship: no lands, more than `max`, fewer than `min` with fewer than `rocks_for_one` rocks (`not_for_one` rocks do
  not count), no blue source (unless a whole `no_blue_ok` group is in hand), or every nonland card costs 7 or more.
  Keep: a blue source, a rock, and a tutor or engine, on three different cards; or a blue source with a combo piece
  and its tutor. Never keep when every blue source in hand is `weak_blue`. Anything else is not settled and is not
  marked. Without `lands`, only an all-land hand ships on land count.
  `dead_lands` make no mana by themselves and are not counted; `also_lands` are spells with a land on the back and
  are. With `check_mana` a rock counts only when the hand can cast it from its own lands. A keep with no `second`
  source in hand, or whose only main source is a rock it cannot cast, is not settled. A hand holding every card of a
  `starts` entry (and one of its `any`) is never a ship: it is not settled. When that entry has a `keep` (the reason, in
  words) and the hand has a land but fewer than `min`, it is a keep.

## Tests

    node --test code/trainer/tests/core.test.js
    python3 -m unittest discover -s code/trainer/tests
    node code/trainer/tests/browser_smoke.js [--fixture] [--shots DIR]     # needs Chrome; CHROME=... to name it

The fixture deck is made up; `tests/make_fixture.py` rewrites it, its guide and its catalog.
