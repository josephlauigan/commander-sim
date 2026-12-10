# Emiel list PR: handoff

Worktree `/home/joseph/projects/commander-sim-wt-emiel-lists`, branch `lists-emiel-tokens-2026-12-07`, base origin/main 7824f7a8. Four commits by the worker, then a Sol tests commit and review fixes (see the PR), not pushed.

## Summary

- Commit A `e1a7803c`: key rename `trostani` -> `emiel` only (60 files). Old list, Trostani commander and tiers t3-t4 unchanged.
- Commit B `f2ec315e`: Emiel the Blessed becomes the commander (Trostani goes into the 99), tiers t4-t5, the 19 Out => In pairs, guide and plan rewritten, ownership (provisional), printings, CHANGELOG, FINDINGS (says plainly the list was NOT simulated), list tests rewritten, probes updated (20 files).
- Commit C `552f9635`: one line in CLAUDE.md (Opponent tiers). AGENTS.md untouched, CLAUDE.md untouched in A and B.
- Commit D: this handoff copied to `rust/agents/handoff-emiel-lists.md`.
- Nothing simulated. No engine behaviour or card code changed (only the `const DECK` in `impls/trostani_misc.rs`, as allowed). No `card_overrides.toml` change. No limit accepted.
- Switch table (19 rows): `/tmp/handoff/emiel-switch-table.md`.

## Changes

Commit A (rename):
- Data: `data/my_decks.toml` `[emiel]`, `data/plans/emiel.toml` (`deck = "emiel"`), `data/printings/emiel.txt`, `data/spellbook/emiel.json` (`deck` field), `data/ownership.toml` `[deck.emiel]` (+ dated comment), `audit/emiel/`, guide `decklists/JD/emiel_tokens.md` (`git mv`), regenerated `data/decks.json`, `tests/fixtures/my_decks_parsed.json`, `rust/crates/practice/tests/fixtures/commander_practice.json` (regenerated with `UPDATE_PRACTICE_FIXTURE=1`, `legacy_save` carried over).
- Code: deck lists in `sim-cli` (`decks.rs`, `duel.rs`, `poolmode.rs`) and `practice` (`catalog.rs`, `session/setup.rs`); refusal list for retired keys in `adv_cali3_cli.rs` now includes `trostani`; `cardgen/tests/workflow.rs` ordering.
- Retired seat: `trostani_retired` in `sim-core/src/testkit.rs` (guide copy at `decklists/pool/retired/trostani-counters.md`, noted in `decklists/pool/README.md`), the card-code tests (`cards_trostani_*`, `adv_trostani_*`, `practice_trostani*`, `adv_gix_a2`, `adv_gix_b`, `adv_liliana_repentant`, `adv_pr4_a`, `trigger_order`) seat it. Tests that need the deck-keyed Cloudshift AI rule (`cloudshift_protects` compares the player key to `DECK = "emiel"`) or the live plan seat `emiel`.
- Docs: README, `documents/testing-decks.md`, `documents/engine-support.md`, CHANGELOG key line, `scripts/test-impact.json` (hand-edited, see Open questions).
- The module name `impls/trostani_counters.rs` (and `trostani_life.rs`, `trostani_misc.rs`) is card code and stays; `git grep trostani_counters` hits are card code, test names, `card_overrides.toml` comments and `engine-limits.md` source citations.

