# Repository instructions for coding agents

## Scope

These instructions apply to the entire repository. The current implementation is the Rust workspace in `code/rust/`.
Read `README.md` for the product and command overview, then use the task-specific documents linked below instead of
guessing at simulator behavior.

`CLAUDE.md` contains Claude-specific harness settings as well as older copies of several repository rules. Do not
carry its model names or Claude-tool instructions into Codex. Use the Codex model policy below. Keep the durable
project rules in this file and the detailed domain documentation aligned when either changes.

## Always use the current rules (origin/main)

At the start of a session, run `git fetch -q origin main`, then read `git show origin/main:AGENTS.md` and
`git show origin/main:CLAUDE.md`. Follow the current remote repository rules where the local copies differ;
Claude-specific model names and tool instructions remain scoped to Claude, and Codex uses the model policy below.
This applies in worktrees and sessions started from a parent directory too; run the commands from the repository
root (or use `git -C <repo>`). If fetching is unavailable, state that the remote rules could not be refreshed and
use the available copies.

Four rules must never be missed: ask the user for approval before starting work, keep swap and package
explanations enabled for deck decisions, simulate each owned deck only against its matched tiers in
`code/data/my_decks.toml`, and answer any card, commander, deck, strategy, package or buy question from the card knowledge
base (`code/scripts/cardgen`), not from memory, ending with a `KB:` line. Details appear in the rules below.

## Codex model policy

The main chat's model is selected by the Codex session and cannot be changed by this file. When choosing a model for
a new session or for delegated work that the user explicitly requests, route work by role:

| Work | Model | Reasoning | Use for |
| --- | --- | --- | --- |
| Lead agent and complex work | `gpt-6.1-sol` | `medium`; `high` for difficult correctness reviews | Coordination, architecture, difficult debugging, final reviews, cross-crate changes, and conflicting simulation evidence |
| Normal implementation or subagent work | `gpt-6.1-terra` | `medium` | Feature work, focused bug fixes, card implementations, tests, and most delegated coding tasks |
| Visual or UI workflow | `gpt-6.1-terra` | `medium` | Practice-mode UI, `ios-shell`, screenshots, computer use, and tightly scoped visual fixes |
| Mechanical or high-volume work | `gpt-6-luna` | `low` | Repository searches, repetitive data edits, triage, audits, and output summarization |

- Use `gpt-6.1-sol` as the highest-level agent for coordination, complex decisions, and final review, with medium
  reasoning by default and high reasoning reserved for difficult correctness issues. Do not select `gpt-6-astra` unless the user
  explicitly requests it.
- Use `gpt-6.1-terra` with medium reasoning as the default implementation subagent, including visual and UI work.
  Escalate ambiguous architecture, subtle engine correctness, and conflicting evidence to the Sol lead.
- Use `gpt-6-luna` only for bounded tasks with clear acceptance criteria; do not use it to judge subtle simulator
  correctness or ambiguous Magic rules.
- Do not select the older `gpt-6-sol` for new work when `gpt-6.1-sol` is available, unless the user asks to preserve
  an existing model configuration.
- Do not delegate work or spawn subagents unless the user explicitly asks for delegation or parallel agent work.
- Prefer completing existing work without additional subagents when delegation would duplicate context or review.
- Keep every delegated assignment narrowly scoped and end the subagent when its assigned work is done or blocked.

## Working as a herdr worker under Claude

When a Claude coordinator starts this session as a herdr worker (JD, 2026-11-08), the coordinator is Opus 5.5, with
Sonnet 5.5 as implementer, Haiku 5.5 for searches and lookups, and Fable 5.2 as a consult only when the coordinator is
highly uncertain (JD, 2026-12-19); the routing is in `CLAUDE.md` ("Models and routing"). Codex's roles there:

- **Autonomous worker**: long run → fail → fix loops with a checkable finish condition (tests, builds, difftests,
  engine debugging, bisects), competing attempts on a bug the coordinator failed twice, large mechanical migrations.
  The loop is the work: end when the finish condition is met or you are blocked. Deck sims stay with the
  coordinator: don't run them or wait on them.
