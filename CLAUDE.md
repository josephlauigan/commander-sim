# Rules for Claude Code sessions in this repository

## Always use the current rules (origin/main)

At the start of a session, run `git fetch -q origin main`, then read `git show origin/main:CLAUDE.md` and
`git show origin/main:AGENTS.md`. Follow the current remote rules where the local copies differ, keeping
Claude-specific model and tool instructions scoped to Claude. This applies in worktrees and sessions started
from a parent directory too; run the commands from the repository root (or use `git -C <repo>`).
If fetching is unavailable, state that the remote rules could not be refreshed and use the available copies.

Four rules must never be missed: ask JD for approval before starting work, keep swap and package explanations
enabled for deck decisions, simulate each owned deck only against its matched tiers in `code/data/my_decks.toml`, and answer
any card, commander, deck, strategy, package or buy question from the card knowledge base (`code/scripts/cardgen`), not
from memory, ending with a `KB:` line. Details follow below.

## Ask for approval before starting work

Before doing any work, present the plan and **explicitly ask JD to approve it**, then wait for a clear go-ahead
(for example "approved", "go ahead", "start"). The plan says what will change, which branches or worktrees, which
agents and which sims. The work that waits includes editing or creating files, creating branches or worktrees,
committing, pushing, opening PRs, spawning agents and running builds, tests or sims. Answering the plan's open
questions, or approving one step, is not approval to start the rest. If the plan changes, ask again. Read-only
investigation needs no approval: reading files, `git log`/`diff`/`fetch`, `grep`, `cardgen audit`. (JD, 2026-11-04.)

## Models and routing

This follows JD's global model organization and routing rules (`~/.claude/CLAUDE.md`, `~/.claude/ROUTING.md`; JD,
2026-11-08). The essentials are repeated here so sessions without those files (cloud, other machines) follow them
too. **Routing decides who does the work, never that work may start:** the approval rule above always applies.

**Roles**
- **Opus 5.5 (main agent, coordinator)**: `opus` (`claude-opus-5-5`), high effort, set in `.claude/settings.json` and
  `~/.claude/settings.json` (JD, 2026-12-19; it was Sonnet 5.5 before). Plans, routes, writes handoffs, checks every
  result, re-runs the checks before any merge, talks to JD. It does coordination and small edits itself and delegates
  scoped implementation.
- **Sonnet 5.5 (implementer and default subagent)**: Agent calls with `model: "sonnet"`, `effort: "high"`: scoped
  features and fixes, tests, refactors, build scripts, docs, and any other subagent work, workflow agents included.
- **Haiku 5.5 (scout, clerk)**: Agent calls with `model: "haiku"`, `effort: "low"`: searching, grepping,
  `cardgen audit`, file reads, legality and colour-identity lookups, summarizing sim output, one-file mechanical edits
  with an exact spec. No card modelling, rules judgements or deck advice. Returns paths, lines, snippets and counts,
  not conclusions. The coordinator checks every Haiku result and diff (open the cited files and lines, re-run the key
  search or lookup) and never passes it on unchecked.
- **Fable 5.2 (consult)**: an Agent call with `model: "fable"` (`claude-fable-5-2`), `effort: "high"`, one short
  consult that ends when it answers. **Only when the coordinator is highly uncertain** (below). Send it the code,
  files and evidence, not your conclusion.
- **GPT-6.1 Sol (Codex, via `sol-run`)**: long run → fail → fix loops with a checkable finish condition (tests, builds,
  difftests, engine debugging, bisects), competing attempts on a bug Sonnet failed twice, adversarial tests against
  Sonnet's card and engine code. Effort: medium; high for debugging and reviews; xhigh/max for competing attempts on
  hard bugs. Unchanged (JD, 2026-12-19).
- **Every Agent call passes `model` and `effort` explicitly.** No subagent default is set: `CLAUDE_CODE_SUBAGENT_MODEL`
  was removed from both settings files (JD, 2026-11-09) because it overrode the `model` passed on Agent calls, so
  Haiku requests ran as Sonnet.

