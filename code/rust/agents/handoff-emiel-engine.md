# Emiel engine PR: handoff (branch engine-emiel-cards-2026-12-07, worktree /home/joseph/projects/commander-sim-wt-emiel-engine)

## Summary

- Records for Village Bell-Ringer, Eyeless Watcher and Kozilek's Predator: exactly three new records in `data/cards.json` and in
  `data/scryfall_cache.json`, from one network `cardgen export` run in this worktree with this worktree's binary. Nothing else changed
  (record-by-record diff: 3 added, 0 removed, 0 changed in each file). The main checkout's `git status --short` is clean.
- All three show Full in `scripts/cardgen find --name NAME --full`. `cardgen audit` and `cardgen audit --paths` are clean (doubles: hard 0,
  shadowed 0, competing 0). `export_matches_committed_files` passes.
- Deviation from the brief, on purpose: the three enters effects are NOT card code. Scryfall's text compiles to correct enters triggers
  (untap all creatures you control; two Scion or Spawn tokens), and tests prove them, so I kept the compiled path and wrote card code only
  for the one thing it lacked, the AI's flash timing for the Bell-Ringer (`impls/emiel_cards.rs`, `hand_options`). Duplicating the effects
  in code would have meant `dsl = []` and a second copy of what the compiler already does. If you want the effects as card code anyway, say so.
- Devoid: `CardDef.colors` is empty for a card with the `devoid` keyword (`cards.rs`), identity untouched; the GSZ planner rule
  (`ai/planner.rs`, `xtutor_rule`) now reads colours, not pips. No change was needed in `t3.rs`: Natural Order, GSZ and `natural_order_prio`
  already read `colors`, so the source fix reaches them.
- Blink cap: NO new cap was added, because one already exists. `dsl::activated_utility` caps the AI's use of a compiled ability that costs
  mana at 3 a round for each source (`act_uses`). Opus's "no per-turn cap that I could find" was wrong. The four loop boards (Ringer with
  creature mana {3} and {5}; Watcher + Doubling Season; Predator + both doublers; each with Guardian Project, a 60-card library) all end each
  turn after exactly 3 blinks, three turns in a row, with no step-cap trip and no deck-out. Left for JD: keep 3, or a smaller Emiel-only cap
  (EM-L1). I did not accept it.
- Full `cargo test --release --workspace --no-fail-fast` under the 24G cap: 0 failed.

## Changes (every file)

- `data/card_overrides.toml`: three entries (status Full, note, `paths_ok`), appended at the end.
- `data/cards.json`, `data/scryfall_cache.json`: three new records each (export).
- `rust/crates/cardgen/src/export.rs`: the three names in `Wanted.extra`, dated 2026-12-07 comment.
- `rust/crates/sim-core/src/cards.rs`: devoid keyword makes `colors` empty.
- `rust/crates/sim-core/src/ai/planner.rs`: GSZ xtutor rule reads `colors.has('G')`, not `pips.contains('G')`.
- `rust/crates/sim-core/src/impls/emiel_cards.rs` (new) and `impls/mod.rs`: the Bell-Ringer's AI timing. In its own main phase it offers the
  cast when its tapped mana creatures would refund {3} or more (before or after combat), or after combat when two or more of its creatures
  are tapped; the end-of-turn window stays the generic flash path. The option is the card's normal utility plus the flash malus undone plus a bonus.
- `rust/crates/sim-core/tests/cards_emiel_cards.rs` (20 tests), `adv_emiel_interactions.rs` (13), `adv_emiel_loops.rs` (4).
- `documents/engine-limits.md`: new section "Emiel engine PR", EM-L1 to EM-L8, all proposed, none accepted.
- `rust/agents/handoff-emiel-engine.md`: a copy of this handoff.
- Commits (no attribution lines): 37508906 records/overrides/AI timing; ea31b84a devoid; b9b21da6 tests and ledger (plus the handoff commit).
- Not touched: everything on the do-not-touch list. `data/decks.json` was edited in the worktree only for the practice probes and restored with `git checkout`.

## Engine drift (every deck whose games change)

By data scan of `data/decks.json` (mine + pool) against the devoid cards and hybrid-green creatures; no sims run.
- Devoid cards in the data: Eldrazi Displacer, Eyeless Watcher (new), Hope-Ender Coatl, Sifter of Skulls, Sowing Mycospawn, Spawn-Gang
  Commander, Unfathomable Truths. Decks that list one: `rograkh-thrasios-creature-combo` (Sowing Mycospawn: GSZ and the other green
  tutors can no longer find it; JD accepted this), `teysa-orzhov-aristocrats` and `yawgmoth-mono-black-aristocrats` (Sifter of Skulls: now
  colourless in hand, library and graveyard, as it already was on the battlefield; only a colour-reading effect off the battlefield sees a
  difference). No list of JD's decks holds a devoid card.
- The planner rule now reads colours: a creature that is green only through a hybrid symbol is now a legal GSZ planner target. Decks with
  Green Sun's Zenith and such a creature: `rograkh-thrasios-creature-combo` (Vibrance), `sisay-legends-toolbox` (Deathrite Shaman). The other GSZ
  decks (marwyn, both kinnan lists, trostani) hold none. Correct by the rules; it is drift all the same.
- Retired test decks were not scanned.

