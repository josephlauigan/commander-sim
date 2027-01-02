# Test selection

List mode is the PR check; the full suite on every push to `main` is the backstop.

A change that only touches deck lists and their data runs the test binaries that can see it (list mode). A code change
that can reach only some crates runs those crates (crates mode, below). Anything else runs the whole suite. The same rule applies locally (`code/scripts/test-select`) and in CI (the `select` job in
`.github/workflows/ci.yml`; the `test` job keeps its name).

- **List mode** (a pull request or a branch that is list-only): faster, and it is designed to catch what real list
  changes break (fixtures, census lists, counts, guide facts, ownership, equivalence). Whole-catalog loading is covered
  by the canaries, which cover the three measured perturbation kinds V1-V3 (below), not every catalog invariant.
- **Full mode** (everything else, a stale manifest, any selector problem, and every push to `main`): the whole suite,
  as before. `main` always runs everything, so a miss in list mode is detected after the merge, one push later, and the
  failing test is named. That is detection, not prevention; and while `main` is red (the baseline failures described
  under "What it cannot catch") a new failure is one more red among known ones, so someone has to read `main`.
- **How often list mode actually runs** depends on how fresh the manifest is (see "The staleness guard"). Measured on
  the last 39 merges to `main`, the staleness hash changed on 33 of them (engine, Cargo, rule-file and CI merges, and
  edits to standalone tests). Stale means `full`, so list mode runs mainly in list-heavy stretches after a regeneration,
  until the hash is narrowed.
- CI prints the selector's reason on every run, and a `manifest stale` reason also raises a `::warning::` annotation, so
  a PR that ran `full` shows whether that was an engine change or a stale manifest. A PR that changes `code/scripts/` or
  `.github/` is `full` by a shell check in the workflow before the selector runs (the selector cannot judge a change to
  itself).
- The `main` ruleset has no required status checks (only deletion and non-fast-forward), so neither mode blocks a
  merge today. Making `test` a required check is a repository setting JD decides; list mode does not change that.

## Full mode in CI: four machines

CI splits the full suite over four machines (the `full` job); each builds and runs only its own share.
`code/scripts/test-shard INDEX TOTAL` makes the shares from `cargo metadata`, so every test file is in exactly one and a new
one needs no entry. Share 0 also runs the unit and doc tests and builds the examples. The `test` job then passes only if
every share passed. To use more or fewer machines change the `part` list in `ci.yml`. The seconds in `test-shard` only keep the
shares even. Locally nothing changes: `test-select --run` still runs the suite as one command.

## Crates mode

A change that list mode does not take can still be unable to reach every crate. Then `test-select` answers `crates` and
every test of the crates it can reach runs (`cargo test --release --no-fail-fast -p A -p B`). It needs no fresh manifest,
but a document needs one that is readable: missing, broken or of another version means `full`.

- It applies when every path is a file of one crate, `code/data/knowledge/**` (read by `cardgen`), a markdown document
  outside `documents/audit/`, or `CLAUDE.md` / `AGENTS.md`. Any other path means `full`, `Cargo.*` files included.
- The crates that run: the owner of each changed file; any crate whose Rust sources name the changed crate's directory
  or the knowledge directory (a full-line comment does not count); any crate whose sources can open a changed document
  (they name it, a folder it is in, or `documents` with no file after it); any crate that includes a
  changed file; any crate the manifest saw reading a changed document; and everything that depends on one of those, by
  the `Cargo.toml` files. When that is every crate, as for `sim-core`, the answer is `full`.
- Example: a `sim-cli` change also runs `cardgen`, because `cardgen/tests/deck_names.rs` reads a `sim-cli` source.
- Rule files, and documents no test reads, run no cargo tests. `cardgen/weekly_script` copies the whole tree, so the
  manifest lists every document for it; it depends on none of them and is not counted (`TREE_COPIERS`).
- What it cannot catch: a test that reaches another crate's files through a path built from pieces. The full run on
  each push to `main` is the backstop, while CI is on.