Commit B (list):
- `data/my_decks.toml`: commander Emiel the Blessed, name Emiel, ident WG, tiers `["t4","t5"]`; `poolmode.rs` tier tables (both, plus the `--all-decks --pool t5` expectation which now includes `emiel`); README and testing-decks tier rows moved to t4-t5.
- List: exactly the 19 pairs (verified by diffing `data/decks.json` before and after: 19 out, 19 in, 100 cards). Out: Aetherflux Reservoir, Archangel of Thune, Archon of Absolution, Branching Evolution, Cartographer's Survey, Ennis, Felidar Sovereign, Follow the Lumarets, Guiding Hydra, Heliod, Innkeeper's Talent, Kalonian Hydra, Mirri, Rhox Faithmender, Something Worth Saving, Sunblast Angel, The Doctor EMH, Ugin the Ineffable, Vinelasher Adept. In: Aura Shards, Awakening Zone, Bloom Tender, Dionus Elvish Archdruid, Elvish Archdruid, Enlightened Tutor, Eyeless Watcher, Faeburrow Elder, Grand Abolisher, Kozilek's Predator, Natural Order, Overwhelming Stampede, Parallel Lives, Priest of Titania, Quirion Ranger, Seedborn Muse, Teferi's Protection, Village Bell-Ringer, Worldly Tutor. (The brief says "Dionus, Elvish Visionary"; the real card is "Dionus, Elvish Archdruid".)
- Guide rewritten (bullets, no tables, no history); the Import list, by-type lines and fixture come from `cardgen deck emiel /tmp/handoff/emiel-final-list.txt --offline` (the Commander line was set by hand to Emiel: the generator does not rewrite it).
- Plan `data/plans/emiel.toml`: no `[[line]]`, wish rows for the loop pieces, doublers, Dionus and Craterhoof; no Genesis Hydra or Wildwood Scourge; no key card row.
- Ownership: outgoing cards removed from `have`/`proxy`, the 19 incoming cards added to `proxy` with a dated "provisional" comment. Printings: the 19 outgoing lines removed; incoming cards have no printing line, so they use the default printing (said in the CHANGELOG ownership line).
- CHANGELOG: section renamed to "Emiel the Blessed", 2026-12-08 entry with the package-level change. FINDINGS: header, plan, and a "NOT simulated" entry with the swap breakdown by package, counts, the old Trostani baseline labelled as the retired list's (t3 22.1%, t4 30.6%, 1,500 games, seed 500000, verified against `/tmp/handoff/trostani-b3-baseline-t3.txt` and `-t4.txt`), what a paired run can and cannot measure.
- `documents/engine-support.md` section renamed "Emiel the Blessed" with the new limits text; the older text about cards that left is kept in one bullet.
- Tests: `adv_trostani_mirri.rs` (plan loads with no lines and no key card, wish rows name the loop pieces and never the X creatures, `emiel_loop_pieces_have_no_combo_lines_yet`, tiers t4-t5, guide/import/fixture agreement with the package bullets summing to 64, creature and walker counts 32 and 1); `adv_trostani_prayer.rs` (Teferi's Protection in the deck and the guide, Bracket 4, six Game Changers, incoming cards are proxies, 11 enchantments, 11 instants); `adv_trostani_conclave.rs` (commander Emiel, Trostani in the 99).
- Test-side fixes needed by the new list (no engine change): `enters_census_double_allow.txt` loses the rows for The Doctor, EMH and Vinelasher Adept (the census requires every allowlisted card to be in a deck); the bounded-turns test in `adv_trostani_mirri.rs` counts a permanent copy by `phys.or(cd)` (a Phyrexian Metamorph or Mirage Mirror copy of my Moss Diamond was counted as the opponent's duplicate, t5 seed 83).
- Probes: `practice_ability_probe.rs` TO_FIX gets "emiel: Quirion Ranger"; `practice_trigger_probe.rs` UNPROBED gets "emiel: Quirion Ranger" and TO_FIX gets "emiel: Awakening Zone (Start)". Each has a comment saying found 2026-12-08, cause not investigated, open for JD, not accepted.

Commit C: CLAUDE.md Opponent tiers: `emiel t4-t5 (Emiel Bracket 4 tokens and blink list; this key was trostani until 2026-12-08, and --deck trostani is now refused)` replaces the trostani t3-t4 entry (2 lines changed).

## Verification run

All under `systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=0`, in the background. Free disk 1359G at the end; rust/target kept.
- After A: `cargo test --release --workspace --no-fail-fast`: 11000 passed, 0 failed (`/tmp/emiel-testA2.log`; an earlier run had four anticipated failures, fixed: workflow ordering, retired seat has no plan, Cloudshift seat, practice fixture regeneration).
- After B: same command: 11001 passed, 0 failed (`/tmp/emiel-testB3.log`; two earlier B runs had the failures listed in the B test fixes above and the two new probe gaps, all addressed).
- `scripts/cardgen validate`: "all decks passed". `audit` and `audit --paths`: clean (Full 2656, Full-auto 293, Approximate 137, Partial 16, Unmodeled 0 across card slots).
- `CARDGEN_ALLOW_WRITE=1 scripts/cardgen export --offline` after B: `data/cards.json` and `data/decks.json` byte-identical to the committed files (`cmp`).
- `git grep '"trostani"'` in rust/data/scripts: only the retired-key refusal list in `adv_cali3_cli.rs`. `deck.trostani|audit/trostani`: only a history comment in `data/ownership.toml` and the CHANGELOG rename entry. `trostani_counters`: card code, tests, `card_overrides.toml` comments, `engine-limits.md` citations (module name stays).
- Old-vs-new list diff: exactly 19 out and 19 in.

## Ownership (what is provisional)

- The 19 incoming cards are all `proxy` in `[deck.emiel]`, provisional: JD has not said which he owns. Worldly Tutor and Grand Abolisher are certainly proxies (his copies are in the Tymna/Thrasios deck).
- The 19 outgoing cards left their lists: eight were `have` (Something Worth Saving, Archon of Absolution, Follow the Lumarets, Cartographer's Survey, Sunblast Angel, Guiding Hydra, The Doctor (EMH), Vinelasher Adept), eleven `proxy`. The eight owned cards are now out of this deck (no home recorded for them in the card-homes ledger yet).
- `confirmed = "2026-12-06"` on the table is unchanged and now overstated for the new cards; JD should confirm.
- Printings: the incoming cards use the default printing (no line in `data/printings/emiel.txt`).

## Gaps and limits found (none accepted)

- Quirion Ranger: no person activation in practice mode (ability probe) and unprobed (trigger probe). Cause not investigated.
- Awakening Zone: the upkeep "you may create a Spawn" is chosen for the person without a question (trigger probe). Cause not investigated.
- The three infinite lines are not played by the AI (EM-L6), EM-L1 three-blink cap, EM-L5 Dionus reset ruling open, EM-L2 Emiel always paid, EM-L3 Aura Shards threshold, EM-L7 Bell-Ringer cast: all in `documents/engine-limits.md`, all open, none accepted here. A paired sim measures the fair game only.
- The AI's Cloudshift rule (`impls/trostani_misc.rs`, read by `ai/pool.rs`) stays keyed to this deck although no Cloudshift is in the list now (harmless, unchanged).
- `documents/engine-limits.md` still says "Decks: trostani" and "trostani t3-t4" in several entries (lines about 4, 11, 146, 160, 282): the brief allows only path-string changes there, and the rename precedent (#442) left it too. It needs a ledger pass.
- Model status of incoming cards: Full except Parallel Lives and Enlightened Tutor (Full-auto) and Teferi's Protection (Approximate, JD's waiver). Below-Full cards still go to JD in one list: Parallel Lives, Enlightened Tutor (Full-auto) and Teferi's Protection.

## Open questions

- Which of the 19 incoming cards does JD own (ownership), and where do the eight owned outgoing cards go (card-homes ledger)?
- Plan wish scores are unmeasured (provisional); the paired run (new list vs old Trostani list, t4 and t5, explain on) needs JD's approval and runs under the coordinator.
- Dionus ruling (EM-L5) is still open.
- `scripts/test-impact.json` was hand-edited (key and file renames, `uses`); the coordinator should regenerate it with `scripts/test-impact-gen`.
- Opus's note counted 23 green creature cards; my count from the Scryfall cache is 22 (Eyeless Watcher is devoid, and Emiel is white). The FINDINGS entry uses 22.
- Stale "Decks: trostani" text in `engine-limits.md` (above).
- Probe gaps for Quirion Ranger and Awakening Zone need tickets or fixes.

## KB:

KB: `cardgen find --name NAME --full` for each of the 19 incoming cards, Emiel the Blessed, Trostani Selesnya's Voice and the guide's named cards (Thalia the Survivor, Topiary Lecturer, Hardbristle Bandit, Black Panther, Genesis Hydra, Wildwood Scourge, Cathars' Crusade, Sphere of Safety, Restoration Angel, Sunpearl Kirin, Ephemerate, Guardian Project, Austere Command, Heroic Intervention, Craterhoof Behemoth); `cardgen validate`, `audit`, `audit --paths`, `export --offline`; list counts from `data/scryfall_cache.json` and `data/decks.json` (data 2026-11-22, roles rules-only; role tags not used for any judgement).
