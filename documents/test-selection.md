# Test selection for list-only changes

A change that only touches deck lists and their data runs the test binaries that can see it. Anything else runs the
whole suite. The same rule applies locally (`scripts/test-select`) and in CI (the `select` job in
`.github/workflows/ci.yml`; the `test` job keeps its name).

## How it decides

`scripts/test-select --base REF [--head REF] [--print | --dry-run | --run] [--json] [--strict]` looks at the paths the
change touches (REF to `--head`, or to the working tree plus untracked files when `--head` is not given).

- `list` mode, only when EVERY path is one of: `data/decks.json`, `data/my_decks.toml`, `data/ownership.toml`,
  `data/printings/**`, `data/plans/**`, `decklists/**`, `audit/**` documents (not `.sh`, `.awk`, `.py` ...),
  `documents/**/*.md`, `CHANGELOG.md`, `tests/fixtures/**`, `rust/crates/*/tests/fixtures/**`,
  `rust/crates/*/tests/*.txt`, a test file `rust/crates/*/tests/*.rs` that no other test includes (`mod x;` or
  `#[path]`; the named helpers `common`, `cali_fixture`, `session_common`, `deck_fixture`, `play_common`,
  `parity_common` never count), and `data/cards.json` / `data/scryfall_cache.json` only when the new file adds entries
  and changes or removes none AND the same diff changes `data/decks.json` or `data/printings/**`.
- `full` mode for everything else: engine source, `Cargo.*`, the toolchain file, `data/card_overrides.toml`,
  `.github/**`, `scripts/**` (this tooling too), any other data file, unknown paths, a deleted or renamed test file or
  card database, an empty diff. The output names the first path that forced it. Pushes to `main` always run `full`,
  and a missing or unparsable manifest means `full`.
- In `list` mode the selected binaries are: every binary whose recorded reads include a changed path; every binary of
  a changed test file; every test file not in the manifest (a new test); every binary listed `incomplete`; and the
  non-cargo step `scripts/cardgen ownership --check` when `data/ownership.toml` or `data/decks.json` changed.
  `--run` runs one `cargo test --release --no-fail-fast -p CRATE --test A --test B ...` per crate under the 24 GB
  memory cap (`--dry-run` prints them) and exits non-zero if any failed; `full` runs `cargo test --release`.

### The catalog files

Nearly every test binary loads `data/decks.json` (511 of 546 at the time of writing) and `data/cards.json` (494), so a
read of them says little. For those files the selector looks at what changed:

- `data/decks.json`: the deck keys whose record changed (added, removed or edited) are compared with the deck keys
  each test's sources name. A binary counts when it names a changed key or may scan every deck (`scans_decks`: it
  calls `decks()`, `tier(`, `load_decks`, `run::` and the like, loads decks without seating one by name, or lives
  outside sim-core's integration tests, whose library calls load the whole catalog inside). A change outside the deck
  records (`formats`, `version`), an unparsable file, or a key the manifest has not seen selects every reader.
- `data/cards.json`, `data/scryfall_cache.json` (additions only): the binaries that may scan every card
  (`scans_cards`).
- `--strict` turns this off: every reader of a changed file runs (about 95% of the suite for a decks.json change).

This part is a static reading of test sources, not a measurement: a test that reaches a deck by a route the patterns do
not see (a key built at run time, an enumerator that is not in the list) is missed. That is the price of skipping
tests, and why `main` always runs the whole suite.

## The manifest

`scripts/test-impact.json` records, per test binary (`crate/test`, `crate/--lib`, `crate/--bin name`), the repository
data it reads: the paths it opens, stats or lists when run under `strace`, plus the `include_str!` / `include_bytes!`
files from its dependency file. Directories it lists end in `/`. It also holds, per binary, the deck keys its sources
name and the two scan flags; per crate the data its library embeds at build time (plan files, model tables); the
workspace dependencies; the `incomplete` binaries (a test that failed, timed out or needed something the generator does
not have: always run on a list change).

Regenerate it (about 10 minutes and up to 90 GB of build output; it re-runs itself under the 24 GB memory cap and refuses to start below 160 GB free):

    scripts/test-impact-gen

Regenerate when a new test file reads list data the manifest has not seen (a new test is selected by name until then),
when a shared helper changes how tests find decks or cards, when a deck is added to or removed from `data/decks.json`
(a key the manifest has not seen selects every reader), and from time to time. The file is deterministic: the same
tree gives the same bytes.

A library embeds `data/plans/*.toml` at build time (`build.rs`), so a plan change cannot be seen in any test's reads: it
selects the library and unit-test binaries of sim-core and the crates built on it, and the tests that name the deck or
may scan every deck.

## What it cannot catch

- An engine regression. That is why anything under `rust/crates/*/src` forces `full`, and why `main` always runs the
  whole suite. Keep engine work out of list changes.
- A dependence the manifest cannot see: embedded data a test reaches through library code (the plan rule above is the
  approximation), the static source patterns above, doc tests (only `full` runs them), and anything that changes with
  the date or network.
- A stale manifest: a test added since it was generated is run until the next regeneration; a test that began reading
  a list file since then is not noticed until the next regeneration.