CI was switched off by hand in the repository settings when this was written (2026-12-22; last run 2026-12-09). Check with
`gh workflow list --all`. While it is off, the local run before the merge is the only check.

## How it decides

`code/scripts/test-select [--base REF] [--head REF] [--print | --dry-run | --run] [--json] [--strict] [--no-stale-check]`
looks at the paths the change touches.

- The change is `--base` to `--head`, or `--base` to the working tree plus untracked files when `--head` is not
  given. The default `--base` is the merge base of `origin/main` and `HEAD` (`git merge-base origin/main HEAD`), so the
  change is this branch's own work; a two-dot diff against `origin/main` would show commits `main` gained since the
  branch point, reversed. `origin/main` is whatever your clone has: fetch first for a current answer. An explicit
  `--base` is used exactly as given.
- `--run` takes no `--head` (it is refused): `--run` tests the working tree, so the tree it tests must be the tree it
  classified. To see what a ref would select use `--print` or `--dry-run` with `--head`; to run it, check the commit out.
- `list` mode, only when EVERY path is one of: `code/data/decks.json`, `code/data/my_decks.toml`, `code/data/ownership.toml`,
  `code/data/printings/**`, `code/data/plans/**`, `code/data/spellbook/*.json`, `decklists/**`, `documents/audit/**` documents (not `.sh`, `.awk`, `.py` ...),
  `documents/**/*.md`, `CHANGELOG.md`, `code/tests/fixtures/**`, `code/rust/crates/*/tests/fixtures/**`,
  `code/rust/crates/*/tests/*.txt`, a test file `code/rust/crates/*/tests/*.rs` that no other `.rs` file anywhere under `code/rust/`
  mentions (see shared helpers below), and `code/data/cards.json` / `code/data/scryfall_cache.json` only when the new file adds
  entries and changes or removes none AND the same diff changes `code/data/decks.json` or `code/data/printings/**`. The rule
  inputs `CLAUDE.md` and `AGENTS.md` are not on the list: changing them is `full`. A Rust file (`*.rs`) is list-only
  only as a standalone test (`code/rust/crates/*/tests/*.rs`, above): a `.rs` under `code/tests/fixtures/**`, `code/data/**` or any
  other directory is `full` always, because `#[path]` and `include!` can compile it into a test from anywhere.
- `full` mode for everything else: engine source, `Cargo.*`, the toolchain file, `code/data/card_overrides.toml`,
  `.github/**`, `code/scripts/**` (this tooling too), any other data file, unknown paths, a deleted or renamed test file or
  card database, an empty diff. The output names the first path that forced it. Pushes to `main` always run `full`.
- `full` also, even for list-only paths:
  - a duplicate deck key in `code/data/decks.json` or a duplicate card name in `code/data/cards.json` at the head (the engine
    refuses both when it loads the catalog: `CardDb::from_raw`), a catalog that is not the expected JSON, or a plan
    file under `code/data/plans/` that is not valid TOML;
  - any `include!`, `include_str!`, `include_bytes!` or `#[path = ...]` in a file under `code/rust/` whose argument is not one
    plain string literal (`concat!`, `env!`, a macro argument, a raw string, an escape or line continuation, an absolute
    path): the file it pulls in cannot be known from the text, so **computed includes disable list mode** for every
    change while one exists. The one recognised shape is `include!(concat!(env!("OUT_DIR"), "<literal>"))`, a file a
    build script generated into the build directory (`sim-core/src/ai/plan_data.rs`); what that build script embeds
    is covered by the plan rule below;
  - a missing, unparsable or stale manifest (below).