- **Adversarial reviewer**: write tests designed to break the coordinator's diff, run them, and report real failures.
- Keep to the handoff contract in the prompt: GOAL, SCOPE (only those files change), DONE WHEN (command and expected
  result), CONSTRAINTS (minimal diff; do not refactor outside scope; no new deps without asking; no destructive git).
  Write results to the handoff file the prompt names (`/tmp/handoff/<name>.md`, sections Summary / Changes /
  Verification run / Open questions) and reply with only that path. A task that involves choosing, ranking or checking
  cards follows "Card recommendations" below, and its handoff ends with a `KB:` section naming the queries run;
  card-related reports end with a `KB:` line. Judge cards and packages on strategy and consistency only, never on
  engine work ("Judge cards and packages on strategy, never on engine work" below).
- Your diff is reviewed and re-checked by the coordinator before it merges; you are never the final check on your
  own work.
- Reasoning effort: medium by default, high for debugging and reviews, xhigh/max for competing attempts on hard bugs.
- The approval rule still applies: the coordinator's handoff states that JD approved the task.

## Non-negotiable rules

- Ask for approval before starting work. Present the plan (what will change, which branches or worktrees, which
  agents, which simulations), explicitly ask the user to approve it, and wait for a clear go-ahead. Until then, don't
  edit or create files, create branches or worktrees, commit, push, open PRs, delegate, or run builds, tests or
  simulations. Answering the plan's open questions, or approving one step, is not approval to start the rest; if
  the plan changes, ask again. Read-only investigation (reading files, `git log`/`diff`/`fetch`, searches,
  `cardgen audit`) needs no approval. (User, 2026-11-04.)
- Run builds, tests, Rust examples, and simulations through the repository's memory-capped commands when possible.
  The root `Makefile` applies a 24 GiB `systemd-run` cap where systemd is available and runs directly on macOS. Exit
  code 137 is a memory failure, not a flaky test.
- Preserve unrelated user changes and untracked files. Never clean or rewrite broad parts of the tree to make a
  focused change.
- Work from the repository root unless a command below explicitly uses `code/rust/` as its working directory.
- Prefer deterministic, seed-controlled comparisons. Do not present simulation output as real-world win-rate
  prediction.

## Repository map

- `code/rust/crates/sim-core/`: game engine, rules, AI, card implementations, and shared test support.
- `code/rust/crates/sim-cli/`: the `commander-sim` simulation and analysis CLI.
- `code/rust/crates/practice/`: browser/terminal practice mode and its HTTP server.
- `code/rust/crates/cardgen/`: card/deck data generation, validation, audits, and deck editing.
- `code/data/`: hand-edited card/deck sources, plans, realism targets, knobs, caches, and generated JSON.
- `decklists/`: JD's decks, opponent pools (retired lists in `pool/retired/`), and changelogs.
- `documents/`: current architecture and workflow documentation. `documents/archive/` is historical.
- `documents/audit/`: simulation evidence and each deck's living findings.
- `code/ios-shell/`: native iPad shell around the Rust practice server.

Read these references for task-specific work:

- Engine and architecture: `documents/how-it-works.md`
- Cards and generated data: `documents/cards.md` and `code/rust/crates/cardgen/README.md`
- Deck comparisons: `documents/testing-decks.md`
- Realism work: `documents/realism.md`
- Practice mode: `documents/practice-mode.md`
- Rust workspace: `code/rust/README.md`

## Build, format, and test

**Disk space** (JD, 2026-11-23: the root volume filled and halted builds): every worktree has its own `code/rust/target`
(40-90 GB). Run `df -BG --output=avail /` before creating a worktree or building; under 150 GB free, do not build:
report it. Delete a `CARGO_TARGET_DIR`, cache or scratch directory you created when your work ends; never delete another
worktree's or session's files. "No space left on device", an empty or truncated log, or exit 101 with no counts is not a
test result: report it and re-run once space is freed. The full rule is in CLAUDE.md ("Keep the drive from filling").