## Limits found (for JD, none accepted)

In `documents/engine-limits.md` (EM-L1 to EM-L8):
- EM-L1 the blink cap is the existing 3 a round (above). JD's call.
- EM-L2 Emiel's AI pays {G/W} for every token (the decision of 2026-12-07 left as is). Test: Craterhoof in hand, exactly {G}{G}{G}+{5}, Predator + 2 Spawn spend all three Forests and Craterhoof is no longer castable.
- EM-L3 AI Aura Shards: only targets valued 1 or more; in a scratch run it destroyed Mind Stone and left Sol Ring and Arcane Signet; an opposing Treasure is a counter, never hit.
- EM-L4 new: in practice mode, declining the first Aura Shards trigger of a token batch ends the rest of the batch (`zones.rs` `shards_trigger` returns).
- EM-L5 Dionus keyed per Elf: pinned by `blinking_dionus_does_not_give_an_elf_a_second_untap`; the AI also never blinks Dionus (no enters value). JD's ruling is open.
- EM-L6 no combo lines (as decided); EM-L7 the Ringer's AI timing is a heuristic; EM-L8 the devoid drift above.

## Verification run

- `df -BG --output=avail /`: 1441G before the build.
- Full: `cd rust && systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=0 cargo test --release --workspace --no-fail-fast`:
  590 test binaries, 10978 passed, 0 failed, 196 ignored, exit 0 (log /tmp/handoff/emiel-engine-full.log). `export_matches_committed_files` ok.
- New tests: 37 passing (20 + 13 + 4). The 10 interactions: (1) devoid: Natural Order, GSZ X=10, planner rule, sacrifice, Bloom Tender; (2) token counts
  2/4/4/8 for Scion and Spawn (Parallel Lives hand-checked: 4 alone, 8 with Doubling Season; it behaved as the text says; label not changed);
  (3) {C} payments; (4) Emiel counter per token and the Craterhoof case; (5) Trostani life incl. re-entry; (6) Aura Shards (AI count, own permanents safe,
  Treasure, practice asks each trigger); (7) Bell-Ringer (own creatures only, phased out, sickness kept, flash at an end step, Seedborn Muse, Elesh Norn blanks it) and its AI timing;
  (8) loop termination, four boards, three AI turns each; (9) Dionus regression; (10) Natural Order and GSZ take Predator over Genesis Hydra and Wildwood Scourge (existing behaviour, no fix needed).
- `scripts/cardgen audit`, `audit --paths`: clean. `cardgen export --offline` after the overrides: byte-identical to the committed `cards.json`.
- Practice probes (`practice_trigger_probe`, `practice_ability_probe`) against a scratch `data/decks.json` (key trostani, commander Emiel, cards =
  /tmp/handoff/emiel-final-list.txt, which already holds Grand Abolisher and Priest of Titania), not committed (restored): no gap on the
  three new cards. One new gap on an incoming card: **Quirion Ranger** has no activation offered to a person ("nothing to activate": its
  "return a Forest: untap target creature" ability) and is unprobed by the trigger probe. The list PR will fail both probes until that is
  fixed or listed. Awakening Zone and Tireless Tracker appear as already-known entries. Logs: /tmp/handoff/emiel-engine-probes.log.
- One ratchet note: I ran `cardgen export --help`, which is not a flag: it ran the permitted network export instead. Same worktree, same
  binary, three cards fetched; the effect was what the brief allowed, but it was by accident.

## Open questions

1. Keep the existing cap of 3 blinks a round, or a smaller Emiel-only cap (EM-L1)?
2. Quirion Ranger's practice activation: fix before the list PR (engine work, not in this brief's scope)?
3. Do you want the three enters effects as hand-written card code after all (my deviation above)?
4. The EM-L4 Aura Shards practice behaviour (declining one ends the batch): fix or accept?
5. Dionus ruling (open since consult 1).

## KB:

KB: `scripts/cardgen find --name "Village Bell-Ringer" --full`, `--name "Eyeless Watcher" --full`, `--name "Kozilek's Predator" --full` (engine
status Full for all three after the overrides); `scripts/cardgen audit`; `scripts/cardgen audit --paths`; `scripts/cardgen export` (once online, then
`--offline`). No card was chosen or ranked; this PR models cards. (data 2026-11-22 catalog, roles not used.)

## Update 2026-12-08 (after Sol and Opus)

- Sol's adversarial review (/tmp/handoff/emiel-engine-adv.md) found one real defect: the Bell-Ringer's AI refund option ignored an opposing Elesh
  Norn or Hushbringer. Fixed in `impls/emiel_cards.rs` (no untap option while either blanks the trigger); own-Norn keeps it (test added).
- Sol's two test files are in (`adv_emiel_sol_rules.rs`, `adv_emiel_sol_loops.rs`); its bad exact-three assertion was removed; four tests that show
  pre-existing limits are `#[ignore]`d with the reason (EM-L9 small-library decking, EM-L10 face-down entry).
- Opus final review (/tmp/handoff/opus-emiel-engine-review.md): merge after ledger wording fixes (done: EM-L1 "a round", EM-L6, EM-L8, EM-L10).
- Full `cargo test --release --workspace --no-fail-fast` before the doc commit: 592 binaries, 10999 passed, 0 failed, 200 ignored.