**Decision procedure** (first match wins): (1) irreversible or high blast radius → JD signs off on the coordinator's
plan; (2) ambiguous requirements, a design trade-off, competing options or agents disagreeing → the coordinator
decides, and consults Fable only if it is still highly uncertain after reading the evidence; (3) read-only "where / what
/ how many" → Haiku; (4) mechanical, exact spec, one file, small diff → Haiku; (5) many run/fail/fix iterations with a
machine-checkable finish → Sol; (6) everything else → Sonnet. A task that fits nothing is under-specified: write its
finish condition first.

**Consult Fable only when the coordinator is highly uncertain** (JD, 2026-12-19: "only do the consult if there is
high uncertainty from opus"). High uncertainty means: it cannot choose between options after reading the evidence;
evidence conflicts and it cannot explain why; or the next step would be a guess. No consult is mandatory: plans, rule
and config changes, swap and package proposals, below-Full cards, surprising sim deltas, tricky Oracle text, a
multi-step task being done, and every diff are all the coordinator's call. In this repository the places where
uncertainty most often arises are reading a swap breakdown beyond the `delta` line, a sim delta that contradicts
`FINDINGS.md` or the recorded baseline, and modelling a card with replacement effects, layers or stack timing. Never for
routine edits, status updates, searches or log reading. No diff gets an automatic Fable review.

**Review chain**: the coordinator checks every result before it merges. Haiku's work → coordinator; Sonnet's → Sol
(adversarial tests) → coordinator; Sol's → Sonnet → coordinator; high-risk → coordinator → JD. The coordinator reads the
diff and re-runs the checks itself before merging (next section). No agent is the last check on its own work.
Escalation: Haiku fails → Sonnet; Sonnet fails twice → Sol competing attempt; both fail → Fable root-cause consult (that
counts as high uncertainty); Fable unsure → JD.

**Handoffs** state GOAL, SCOPE (files allowed to change), DONE WHEN (a command and its expected result), CONSTRAINTS
(minimal diff, no new deps without asking, no destructive git), and end with "Write your results to
/tmp/handoff/<name>.md and reply with only that path." Never give two workers overlapping files.
**Card-touching briefs** (any that involves choosing, ranking or checking cards) tell the worker to follow the
"Card recommendations" steps and to end its handoff with a `KB:` section naming the queries it ran; a worker's card
claims are relayed to JD only with its `KB:` line. They also carry the rule "Judge cards and packages on strategy,
never on engine work" (below).

- **Sol launches** go through `~/.claude/bin/sol-run` (see ROUTING.md §3), never a hand-written `codex exec` or an
  interactive `--kind codex` agent. Only if `~/.claude/bin/sol-run` does not exist on this machine (cloud sessions):
  `setsid timeout -k 60 4h codex exec ... < /dev/null > log 2>&1` as a background job, and check at 90 seconds that
  the log shows the codex `session id:` header.
- **An agent is open no longer than its work needs** (JD, 2026-11-01: "My usage is completely getting eaten up"). A
  Sol worker's loop is its work; it ends when its finish condition is met or it is blocked. **Sims stay with the
  coordinator** (JD, 2026-11-08): no agent, Sol included, runs deck sims or waits on them. An agent writes code or a
  queue script and stops; the coordinator runs the queue as a background script with a watcher on its "all done"
  line, and a new short agent reads the outputs and writes the results. An agent whose work is done or blocked
  reports and ends; resume it only for a short follow-up. Never keep an agent open as a monitor.
- **When Sol is out of usage** (JD, 2026-11-23): the run ends with `SOL EXIT 1` and its log has a "…hit your usage
  limit… try again at <date>" line (the log writes "You’ve" with a typographic apostrophe: search for `hit your usage
  limit`; it can happen at any point in a run). Do not wait for the reset and do not skip the step: give the same brief
  to a fresh Sonnet agent (`model: "sonnet"`, `effort: "high"`), a new instance and never the author of the code under
  test, with the same scope, finish condition and handoff path; a review or adversarial-test pass opens with "You are
  an independent adversarial reviewer, not the author". The coordinator's final check stays and notes which pass was
  Sonnet's. Tell JD in the next report that Sol was out of usage and who did the work. A competing attempt on a bug
  Sonnet failed twice is not handed back to Sonnet: it goes to a Fable root-cause consult (JD, 2026-11-23, then
  2026-12-19). Full rule: ROUTING.md §3.

## Checking subagents' work

A subagent's report is a claim, not a result. Before treating delegated work as done, or reporting it to the user:

1. **Read the diff** the agent made (`git diff` / `git show` in its worktree or branch), not only its summary.
2. **Re-run the checks yourself**: the tests the change needs ("Run only the tests a change needs", under the memory cap below), plus any test,
   difftest or sim command the task names. Don't rely on the agent's "all tests pass".
3. **Spot-check the claims**: for card code, compare the behaviour with the card's Oracle text; for numbers, open
   the output files the agent cites.
4. **Merge only after the checks pass.** If something is wrong, send it back with the failing output (or fix it),
   and tell the user what was found.

Agents work from brief files (`code/rust/agents/RULES.md`, `code/rust/agents/<task>.md`), keep a handoff file, and report in
15 lines or fewer with details in `code/rust/agents/report-<task>.md`.

## One engine branch at a time

Only one open branch at a time changes the engine (`code/rust/crates/sim-core/src`). A git hook refuses the commit that
would open a second one (`code/scripts/engine-guard/`; `install.sh` sets it up once per machine, `--check` checks it).
- **When refused, also overnight:** continue the work in the open branch (or stack on it, or wait for it to merge).
- **A second branch** needs a one-page plan (why a split is needed, the order, the shared pieces and which branch builds
  each first; an `engine-plan` block, format in `~/.claude/bin/plan-approve --help`), one independent review
  (`<plan>.review.md`), then JD's click on `~/.claude/bin/plan-approve <plan.md> <branches>`, with one
  `--together a,b` for each `together:` line of the plan. An overnight go-ahead does not cover a new split.
- **A small deck PR** that also touches the engine needs an exception, also JD's click:
  `~/.claude/bin/plan-approve --exception <branch> "<reason>"`.
- Each engine branch gets one review and one round of fixes. Tell JD when one has been open more than two days.
- Type the command as `~/.claude/bin/plan-approve`, never another way; never edit its records or skip the hook.
- **Limits:** this stops forgotten steps, not a deliberate bypass. It sees only branches checked out in a worktree, and
  does not cover commits git makes without running the pre-commit hook (clean merges, cherry-picks and reverts,
  `git am`, rebases) or `gh api`.

## Running heavy commands

Run every sim, Rust example and test binary under a memory cap, so a runaway can't take VS Code down with it:

```
systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=0 <command>
```

Exit code 137 means the cap was hit: treat it as a memory bug, not a flake.

## Run only the tests a change needs

(JD, 2026-12-22: "only run what tests are needed".) Before a merge, run the tests the change can reach, not the whole
suite by default. `code/scripts/test-select` decides, never a guess or a grep; CI uses the same script.

    code/scripts/test-select          # what this branch needs, and why
    code/scripts/test-select --run    # run it (memory cap included)

- `cardgen`, `practice`, `sim-cli` or `code/data/knowledge/`: every test of the crates the change can reach. `sim-core`: everything,
  because every crate depends on it. Deck lists: the test binaries that read them. Only rule files, or documents no test
  reads: nothing. Cargo files, scripts, CI, other data, or anything unclear: everything.
- Stacked branches are tested once, on the last one with the others merged in, then merged in order.
- Timing is unchanged: once, right before the merge, not while working. Report the mode it chose and what was not run.
- CI is off unless `gh workflow list --all` shows it active (off on 2026-12-22): then this run is the only check.
- How it decides, and what it cannot catch: `documents/test-selection.md`.

## Keep the drive from filling

(JD, 2026-11-23: the root volume reached 100% and halted builds, tests and agents mid-run.) Every worktree has its own
`code/rust/target`, and a release build is 40-90 GB: about 25 worktrees held over 1.2 TB.

1. **Check before you build.** Before creating a worktree, or starting a build, a test run, a sim queue or a batch of
   agents, run `df -BG --output=avail /`. Start only if free space is at least 100 GB plus 60 GB for each new
   `code/rust/target` that will build at the same time (yours and any already building): about 400 GB for the usual 4-6.
   Short of that, free space first (rules 2-4) or run fewer at once. Below 150 GB: start nothing new and tell JD;
   running jobs may finish unless a write fails. Agent briefs that build say to run this check first and to report
   instead of building when it fails.
2. **Remove build directories when done.** Delete a worktree's `code/rust/target` when its PR is merged or abandoned; an
   adversarial copy deletes its target once its review is written. Reuse the open worktree for follow-up fixes to the
   same branch. Before `git worktree remove` on a merged worktree, check `git status --short --ignored`: it must list
   only `code/rust/target/` and regenerable views (no `code/data/saves/`, `.jsonl`, reports or logs), because ignored files are
   deleted with the tree. Then run `git worktree prune`.
3. **Scratch space belongs to its author.** A `CARGO_TARGET_DIR` or cache directory (for example
   `~/.cache/<name>-target`) that an agent or session creates is deleted by it when its work ends; briefs that set one
   say so. Trace sets, gate recordings (`/tmp/handoff/gates`) and logs under `/tmp/handoff` are removed by their author
   once the PR they support is merged and their results are logged (decisions log, FINDINGS or the PR text).
4. **Making room.** You may delete regenerable build output: a `code/rust/target` or `~/.cache/*-target` that no running
   session, agent or queue uses (check `pgrep -af 'cargo|rustc'` and the worktree's owner). Never delete source,
   branches, unmerged work, `code/data/saves/`, sim or LLM outputs, the main checkout's data, or another author's logs and
   recordings without JD's yes. Tell JD what was deleted and how much was freed.
5. **A full disk is not a test result.** "No space left on device", an empty or truncated log, a missing handoff or gate
   file, or exit 101 with no test counts is an infrastructure failure: stop, free space, and re-run the failed step. If
   the re-run gives link or "file truncated" errors, delete that target and rebuild. Check `git status` for files the
   failed write truncated. Never report a result from a run that overlapped a full disk; tell JD which runs were lost.

## Commit results, not run output

(JD, 2026-12-08.) Raw run output (`analyze-*.txt`, `pkg-*.txt`, `*.rc`, `*.err`, `nohup*.txt`, logs, `*.tsv.gz`,
`*.jsonl`) stays untracked: write it under the main checkout's `code/data/saves/<date>-<deck>/` (outside any worktree; not
`/tmp/handoff/`, which is cleaned when a PR merges), and put the command, summary numbers, noise band and why into
`documents/audit/<deck>/FINDINGS.md`. Briefs, handoffs and reports of a finished agent task are removed from `code/rust/agents/`
when its PR merges, and a swap proposal or design doc under `documents/` likewise, unless data, source, a ledger or a
rule file still cites it (the PR text and `decklists/CHANGELOG.md` are the record). Anything removed is in git history
(`git log --diff-filter=D -- <path>`). Full rule: `AGENTS.md`, "Commit results, not run output".

## Engine PRs leave the shared docs to one docs sync

(JD, 2026-12-12: six engine PRs, #485-#490, several stacked, conflicted again after every merge, always on the same lines: the deck status paragraphs in `documents/engine-support.md`, the end of `documents/engine-limits.md`, the "Engine facts" counts in `FINDINGS.md`, the tail of `code/data/card_overrides.toml` and the probe-test lists.)

- **When it applies.** An engine or card-code PR is one that changes `code/rust/` or `code/data/card_overrides.toml`. The rule applies when two or more of them will be open at the same time: every PR of the plan, and any such PR opened while another is open. A PR open alone may edit the docs below; if another opens before it merges, only the new one leaves them out.
- **What they leave out.** Those PRs do not edit `documents/engine-support.md`, `documents/engine-limits.md` or any `documents/audit/<deck>/FINDINGS.md`. The PR text carries it instead: each touched card's engine status, each proposed limit and ticket with its id, any count or drift, and JD's word and date when he accepts a limit. Handoffs and reports are deleted when the PR merges, so the PR text must be complete. During a batch this replaces the line in `engine-limits.md` that the ledger changes the day a limit is proposed, and "update current documentation" in AGENTS.md.
- **Ids.** A PR's limit and ticket ids use a prefix that is not in `engine-limits.md` on main or in another open PR's text; check both before writing it.
- **The docs sync.** When the last PR of the batch merges (earlier if JD asks), the coordinator opens one docs-sync PR from main. It enters the merged PRs' statuses, limits, tickets and accepted dates, and recounts every below-Full count with `code/scripts/cardgen audit --mine` on main. It writes "accepted" only where JD's word and date are recorded; everything else is "proposed, not accepted". It is reviewed and tested like any PR.
- **Shared code files.** In `card_overrides.toml` a PR adds its new entries as one section headed `# --- <branch>`; a card that already has an entry is edited in place, never given a second table. In the `practice_*_probe.rs` lists a PR adds or removes only its own rows.
- **Branches and merges.** Open each PR against `main`; base it on another PR's branch only when it needs that branch's code, and then it merges after it. PRs merge one at a time. Merge `origin/main` into a branch once, just before it merges, not after every merge. Resolve: keep both sides' new override sections and ledger lines; regenerate `cards.json` and `decks.json` with `cardgen export` instead of hand-merging them; for a probe list, run that probe test and follow its NEW GAP and NO LONGER FOUND lines. Then run the tests the change needs before it merges (CLAUDE.md, "Run only the tests a change needs"). A deck-key rename merges after the batch.
- **Deck-list PRs** (JD's swaps) still add their `decklists/CHANGELOG.md` and `FINDINGS.md` entries, and a sim run is still logged in the deck's `FINDINGS.md` in the same PR. While a batch is open, a list PR leaves the engine-status paragraph and below-Full counts to the docs sync and puts them in its PR text; if it is open when the sync opens, it merges first.

## Opponent tiers

Each of JD's decks is simulated only against the opponent tiers listed for it in `code/data/my_decks.toml` (`tiers = [...]`,
also exported to `code/data/decks.json`). The seven live decks:
- molecule_man t4-t5 (colourless Eldrazi ramp list, registered 2026-12-11 as `ulamog` with Ulamog, the Infinite Gyre as commander; Molecule Man since 2026-12-14, Ulamog in the 99; renamed to `molecule_man` 2026-12-17, and `--deck ulamog` is now refused);
- noctis t3-t4 (Noctis, Prince of Lucis Esper artifact-recast list, Bracket 4, W/U/B: every artifact cast once from hand and once from the graveyard; since 2026-12-17 this is the old Emet-Selch deck rebuilt around Noctis; the key was `emet_selch` 12/05-12/17 (the Dimir spells engine, registered 11/26 as a UB sacrifice and recursion list), `thraximundar` until 12/05 and `marchesa` until 12/03; `--deck emet_selch` is now refused and `--deck marchesa` gets the generic unknown-deck error);
- tymna_esior t5-t6 (Tymna and Esior W/U/B enchantment and Replenish list, Bracket 5, since 2026-12-08, tiers still placeholders; this key was `tymna_thrasios` until 2026-12-09, and `--deck tymna_thrasios` is now refused);
- garth t4-t5 (Garth One-Eye W/U/B/R/G Treasure and blink list, Bracket 4, with two Commander-banned cards under JD's house rule; registered 2027-01-01 in place of the Korvold deck; tiers are a placeholder);
- lurrus t4-t5 (Lurrus of the Dream-Den sacrifice-loop and drain list, Bracket 5, every card black or colourless; since 2026-12-28 this is the old Mikaeus deck's list and plan with Lurrus as commander and Mikaeus, the Unhallowed in the 99. The W/B sacrifice-lock and edicts list that had the key 2026-12-17 to 2026-12-28 (Bracket 3, t3-t4) is the test seat `lurrus_edicts_retired`; its key was `noctis` 12/16-12/17 and `thraximundar` 12/11-12/16, and `--deck thraximundar` is now refused with a pointer to `lurrus`);
- captain_sisay t3-t4 (Captain Sisay Bracket 3 legends toolbox list, Bracket 3 and tiers t3-t4 since 2026-12-19 (it was Bracket 4, t4-t5); since 2026-12-20 Captain Sisay is the commander and Emiel the Blessed is in the 99; the key was `emiel` 12/08-12/20 (`--deck emiel` is now refused with a pointer to `captain_sisay`) and `trostani` until 2026-12-08 (`--deck trostani` gets the generic unknown-deck error));
- vren t3-t4 (Vren, the Relentless U/B control list with Polymorph effects and three giants, Bracket 3; registered 2026-12-30, built from the broken-up Loot and Arzakon decks; tiers are placeholders).

Keys that are no longer in `code/data/my_decks.toml` (retired, not simulated; a retired list that remains is a test seat only,
and the card code stays in the engine):
- korvold was t4-t5 (Korvold, Fae-Cursed King B/R/G Treasure and sacrifice list, Bracket 4, registered 2026-12-30), retired 2027-01-01 (JD replaced it with `garth`), list kept in `decklists/pool/retired/korvold_retired.md` (not a test seat); `--deck korvold` is now refused with a pointer to `garth`. The pool deck `korvold-jund-sacrifice` (t3) is a different deck and stays;
- loot was t4-t5 (Loot, the Pathfinder R/G/U Dragons, Treasure and blink list, Bracket 4; the key was `zirda` 12/19-12/27, and it took the slot of `scion`), retired 2026-12-30 (JD broke the deck up; its cards went to `korvold` and `vren`), list kept as test seat `loot_retired`; `--deck loot`, `--deck zirda`, `--deck scion` and `--deck urdragon` are now refused;
- arzakon was t4-t5 (Arzakon Bracket 5 five-colour Doomsday list, registered 2026-12-14 as `garth`; the key was `garth` until 2026-12-16), retired 2026-12-30 (JD broke the deck up; its cards went to `korvold` and `vren`), list kept as test seat `arzakon_retired`; `--deck arzakon` is now refused (the key `garth` is live again since 2027-01-01, for another deck);
- mikaeus was t4-t5 (Mikaeus, the Unhallowed mono-black sacrifice and drain list, registered 2026-12-11; the key was `bontu` 12/11-12/19 while Bontu the Glorified was the commander), retired 2026-12-28 (JD merged it into `lurrus`), list kept as test seat `mikaeus_retired`; `--deck mikaeus` and `--deck bontu` are now refused with a pointer to `lurrus`;
- jin_gitaxias was t4-t5 (Jin-Gitaxias, Progress Tyrant mono-blue artifact and infinite-mana list; the key was `karn_reforged` until 2026-12-21), retired 2026-12-27 (JD broke the deck up: its real cards replaced proxies in six other decks, and no deck replaces it), list kept as test seat `jin_gitaxias_retired`; `--deck jin_gitaxias` and `--deck karn_reforged` are now refused;
- sheoldred was t3-t4 (band 2), gix was t4-t5 (registered 12/01) and karn_gilded was t4-t5: all three retired 2026-12-11 (JD; the four-deck reshuffle; their lists remain as test seats);
- yshtola was t5 (band 1);
- the Cali Arzakon deck was t5 under the key `arzakon` (Arzakon artifact combo, a Cali Commander list since 11/13; that key was `kyodai` until 11/23 and `thanos` until 11/22, and `--deck kyodai` and `--deck thanos` get the generic unknown-deck error; the deck was replaced in place on 11/29 by `tymna_thrasios`, now `tymna_esior`; the key `arzakon` was live again 2026-12-16 to 2026-12-30 for the Arzakon Doomsday deck listed above);
- yoshimaru was t4-t5 (Yoshimaru and Tymna blink deck, registered 11/21; it replaced thrasios);
- ghave retired 11/02;
- cloud retired 11/21 (JD; its Equipment package moved into the yoshimaru deck); veyran retired 11/01;
- scion_retired retired 10/30 (test seat only);
- scion was t5 (Scion of the Ur-Dragon Dragons list, key `urdragon` until 12/06), retired 2026-12-19, list kept as test seat `scion_dragons_retired`;
- thrasios retired 11/21 (the Tymna/Thrasios Doomsday list);
- aragorn retired 11/15 (Kefka and Sauron had been merged into it, both keys retired 11/06);
- karn retired 11/05; Avery's alela and galadriel no longer tracked 11/06.

`--pool all`, `--all-decks`, `--analyze`,
swap runs and `searchtest` use only those tiers; `--deck X --pool tN` outside them is refused. Report averages over
the deck's own tiers (label them, e.g. "over t1-t3"). Use `--any-tier` only when JD asks for it. `--calibrate` is unchanged.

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

## Loose profile only

Sims run the **loose** interaction profile only (JD, 2026-10-19): loose opponents counter and remove more freely, the
more interactive table and the worst case for JD's decks. It is the CLI default (`--profiles` defaults to `loose`, and
`swaptest` uses it too); don't pass `--profiles conservative,loose` or `--profile conservative` unless JD asks for it.
Report one number per tier.

## Swap tests explain themselves

`--swap` (and every package test built on it) runs with the paired breakdown by default (`--no-explain` turns it
off): before the run, the model status of each swapped-in card (Full ... Unmodeled, WARNING on Partial/Unmodeled);
after it, the swapped cards' drawn / cast / average round / stuck-in-hand numbers for both lists, and the game
shape (win, survival, how it wins and dies, plan timing, commander removals, mana and hand at turns 4 and 8). It
costs no extra games and the `delta` line is unchanged. Never pass `--no-explain` for a deck decision. After every
run, update `documents/audit/<deck>/FINDINGS.md`, the deck's living list of strengths and weaknesses and what was tested
(with why it helped or not), and tell JD the why along with the number.

## Check every swap before proposing it

Before you propose a card for one of JD's decks (or test, model or buy-advise it), check all three, and say so:

1. **Commander legality**: `legalities.commander` must be `legal` (Scryfall: `code/data/scryfall_cache.json`, or
   `https://api.scryfall.com/cards/named?exact=<name>`). Banned or not legal: don't propose it (Primeval Titan,
   10/18).
2. **Colour identity**: the card's `color_identity` must fit the deck's `ident` in `code/data/decks.json` (Lurrus is W/B; Noctis is W/U/B; Molecule Man is colourless; Captain Sisay is G/W; Garth is W/U/B/R/G; Vren is U/B).
3. **The cut is in the current list**: fetch origin/main first and check the card out is in that deck's `cards` in
   `code/data/decks.json`; FINDINGS files can name cards that have since left.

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

Claude Code hooks (`.claude/settings.json`, `code/scripts/hooks/kb_guard.py`) add a reminder to card questions and, when the
turn ends, check once for a KB query and a closing `KB:` line. The check runs after the answer was shown: if it asks for
a correction, post one that says what changed, ending with the `KB:` line. Details of the check:
- Only queries made in this session or by Agent-tool subagents count; queries by herdr or Sol workers do not (they run
  elsewhere), so a coordinator that relays a worker's card claims runs `find --name NAME --full` itself (step 4).
- On a prompt the hook classes as strong, `KB: not applicable` is rejected; on a weak one it is rejected when the answer
  names a catalog card of two or more words. Opt-outs are logged (`kb_guard.py report` summarises them).
- A handoff brief is exempt: its prompt names `/tmp/handoff/` and has `GOAL:` or "write your results to
  /tmp/handoff/..." (or is over 4000 characters with `GOAL:`). Follow-up messages to a worker repeat the path, or they are
  checked like any prompt.
- The check waits while background work started for the question is still running, and warns once, not on every later
  turn, when a question ends without the KB. Sessions started before the hooks existed need a restart.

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
