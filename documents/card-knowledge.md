# Card knowledge base

The approach for giving an agent as close to the entire Magic: The Gathering card catalog as context as is physically
possible when it makes a card or strategy decision for JD's decks. Status of each phase is in
[Status](#status); the card pipeline the simulator itself uses is in [`cards.md`](cards.md).

## Goal

**When JD asks for a recommendation (a swap, a cut, a buy, a package, "what should this deck be doing"), the agent
has as close to the whole catalog as context as it can: every Commander-legal card that could matter, with its
rules text, roles, popularity, legality, and what this repo already knows about it.**

The catalog (about 30,000 Oracle cards) cannot literally sit in context: as full text it is millions of tokens, and
even one compact line per card is on the order of a million. So the goal is met by layers. The agent always holds a
compact view of the whole catalog and pulls full detail for any card on demand. It never decides from memory
alone, and it never skips the sim.

| Layer | What the agent holds | Size | Command |
|---|---|---|---|
| 1. Catalog map | Whole catalog summarised: counts by colour identity, role, creature type, keyword; bans and Game Changers; known combos | about 3k tokens | `cardgen map` |
| 2. Deck digest | Every Commander-legal, in-identity card that clears a per-role cap, one line each, with roles, a rules-text gist, popularity and flags | about 40k tokens per deck | `cardgen digest --deck X` |
| 3. Card detail | Full Oracle text, roles and their evidence, engine model status, which decks use it, `FINDINGS.md` hits | per card | `cardgen find --name N --full` |
| 4. The sim | Paired swap-test evidence | per test | `commander-sim --swap` (existing) |

Layers 1 and 2 give breadth: the agent knows what exists. Layers 3 and 4 give correctness: exact wording, then
measured evidence. A digest line is a compressed view, so an agent working from digests can judge a card's role and fit
but will not catch subtle Oracle interactions until it reads the full text. Every card on a final shortlist therefore
gets layer 3 before it is proposed.

## How an agent uses it

The working steps are the section "Card recommendations: use the card knowledge base" in `CLAUDE.md` and `AGENTS.md`
(the same text in both, apart from the Claude hook paragraph). In short: read the map, read the deck's digest (header first), query `find` for what the digest
trimmed, read `find --name NAME --full` before proposing a card, run the swap checks and put a `--swap` test in the plan JD approves, and
say which digest and data date the answer used, as the closing `KB:` line (Claude Code hooks check for it; see the
"Card recommendations" section for the forms and `code/scripts/cardgen` for the invocation).

| Command | What it gives | Writes |
|---|---|---|
| `cardgen bulk-sync` | the catalog (`code/data/knowledge/oracle.json`) | `oracle.json`, `oracle.prev.json` and the untracked `sync.lock` |
| `cardgen roles --rules` / `--merge` | the role table (`roles.json`), rules and merged with the LLM answers | `roles.json` beside the catalog it read (in a worktree without its own catalog, the main checkout's) |
| `cardgen map` | the whole-catalog summary (`map.md`) | `map.md` (also with `--stdout`) |
| `cardgen digest --deck KEY` | one line per candidate card (`digests/KEY.txt`) | the digest file (also with `--stdout`) |
| `cardgen find ...` | any slice of the catalog, with engine status, deck usage and FINDINGS hits | nothing |

Keeping it fresh is the weekly job ([The weekly job](#the-weekly-job-phase-6): `bulk-sync`, `roles --rules`, `roles
--merge`, the LLM stage, `map`, `digest`, a report), which JD has installed; by hand it is the same commands. A recommendation
session never runs `bulk-sync`, `roles` or `export`; a refresh is its own step that JD approves.
`map` and `digest` write only their gitignored views.

## Where the data lives

Everything is under `code/data/knowledge/` (override with `CARDGEN_KNOWLEDGE_DIR`; a worktree without the directory falls
back to the main checkout's). Generated data is gitignored except what cannot be regenerated.

| File | Tracked | Content |
|---|---|---|
| `oracle.json` | no | Every catalog card as a slim record, from Scryfall's Oracle Cards bulk file (a gzip file of JSON Lines, read with `flate2`) |
| `oracle.prev.json` | no | The previous sync, for the weekly diff |
| `sync.lock` | no | Which bulk file `oracle.json` was built from: `bulk_updated_at`, `count` and `fnv1a64` (FNV-1a-64 of the `cards` array text). A cross-check: the bulk `updated_at` is also in `oracle.json`'s meta, and a missing lock is rebuilt from the file |
| `roles.toml` | yes | Role taxonomy: the shared rules block, cross-role conventions, and per role an id, a one-line definition, role-specific clauses and a guard regex (the prompt text is built from all but the guard), `keep_rule` |
| `roles_overrides.toml` | yes | Hand role sets, highest precedence |
| `deck_invariants.toml` | yes | The counts each deck's plan relies on, read by `cardgen census` ([Slot rule](#slot-rule)) |
| `roles_gold.toml` | yes | About 150 hand-labelled cards, the precision standard |
| `llm_roles.jsonl` | yes | Local-LLM classification cache: the only non-reproducible input |
| `llm_roles.pending.jsonl` | no | Rows from the scheduled job not yet reviewed; `roles --merge` ignores them unless given `--pending` |
| `roles.json` | no | Merged roles per card |
| `map.md`, `digests/`, `reports/` | no | Generated views and weekly reports |

`code/data/scryfall_cache.json` (the engine's small, tracked, name-keyed cache) is unchanged. The bulk record is a strict
superset of the cache record, so any catalog card can go through the existing autotag, DSL and audit code to get a
predicted model status without a second parser.

## Design decisions

**Slim record.** The cache's 15 fields stay byte-compatible; the bulk record adds `oracle_id`, `edhrec_rank`, `usd`,
`released_at`, `set`, `rarity`, `reserved` and the meld/face extras. `set` and `released_at` describe Scryfall's chosen
printing, not the first printing; new-card detection uses an `oracle_id` diff. Tokens, emblems, art cards, schemes,
planes, vanguards and the memorabilia `front_card` layout are dropped, and so is any card whose type line (or a
face's) starts with `Token`, `Card` or `Dungeon` (Role tokens that have a card layout, helper cards such as
Experience, Dungeons), and a repeated `oracle_id`. Digital printings are **not** dropped: Scryfall
picks one representative printing per card, and for many paper staples (Mind Twist, Lotus Petal, Badlands) it is a
Masters or Remastered set flagged `digital`, so dropping them would lose over a thousand Commander-legal cards. Banned
and not-legal cards are kept so "why can't I play X" answers correctly, but `find` and `digest` default to legal
only. Faces are searched by every face name and text;
nothing branches on layout names except the drop list.

**Index.** Typed serde load of `oracle.json` into an in-memory index (identity bits, cmc, type flags, a lower-case
search string, a role bitset). Every query is a linear scan, milliseconds for 30k cards. The only dependency added
is `flate2` (already in the lockfile through `ureq`), because Scryfall serves the bulk file as a plain gzip file, not
with a `Content-Encoding` header; `ureq` and `fancy-regex` were already in `cardgen`.

**Roles.** Thirty-two roles, some with sub-tags ([Role ids and sub-tags](#role-ids-and-sub-tags-2026-12-22)), defined
in `roles.toml`, separate from the engine's tag vocabulary in `sim-core`.
A card gets a role only for a main or repeatable effect, at most four, ordered by prominence. Rust rules over Oracle
text decide most roles. The local LLM proposes roles only for cards the rules cannot fully read, and each role it
proposes must cite an Oracle line and pass a textual guard for that role. Precedence: hand override, then rule-certain
roles, then the LLM's guarded roles together with the rules' non-certain roles. The merge is add-only (the LLM never
removes a rule role), and every role's `llm_add` is off until its additions are audited, so today the merged table
uses nothing from the LLM (every assignment is the rules'). Every disagreement is reported.

**Digest.** One `|`-separated line per card (`Name|cost|type|roles|gist|flags`), at most 160 characters. The gist is
the Oracle line cited as evidence for the primary role, never LLM-written prose, so it cannot be a hallucination.
Sections: the deck's own cards; per-role top cards by EDHREC rank (caps keep a five-colour deck in budget); a synergy
section for subtypes the commander's text names; cards new since the last sync; unranked cards. `--role R` lifts that
role's cap and pages through the rest.

**Local LLM.** The production model is the dense Qwen3.6-27B-Q5_K_M, thinking off (32K context, no internet), behind
llama.cpp's OpenAI API. Requests use temperature 0, a fixed seed and a JSON schema that constrains roles to the
taxonomy; ten cards per request. The
prompt is fixed and versioned. Output is validated (ids, vocabulary, cited line, guard regex), retried once as a batch
and once per card, and a card that still fails keeps its rule roles. Results are cached by a hash of the normalised
card text, the taxonomy version, the prompt version and the model id, so reruns are cheap and diffs reviewable.

**Weekly job.** A systemd user timer (a cron equivalent that survives missed runs and tracks units in git) runs a
script that builds from a separate clone of origin/main, syncs the bulk file only if `updated_at` changed, refreshes
roles, runs the LLM stage, regenerates the map and digests, and writes a report. It starts the dense Qwen3.6-27B server
only if none answers on port 8080 and the GPU is free, and stops it only if it started it. It never commits, pushes, edits a
tracked file, runs a sim, proposes a swap or merges pending LLM rows. JD installed the timer by hand. Details:
[The weekly job](#the-weekly-job-phase-6).

## Acceptance

Each phase has command-level checks (below). They are what the adversarial review tries to break.

| Phase | Check |
|---|---|
| 1 | `bulk-sync` yields 25,000 to 40,000 cards, none a token, and every card in `code/data/scryfall_cache.json` present; a second run reports "up to date" and downloads nothing; `slim_bulk` agrees with `slim` on the 15 cache fields; a corrupt `--from-file` exits non-zero and leaves `oracle.json` byte-identical; peak memory under 2 GB |
| 2 | `find` returns the right cards for each filter and never an off-identity or already-in-deck card under `--deck`; back-face names resolve; a bad regex exits non-zero; a full scan under 1 s |
| 3 | `roles --rules` is byte-deterministic; hand-tag recall at least 0.95; gold precision at least 0.90 and recall at least 0.85; bait cards get no guarded role; schema-valid after retries at least 99%. The merged gate (`roles --validate --stage merged`: routed F1 of the merged table not below the rules alone) can only tie or fail on the tuning and regression gold, because the rules score 1.0 there by construction and an add-only merge can only add false positives; the blind set is where it was meant to run, and the LLM-stage check is the audit of its additions (a follow-up). With `llm_add` off for every role it ties, prints that the merged stage equals the rules stage, and passes |
| 3b | `map.md` under 32 KB; the five-colour digest under 200 KB; every digest line has six fields and at most 160 characters; two runs byte-identical |
| 4 | `find` shows model status, deck usage and `FINDINGS.md` hits; a card not in `cards.json` never shows `Full`; status agrees with `cardgen audit` on 20 sampled cards |
| 5 | `CLAUDE.md` and `AGENTS.md` carry the same workflow section; this document is linked from `cards.md` |
| 6 | The three failure scenarios (server already running, GPU busy, no network) leave the working tree and previous outputs untouched; a run with nothing new exits 0 and says there are no new cards; a ban injected into `oracle.prev.json` for a card in JD's decks leads the report's Action needed |

## Catalog facts that shape the later phases

Found while building and reviewing phase 1, on the 2026-11-21 bulk file (39,356 records; 35,113 kept: 32,643 legal,
83 banned, 2,387 not legal).

- **Names are not unique.** 15 names are shared by two or more kept cards (Un-card variants, plus pairs such as Pick
  Your Poison, Red Herring and Fast // Furious). The `find` index maps a name to a list of cards, prefers a
  Commander-legal one, and shows all under `--legal any`.
- **An exact full name beats a face name.** About 25 face names (27 before name folding) equal another card's full name, mostly the `prepare` layout
  (Emeritus of Conflict // Lightning Bolt) and split cards. `find --name "Lightning Bolt"` returns Lightning Bolt first,
  and roles and digests never credit a `prepare` card as the spell it names.
- **Fields are absent, never null.** `mana_cost` is absent on 493 records and `oracle_text` on 896 (the text is on
  the faces); `power`, `toughness`, `loyalty`, `edhrec_rank`, `usd`, `produced_mana`, `card_faces` and the meld fields
  are absent when they do not apply. Face `colors` is on only 986 of 1,797 faces, so identity comes from the
  top-level `color_identity`.
- **Meld.** Seven meld results exist, all Commander-legal. They carry `all_parts_meld` and `meld_parts`, and `find`
  excludes them by default. Meld is matched by id or name because `all_parts` ids are printing ids.
- **Digital printings are real cards.** Scryfall's one representative printing per card is a digital Masters set for
  many paper staples, so the `digital` flag says nothing about playability; Commander legality does.
- **Names are matched folded.** `find` compares names, face names, `--name-contains` and deck lists after a fold:
  lower case, accents and combining marks dropped, every apostrophe a plain `'`, `Æ`/`Œ`/`ß` spelled out. So `Anduril`
  finds Andúril and a deck list may spell a name either way. Hyphens, commas and spaces stay, so folding creates no new
  shared names.
- **A deck's identity is a ceiling.** Under `--deck`, `--ident` may only narrow it. `Index::search` is the one place
  that applies the ceiling, the deck's exclusions and the filters, so the digest cannot re-implement it.
- **`find --json` is a contract.** One row shape, `oracle_text` is the joined text, keys are only added, never
  renamed or removed, and consumers ignore unknown keys. A cut page, a named card removed by the filters and
  unresolved deck names are reported as notes (stderr for JSON), never silently.
- **Worktrees.** A worktree falls back to the main checkout's store when its own `oracle.json` is missing, whether or
  not its `code/data/knowledge/` directory exists (it usually does, for the tracked role files; nothing relies on it).
- **`sync.lock` is untracked** (JD, 2026-11-22): every new bulk file rewrote it, which conflicts with a weekly job that
  must not edit tracked files. The bulk `updated_at` is in `oracle.json`'s meta and in the weekly report. A missing lock
  is rebuilt from a whole `oracle.json`, so the merge that untracks it (it deletes the file) costs nothing. Two concurrent
  `bulk-sync` runs can still pair one run's oracle with the other's lock; it heals on the next run, and the weekly job
  holds a lock of its own.

## The weekly job (phase 6)

`code/scripts/knowledge-weekly.sh`, run by the systemd **user** timer `code/scripts/systemd/knowledge-weekly.timer` (Sunday 04:00,
`Persistent=true` so a missed run happens at the next start, a small random delay) through
`code/scripts/systemd/knowledge-weekly.service` (`RuntimeMaxSec=4h`, `MemoryMax=24G`, `Nice=10`, idle disk priority, `ExecStopPost=` for the server cleanup). Nothing
installs it: JD does (below). JD's decisions of 2026-11-22: Sunday 04:00, the LLM stage on the dense Qwen3.6-27B (thinking
off), `sync.lock` untracked.

**Stages.** Each is recorded `ok`, `skip` or `fail` with its time and a reason, in the report. One failing never changes
the published files and never stops the report.

**Staging.** Stages 2 to 6 never write into the published directory while they work. Each builds its outputs in a per-run
staging directory (`~/.cache/commander-sim-knowledge/staging/RUNID/STAGE`, with the catalog and the tracked role files
linked in, `CARDGEN_KNOWLEDGE_DIR` pointing at it) and the script renames them into `code/data/knowledge/` only after the
whole stage succeeded: the bulk file with its previous copy and lock, the rules and the merge together, the map with
every digest, the report. A failed or killed stage leaves the published directory byte-identical with no temp files in
it, and the next run deletes abandoned staging directories. The LLM stage publishes the rows it finished at the end of
the stage, also after a spent budget or a failure, so they carry over. Known limit: a rename needs the staging and the
published directory on one filesystem (both default places are under `$HOME`); otherwise the file is first copied to a
hidden temp file in the target directory, and a kill during that copy leaves it there.

| # | Stage | What it does |
|---|---|---|
| 1 | `fetch-build` | fetches into a separate clone (`~/.cache/commander-sim-knowledge/repo`), resets it to `$KNOWLEDGE_REF` (default `origin/main`), builds `cardgen` there under the memory cap; the clone is `--root`, so decks, the engine cache and FINDINGS come from it. A failed fetch or build keeps the previous build in use |
| 2 | `bulk-sync` | the Oracle Cards bulk file, only if its `updated_at` changed (else `skip`, "up to date"); fewer than 25,000 cards is refused; the previous catalog stays as `oracle.prev.json` |
| 3 | `roles` | `roles --rules`, then `roles --merge --no-think --model Qwen3.6-27B-Q5_K_M.gguf` when the tracked `llm_roles.jsonl` has rows (add-only; pending rows stay out). No merge when every role in `roles.toml` has `llm_add = false` and `keep_rule = true`, as today: the model can change no role. The table from before the run goes to the report |
| 4 | `llm` | skipped, before any GPU or server decision, when the model can change no role (as in stage 3). Else: cards the rules could not read (route `NoRole` or `UnknownLine`) that miss the cache: `roles --llm --routes NoRole,UnknownLine --only-routed --batch 10 --no-think --pending` with `CARDGEN_LLM_VARIANT=think`, new rows to `llm_roles.pending.jsonl` only. A dry run first counts the cards to do; none means `skip` and the GPU is not woken |
| 5 | `map-digest` | `map.md` and one digest per deck of `mine` |
| 6 | `report` | `reports/YYYY-MM-DD.md` by `cardgen weekly-report`, built whole in staging and then renamed into place; an earlier report of the day stays as `DATE.N.md` (N counts up, compared as a number) and the newest 12 stay; if `cardgen` cannot run, a short report goes through the same publication. If the state directory is unusable (read-only, full) the failure is still reported. The exit code is non-zero only if no report could be written |

**Where things go.** Output goes to the main checkout's `code/data/knowledge/` (override `KNOWLEDGE_OUT`), through
`CARDGEN_KNOWLEDGE_DIR`, never to the clone. Everything written there is gitignored: `oracle.json`, `oracle.prev.json`,
`sync.lock`, `roles.json`, `map.md`, `digests/`, `reports/`, `llm_roles.pending.jsonl`. The tracked role files
(`roles.toml`, `roles_overrides.toml`, `llm_roles.jsonl`) are only read from there, so they must be checked out in the
main checkout. **Where each part comes from at run time:** the script itself, the unit files and the tracked role files come
from the main checkout's working tree (so a main checkout on an old commit runs an old script), while the code that is
built (`cardgen`), `code/data/decks.json`, the engine cache and FINDINGS come from `origin/main` in the clone. Install the job
only after the knowledge branches are merged into main and the main checkout is on main: `ExecStart`, `ExecStopPost` and
`systemctl --user link` all point at the main checkout, which has neither the units nor the script before that. Logs of the
last 12 runs are in `~/.cache/commander-sim-knowledge/runs/DATE/`.

**Publication is atomic per file and per stage, not per run.** A stage's files are renamed into place one at a time after
the stage succeeded, so a SIGKILL during publication can leave a mix of new and previous files, each one whole (a TERM is
deferred by bash until the `mv` in progress finishes, then the publication completes). If stage 3 fails after stage 2
published a new catalog, `roles.json` is stale for it: readers get "roles.json: stale ... run `cardgen roles --rules`", stage 5
fails too and the previous digests stay, until the next good run. Both failures are in the report's Action needed.

**The LLM stage and the GPU.** The production model is the dense Qwen3.6-27B-Q5_K_M behind the user unit
`code/scripts/systemd/llama-27b.service` (tracked, not enabled; the coder `llama-server` service is not touched). The job:
if a server already answers on port 8080, it uses it only if its model id contains `Qwen3.6-27B` and never stops it (any
other model: skip, "other model on the port"); if the port is held but silent, skip; if other processes hold 1 GiB or more of
the B70's video memory (below), skip, "GPU busy"; if the unit is not installed, skip with the link command; otherwise it
starts the unit, waits up to 5 minutes for the model, sends a smoke prompt, runs the stage for at most 90 minutes (the rest
carries over to next week; the finished batches are published at the end of the stage), and stops the unit only because it
started it. The details that make "only because it started it" hold:

- **The night window.** The stage runs only when the local hour is inside `KNOWLEDGE_LLM_HOURS` (default `0-7`: 00:00 up to
  07:00; `22-6` wraps past midnight). Outside it the stage is skipped ("outside the night window") and the rest of the job
  still runs, so a catch-up run after a missed Sunday 04:00 (`Persistent=true`: it runs at wake, in the daytime) leaves the GPU
  to JD. The report says so in the stage table. The window gates the start of the stage, not its end.
- **The GPU check is about video memory, not about an open file.** The desktop session and every client of the card hold the
  render node open with no memory, so `fuser` would call the card busy all day. `gpu_state` sums `drm-resident-vram0` from
  `/proc/PID/fdinfo` of every file descriptor that points at the render node (or its `-card` sibling), each DRM client
  once (`drm-client-id`), units KiB, MiB and GiB (none: bytes). At or above `KNOWLEDGE_GPU_BUSY_MIB` (default 1024) it is
  busy. Unknown, and the stage skips (fail closed): a matching descriptor whose fdinfo cannot be read or has no
  `drm-resident-vram0`. Free: nothing matches, or the sum is below the threshold. Only processes whose descriptors this
  user can read are seen.
- Right before `systemctl --user start`, the job asks again: if a server answers or `is-active` says active or
  activating, the unit is somebody else's, is used if it becomes ready, and is never stopped.
- Right after a start it caused, the job writes the ownership marker `~/.cache/commander-sim-knowledge/owns-llama-27b` (run
  id and the unit's `InvocationID`). It stops the unit only if that marker exists, and only if the unit still has that
  invocation, then removes the marker. This happens on exit and on TERM, INT and HUP (a TERM sent to the script alone is
  forwarded to the running stage, which is reaped first), and from the service's `ExecStopPost=` through
  `knowledge-weekly.sh --cleanup`, which runs after the job ended however it ended, a SIGKILL included.
- `llama-27b.service` has `RuntimeMaxSec=7200` (the worst case is 300 s to load, 180 s smoke prompt, 5400 s budget and 60 s
  kill-after, about 5950 s), so a server that is somehow left behind ends itself. Raise it together with
  `KNOWLEDGE_LLM_BUDGET_SECS` or `KNOWLEDGE_LLM_READY_SECS`. The stage's `timeout` runs in the stage's own process group, so
  a TERM to the script reaches `cardgen` too.
- **Residual window (a known limit):** another actor that starts the unit in the milliseconds between the final
  `is-active` check and `systemctl start` makes the job believe it started it, and it would stop that server at the end.
  systemd has no "start only if inactive" call, so the window cannot be closed from a script.

A start, readiness or smoke failure is a `fail` in the report; the skips are not.

**The report** (`cardgen weekly-report`, in the cardgen README): Action needed (for JD's decks only: every deck card that is not
Commander-legal now, every run ("became X (was Y)" when this run's comparison holds the change, else "is X"); a Game Changer added or removed, with the deck's new count against the rule of each tier it lists,
`decks::gc_rules`: t0-t1 none, t2 one or two, t3 exactly three, t4-t5 unrestricted, which is the pool decks' rule and is
shown as information for JD's decks; a deck card the catalog does not know; Oracle errata against
`code/data/scryfall_cache.json`, meaning the engine's model may be stale: the Oracle text is compared as the role classifier
reads it (reminder text stripped, the card's own name as `~`, whitespace collapsed), so those alone are no erratum, and
the other fields are compared with whitespace collapsed; a power, toughness or loyalty that file lacks, listed apart as
a gap and not as errata, because the engine may then play the card with the wrong stats; any failed stage). A deck's card names are resolved as `find`
resolves them (an exact full name before a face name, the Commander-legal card of a shared name). Names, keys, sets and
notes in the report are flattened to one line and Markdown-escaped, so no card name can make a heading, link or table cell · Run · New cards (by set, then inside
each of JD's identities with their roles) · Bans/unbans and Game Changer changes · Role changes and LLM stats. On a failure
the script also calls `notify-send`, if it exists.

**Never automated:** commits, pushes, PRs, writes to any tracked file, `cardgen export`, sims, swap or cut proposals,
refreshing the cache with errata, llama.cpp or model updates, merging pending LLM rows (`roles --merge --pending`, in a
reviewed session, then `llm_roles.jsonl` is edited by hand), installing or enabling the timer.

**Install (JD, by hand; nothing here runs them), only after the knowledge branches are merged into main and the main checkout
is on main:**

```
chmod +x ~/projects/commander-sim/code/scripts/knowledge-weekly.sh        # already executable in git
systemctl --user link ~/projects/commander-sim/code/scripts/systemd/llama-27b.service
systemctl --user link ~/projects/commander-sim/code/scripts/systemd/knowledge-weekly.service
systemctl --user link ~/projects/commander-sim/code/scripts/systemd/knowledge-weekly.timer
systemctl --user enable --now knowledge-weekly.timer
systemctl --user list-timers knowledge-weekly                          # next run
journalctl --user -u knowledge-weekly                                  # what a run printed
```

**First run: supervise it, on a weekday.** Do not wait for Sunday. Start `systemctl --user start knowledge-weekly.service` and
watch `journalctl --user -fu knowledge-weekly`. That run clones over ssh, downloads the crates, builds `cardgen` in release
(minutes, behind the heavy lock `/tmp/cargo-heavy.lock`, which it waits for at most an hour), downloads about 160 MB of bulk
data and reports "first run" with the deck cards that are not legal now. In the daytime the LLM stage is skipped by the night
window; to see it work, run during the window or open the window once: `systemctl --user set-environment KNOWLEDGE_LLM_HOURS=0-24; systemctl --user start knowledge-weekly.service; systemctl --user unset-environment KNOWLEDGE_LLM_HOURS` (the unit captures the environment when it starts; `systemctl --user show-environment | grep KNOWLEDGE` must be empty afterwards), and watch the GPU decision. Then check:
`reports/DATE.md` has the six stage rows; `git status --porcelain` of the main checkout is unchanged; there is no
`~/.cache/commander-sim-knowledge/owns-llama-27b` marker; `llama-27b` is inactive (if the job started it); the llm note
says the GPU decision. Merging the branch deletes the tracked `sync.lock` in the main checkout; the next `bulk-sync`
rebuilds it from `oracle.json`. A catch-up run at wake time uses the CPU and disk at low priority, and the GPU only if it wakes between 00:00 and 07:00 (the window gates the start: a stage that starts at 06:59 can hold the GPU until about 08:40).
No long manual runs on `llama-27b` while the job may start it: `systemctl --user stop llama-27b` ends the job's server (its
rows are kept).

A manual run: `code/scripts/knowledge-weekly.sh --dry-run` (prints what each stage would do; writes nothing), or `systemctl --user
start knowledge-weekly.service` for a real one, or `code/scripts/knowledge-weekly.sh --stage 2` for one stage. To remove it:
`systemctl --user disable --now knowledge-weekly.timer`.

**Checks** (no network, GPU or systemd changes): `tests/weekly.rs` (the report), `tests/weekly_sync.rs` (the untracked lock,
`--updated-at`), `tests/weekly_script.rs` (a full offline run on a fixture bulk file, a failed stage, no binary, a failed
fetch, a busy cargo lock, two runs at once, an interrupted run, the night window on a stubbed clock, `gpu_state` on fake
`/proc` trees, and the LLM decisions against stubs of `curl`, `ss` and `systemctl`: server already running, another model,
GPU busy, quiet week, smoke failure, spent budget, a killed job; the skips when no role has the model on), and
`systemd-analyze --user verify code/scripts/systemd/*`.

## Role ids and sub-tags (2026-12-22)

The 32 role ids, in `roles.toml` order: `ramp`, `fixing`, `draw`, `wheel`, `selection`, `tutor`, `removal`, `theft`,
`wipe`, `counter`, `protection`, `stax`, `goad`, `discard`, `gy-hate`, `recursion`, `reanimate`, `cheat`, `mill`,
`graveyard-fill`, `tokens`, `anthem`, `sac-outlet`, `drain`, `lifegain`, `counters`, `blink`, `copy`, `untap`,
`extra-phase`, `finisher`, `evasion`. The old `self-mill` is gone: it became `mill` (milling, any player's library) and
`graveyard-fill` (your own cards into your graveyard without milling).

**Sub-tags.** A sub-tag narrows a role and never replaces it: `removal:shrink`, `theft:temporary`, `counters:minus`,
`mill:self`, `mill:opponent`. `find` and `digest` take `--role ROLE` (every card with the role) or `--role ROLE:SUB`
(only those with the sub-tag); an unknown sub-tag is an error that lists the valid ones. `find --full` and the digest rows
print `role:sub`, and `find --json` adds a `sub_tags` list beside `roles`, which stays plain ids. For example, black's
toughness-lowering removal:

```
code/scripts/cardgen find --role removal:shrink --ident B
```

The rules assign every new role and all five sub-tags. A sub-tag needs its own evidence, so a card with a
rare wording can lack one it should have.

**The new roles and sub-tags** (JD approved the table 2026-12-22):

| Role or sub-tag | Meaning | Not included |
|---|---|---|
| `theft` | gain control of a permanent or spell you do not control (for good, while a permanent stays, by exchange, or for a turn: `theft:temporary`); no longer `removal` | giving control away; playing an opponent's cards (`draw`); their creature card from a graveyard (`reanimate`) |
| `removal:shrink` | removal by lowering toughness: -X/-X, +3/-3, -N/-N Auras, -1/-1 counters, for a turn or for good | lowering power only |
| `counters:minus` | puts -1/-1 counters on things (also `removal` if it can hit an opponent's creature) | counters on your own creature only as a cost or drawback (no role) |
| `mill` | cards from the top of a library into the graveyard; `mill:self` if you can be milled, `mill:opponent` if an opponent can | searches, choices and discards that fill your graveyard |
| `graveyard-fill` | your own cards into your graveyard without milling: a search or choice, looked-at leftovers, a free repeatable discard outlet | surveil (`selection`); an outlet that also taps or costs mana |
| `wheel` | a player discards or shuffles away a hand and draws a new one; also `draw`, not `discard` | looting; a wheel only opponents get is `wheel` without `draw` |
| `cheat` | a nonland permanent card from your hand or library onto the battlefield without casting it (also `tutor` if it searches) | lands (`ramp`), from a graveyard (`reanimate`), blink, tokens, free casting, manifest, cloak |
| `untap` | untaps permanents other than only itself, lands included | a creature you just stole; the untap of an extra combat; vigilance |
| `goad` | goads, or forces creatures you do not control to attack | your own creatures having to attack; "must be blocked"; an Aura whose main effect is a boost |

**Other decisions.** The standard is otherwise unchanged (a main or repeatable effect, at most four roles). The calls on
fabricate, discover and one-turn locks came with JD's table; the finer points (exclusions and edge cases, in the table
too) are the coordinator's readings, open to JD's veto.
- Changed calls: fabricate is `tokens`, not `counters`; discover is `draw`, once or repeated; a lock on opponents for
  this turn only (Silence) is `protection`, while a standing one or "until your next turn" stays `stax`, and a one-turn
  lock that only rides on a counterspell or bounce spell gives no role.
- Theft: taking a card from an opponent's library or hand onto your battlefield is `theft` and `cheat`; regaining your
  own permanent is not theft; control ending at a next end step or at the end of your next turn is `theft:temporary`.
- Mill: milling only as a cost gives no `mill`, nor does a single milled card beside another effect; dredge and rad
  counters are `mill`; "mill N, take one" is also `selection`.
- Mass -1/-1 counters are `wipe` and `counters:minus`, not `removal`; a mass +N/-M is `wipe`; granting wither or infect
  is not `counters:minus`.
- Cheat: "a permanent card" or "a creature or land card" put into play is `cheat` and `ramp`; a land only is `ramp`.
- Untapping lands is `untap`; whether such a card also has `ramp` is left to the existing rules.

**JD's rulings (2026-12-23)**, after a blind audit of the table; they apply over anything above that differs.
1. A card that returns only itself to hand (Rancor) is not `recursion`.
2. A card that returns only itself to the battlefield (Reassembling Skeleton) is not `reanimate` or `recursion`.
3. An outlet that sacrifices only Treasures, Foods, Clues or Blood is not `sac-outlet`; "sacrifice an artifact, a token or
   another permanent" still is.
4. Living weapon gives no `tokens`.
5. Endure, once or repeatedly, is `tokens`, not `counters` (as fabricate).
6. Firebending is `ramp` only when it adds 2 or more (X counts, and granting it counts); firebending 1 is nothing.
7. Spending mana as though it were any colour or type is `fixing` when it covers all your mana, not only certain spells.
8. Every opponent or each player sacrifices: one permanent each is `removal`, also when repeatable; two or more, X,
   "all" or "the rest" is `wipe` and not `removal`.
9. A keyword for only your creatures with counters (flying, trample, menace, double strike) is `anthem`; protection
   keywords only are `protection`, lifelink only is `lifegain`.
10. Stopping permanents from untapping once is not `stax`; repeatable or standing locks, and stun counters, are.
11. A spell that draws no more than it discards plus one (itself) is `selection`, not `draw`. Wheels keep `draw`; a
    permanent is judged on its ability alone.
12. Shuffling your whole graveyard into your library is `recursion` as a main effect, not as a safety trigger on dying
    or being put into a graveyard, nor as part of a wheel.
13. Getting a card from outside the game is not `tutor`, and neither is a companion.
14. A huge creature is not a `finisher` for its size: it must win the game, make opponents lose, or be a team pump or
    extra damage meant to kill.
15. Hand patches: Mirri, Weatherlight Duelist is also `evasion`, Unbreakable Formation `anthem`, Beluna Grandsquall
    `draw`, Boiling Rock Rioter `recursion`.
16. A lasting "if it would die or go to a graveyard, exile it instead" over opponents' or everyone's cards is `gy-hate`
    (Kalitas, Anafenza). Not: the card's own death, only your own cards, a one-turn rider on a spell, or only creatures
    the card damaged.
17. Containment Priest is `stax`, not `removal`. The one-turn versions (Hallowed Moonlight, Mistcaller) are neither.
18. A repeatable one-turn freeze of a permanent an opponent can control is `stax` (Frost Titan); this narrows ruling 10.
    Repeatable is an activated ability that does not use the card up, or a trigger that can happen again. A spell, a
    trigger only on entering or dying, and a drawback on the card or your own permanents are not.
19. A land that gains 2 or more life, or a variable amount, is `lifegain`. Lands that gain 1 as they enter stay without.
20. A card that puts only itself back into the library is not `recursion` (Gate Colossus), as rulings 1 and 2.
21. A repeatable freeze that lasts for as long as something holds is `stax` too, as well as `removal` (Amber Prison, Rust
    Tick). A freeze that happens once, on entering, and an Aura on one creature stay `removal` only (JD, 2026-12-24).
22. When a card earns more than four roles, a passive exile line (ruling 16) ranks after its active roles, so Garruk,
    Veiled Butcher keeps `discard`. Printed lifelink still ranks last (JD, 2026-12-24).

**Measured** on the 32-role taxonomy (before the 2026-12-23 audit fixes):
- Tuning gold (`roles_gold.toml`, 207 cards): 253 role assignments right, 0 wrong, 0 missed. Regression gold (932 cards):
  1,185 right, 59 wrong, 49 missed (precision 0.953, recall 0.960); nearly all of these are in roles this round did not add.
- The 244 new regression cards were labelled from Oracle text before any rule existed. The first rule drafts, whose writers
  never saw the labels, missed 3 of the labelled new-role assignments and gave no wrong one. The final rules were fixed
  against the labels (0 wrong, 0 missed for the seven new roles), so that score is not blind. Clear cards are
  over-represented in the labels.
- An independent review then read 20 to 95 random cards per new role or sub-tag: one doubtful `mill`, two wrong
  `removal:shrink` of 40, no other wrong tag. It also found 46 cards with missed or wrong tags by searching for unusual
  wordings; those are fixed and tested (`tests/adv_roles_nr2.rs`). Other rare wordings may still be missed.
- Cards per role on the 2026-12-11 catalog (35,014 cards): `theft` 347, `mill` 634, `graveyard-fill` 266, `wheel` 132,
  `cheat` 447, `untap` 358, `goad` 155. Sub-tags: `removal:shrink` 434, `theft:temporary` 131, `counters:minus` 86,
  `mill:self` 534, `mill:opponent` 314. 2,478 cards changed roles, `self-mill` renames included.

The audit fixes and rulings of 2026-12-23 are tested in `tests/roles_audit.rs`, and the three reviews of them in
`tests/adv_roles_audit.rs`, `adv_roles_audit_2.rs` and `adv_roles_audit_3.rs`. On a blind sample of 620 cards the rule
authors never saw, cards with a clear mistake fell from 70 (11.3%) to 55 (8.9%), none newly wrong. On the 2026-12-22
catalog they change the roles of about 1,250 cards; on the regression gold they give 1,197 right, 50 wrong, 37 missed
(before: 1,185, 59, 49). The tuning gold stays at 253 right. Its hand-tag `draw` recall is 13 of 15: the check leaves
out Big Score, which `data/cards.json` tags `draw` and ruling 11 calls `selection`. Rulings 15 to 20 came later that day
(`tests/roles_rulings_2.rs`): on the 2026-12-23 catalog they change the roles of 84 more cards, and the regression gold
gives 1,198 right, 50 wrong, 36 missed, with no gold label changed.
Their review is `tests/adv_roles_rulings_2.rs`. Rulings 21 and 22 (`tests/roles_rulings_3.rs`) change 23 more cards,
among them five misses that review found: Planar Void and Niv-Mizzet's Diary are `gy-hate`; Tsabo's Web, Temporal
Distortion and Merchant Raiders are `stax`.
Their review, `tests/adv_roles_rulings_3.rs`, found seven more older misses, fixed the same day: Shipbreaker Kraken, Merchant
Raiders, Ty Lee, Chi Blocker and Spider-Woman, Secret Agent are `removal` (Merchant Raiders `stax` too); Giant Oyster,
Mindbender Spores and Freyalise's Winds are `stax`. Giant Oyster's gold label gained `stax` for ruling 21.

A one-turn `protection` that rides on a +1/+1 counter, or that the permanent gives when it enters (unless it covers your
whole team), ranks after the lasting effects, both for the primary role and at the four-role cap (The One Ring is `draw`
first, Snakeskin Veil `counters` first).

## Roles: the rule stage (phase 3)

`cardgen roles --rules` gives every deck card (35,014 of the catalog; Stickers and Attractions are skipped) its roles
from deterministic rules over its Oracle lines, with the evidence line for each and a `needs_llm` flag with route reasons
(`NoRole`, `UnknownLine`, `RejectedHit`, `RiskyRole`, `SameLine`, `Overflow`, `RegexError`). Every role the rules are
less than sure of, and every roleless card with a substantive line, routes to the LLM stage; a card the rules decide
alone keeps its rule roles. `roles --validate`, `--lint`, `--audit`, `--show` and `--stats` measure and inspect it, and
`find --role R` filters by role. The written standard is the header of `code/data/knowledge/roles_gold.toml` (role
definitions, 21 conventions and clauses C1-C18, every one ruled on by JD) as amended by the taxonomy of 2026-12-22
([Role ids and sub-tags](#role-ids-and-sub-tags-2026-12-22)).

How it was measured, honestly:

| Set | Cards | Used for | Result (rules stage) |
|---|---|---|---|
| `roles_gold.toml` | 207 | tuning | 248 of 248 role assignments right: memorised, says nothing about generalisation |
| `roles_gold_regression.toml` | 113 | first a hidden acceptance set, scored four times and its failures fed back, so now regression only | precision 0.979, recall 0.960 |
| independent audits | 200 + 200 random cards, two unseen seed pairs | an estimate by a second labeller | cards the rules decide alone: precision 0.955 and 0.967, recall 0.955 and 0.983 when only clear errors count; precision 0.82 to 0.83 when debatable calls count against the rules |
| blind set 3 | 120, hidden | scored once, rules-only against rules plus LLM | rules 27 errors, merged 26 (+4 true, +3 false, -4 missed roles), routed F1 0.8661 against 0.8500; measured on the pilot's answers, which the production run did not reproduce card for card ([LLM results](#llm-results-2026-11-22)) |

The first held-out half scored precision 0.851 and recall 0.841 against 0.989 and 1.000 on the tuning cards it had
been tuned on: that is the overfitting this process exists to catch.

Named limits of the rule stage (each is covered by a check or a later phase, none is accepted silently):
- The rules decide about 27% of legal cards alone. Routing is 73% of legal cards (23,773), because the rules are
  deliberately conservative: a routed card is re-checked and a confident wrong rule is not. The first LLM run is
  therefore a long GPU run: the production run over the 12,520 candidate cards took about 12 hours, paid again only when
  the prompt changes.
- A card with a real role plus a second function the rules never read can still be decided by the rules alone (2 of 52
  in one audit). The shadow audit in phase 3L re-checks a seeded sample of rules-decided cards for exactly this.
- Only 4 of 246 gold assignments are `certain`, but the merge is add-only: a wrong non-certain rule role on a routed
  card stays, because letting the LLM veto roles scored worse on the blind set.
- Roles are about what a card does, not whether it is good in a deck. The sim and JD decide that.

The local-LLM stage (phase 3L) is described in `code/rust/crates/cardgen/README.md` ("The LLM stage" and "Final configuration
and the production run"): the validation and retry ladder, the cache keyed on the card text, the prompt fingerprint
(variant and no-think marker included) and the model file name (never the rules fingerprint), the merge policy and its
disagreement reports. It runs on the dense Qwen3.6-27B-Q5_K_M with thinking off, started by hand for a manual run
(`systemctl --user start llama-27b`, the tracked unit `code/scripts/systemd/llama-27b.service`; `llama up` starts the coder
model, which is not this one) or by the weekly job. The coordinator's sequence is `roles --llm`, `roles --merge
--no-think`, `roles --validate --stage merged`, then committing `llm_roles.jsonl`.

### LLM results (2026-11-22)

**The production run.** The dense Qwen3.6-27B, thinking off, the `think` prompt variant, over the 12,520 candidate
cards (Commander-legal cards whose rules route contained `NoRole` or `UnknownLine`): 12,288 classified and 66 failed
(0.5%), with 218 per-card retries and 1,454 chat requests, about 12 hours at roughly 34 s per batch of ten. The rows are
in the tracked cache `code/data/knowledge/llm_roles.jsonl`.

**The merge.** 23,685 routed legal cards, of which 12,454 have an LLM answer and 11,231 were not run: about 11,165 were
never sent (their route held only `RejectedHit`, `SameLine` or `RiskyRole`) and 66 failed (without `reports/llm-failed.txt`
the failed cards are counted in the not-run figure). The merge reported 2,513 disagreements with the additions on and
reports 4,792 today, because every dropped proposal counts as a `GuardDrop`. The add-only merge with
every role on would add 2,293 LLM-only roles on 2,176 cards: removal 547, anthem 313, counters 198, recursion 197, stax
172, drain 135, protection 133, wipe 113, lifegain 96, gy-hate 92, reanimate 89, tokens 71, tutor 36, self-mill 34,
discard 32, copy 27, counter 8.

**How good are those additions: unknown, and probably not good enough.**
- Opus's rough eyeball of 60 of them put roughly 40 to 45% right (an unverified judgement, not a measurement). The misses
  it named: drain on one-shot spells (convention 8), self-only "enters with counters" (convention 4), single-target
  pumps as anthem.
- On the routed tuning gold the merge added 2 false positives (Mystic Confluence to stax, Refuse // Cooperate to drain);
  on the regression gold 2 (Cost of Brilliance and Quest for Pure Flame, both to counters). It fixed none of the rule
  misses. That is why the merged gate fails with additions on, on both sets.
- The one-time blind-set result (rules 27 errors, merged 26) was measured on the pilot's answers. A comparison of the 92
  cards present in both the pilot and the production cache found only 90.2% identical on-role answers (84.8% on all
  roles): answers depend on the batch neighbours, so the pilot's figures do not carry over to the production rows.
- Stability test, run 2026-11-22 (200 random legal, uniquely named cards from the production cache, seed 20261122, re-asked at
  `--batch 5` instead of 10 with the same model, prompt, role definitions and temperature 0 with a fixed seed): 148 of 200 answers
  (74.0%) have the identical role set and 154 of 200 (77.0%) the identical primary role; all 200 were answered, none failed. The
  target was at least 97% and the rework threshold 93%, so the prompt or the batching needs rework before any addition is
  trusted. The differences are real flips, not noise at the margin (Reset: none became ramp; Conundrum Sphinx: selection became
  none; Immovable Rod: stax became removal; Shineshadow Snarl: fixing became ramp). The result is for the raw role sets, before
  the guards.

**The decision.** `llm_add = false` for all 26 roles in `code/data/knowledge/roles.toml`; `keep_rule = true` for all 26. The
cache is kept as an inert artefact (rows keyed on card text, prompt and model; nothing reads them for a role). With no
role on and every `keep_rule` set the merge uses nothing from the LLM (`Taxonomy::llm_inert`): every card's assignment is
the rules' own, so no card differs from the rules table in role set, order or primary (checked on all 35,014 cards), and
every routed legal card keeps `llm_failed`, so every routed card keeps `?` in the digest and none counts as answered in
the map. The digest header still reads `merged (model ...)`, because the table carries the model and prompt it was
merged under. The merge code is otherwise unchanged and tested; a role is switched on again only after its additions pass the audit below. A merge that
finds rows in the cache but none under the current prompt is an error (`--model <id>`, the same `--no-think` flag and
`CARDGEN_LLM_VARIANT` as the run), not a silent rules-only table.

**Since the 2026-12-22 taxonomy** all 32 roles are frozen the same way, and the new role texts changed the prompt, so no
cached row matches it: `roles --merge` by hand fails with the error above. While no role has the model on, the weekly job
skips both the merge and the LLM stage, so its table and digest headers read `rules-only`. Switching any role on brings
both stages back, and then needs a new LLM run over the routed cards first (stage 3 fails until the cache has rows for
the current prompt).

### Follow-ups (not in this PR)

- A prompt or batching round to reach at least 97% identical role sets at batch 5 (measured 74.0%; below 93% means
  rework).
- A seeded precision audit of the LLM additions: n = 30 per role (all of them when fewer), a blind Sonnet labeller that
  sees the card text and the gold header but never the LLM's answer, Opus review of the wrong and debatable rows, a 0.85
  precision floor per role; JD decides each role.
- A gate rewrite: `--validate --stage merged` becomes an addition-audit gate over a tracked
  `code/data/knowledge/roles_llm_audit.toml` (rows of `oracle_id`, `role`, `verdict`, plus the seed and the labeller), instead
  of an F1 comparison on gold the rules were tuned on.
- `roles --audit --llm-added` as a tracked flag, in place of the one-off script that sampled the additions.
- A prompt round for "counter unless pays" (not stax) and for convention 8 (drain). It re-asks every card, about 12 hours
  of GPU, so it comes after the audit.
- ~~The ramp and fixing rule gaps (Gaea's Cradle, Cabal Coffers, the Verge lands)~~: closed by the colour-neutral rule
  fixes below.
- ~~Installing the weekly job~~: done (JD, by hand); the timer is enabled.
- The phase status table rows below: the LLM stage is run, with additions off.

### Colour-neutral rule fixes (2026-12-19 to 2026-12-22)

An audit on 2026-12-19 found the rule roles of coloured cards wrong on about 8% of a random sample and 21% of popular
cards, because the rules ignored whole phrasing classes. Three PRs added colour-neutral rules, each class with its own rule
id, non-certain evidence and blind gold labels written before the rule (`source = "new-3a"`, `"new-3b"` and `"new-3c"` in
`roles_gold_regression.toml`):

| PR | Rule ids | Roles |
|---|---|---|
| 3a | `stun-lock`; C12 owner-creates; `mass-removal` (swept object only, return-all); `name-tutor`; `fight` (also "those creatures fight each other"); `aura-shrink`; `tuck`, `tuck-spell`, `tuck-all` | stax, tokens, ramp, wipe, tutor, removal, counter |
| 3b | `extra-land`, `mana-double`, `mana-double-fixing`, `x-land`, `dual-land`, `chosen-colour-land`, `bounce-land`, `token-double`, `counter-double` | ramp, fixing, tokens, counters |
| 3c | `bite`; `targeted-damage`; `multi-target`; `minus-counters`; `hand-exile`, `reveal-discard`; `graveyard-exile` (also same-name searches); `landwalk-grant`, `double-strike-grant`; `impulse`; `mass-sacrifice` | removal, discard, gy-hate, evasion, draw, wipe |

JD's rulings behind them (2026-12-19; the rest of the standard is unchanged): a stun counter on another permanent is a
lock (`stax`, never `counters`); a tuck is removal and a tuck that can hit a spell is also `counter`; Boon of Emrakul,
Immolation and -N/-1 Auras are removal; symmetric mana doublers and extra land drops are ramp; a land that adds a chosen
colour is fixing (C16 reversed for lands only); a two-colour bounce land is fixing and ramp; token replacers and Primal
Vigor are tokens, and Doubling Season and Primal Vigor are also counters; untappers are not ramp (a tap/untap role is for
the taxonomy step).

Rulings behind 3c (made by the coordinator under JD's delegation; JD approved 3c and its five deck-card changes 2026-12-22): an opponent's hand
exile, including "reveal their hand, you choose a card, exile it", is `discard`; a mass -1/-1 for a turn is `wipe` (C14's
analogy); a one-card impulse from your own library is `draw` only when repeatable (or when storm copies it), as a
cantrip is not draw (convention 3), while cascade and exiling cards from an opponent's library to play them stay `draw`
(net card advantage, as before 3c; discover is not read as draw yet, a known gap); a grant of landwalk or double strike to other
creatures, tribal lords included, is `evasion`; -1/-1 counters on your own creature as a cost are neither removal nor
counters.

Hand patches (2026-12-22): 33 `[[patch]]` entries in `roles_overrides.toml` cover audit cards no rule class reaches. JD
approved three by name: Urborg, Tomb of Yawgmoth is `fixing`, a written exception to "a source of ONE colour is not
fixing" (every other land keeps its own colours and gains black; it does not extend to other one-colour sources);
Arzakon is `removal` and `ramp`; Steel Hellkite is `wipe` and `removal`. The exception is kept here and in the card's
note, not in `roles.toml`, whose definitions are part of the LLM prompt (a change would discard the LLM cache).

Measured on the 2026-12-11 catalog: `roles_gold.toml` stays 249/0/0; the regression set's old entries are unchanged and
its 3a/3b entries went from 188 differences to 35 and its 3c entries from 135 to 25 (the rest are cards no class
reaches, or older rules' calls);
`roles --rules` is byte-deterministic. A blind labeller who never saw the rules labelled a seeded sample of changed
cards (up to 15 per rule; 263 cards for 3a and 3b, 151 for 3c): every 3a and 3b rule scored at least 0.93 precision,
and every 3c rule at least 0.93 except `targeted-damage` (12/15; its one clear error, a one-shot 1 damage rider, is a
hand patch). Colourless per-role precision
against the 2026-12-12 agent labels fell only where a ruling changed the answer (stax: stun; ramp: land from hand;
fixing: chosen-colour lands). Each PR had a Sol adversarial pass (`tests/adv_roles_3a.rs`, `tests/adv_roles_3b.rs`,
`tests/adv_roles_3c.rs`).

Known gaps left for later: the ramp accept's `contains("less")` also matches
"unless" (Rhystic Cave keeps its patch); one -1/-1 counter on a target still gives `counters` and `removal`; discover is not read as `draw`; the
families that need a ruling first (steal and exchange, temporary +N/-M, fabricate, goad, "target player mills", wheels,
polymorph with compensation, stax restrictions on opponents). Several of these were ruled on later that day
([Role ids and sub-tags](#role-ids-and-sub-tags-2026-12-22)).

## Packages and slots

(JD, 2026-11-22.) The rule is in `CLAUDE.md` and `AGENTS.md` ("Recommend packages, not loose cards"). This section is
the long form. It adds to the approval, swap-check, tier, explain and FINDINGS rules and overrides none of them. Only
what exists today is described as existing; planned tools are marked.

### What a package is

A package is a sub-strategy that goes into a deck as a unit and costs the same number of cards: an engine with its
payoffs, enablers and tutors; a combo with its protection; an answer suite; a mana-base change. In the sim a package is
a named set of `Out=>In` pairs run together (`commander-sim --deck K --pool all --swap "A=>B" --swap "C=>D"`,
`documents/testing-decks.md` section 3). Package runs are recorded in `documents/audit/jd-packages/` (`2026-10-13/README.md`;
`2026-11-06-card-pile/PACKAGES.md` and `packages.tsv`). Every package, run or not, is in the deck's
`documents/audit/<deck>/FINDINGS.md` and `decklists/CHANGELOG.md`. Past packages come in three kinds:

- **Sub-strategy for sub-strategy**: Doomsday (Y'shtola), the Coffers drain (Sheoldred), Equipment (Yoshimaru)
  (adopted on JD's choice, not simulated).
- **Spare-pile slotting**: the card-pile packages of 2026-11-06, with the cuts chosen by ownership.
- **Evidence-driven answer packages**: A1 (Aragorn, now retired: `documents/audit/retired/aragorn/FINDINGS.md`), chosen from a
  loss analysis; the only card-pile package with a clear gain (t4 +4.3, t5 +2.4).

### Where an agent starts

Before naming a card, read the deck's plan: the deck's guide (`decklists/JD/<deck>_*.md`; the Tymna/Esior deck:
`decklists/JD/tymna_esior_replenish.md`), `code/data/plans/<deck>.toml` (engine plan
config), `documents/audit/<deck>/FINDINGS.md` (what was tested and why it helped or not), `decklists/CHANGELOG.md` and
`documents/audit/jd-packages/`. Write down the strategy in a paragraph and the deck's packages (name, job, members, support).
FINDINGS can name cards that have since left a list: check `code/data/decks.json`.

### The answer shape

1. Strategy and the packages it runs.
2. The proposed package: goal, cards in (job, source), cards out (job lost, why chosen), the `Out=>In` pairs, each
   labelled slot or package.
3. The footprint: roles, curve, lands, colour sources, Game Changers and the deck's invariants, before and after.
4. The evidence plan: all pairs run together, the deck's own tiers, explain on, in the plan JD approves.
5. Risks, and what needs JD: every below-Full card in one list, cards with no engine record, limits.

### Slot rule

A single swap is allowed on its own only when both cards sit in the same slot. Slot rule v2 (JD, 2026-11-22):

- **Lands match lands only**, judged by colour sources: state the deck's sources of each colour before
  and after (`cardgen census` counts them; it sets no floor).
- **Nonlands need role-family overlap.** Families: mana = ramp + fixing; answer = removal + wipe + counter; cards = draw +
  selection; find = tutor; graveyard = recursion + reanimate; drain = drain + lifegain; every other role is its own
  family.
- **Mana value in is at most mana value out plus one** (cheaper is always fine).
- **Type is shown, not gating.**
- **No deck invariant may move.** Invariants are counts the plan relies on (trigger spells, Zur targets, a Game Changer
  cap). They are recorded per deck in `code/data/knowledge/deck_invariants.toml` (not in `code/data/plans`: the sim's plan
  loader rejects unknown keys, and some decks have no plan file), each with a floor, a cap or both, and
  `cardgen census` checks them: a pair that on its own changes a confirmed count is a package. A list is a draft until
  JD confirms it, and a draft is shown but does not decide. For a deck with no list, take the counts from the deck's
  guide and plan file. A list is changed with JD's confirmation, and a swap PR that changes a count updates the file in
  the same PR.

Scored by a one-off script on the 14 pairs the records call same-slot or a true upgrade (labels not yet confirmed by
JD), v1 (same primary role, same type, mana value within one)
passed 5 and v2 passed 12. A pair that fails the rule is proposed inside a package, or as a plan change, with what the
deck loses stated. The rule is a heuristic over coarse, rules-only roles; calibration against all 96 past pairs is
pending and may change it. Examples from the records: Diabolic Tutor => Diabolic Intent is a slot swap (same family,
cheaper). Grand Abolisher => Windborn Muse fails (mana value +2) and went in inside package A1. Three Visits => Spark
Double is cross-slot, declared inside A2 as one ramp card fewer.

### Ownership

Standing rule (JD, 2026-11-06): take cards from proxies or cards not owned first; take an owned card only for a true
upgrade. The record is `code/data/ownership.toml` (tracked), a full inventory in this format:

- Each deck in `code/data/my_decks.toml` lists every card of its current list, commanders included, in exactly one of
  `have`, `borrow`, `proxy`, `missing`. Basic lands are not listed; a basic land cut is judged by the land rule, not ownership.
  `proxy` is a proxy standing in for the card; `missing` is JD's "Don't Have" (not owned, no proxy). Both count as not owned.
  `borrow` is a card JD owns whose one real copy lives in another deck (its `have` deck) and moves over for a game (JD,
  2026-12-31). It counts as owned.
- Ownership is recorded per deck only: there is no list of owned cards that are in no deck, and a card that leaves a deck
  is only removed from that deck's records.
- An entry is a name or `{ card = "Name", copies = N }`; `copies` defaults to 1.
- A deck has `confirmed = "<date>"` once JD has checked it. An unconfirmed deck is unknown: ask JD which cards are
  proxies or not owned.
- Cut order: `missing` or `proxy` first, then `have` or `borrow` (only for a true upgrade). When a `have` card that other
  decks borrow leaves its deck, name the new home deck in the same proposal (the check fails without one). Incoming cards come from another
  deck (`d:` in the digest) or a buy. A card taken from another of JD's decks is a cut in that deck: name it there,
  with its replacement, in the same proposal. After a package is adopted, propose the file edit as a diff.
- Checks (`cardgen ownership --check`): each deck's four lists equal its list in `code/data/decks.json`, every name
  resolves in the catalog, no card has two statuses in a deck, a `borrow` card is `have` in another deck, and a `have` card in two decks is a warning until JD records the confirmed copies
  (`copies = N` in each of the N decks).

The file is JD's record. Anything seeded from past records is not true until JD confirms the deck.

### The census

`cardgen census --deck KEY [--swap "A=>B" ...]` (`code/rust/crates/cardgen/README.md`, "Census") counts a deck, and a
package before and after: roles and role families with the odds of seeing one, the tutors that could find one, curve and
types, lands, colour sources and pips, Commander legality, identity and Game Changers, the deck's recorded invariants,
the slot rule per pair, ownership and the engine status of the incoming cards. It gives counts and flags, never a
verdict or a recommendation. It does not set a mana floor, see effects that change other lands, or run a sim; a deck
with no invariant list is not checked for invariants (read them from the deck's guide), and its role counts are only as
good as the role tags. A tutor is counted when its search, read from Oracle text, can find one of the cards: a variable
mana value limit is taken as one that can be met, a tutor that fills the graveyard is marked, and a search the reader is
not sure of is listed as not read instead of counted.

### Planned tools

Each built on its own branch and reviewed: `find --like CARD [--deck KEY]` (same role family,
mana-value ceiling, inside the identity, legal, not in the deck, by EDHREC rank); a Commander Spellbook near-miss view
for combo packages; exact-type tags (equipment, aura, saga, vehicle, treasure, food, clue, blood). Mechanic "matters"
and "needs" tags and an automatic package proposer are built only if JD asks after using these. Until then the agent
works with `census`, `find --role`, `--text`, `--status`, the digest sections and the records above.

### Limits of the package rule

- Roles are rules-only: a primary-role error or a missing role (Growth Spiral has none) carries into any slot judgement.
- A package is subjective. The rule defines it operationally (a stated goal and a set of paired swaps the sim can run).
- Only instructions enforce the discipline; the answer shape makes a violation visible to JD.
- Reading the plan costs context: the deck guide and FINDINGS, plus a digest of about 40k tokens.

## Limits

- Role tags will miss or mislabel some cards. The recall and precision numbers are reported, not assumed.
- A card the engine does not model can be recommended but not evaluated by the sim. Digest lines and `find` flag it; a
  card below Full goes to JD before it is accepted.
- EDHREC rank favours popular cards. The synergy, new-card and `--role` views exist to reach past it.
- Roles and gists describe a card; they do not say it is good in a particular deck. The sim and JD decide that.

## Status

| Phase | Branch | State |
|---|---|---|
| 0 Design consult (Opus) | none | done |
| Approach doc | `knowledge-base` | written |
| 1 `bulk-sync` | `knowledge-bulk-sync` | done, merged into `knowledge-base` |
| 2 `find` | `knowledge-find` | done, merged into `knowledge-base` |
| 3 Roles, rule stage | `knowledge-roles`; `kb-roles-rules-a`, `kb-roles-rules-b`, `kb-roles-rules-c` | done, merged into `knowledge-base`; colour-neutral rule fixes 3a, 3b and 3c built and reviewed 2026-12-22 ([Colour-neutral rule fixes](#colour-neutral-rule-fixes-2026-12-19-to-2026-12-22)) |
| 3L Roles, local LLM stage | `knowledge-llm`, `knowledge-final` | built and measured against the real model (dense Qwen3.6-27B); the targeted production run is done (12,288 of 12,520 cards classified, cache committed) and `llm_add` is off for every role until the additions are audited ([LLM results](#llm-results-2026-11-22)) |
| 3b `map` and `digest` | `knowledge-digest` | done, merged into `knowledge-base` |
| 4 Status, decks and findings join | `knowledge-status` | done, merged into `knowledge-base` (adversarial tests, Opus review; no-record cards print `m:N`, Full-auto counts as below Full) |
| 5 Workflow in the rule files | `knowledge-workflow-doc` | section written and Opus-reviewed, merged into `knowledge-base`; JD signs off the wording before the final PR; linked from `cards.md` |
| 6 Weekly timer and report | `knowledge-weekly` | done and merged; the timer is installed and enabled (Sundays 04:00), and the last run, 2026-12-23, had no failed stage (`sync.lock` untracked, LLM rows go to pending by default, 27B decisions of 2026-11-22; the LLM stage is skipped while every role has `llm_add = false`) |

Branching: `knowledge-base` is the integration branch off origin/main. Each phase is built on its own branch
(`knowledge-<phase>`), and merged into `knowledge-base` only after its review chain passes: built by Sonnet,
adversarial tests by Sol, final review by Opus, checks re-run by the coordinator. `knowledge-base` goes to main by PR
at milestones, and JD decides when each merges.