The workspace uses Rust edition 2024 and the toolchain pinned by `code/rust/rust-toolchain.toml`. `code/rust/Cargo.lock` is
committed and must remain authoritative.

From the repository root:

```sh
make build
make test
eval "$(make -s env)"
```

For a focused check, run Cargo from `code/rust/` and use release mode, for example:

```sh
cargo test --release -p sim-core
cargo test --release -p practice
cargo test --release -p sim-cli realism
```

- Use targeted tests while iterating. Before a merge, run the tests the change needs with
  `code/scripts/test-select --run` (CLAUDE.md, "Run only the tests a change needs"); `make test` runs everything.
- CI, when it is enabled, runs what `code/scripts/test-select` picks for a pull request and the full release suite on `main`.
- Format only Rust files changed by the task: `rustfmt --edition 2024 path/to/file.rs`. Do not format the entire
  workspace. The configured maximum width is 120.
- Add or update focused tests for behavior changes. Card implementations should be tested against the card's Oracle
  text, not merely against existing simulator behavior.

## Data and generated artifacts

- `code/data/cards.json` and `code/data/decks.json` are generated by `cardgen export`. Edit their sources, not the generated
  JSON directly, then regenerate and include the resulting JSON changes.
- Card sources include `code/data/carddb.txt`, `code/data/card_overrides.toml`, `code/data/audit.toml`, the Scryfall cache, Rust card
  implementations, and decklists. See `documents/cards.md` before changing the card pipeline.
- The test `export_matches_committed_files` detects stale generated JSON.
- Prefer `cardgen deck <key> <list> --dry-run` before applying a full deck list. When a deck change is accepted, use
  `--log "Why."` so the appropriate changelog is updated, then run `cardgen export`.
- Do not hand-edit audit output or generated evidence to manufacture a passing result. Record the command, seed,
  game count, AI, tiers, and raw-output location for substantive simulation claims.

## Commit results, not run output

(JD, 2026-12-08: the tree held about 3,000 run dumps and finished briefs that git history already keeps.)

- Raw output of a run stays untracked: `analyze-*.txt`, `pkg-*.txt`, `*.rc`, `*.err`, `nohup*.txt`, logs,
  `progress.log`, `*.tsv.gz` and `*.jsonl` dumps. Write it under the main checkout's `code/data/saves/<date>-<deck>/`
  (gitignored, and outside any worktree, so removing a worktree never deletes it). Not `/tmp/handoff/`: that is
  cleaned when a PR merges. `documents/audit/<deck>/FINDINGS.md` carries what is worth keeping: date, command, result and noise
  band, the summary numbers inline, and why. Its pointer to the raw output is a local path and may go stale.
- What may be committed under `documents/audit/`: `FINDINGS.md`, `README.md`, `SPEC.md`, design and report `.md` files, and an
  input that a command rereads (a fitted knobs file, a plan). Add such a file with `git add -f` if a pattern in
  `.gitignore` catches it.
- Briefs, handoffs and reports of finished agent tasks are removed from `code/rust/agents/` when their PR merges; the PR
  text and `decklists/CHANGELOG.md` are the record. `code/rust/agents/` keeps the `*RULES.md` files and the live briefs. A
  source comment that cites a brief keeps it alive until the comment is changed. A swap proposal or design doc under
  `documents/` goes the same way once its PR merges, unless data, source, a ledger or a rule file still cites it.
- Removed files stay in git history: `git log --diff-filter=D -- <path>`, then `git show <commit>^:<path>`.

## Engine PRs leave the shared docs to one docs sync