- In `list` mode the selected binaries are:
  - every binary whose recorded reads include a changed path;
  - every binary of a changed test file, every test file not in the manifest (a new test), every binary listed
    `incomplete`, and every binary whose recorded read set is empty (the manifest has not seen what it reads);
  - the canaries (below) whenever a catalog file or a plan file changed;
  - when a data file that library, binary or build-script source includes with a plain `include_str!` / `include_bytes!`
    literal changes (today the retired deck guides under `decklists/pool/retired/` that `sim-core`'s test kit embeds):
    every binary of that crate and of the crates built on it, and the canaries. Such a file can name the files the library
    reads, which no run of the manifest has seen. A test's own `include_str!` is not widened this way: that binary
    already reads the file, so the ordinary read rule selects it;
  - the non-cargo step `code/scripts/cardgen ownership --check` when `code/data/ownership.toml` or `code/data/decks.json` changed.
- `--run` runs one `cargo test --release --no-fail-fast -p CRATE --test A --test B ...` per crate under the 24 GB
  memory cap (`--dry-run` prints them) and exits non-zero if any failed; the commands after a failing one still run.
  `full` runs `cargo test --release --no-fail-fast`.

### Shared test helpers

A changed `code/rust/crates/*/tests/X.rs` is list-only only if no other `.rs` file anywhere under `code/rust/` mentions `X.rs` or
`mod X` (a plain substring rule on the head tree: `include!("X.rs")`, `#[path = "../../other/tests/X.rs"]`, a string
literal naming the file, a directory-style test `code/tests/consumer/main.rs`, a `mod X` in engine source). A false positive
only forces `full`. The named helpers `common`, `cali_fixture`, `session_common`, `deck_fixture`, `play_common`,
`parity_common` and `sess` always count as shared.

`mod` and the name may be separated by any whitespace (tabs, several spaces, a newline) or comments.

Comments are not mentions: a line that is only a `//`, `///` or `//!` comment is ignored, so prose that names a test file
(a doc comment in engine source pointing at `code/tests/practice_trigger_probe.rs`) does not make it shared. The reading is
done by a small Rust lexer, not by line: a `//` line that continues a string (the line before ends in a backslash inside
the literal, as in `include!("../tests/\` then `//shared_bits.rs")`), sits inside a raw string or a block comment, or follows a
quoted `//` is not a comment line and still counts. Code with a trailing comment (`let x = 1; // X.rs`) is not a comment
line and still counts, and block comments (`/* ... */`) are not stripped, so they still count. A file the lexer cannot
read (an unterminated string or block comment) has nothing stripped: conservative on purpose.

### The catalog files

Nearly every test binary loads `code/data/decks.json` (511 of 546 at the time of writing) and `code/data/cards.json` (494), so a
read of them says little. For those files the selector looks at what changed:

- `code/data/decks.json`: the deck keys whose record changed (added, removed or edited) are compared with the deck keys
  each test's sources name. A binary counts when it names a changed key or may scan every deck (`scans_decks`: it
  calls `decks()`, `tier(`, `load_decks`, `run::` and the like, loads decks without seating one by name, or lives
  outside sim-core's integration tests, whose library calls load the whole catalog inside). A change outside the deck
  records (`formats`, `version`), an unparsable file, a key the manifest has not seen, or a key that occurs twice on
  either side selects every reader. The `scans_decks` rule is not narrowed for the cardgen, practice and sim-cli
  binaries: those are where list changes actually break things.
- `code/data/cards.json`, `code/data/scryfall_cache.json` (additions only): the binaries that may scan every card
  (`scans_cards`).
- `--strict` turns this off: every reader of a changed file runs (about 95% of the suite for a decks.json change), and
  a plan change runs every binary of the crates that embed plans.

The selection by deck key is a static reading of test sources, not a measurement (the residual risk is below).

### Plans

A library embeds `code/data/plans/*.toml` at build time (`build.rs`), so a plan change cannot be seen in any test's reads.
It selects the library and unit-test binaries of sim-core and the crates built on it, every `plans_*` test (every AI
game parses all plans on first use, so a bad plan fails far from its own deck), the tests that name the deck or may
scan every deck, and the canaries. `--strict` selects every binary of those crates.

### Canaries

Whole-catalog loading (every deck parsed into types, every card name unique, every plan parsed) fails at a few shared
loader sites, in whichever test touches them first. The generator measures which binaries those are, instead of
guessing: it re-runs the binaries that read `code/data/decks.json` or `code/data/cards.json`, without rebuilding, against three
broken catalogs (V1 a pool deck `__sentinel__` holding one unknown card, V2 a sentinel deck whose `cards` is a number,
V3 one card record duplicated), groups the failures by the panic site (file and line), and records per site the two
smallest binaries that failed there (smallest executable, then name: a deterministic stand-in for fastest), plus every
binary whose failure is in its own test source (a whole-catalog validator). These are the `canaries` in the manifest
(`canary_info` shows the sites). The selector adds all of them on any change to a catalog file or a plan file, so at
least one binary that goes through each shared loader runs even when no test names the changed deck.

## The manifest

`code/scripts/test-impact.json` records, per test binary (`crate/test`, `crate/--lib`, `crate/--bin name`), the repository
data it reads: the paths it opens, stats or lists when run under `strace -y` (each open is named by the file the
descriptor really points at, so a test that reads through a temporary directory of symlinks, as the practice HTTP tests
do, is seen reading the repository file; the path as the test spelled it is recorded too, so a repository symlink that
is later retargeted still selects its readers), plus the `include_str!` / `include_bytes!` files from its dependency
file. Every path the list-only rule accepts is a path the generator records (the root `CHANGELOG.md` included); only
scratch output is dropped: an untracked `*.tmp` file (a tracked one is a fixture and is recorded).
Directories it lists end in `/`. It also holds, per binary, the deck keys its sources name and the two scan flags; per
crate the data its library embeds at build time (plan files, model tables); the workspace dependencies; the
`incomplete` binaries (a test that failed in the generator's baseline run, timed out or needed something the generator
does not have: always run on a list change, and in particular any test that is already failing on `main`); the
canaries; and `tree_hash`.

The generator refuses to start when `code/data/decks.json` or `code/data/cards.json` is modified (the canary runs edit and restore
them), so commit list changes first. It checks itself: `practice/http_catalog` must read `code/data/decks.json` and
`decklists/`, else the manifest is written to `code/scripts/test-impact.json.rejected` and the run fails.

Regenerate it (tens of minutes and up to 90 GB of build output; it re-runs itself under the 24 GB memory cap and refuses
to start below 160 GB free):

    code/scripts/test-impact-gen

`code/scripts/test-impact-gen --check` builds nothing and says whether the manifest is fresh for the working tree.

### The staleness guard

What a test reads depends on engine code, so a manifest measured on an older engine can be wrong (an engine change makes
sim-core read `code/data/my_decks.toml` at run time; the manifest still says no test reads it). The manifest records
`tree_hash`: a hash over `mode path blob id` of every tracked path that is NOT list-allowed (engine source, Cargo files,
CI, scripts, unlisted data, shared test helpers, the rule files and CI; not the manifest itself, the two card databases
or the selection tooling), and also of:
- every standalone test source `code/rust/crates/*/tests/*.rs`, because the manifest's read set for a test is a measurement of
  its source: a PR that edits a test (it can read another file) makes the manifest stale. The probe-list tests
  `code/rust/crates/sim-core/tests/practice_*_probe.rs` are left out (`RE_LIST_EDITED_TEST`): list PRs edit the card lists
  inside them, and the allow-list treats those edits as list-only;
- every data file a library, binary or build-script source includes with a plain `include_str!` / `include_bytes!`
  literal (the data a library embeds can name the files it reads);
- the git mode of each of them: a test that runs a script reads other files once the script is executable.

The selector recomputes it at the base; a mismatch means `full`, with the reason `manifest stale: run
code/scripts/test-impact-gen`.

The rule:
- **Stale means `full`.** That is the expected state after an engine, Cargo, rule-file or CI merge, and it is safe: only
  slower. CI says so in the log and as a warning annotation.
- **Regeneration is done by the coordinator, on current `main`, before a batch of list PRs, in a manifest-only PR.**
  `code/scripts/test-impact.json` is excluded from the hash, so a PR that changes only the manifest leaves it fresh.
  Disk rule: about 60 GB for the one `code/rust/target` it builds, on top of the 100 GB floor (`df -BG --output=avail /`).
  It takes about 25 minutes. An engine PR does not regenerate before merge: a manifest measured on the PR branch records
  that branch's hash, and the merge into `main` differs whenever anything hashed merged in between; two such PRs would
  also conflict on a 15,000-line JSON, and each regeneration costs more than the full run it would save.
- **A single list PR on a stale manifest simply runs `full`.** Do not regenerate for one PR.
- Regenerate when a new test reads list data the manifest has not seen (a new test is selected by name until then),
  when a shared helper changes how tests find decks or cards, and when a deck is added to or removed from
  `code/data/decks.json` (a key the manifest has not seen selects every reader), if list PRs are about to follow.
- `--no-stale-check` skips the comparison, only to replay old commits against the current manifest; never use it in CI.
- A PR that changes a standalone test source other than the probe lists is itself judged against the manifest as it
  stood (it is list-only and selects that test), and leaves the manifest stale for the next one (stale means `full`).
- The hash covers everything that forces `full` (`CLAUDE.md`, `AGENTS.md`, `.github/**` and the rest of `code/scripts/`
  included) except the manifest, the two card databases and the selection tooling itself (this selector, the generator
  and their tests). The rule and CI files are in the hash because the manifest shows a binary reading them:
  `cardgen/weekly_script` copies the whole tree into a sandbox. So a rule-file-only or CI-only PR makes the manifest
  stale (the next list PR runs `full` until the coordinator regenerates). They could be left out of the hash (the PR
  that changes them would still be `full`) once no binary reads them; the generator records reads of them, and
  `code/scripts/tests/test_impact_gen.py` fails if a manifest shows a reader while the hash excludes the file. After
  changing how the generator records reads, regenerate by hand: the hash cannot see it.

## What it cannot catch

- A green signal while `main` is red. Some tests already fail on `main` (11 binaries at the time of writing, all failing
  in the generator's baseline run on the merged tree: see `incomplete` in `code/scripts/test-impact.json`). List mode always
  selects the `incomplete` binaries, so every list run is red until they are fixed and the manifest is regenerated. A
  new failure then shows up as one more red among known ones.
- An engine regression. That is why anything under `code/rust/crates/*/src` forces `full`, and why `main` always runs the
  whole suite. Keep engine work out of list changes.
- A dependence the manifest cannot see: the static source patterns above, embedded data a test reaches through library
  code, and anything that changes with the date or network.
- **Data-dependent reads, accepted with the `main` backstop (not closed).** A list-allowed file whose content names
  which other file a test or library reads (a config that picks `old.txt` or `new.txt`, a list of paths a test then
  opens) can move the reads to a file the manifest has never seen. Two shapes are closed: the config is embedded by
  library, binary or build-script source with `include_str!` / `include_bytes!` (it is in the staleness hash and
  selects the whole crate), and the test source itself changes (it is in the hash). Left open: the config is read at run
  time or embedded by a test, and a later change to the file it points at selects nobody until the manifest is
  regenerated. The full run on every push to `main` names the test within one push.
- Doc tests never run in list mode (only `full` runs them). The baseline has no doc tests in cardgen and practice and
  one ignored in sim-core; doc tests live in `src`, and `src` changes force `full`.
- A stale manifest is caught (see the guard), but only at the commit it is compared with: a manifest measured on one
  engine and an unregenerated engine PR in between is caught at the next list PR, not before.

**Residual risk.** A sim-core test that reaches a changed deck in a way the source scan cannot see (a key built at run
time, a deck reached by commander name) could pass the PR check. The full run on `main` then fails within one push and
names the test; the fix is a follow-up commit plus adding the pattern or a regeneration. The way to remove this risk is
to measure the deck dependence instead of reading sources (log which decks each test touches in one suite run, or run
each test once per deck with that deck poisoned); that is a follow-up, not needed while `main` runs everything.

The tooling uses repository-relative paths under `code/` and `documents/audit/`.
`code/scripts/layout.py` and `code/scripts/layout.sh` resolve checkout roots, code roots and flat scratch trees.
The relocated impact manifest retains its measured tree hash, so it is stale after the move and selection falls back
to the full suite until an approved regeneration.