(JD, 2026-12-12: six engine PRs, #485-#490, several stacked, conflicted again after every merge, always on the same lines: the deck status paragraphs in `documents/engine-support.md`, the end of `documents/engine-limits.md`, the "Engine facts" counts in `FINDINGS.md`, the tail of `code/data/card_overrides.toml` and the probe-test lists.)

- **When it applies.** An engine or card-code PR is one that changes `code/rust/` or `code/data/card_overrides.toml`. The rule applies when two or more of them will be open at the same time: every PR of the plan, and any such PR opened while another is open. A PR open alone may edit the docs below; if another opens before it merges, only the new one leaves them out.
- **What they leave out.** Those PRs do not edit `documents/engine-support.md`, `documents/engine-limits.md` or any `documents/audit/<deck>/FINDINGS.md`. The PR text carries it instead: each touched card's engine status, each proposed limit and ticket with its id, any count or drift, and JD's word and date when he accepts a limit. Handoffs and reports are deleted when the PR merges, so the PR text must be complete. During a batch this replaces the line in `engine-limits.md` that the ledger changes the day a limit is proposed, and "update current documentation" in AGENTS.md.
- **Ids.** A PR's limit and ticket ids use a prefix that is not in `engine-limits.md` on main or in another open PR's text; check both before writing it.
- **The docs sync.** When the last PR of the batch merges (earlier if JD asks), the coordinator opens one docs-sync PR from main. It enters the merged PRs' statuses, limits, tickets and accepted dates, and recounts every below-Full count with `code/scripts/cardgen audit --mine` on main. It writes "accepted" only where JD's word and date are recorded; everything else is "proposed, not accepted". It is reviewed and tested like any PR.
- **Shared code files.** In `card_overrides.toml` a PR adds its new entries as one section headed `# --- <branch>`; a card that already has an entry is edited in place, never given a second table. In the `practice_*_probe.rs` lists a PR adds or removes only its own rows.
- **Branches and merges.** Open each PR against `main`; base it on another PR's branch only when it needs that branch's code, and then it merges after it. PRs merge one at a time. Merge `origin/main` into a branch once, just before it merges, not after every merge. Resolve: keep both sides' new override sections and ledger lines; regenerate `cards.json` and `decks.json` with `cardgen export` instead of hand-merging them; for a probe list, run that probe test and follow its NEW GAP and NO LONGER FOUND lines. Then run the tests the change needs before it merges (CLAUDE.md, "Run only the tests a change needs"). A deck-key rename merges after the batch.
- **Deck-list PRs** (JD's swaps) still add their `decklists/CHANGELOG.md` and `FINDINGS.md` entries, and a sim run is still logged in the deck's `FINDINGS.md` in the same PR. While a batch is open, a list PR leaves the engine-status paragraph and below-Full counts to the docs sync and puts them in its PR text; if it is open when the sync opens, it merges first.

## Simulation and deck-analysis rules

- Use the loose interaction profile, which is the CLI default. Do not use conservative or multi-profile comparisons
  unless the user explicitly asks.
- Simulate each owned deck only against the tiers currently listed for it in `code/data/my_decks.toml` (also exported to
  `code/data/decks.json`). Use `--pool all` for all of that deck's tiers. Use `--any-tier` only when the user explicitly
  requests an off-tier experiment.
- Label aggregate results with the tiers included. Report one result per tier when that distinction matters.
- Use adaptive AI for a quick directional check and the default look-ahead AI for final claims unless the task says
  otherwise. Always state which AI produced a reported result.
- Keep the paired explain breakdown enabled for `--swap` and package tests. Do not pass `--no-explain` for a deck
  decision. This includes incoming cards' model status and the paired drawn / cast / stuck-in-hand and game-shape
  breakdown. Keep preflight enabled unless diagnosing the preflight itself.
- After every swap or package run, and every other substantive deck run, update `documents/audit/<deck>/FINDINGS.md` with the
  date, exact command, result and noise band, the summary numbers, where the raw output is kept (a local, untracked
  path), strengths and weaknesses, and what was tried and why it helped or not. Tell JD the why along with the number.
- Interpret paired differences against their reported noise band. Treat an effect inside the band as no clear
  effect.

Before proposing, modeling, testing, or recommending a card swap, verify and report:

1. The incoming card is Commander-legal.
2. Its color identity fits the deck.
3. The outgoing card is in the current deck list.
4. The incoming card's model status and any known approximation or missing behavior.

Use `code/data/scryfall_cache.json` for legality and color identity when available, `code/data/decks.json` for current exported
lists, and `cardgen audit` or `commander-sim --deck <key> --cards` for model status.

## A new commander renames the deck

(JD, 2026-12-21, after the Jin-Gitaxias deck kept the Karn key and guide name for a day, the latest of several such misses.) When a
deck's commander changes, the same PR renames the deck everywhere; keeping the old name "until a later rename" is not allowed.

- **Key:** a new key from the new commander's name (`captain_sisay`, `jin_gitaxias`). `refused_key` in
  `code/rust/crates/sim-cli/src/decks.rs` refuses the old key with "use --deck NEW", and a `rename_NEW.rs` test checks it.
- **Files named after the key,** moved with `git mv`: the guide `decklists/JD/<key>_<theme>.md` (and `file =`, `name =` and
  `commander =` in `code/data/my_decks.toml`), `code/data/plans/<key>.toml` (and its `deck =`), `code/data/printings/<key>.txt`,
  `code/data/spellbook/<key>.json`, `documents/audit/<key>/FINDINGS.md`, and the `[deck.<key>]` tables in `code/data/ownership.toml` and
  `code/data/knowledge/deck_invariants.toml` (a key left behind there stops `cardgen census` for every deck).
- **No live use of the old key is left:** `git grep -n -w OLD` shows only dated history, card names, modules or tests named after a
  card, and the refusal.
- The cardgen test `deck_names_follow_the_commander` fails when a key or its files do not match the deck's commander.

## A deck guide describes only the current list

(JD, 2026-12-22: "decklists should not track changes to the decks"; "enforce this rule moving forward".)

- A guide in `decklists/JD/` says what the deck is now. Swaps, former cards, old names and keys, dates and before/after
  numbers go to `decklists/CHANGELOG.md` (or the deck's `documents/audit/<deck>/FINDINGS.md`). The one date a guide may
  hold is Wizards' own rules update, written directly before "Brackets update" ("Wizards' 2026-12-14 Brackets update").
- A swap PR rewrites the guide as if the new list had always been the list. Evidence measured on an earlier list stays
  only if it still says something true about this one, and then says the current list was not re-run.
- `cardgen validate` enforces it on every `decklists/JD/*.md` (`code/rust/crates/cardgen/src/guides.rs`). It fails on
  any other ISO date; an arrow (`=>`, `->`, `→`); "left the list", "joined the list", "left on December 20" (or 12/20),
  "earlier list left"; "was the commander until", "used to be the commander", "now in the 99"; "was replaced by", "it replaced", "took
  the slot of", "took ...'s place"; "used to run", "swapped in/out", "land swaps"; "rebuilt from/around", "renamed
  to/from". Markdown emphasis and code marks do not hide a match. It is strict: reword a sentence it flags. It catches
  only these forms, so read the guide for the rest.

## Recommend packages, not loose cards

(JD, 2026-11-22.) Decks run their strategy through packages: cards that do one job together (an engine with its
payoffs, enablers and tutors; a combo with its protection; an answer suite; a mana-base change). Recommend at that level.

1. Start from the deck's plan (its guide in `decklists/`, its `code/data/plans` file, FINDINGS, `decklists/CHANGELOG.md`) and
   name its packages before naming any card.
2. A proposal is a package: its goal; each card in with its job and where it comes from (another deck,
   buy); each card out with the job lost and why it was chosen (evidence, proxy or not owned, a weaker sub-plan); the
   `Out=>In` pairs; the change in roles, curve, lands and colour sources, Game Changers and any count or invariant the
   plan relies on.
3. A single swap stands alone only slot-for-slot: same job (role family), mana value at most one higher, land for
   land, and no count the plan relies on changes. Say so for that pair. Any other pairing belongs to a package or plan
   change, proposed as one, with what the deck loses.
4. Choose cuts by job first, then by evidence or ownership: cut proxy or not-owned cards first, an owned card only for a
   true upgrade (JD, 11-06; standing rule since 11-22). Read `code/data/ownership.toml` when it exists and the deck is
   marked confirmed there (`borrow` = owned, shared from another deck); otherwise ask JD which cards are proxies or not owned.
5. Every card gets the swap checks; all below-Full cards go to JD in one list; the package runs as one paired test (all
   pairs together, the deck's own tiers, explain on) in the plan JD approves. Details: `documents/card-knowledge.md`.
6. **Count the role, not only the best card in it** (JD, 2026-12-21: "i will not always be drawing a single card in my
   deck. so i want to make sure i have multiple cards that do similar roles"). For each card in and each card out, give
   the role's size before and after (the cards that do the job, plus the tutors that find one) and the odds of seeing
   at least one by the turn it matters (hypergeometric: with 12 cards seen, about turn 5, from a 98-card library, 1 card
   12%, 4 cards 41%, 8 cards 66%, 9 cards 71%). A weaker extra copy of a role the plan relies on, or of one the guide
   names as a weakness, is a consistency gain and can earn a slot: never pass a card only because the deck already has
   a better card for that job. Each verdict says which it is: an upgrade (does the job better), a consistency gain
   (another copy of a role that needs one) or neither; a cut from a thin role says how far its odds drop.

## Judge cards and packages on strategy, never on engine work

(JD, 2026-12-01; first said 2026-11-28.) Whether a card or package is viable, a good fit, worth a slot or worth a cut
is decided on the deck's strategies, packages and win lines, mana and curve, colours, and how consistently it does its
job. Engine support never rejects, downgrades, ranks lower, breaks a tie against, shrinks or reshapes a card or
package, and never counts as a cost: no engine record (`m:N`), any status below Full (Full-auto, Approximate, Partial,
Unmodeled), an AI that does not cast or use the card (a `WARNING AI:` line, a preflight stop), a sim that does not
model its effects, or the size of the build. Sim results stay evidence for what the engine models: a paired delta,
cast rate or stuck-in-hand number for cards at Full or Full-auto counts. For a card with no record or below Full-auto,
those numbers, and FINDINGS lines recorded while it was so, are not evidence about that card either way, and a delta
inside the run's noise is evidence for nothing. Report the engine facts afterwards, in a separate section placed after
the verdict: the engine status, what a build would involve, and what a paired sim can and cannot measure. The
below-Full step still applies as a gate to pass, not a deterrent: such cards go to JD in one list. Every card-touching
brief, Fable consults included, carries this rule.

## Card recommendations: use the card knowledge base

Any answer that names, ranks, compares or evaluates a card, commander, strategy, package, deck or purchase works from
the catalog tools, not memory (approach, data and limits: `documents/card-knowledge.md`). This includes brainstorming,
hypothetical or new decks, decks JD does not own, and card facts (commander eligibility, legality, colour identity,
what a card does). This adds to the rules above and overrides none of them (approval, swap checks, packages, tiers,
explain, FINDINGS). Steps 1-4 are read-only investigation: `map` and `digest` also rewrite their own gitignored view
file (even with `--stdout`), and nothing else is written. Below, `cardgen` means `code/scripts/cardgen`: it runs this
checkout's binary, else the main checkout's, and never builds (if it exits 1, the binary is not built: that is "KB
unavailable" in step 6, and a build needs JD's approval).

1. **Map**: `cardgen map --stdout` (about 3k tokens): what exists, role and colour counts, JD's decks.
2. **Digest**: `cardgen digest --deck KEY --stdout` (about 40k tokens). Read its header first: data date, role table
   (`rules-only` or `merged`), flag legends, and the `d:` letters (per digest). `digest --deck KEY --role R` pages
   through every card with role R; `--view roleless` and `--view new` reach the rest. Absent from the digest does
   not mean it does not exist.
3. **Query**: `cardgen find ...` for what the digest trimmed (`--deck KEY` applies the colour ceiling and leaves out
   the deck's cards; also `--role`, `--text`, `--status`, `--in-deck`, `--not-in-deck`; status, decks and FINDINGS
   hits show only with `--json` or `--full`).
   No deck key (a new or hypothetical deck): `digest --ident LETTERS` (`C` for colourless) and `find --ident LETTERS ...`,
   for example `find --ident C --text 'can be your commander'`.
4. **Read before proposing**: `cardgen find --name NAME --full` for every card or commander you name as a pick,
   recommendation or example: Oracle text, roles with their evidence line, engine status, which of JD's decks play it,
   FINDINGS hits.
5. **Check, then test**: do the swap checks above yourself (flags are a pre-filter: no `BAN` is not the legality
   check, `*` and `d:` are not the cut check), then put the `--swap` runs (explain on, the deck's own tiers) in the
   plan JD approves. The `--swap` explain output is the model-status authority, not `m:`.
6. **Say what you used**, as the last line of the answer (or just before a closing question to JD such as "Approve
   this plan?"): `KB: <queries run> (data <date>, roles <rules-only|merged>)`, plus which role tags are unreviewed
   (`?`). Two other forms: `KB: not applicable (<reason>)`, only when the answer names, ranks or evaluates no card;
   `KB: unavailable (<reason>)` when the catalog or binary is not reachable (cloud, no build), which also tells JD the
   answer is from memory and unverified.

How the flags mislead if read carelessly:
- `m:N` = NO engine record: status unknown, not fine and not Unmodeled. An incoming card with `m:N` or below Full
  (`m:f`, `m:A`, `m:P`, `m:U`; Full-auto counts as below Full) goes to JD before it is accepted. Giving it a status
  means editing data and running `cardgen export`, which JD approves first; `m:` lags unexported data edits.
- `?` = role tags not reviewed yet (about the tags, not the card); a `rules-only` table has many. No role = no rule
  matched.
- `k:N` counts FINDINGS lines (commander shorthand included): read `find --full` before citing one, and check
  `code/data/decks.json`, because FINDINGS can name cards that have since left a list.
- `BAN` or `NL` (section A can show them): not Commander-legal; never propose the card; tell JD.
- An error naming `bulk-sync`, `roles` or `export` (no catalog, no or stale role table, engine status unavailable):
  stop and report it. Do not run them in a recommendation: in a worktree they can write the main checkout's data,
  and `bulk-sync` replaces the shared catalog the weekly job maintains (`oracle.json`, `oracle.prev.json`, `sync.lock`).

## Implementation expectations

- Fix root causes and follow existing module boundaries and naming patterns. Avoid broad refactors during focused
  card, deck, or simulator fixes.
- Keep game behavior deterministic for a fixed seed. Do not introduce iteration-order or shared-RNG changes without
  tests that make the intended effect explicit.
- Preserve overflow checks and bounded resource use. A change that sharply increases memory or runtime needs
  investigation before acceptance.
- When adding card behavior, use the simplest correct layer: data/DSL first, Rust hooks only when the data model
  cannot express the Oracle behavior, and deck-specific AI rules only when a generic rule is insufficient.
- Update current documentation when commands, data ownership, user-visible behavior, or workflow changes. Do not
  use archived port-era documents as current authority.

## Completion checklist

Before reporting work complete:

1. Review the full diff and confirm unrelated files were not changed.
2. Format only changed Rust files.
3. Run the narrowest relevant tests, plus the full release suite when the change has shared or cross-crate impact.
4. Regenerate and verify committed JSON when card or deck sources changed.
5. Record simulation evidence and update the deck's findings when the task includes a substantive deck run.
6. State exactly which checks were run and any checks not run.

If work is delegated, treat the delegate's report as a claim: inspect its diff, rerun the relevant checks, and
spot-check card behavior or numerical output before accepting or reporting it.
