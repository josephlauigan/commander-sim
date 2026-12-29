# Engine limits ledger

One bullet for each known engine limit, ticket and practice gap that reaches one of JD's eight decks (scion (zirda from 2026-12-19, loot since 2026-12-27), molecule_man,
captain_sisay (emiel until 2026-12-20), tymna_esior, lurrus, jin_gitaxias, bontu, noctis), or is listed in the last section because it reaches
none of them. Built from origin/main at 05dc666f on 2026-12-06, the probe lists and ignored tests in
`code/rust/crates/sim-core/tests`, each deck's `documents/audit/<deck>/FINDINGS.md`, `documents/engine-support.md`, and the unmerged branches
named below. This file is the place to add or change a line the day a limit is accepted, proposed or fixed (during a batch of engine PRs, in the docs-sync PR: see "Engine PRs leave the shared docs to one docs sync" in `CLAUDE.md` and `AGENTS.md`).

**2026-12-28 Mikaeus and Lurrus merge.** The key `mikaeus` left `my_decks.toml` (the list is the test seat `mikaeus_retired`; its FINDINGS are in `documents/audit/retired/mikaeus/`), and `lurrus` now names that deck's combo list with Lurrus of the Dream-Den as commander, tiers t4-t5. The sacrifice-lock list that was `lurrus` is the test seat `lurrus_edicts_retired`. In the entries below, written before this date, `mikaeus` and `bontu` name the retired Mikaeus list, most of which is now in `lurrus`, and `lurrus` names the sacrifice-lock list. The entries have not been re-keyed one by one.

**2026-12-27 Jin-Gitaxias retirement.** The key `jin_gitaxias` left `my_decks.toml` (the list is the test seat `jin_gitaxias_retired`; its FINDINGS are in `documents/audit/retired/jin_gitaxias/`) and no deck took its slot. In the entries below `jin_gitaxias` still names the retired list. Its cards that moved to live decks bring their entries with them: the list of who took what is in `decklists/CHANGELOG.md`, 2026-12-27. The entries have not been re-keyed one by one.

**2026-12-20 key rename.** The key `emiel` became `captain_sisay` (Captain Sisay is the commander, Emiel the Blessed is in the 99); the deck's findings are under `documents/audit/captain_sisay/` and its guide is `decklists/JD/captain_sisay_legends.md`. In the entries below a deck written "Emiel" or `emiel` names this deck.

**2026-12-21 key rename.** The key `karn_reforged` became `jin_gitaxias` (the commander is Jin-Gitaxias, Progress Tyrant since 2026-12-20; no card changes); the deck's findings are under `documents/audit/jin_gitaxias/` and its guide is `decklists/JD/jin_gitaxias_artifacts.md`. In the entries below a deck written `jin_gitaxias` was `karn_reforged` when the entry was written, and `--deck karn_reforged` is now refused.

**2026-12-19 Scion retirement.** The key `scion` left `my_decks.toml` (the Scion Dragons list is the retired test seat `scion_dragons_retired`; its plan file, Commander Spellbook file and FINDINGS are kept under that name or in `documents/audit/retired/scion_dragons/`) and `zirda` (Zirda, the Dawnwaker, t4-t5) took its slot. In the entries below `scion` still names the retired Dragons list (a test seat); Zirda's engine facts are in `documents/audit/zirda/FINDINGS.md` and no ledger entry has been audited against it yet (below-Full cards in the Zirda list: Zirda, Breeches, Beast of Burden, Bygone Colossus, Dragon's Rage Channeler, Manaform Hellkite, Purphoros, Sarkhan, Dragonsoul, Teeka's Dragon, Teferi's Protection, Belbe's Portal).

**2026-12-11 reshuffle.** The keys sheoldred, gix and karn_gilded left `my_decks.toml` (retired test seats now: their lists, plan files and FINDINGS are kept) and ulamog, thraximundar and bontu (`mikaeus` until 2026-12-11 later) took their places. In the entries below a retired key still names the retired seat. Entries were not re-audited card by card for the new keys: where an entry names a card that now sits in ulamog, thraximundar or mikaeus, the new deck reaches it too (Mikaeus's list holds the Gix engine, the sacrifice and drain package and Recurring Nightmare; Thraximundar's holds the edicts, Grave Pact, Tergrid and Hexing Squelcher; Ulamog's holds the Eldrazi, Urza lands and Karn Liberated). A card-by-card remap of the "Decks:" fields is a follow-up.

Reach rule (used for every "Decks:" entry): a limit reaches a deck if the card or rule is in that deck's own list, or in a pool deck
(`code/data/decks.json` `pool`) that the deck plays against at one of its own tiers (`code/data/my_decks.toml`; noctis and
lurrus t3-t4, captain_sisay t3-t4 (key `emiel`; t4-t5 until 2026-12-19), jin_gitaxias, molecule_man and mikaeus t4-t5, tymna_esior t5-t6, scion t5 (zirda t4-t5 from 2026-12-19, loot since 2026-12-27)). A pool deck's card reaches by the
second route is written "as an opponent at tN". A limit is in the last section only if neither route reaches any of the eight.
The 2026-12-06 audit of the entries that moved decks recorded the moved decks and, where it checked, the opponent routes; an "as an opponent" note on such an entry is not a complete list of the decks that route reaches.

How to read a bullet:
- `id` - plain effect - decks reached - status - fixing ticket or PR - source.
- **Status** is one of: open; accepted by JD on a date; ticket; fixed in a PR number; fixed in PR3 (#452, open) or PR4 (unmerged,
  in progress); or fixed on a named unmerged branch.
  "Accepted" appears only where a FINDINGS file, a guide or the running ledger records JD's word, with its date. Everything
  else is open.
- PR3 is the branch `pr3-engine-correctness-2026-12-03`, pushed and open as #452
  (https://github.com/josephlauigan/commander-sim/pull/452): Captain America crew taps, Tinybones, surveil under Rest in Peace,
  Blood Moon with Haven and Mire, modal lands tapped late, dying creature's own trigger, Gamble and Mardu Charm discards.
  PR4 is the branch `pr4-trigger-order-2026-12-03` (Herald's Horn, Ajani lore, Summon: Bahamut, the trigger-guard work): unmerged
  and in progress. Whichever of #452 and this ledger merges second gets a short commit flipping the PR3 lines to "fixed in #452".
- Ids that repeat across packages carry a prefix: GIX (Gix engine), ELD (Karn Eldrazi proposal), LIL (Liliana the Repentant),
  MON (Eldrazi Monument), STW (Tombstone Stairwell), BRG (Planar Bridge), TR (Trostani tickets), TT (Tymna/Thrasios), KG (Karn
  Gilded), KR (Karn Reforged), SH (Sheoldred), UD (Ur-Dragon), PA/PT/PC/PX (practice gaps from the ability, trigger and choice
  probes and other practice items).
- Engine status words come from `code/scripts/cardgen audit --mine` on origin/main (Full, Full-auto, Approximate, Partial,
  Unmodeled). They are flagged facts about the engine, never a verdict on a card.
- Where a bullet gathers several tests or numbered limits with one root, the source note lists them.

## Practice gaps (a person's seat)

JD plays mainly over LAN, so a gap here shows in every game he plays.

Reopened by JD on 2026-12-06 (earlier accepted under the old standard):
- P1 - Reassembling Skeleton's return ({1}{B}) is offered to a person only in their own main phase with an empty stack; the card
  allows it whenever they have priority. Decks: gix. Status: open (accepted 2026-12-03, reopened 2026-12-06). Plan item 2d.
  Source: `human/alt.rs:30-32,88-104` (`timing_ok`, `gy_alts`); documents/audit/gix/FINDINGS.md:73-74.
- L-F - nothing exiled "playable this turn" during cleanup (Containment Construct's card) can be cast in that cleanup; the AI
  never casts in cleanup, so only a person loses the option. Decks: gix. Status: open (accepted 2026-12-02, reopened 2026-12-06).
  Plan item 2d. Source: documents/audit/gix/FINDINGS.md:55-56.
- P2 - when an AI controls Gix and a person's creature hits that AI's opponent, the person is asked whether to pay 1 life and draw
  with no chance to respond to the trigger first. Decks: gix, only at a practice or LAN table where an AI seat plays gix or sheoldred
  (Gix is in both lists). Status: open (accepted 2026-12-03, reopened 2026-12-06). Source: documents/audit/gix/FINDINGS.md:75-76.

Abilities a person cannot activate (`practice_ability_probe.rs` TO_FIX, lines 212-227; each entry is a card the probe finds with no
person activation):
- PA-top - Sensei's Divining Top: only the AI's desired draw is offered, and rearranging runs automatically at upkeep. Decks:
  jin_gitaxias. Status: open; plan item 2b. Source: `practice_ability_probe.rs:219`.
- PA-rack - Scroll Rack runs automatically at upkeep; a person has no manual activation or hand selection. Decks: jin_gitaxias.
  Status: open; plan item 2b. Source: `practice_ability_probe.rs:218`.
- PA-mutavault - Mutavault keeps the AI's attack and just-played guards; no unrestricted person activation. Decks: jin_gitaxias.
  Status: open; plan item 2b. Source: `practice_ability_probe.rs:217`.
- PA-hall - Hall of Echoes: no person activation in the driven state. Decks: jin_gitaxias. Status: open; plan item 2b. Source:
  `practice_ability_probe.rs:213`.
- PA-depths - Dark Depths' {3} ice-counter removal is the AI's hand-written path, so a person cannot make Marit Lage. Decks:
  jin_gitaxias. Status: open; plan item 2b. Source: `practice_ability_probe.rs:220`.
- PA-stage - Thespian's Stage's {2},{T} copy of Dark Depths is the AI's hand-written path; a person has nothing to copy with.
  Decks: jin_gitaxias (engine status Approximate). Status: open; plan item 2b. Source: `practice_ability_probe.rs:221`.
- PA-klegacy - Karn, Living Legacy: a stub record, so a person is offered none of her three loyalty abilities. Decks: jin_gitaxias
  (Unmodeled). Status: open; ticket (Karn engine work, plan item 3a). Source: `practice_ability_probe.rs:222`;
  documents/engine-support.md (Karn, Legacy Reforged limits).
- PA-sorin - Sorin, Imperious Bloodlord: a person cannot activate it; the trigger probe also shows the AI choosing for the person
  at all three loyalty abilities (PT-sorin). Decks: gix (moved from emet_selch 2026-12-06). Status: open; plan item 2c. Source: `practice_ability_probe.rs:214`.
- PA-dralnu - Dralnu, Lich Lord: body-only record, so no {T} flashback grant is offered. Decks: emet_selch (Partial). Status: open;
  ticket (plan item 3a). Source: `practice_ability_probe.rs:223`.
- PA-blackgate - The Black Gate: no person activation in the driven state. Decks: sheoldred (Partial). Status: open; plan item 2c.
  Source: `practice_ability_probe.rs:215`.
- PA-sarkhan - Sarkhan, Dragonsoul: no person activation in the driven state. Decks: scion (Partial). Status: open; plan item
  2c. Source: `practice_ability_probe.rs:216`.
- PA-liliana-lh - Liliana, the Last Hope: only her -2 is compiled, and `dsl::human_abilities` offers activated abilities only, so a
  person can use none of her loyalty abilities. Decks: gix (Partial on main). Status: fixed in PR #456
  (a card-code walker with a person's choices; Full). Source:
  `practice_ability_probe.rs:224`.
- PA-varragoth - Varragoth, Bloodsky Sire: body-only record, so the Boast tutor is not offered. Decks: lurrus (Partial; in for Diabolic Tutor 2026-12-11 later; it was in the retired gix box). Status: open;
  ticket (plan item 3a). Source: `practice_ability_probe.rs:225`.

Triggers where the AI chooses for the person (`practice_trigger_probe.rs` TO_FIX, lines 1010-1016):
- PT-jace - Jace, Wielder of Mysteries: the mill target is chosen for a person. Decks: karn_gilded. Status: open; plan item 2c.
  Source: `practice_trigger_probe.rs:1011`.
- PT-sphinx - Sphinx's Tutelage: the draw-trigger choices are pending for a person. Decks: karn_gilded (Partial). Status: open; plan
  item 2c. Source: `practice_trigger_probe.rs:1012`.
- PT-tefTut - Teferi's Tutelage: the draw-trigger target is pending for a person. Decks: karn_gilded. Status: open; plan item 2c.
  Source: `practice_trigger_probe.rs:1013`.
- PT-sorin - Sorin, Imperious Bloodlord: the loyalty choices of all three abilities are pending for a person. Decks: gix (moved from emet_selch 2026-12-06).
  Status: open; plan item 2c. Source: `practice_trigger_probe.rs:1014`.
- PT-unprobed - sixteen cards the trigger probe cannot drive, each with its reason (cards not modelled, or a trigger the driven
  moments never fire): Eye of Ugin, Hall of Echoes, Thespian's Stage, Karn Living Legacy, Ulamog the Defiler, Ulamog the Infinite
  Gyre, Emet-Selch of the Third Seat, Dralnu, Liliana the Last Hope, Varragoth, Nicol Bolas, The Black Gate, Sarkhan Dragonsoul,
  Reaper King, The Mind Stone, The Soul Stone. Decks: jin_gitaxias, emet_selch, gix, karn_gilded, sheoldred, scion. Status:
  open. The probe cannot see a person path for them. Source: `practice_trigger_probe.rs:1083-1136`.

Choices made by the AI for the person (`practice_choice_probe.rs` TO_FIX, lines 261-264):
- PC-feign - FIXED in the Mikaeus recursion PR (Feign Death is Full: a person chooses its target; remove this line after merge). Original text: its return-on-death effect and target choice were unparsed, so a person was asked nothing. Decks: sheoldred
  (Unmodeled). Status: open; ticket (plan item 3a). Source: `practice_choice_probe.rs:262`.
- PC-malice - Undying Malice: the same gap as Feign Death. Decks: sheoldred (Unmodeled). Status: open; ticket (plan item 3a).
  Source: `practice_choice_probe.rs:263`.

Other practice gaps:
- PR-chorus - Elven Chorus: the person path does not offer Rings of Brighthearth's copy. Decks: none of the eight (Rings is in
  tymna_esior, Chorus in scion). Status: open, low priority. Source: `practice_rings_probe.rs:439`.
- PX-agent - a person's search (tutor, land ramp, land to hand, Unmarked Grave, Entomb, Buried Alive) returns before
  `agent_for` is checked, so under an opposing Opposition Agent the person keeps the card the Agent should take; the AI path honours
  it. Decks: emet_selch (Unmarked Grave), scion (Entomb), at the t4 and t5 tables that hold the Agent. Status:
  accepted by JD 2026-12-02 (Liliana package, limit L9 of the Repentant note); plan item 2d proposes a fix. Source:
  `engine/tutors.rs:104-122`, `engine/zones.rs:2183-2190,2343-2349`; `adv_stage2_piles.rs:112`; documents/audit/noctis/FINDINGS.md:222.
- PX-cancel - "cancel" ends the session and `yes_no` falls back to "yes" after five invalid answers, so cancel is not "no" on an
  optional prompt. Decks: all eight. Status: spec given by JD 2026-12-06 ("cancel" on an optional prompt declines the optional choice;
  mandatory choices keep asking); build in plan step 2d after an Opus spec check. Source: `human/choices.rs:110,122,431`;
  /tmp/handoff/overnight-decisions-2026-12-06.md (decision 1).
- PX-trigorder - a person's trigger-order list has no sensible default (ordering is asked, the default is the engine's order).
  Decks: all eight at tables with simultaneous triggers. Status: ticket (practice-UX list). Source: documents/audit/gix/FINDINGS.md:296-312.
- PX-rankle - Rankle's modes are asked when the trigger resolves, not as it goes on the stack. Decks: gix. Status: ticket
  (practice-UX list); plan item 2d. Source: documents/audit/gix/FINDINGS.md:309-312.
- PX-miracle - the miracle prompt occurs inside Sensei's Divining Top's resolution, before Top is put on the library (CR 603.3).
  Decks: jin_gitaxias (Molecule Man, Top). Status: ticket; plan item 2e. Source: `adv2_molecule_man.rs:497`.
- PX-pod - Birthing Pod: FIXED in the T1 PR (the two-life Phyrexian payment for the AI and a person; a person now picks any creature as fodder, token and commander included, and the card; the Pod can be activated the turn it enters). Remaining AI-side limits are T1-L2, T1-L5, T1-L13 and T1-L15 below, all open for JD (not accepted). Remove this line after merge.
- PX-reaper-may - The Reaper, King No More: a person is never offered its "may" (the card is always taken, once each turn); Reaper
  King's enters hook asks which permanent to destroy and has no decline. Decks: karn_gilded. Status: open (named in the probe's
  allow-list; no acceptance date recorded). Source: `practice_trigger_probe.rs:1064-1065,1125`; documents/audit/karn_gilded/FINDINGS.md:37.
- PX-braids - a person who is the chapter III target of Braids's Frightful Return is made to sacrifice whenever any eligible
  permanent exists; the "lose 2 life and the controller draws" branch is not offered. Decks: emet_selch. Status: open (in the guide
  and engine-support; the person's other Braids choices were fixed in #434). Source: documents/engine-support.md (Emet-Selch);
  documents/audit/noctis/FINDINGS.md:169.
- PX-necro - a person's practice Necropotence offers the whole life total, is refused under a life or ability lock, and checks for a
  loss before exiling. Decks: gix, tymna_esior. Status: accepted by JD 2026-12-04 ("accept all the limits", #437). Source:
  documents/audit/tymna_esior/FINDINGS.md:476 (reads "Named limits, for JD"); memory tymna-thrasios-novel-wins-2026-12-04.md:14 (the acceptance).
- PX-teferi-lands - a person's Teferi's Protection shows lands tapped (not phased out) and empties floating mana. Decks:
  karn_gilded, tymna_esior. Status: open; the 2026-11-24 waiver is superseded, JD approved building the phasing design on 2026-12-06. Source:
  `code/data/card_overrides.toml:5067-5069`; documents/design-teferis-protection-phasing.md.
- PX-bmc - Black Market Connections asks a person for its modes after the response window. Decks: sheoldred. Status: open (named
  "practice only" in the findings, no acceptance). Source: documents/audit/sheoldred/FINDINGS.md:122.
- PX-theorist-ward - the Theorist's practice -2 pays ward per target in a per-target loop, so one unpaid ward cannot counter the
  whole ability (the same root as the ward limit in the rules section). Decks: scion (The Theorist, Jace Beleren). Status:
  accepted by JD 2026-11-21 (engine-wide, three ignored tests); plan item 2f proposes the fix. Source: `theorist_adversarial.rs:265,279,292`.
- PX-hydra - Trostani: a person with several counter effects is asked the order once for each creature Guiding Hydra's trigger
  touches (T16), and a trigger with nothing to do is not put on the stack, so a person cannot respond to it (T17). Decks: trostani.
  Status: open (put to JD, not accepted). Source: documents/audit/captain_sisay/FINDINGS.md:192-246.
- PX-oring - the shared Oblivion Ring helper (Prayer of Binding's family): in practice a person cannot cast one with no legal target
  and the target a person picks at the cast is ignored. Decks: trostani (Prayer of Binding is fixed; the rest of the family is in no
  deck of the eight). Status: ticket T23, open. Source: documents/audit/captain_sisay/FINDINGS.md:238-241.

## Rules and timing limits (shared engine)

Trigger order and timing:
- T6s - whenever a person is seated, every trigger batch takes the stack path (`abilities_answered` returns true), and on that path
  windowless hooks run early inside the probe and misplaced guards drop triggers. Reaches every practice game; hits Gix's
  combat-damage trigger (dropped), Braids's Frightful Return, Gleaming Splendor and Steel Hellkite (impure). This is the top
  practice defect. Decks: all eight in practice, and sims only at tables where an ability answer is held or a copier is ready.
  Status: ticket; plan item 2a. 2a-1 (engine core: probe nets, per-ability windows, the forced-stack census, and the named hooks
  Map, Valakut, Pestilence, Linvala, Keeper, Gleaming Splendor, The Cabbage Merchant, Marvin) is built on branch
  `engine-2a1-stack-core-2026-12-06`; the sweep of the remaining hooks (2a-2) is open. Source: `engine/stack.rs:594-597`; census in /tmp/handoff/pr4/census.txt.
- T6 - on the no-response (fast) path, an intervening "if" (CR 603.4) is read when the trigger is processed, not when it triggers;
  PR4 narrows the fix to hooks whose Oracle text has such an "if". Decks: trostani (Felidar Sovereign), tymna_esior
  (Near-Death Experience, Triskaidekaphile); gix left this line when Asylum Visitor left its list 2026-12-06. Status: fixed in PR4 (unmerged, in progress). Source: documents/audit/captain_sisay/FINDINGS.md:215;
  `adv_trostani_life.rs:453`.
- T7 - the no-response trigger loop resolves the active player's triggers first, ignoring APNAP for a late key. Decks: all eight at
  tables with a non-active player's trigger. Status: ticket (not built in PR4 so far). Source:
  `adv_trostani_life.rs:541`; `adv_gix_c.rs:586`; documents/audit/captain_sisay/FINDINGS.md:216.
- T6c - a targeted trigger with no legal target when the batch began that gains one mid-batch (CR 603.3d) is not probed on the fast
  path; rare, and the fast path picks targets at resolution. Decks: all eight (rare). Status: ticket. Source: /tmp/handoff/opus-pr4-t6.md:129-130.
- T-tgt - hand-written triggered abilities with targets or modes chose them as they resolved, not as they went on the stack
  (CR 601.2c, 603.3c, 603.3d, 608.2b). Step 2a-5a (the core) adds `engine/choice.rs` (`TrigChoice`, `Spec`, `Slot`), the
  `stack::target_window` helper, the choose pass after the person orders their triggers, the mirror on `StackItem.ctx.target`,
  and the `Game::ttgt_full` flag (off: the no-response path chooses as the trigger resolves, with the changes listed below), and converts 16
  exemplar hooks (`impls/push_choice.rs`). The other targeted and modal hooks (143 cards) sit in `tests/push_choice_exempt.txt`
  as `pending 2a-5:` until the sweep PRs 2a-5b to 2a-5i; the flip PR (2a-5z) sets the flag and asserts none is left. Named limits
  accepted by JD: L1 a graveyard-card target that leaves and returns while the trigger waits is the same card (no zone-change
  identity for cards); L2 a copy keeps its original's targets (a person is not offered new ones, step 2d; the AI never takes
  them); L3 "becomes the target" effects (ward, Phantasmal Image) on a hand-written trigger's targets stay at resolution until 2f;
  L4 retargeting a hand-written trigger: the AI's Redirect Lightning still redirects only compiled abilities and a person's
  Deflecting Swat finds no new target for one (`protect.rs:85`); L5 an `EtbOnce` item bundles a card's tag-driven enter abilities
  into one stack item (CR 608.2b and 603.3d applied per ability inside it); L6 Outlaws' Merriment's random mode is drawn at
  resolution (in no deck). Status: in progress (2a-5a core built). Source: documents/audit/gix/FINDINGS.md "T-tgt".
  **With `ttgt_full` off the no-response path still changes** (each is a correction or an intended conversion, none is a
  chooser bug, so a same-seed run differs from before the PR on these and only these): (1) Terror of the Peaks and Forerunner
  of the Legion token triggers are queued one per token; they ran inline inside the token-making effect, and now resolve after
  it, with Panharmonicon repeats, in batch order; (2) state-based actions run between the enters triggers of one source for
  different entering permanents (rule below); (3) five source-presence guards are gone (Vito, Enduring Tenacity, Witch of the
  Moors, Forerunner, Smaug: a trigger already on the stack resolves though its source left, CR 113.7a) and so is Smaug's
  zero-Treasure guard (no intervening if, CR 603.4); (4) Smaug and Orcish Bowmasters mark damage on a survivor, where the old
  code expected the target to die; (5) `human::choices::damage_targets` leaves out the controller's own shrouded creature (the
  helper is shared with callers that are not converted); (6) the shared `targetable_by` reads the controller of the trigger
  (Reaper King, The Reaper, Dread Tiller); (7) an AI pick that is not a legal target (Leyline of Sanctity, Shalai, shroud, protection
  from the source's colour; the two the 60-seed census found, Clavileño's and Forerunner's, were the controller's own creatures)
  now goes to a legal opposing target, or, when the picker finds none, the trigger is skipped (the AI's legacy skip until the
  flip, where `force_legal` takes over; Orcish Bowmasters and Smaug name only an opponent's creature or planeswalker, never
  their controller's own permanent); before it was dealt to the illegal target. The same-seed and speed checks of
  the design (`/tmp/handoff/pr4/inert.sh`; all-decks CPU ratio at most 1.03, gix t4 look-ahead at most 1.05) are to be run
  and their differences attributed to this list. The state-based-action rule, as of the last commit of the core
  (e05ae470): `resolve_batch` runs `check_state` between two enters triggers of one source and controller for different entering
  permanents; its reach is every `Call::Etb` hook (Etb and LandEnters, any "whenever a creature enters" hook with several
  entrants from one source, Haliya), not only the per-token queues; Panharmonicon repeats for one permanent are excluded. It is
  narrower than CR 704.3 (F5). Tickets from the final review of 2a-5a: F1 `EtbOnce` removal slot is `Slot::one` for a mandatory
  target (before the flip); F2 `Spec::force_legal`: modal "any number" may choose zero modes (CR 603.3c), and it needs a least-bad
  order (flip); F3 the flip's choose pass in `triggered_now`: fill `trig_pending`, index 0 first, the per-ability split of a
  multi-ability hook, `EtbOnce`, the fast path's statistics and RNG (flip); F4 Terror of the Peaks re-reads "you control", creature
  and power as it resolves (CR 603.4; T6s class); F5 state-based actions between every two resolutions and before priority
  (CR 704.3) are an engine-wide gap, not only here (priority runs none): measure at a baseline; also the audit-only ghost slots
  break the adjacency test, so an SBA can be skipped that production runs; F6 closed (`etb_once` takes the stored choice at
  entry); F7 the design's P11 classification of the 34 inline engine windows and the generic fizzle and asked-once sweeps
  (before the sweeps scale); F8 the mirror (`ctx.target`, `ctx.face`) for case-4 inline items outside a batch; F9 `player_legal`
  ignores colour hexproof (Veil of Summer); F10 `TrigChoice::sync_mirror` can duplicate a target when a retarget moves the first
  mirror to another target already chosen (reachable only through L4).
- T6b - "trigger time" on both paths is when the batch is flushed (after the resolving spell finishes), not the instant of the event.
  Decks: all eight. Status: ticket. Source: /tmp/handoff/opus-pr4-design.md:64.
  Gleaming Splendor's part is FIXED (branch engine-splendor-t6b-2026-12-06): it had been wrong in both directions (two cards
  drawn in one resolution gave two Treasures; an opponent who drew in the draw step and then resolved "draw two", or a wheel,
  gave none) because every held Draw trigger read the final `draw_n`. `zones::draw_cards` now stamps the draw ordinal into the
  Draw trigger at event time (`Call::Draw { ord }`, `Game::draw_ord` inside the hook, as `discard_ev` does for Discard) and
  Splendor tests `draw_ord == 2`. The ordinal is read beside the `draw_n` increment,
  before anything that can run card effects, so a draw trigger that causes another draw (Niv-Mizzet, Parun plus Vilis; Psychosis
  Crawler plus Vilis) cannot give the original card a later card's ordinal. Splendor's T6b part is fixed in full (Splendor is still affected by
  T-extra-turn-stamp, below). Tests:
  `tests/splendor_t6b.rs`, `tests/adv_splendor_events.rs`, `splendor_two_draws_in_one_resolution_create_exactly_one_treasure`.
  The rest of T6b stays a ticket; the other Draw hooks still read `draw_n`, by two mechanisms. Queued hooks read the count when
  held triggers flush (T6b proper): Black Widow, Agile Avenger (`tymna_cards.rs:230`, `draw_n != 2`: Splendor's old bug in both
  directions), Consecrated Sphinx (`t4.rs:980`: its once-per-turn key is built from `draw_n`, so two held draws read one count and
  the second trigger is suppressed), Trouble in Pairs (`t3_aurelia.rs:160`: reads `>= 2` once per turn, mostly robust). Faerie
  Mastermind (`partials.rs:2102`) runs at once, is never held, and is exposed only to a nested draw: a compiled draw trigger that
  draws (Niv-Mizzet, Parun plus Vilis; Psychosis Crawler plus Vilis) bumps `draw_n` before it reads, so it can draw twice for one
  turn's second card. All pre-existing and unchanged here; the fix path is `Game::draw_ord`, which any of them can switch to.
- T-extra-turn-stamp - same root as TURNSTAMP (below): `Game::turn_stamp` is round and active player only, so any extra turn a
  seat takes right after its own turn (Time Warp, Emrakul, the Aeons Torn) reuses the previous turn's per-turn counters, not only
  loyalty: the draw count `draw_n` stays at its old value, so Splendor's "second card each turn" misses on the later turn.
  Decks: scion (Emrakul, the Aeons Torn), any pool deck with extra turns; Splendor in karn_gilded when an opponent takes one.
  Pre-existing; it touches every per-turn counter and is not changed here. Status: ticket. Source:
  `adv_splendor_events.rs` `consecutive_extra_turns_start_a_new_draw_count` (ignored).
- T6r-valakut-bounce - Valakut Exploration's pile is per player and card id, so a card played from it and bounced to hand the same
  turn is still read as exiled at cleanup (CR 400.7). Decks: pool lord-windgrace-jund-lands t2; no JD deck faces t2. Status:
  ticket. Fix sketch: remove a card from `valakut_cards` when it leaves the hand by being played (`turn::play_land_card` and the
  cast-from-hand path); card id equality is then enough, because a card back in hand is no longer in the pile. Source:
  `adv_2a1_cards.rs` `valakut_played_then_bounced_card_is_not_still_exiled_at_cleanup`.
- T-transform-ctl - Growing Rites of Itlimoc's transform is modelled as `leave` plus `add_land`, so a stolen Rites becomes a land
  owned by the thief (`new_perm` sets owner and controller alike), and a control effect with a duration keyed to the old PermId is
  lost. Pre-existing; needs a control change. Decks: pool marwyn (t3) and rograkh (t6). Status: ticket.
- T-probe-swallow - four callers swallow the probe's stop signal: `t0_stella.rs:1050` (Cursed Mirror, `.ok()??`),
  `engine/repl.rs:546` (replacement order, `unwrap_or(0)`), `impls/common.rs:2491` (Spark Double, `.ok().flatten()`) and
  `dsl/mod.rs:452` (`ask_target`, `.ok().flatten()`). Each must re-raise `Stop::Probe` and `Stop::Cancelled`. They are effect
  paths (enter and counter replacements, target choice), reached by a probe only through a pre-window write that the audit
  already lists; with a person at the table the old double prompt is now a silent default. Status: ticket for 2a-2. Design
  verification item 3 (`practice_trigger_probe` with `probe_audit` on and `prompt_in_probe` empty) moves to 2a-2 too.
- T-ctl - a hand-written trigger already on the stack reads its controller from its source as it resolves, not when it triggered
  (Tinybones, The Raven Man; Reaper King's queued hook rechecks the entrant's controller). Only an instant-speed steal in response
  shows it. Decks: karn_gilded (Reaper King, `adv2_reaper_king.rs:636`); The Ur-Dragon's attack trigger was the same class (see UD-attack; once
  `urdragon-ur-attack-fix` merges, drop The Ur-Dragon from this line, since it then reads its controller from the trigger).
  Status: ticket; plan item 2a. 2a-1 fixed the engine half (the stack item keeps its trigger-time controller, the audit lists a
  mismatch) and the named hooks (Tinybones, The Raven Man, Growing Rites, Gleaming Splendor, The Cabbage Merchant, Map, Linvala,
  Keeper, Pestilence, Valakut; the `adv_pr3_edges` test runs); the sweep of the other hooks is 2a-4. Source: `adv_pr3_edges`; /tmp/handoff/opus-pr3-final.md:153,169,360.
- T-wipe - creatures destroyed together do not die at the same moment for leaves-the-battlefield look-back (CR 603.10a): `zones::die`
  runs one death at a time, so a Blood Artist or Pawn of Ulamog earlier in the order sees only what died before it. Decks:
  gix (Blood Artist, Pawn of Ulamog, Mikaeus and its Servant, moved from emet_selch 2026-12-06; Falkenrath Noble in a wipe), karn_gilded (Dread Tiller, The Reaper),
  emet_selch (as an opponent at t3: Blood Artist and Pawn of Ulamog in korvold-jund-sacrifice), jin_gitaxias annihilator (Karn Eldrazi build) and Emrakul, the Exigent Doom's ward sacrifice (two drain observers, Blood
  Artist and Zulaport Cutthroat, among the three sacrificed: the earlier sees one death fewer, 5 drains instead of 6; reached by jin_gitaxias at t5
  against yawgmoth-mono-black-aristocrats only; ignored test `adv_lili2_emrakul.rs` `ward_sacrifice_of_two_drain_observers_drains_for_every_death_each_saw`). Status: accepted by JD 2026-11-25 for The Reaper and Dread Tiller only; open
  for the others; ticket; plan item 2g. Source: `adv_e2.rs:564,584,594,433,958`; documents/audit/karn_gilded/FINDINGS.md:34-37.
- BAHAMUT - Summon: Bahamut counted its stats twice (`bahamut_enters` ran in the probe as well as the resolution). Decks: scion.
  Status: fixed in PR4 (unmerged, in progress). Source: /tmp/handoff/engine-plan-opus.md:110.
- UD-attack - The Ur-Dragon's attack trigger checks `owner` and `live` before its window, so the trigger was lost when the Dragon was
  removed in response (the draw engine of JD's commander), and it recounted the Dragons when it resolved, so a Dragon token exiled in
  response shifted the count. Decks: scion. Status: fixed on the unmerged branch `urdragon-ur-attack-fix` (not in PR3 or PR4):
  the trigger resolves independently of its source and counts the Dragons that attacked, through a new opt-in `attack_counts` slot
  (d95c711f, 2026-11-26, and the adversarial-test commit 8489d74b); not merged; plan item 1d. Source: `impls/t45_urdragon.rs:255-259`;
  `git show urdragon-ur-attack-fix:audit/urdragon/FINDINGS.md` (2026-11-26 entry).
- UD-L1 - the attack narrowing is made when the attack trigger is dispatched, not at the declaration, so attack payloads written as
  inline code or compiled DSL triggers (`combat.rs:687-709`) can act before it; rare in this deck. Decks: scion. Status: accepted
  by JD 2026-11-26 (on the unmerged branch `urdragon-ur-attack-fix`, audit/urdragon/FINDINGS.md:160). Source: that branch's FINDINGS.
- UD-L2 - a Firebender Ascension copy of the trigger recomputes the narrowing when the Ascension's own trigger resolves, instead of
  copying the original trigger's list (two ignored tests). Decks: scion. Status: accepted by JD 2026-11-26 (same source). Source: that
  branch's FINDINGS:160; commit 8489d74b.
- UD-1 - practice gap: a person cannot choose a legal Aura for The Ur-Dragon's "put a permanent card onto the battlefield" (`ur_attack`
  excludes every Aura; the comment is wrong under CR 303.4f); the AI leaving an Aura is fine. Decks: scion. Status: ticket (JD
  2026-11-26; on the unmerged branch). Source: that branch's FINDINGS:161; the ignored test `human_may_put_aura_onto_existing_legal_creature`.
- UD-2 - `magda_attack` (`impls/t6_legends2.rs`) has the same early return on the source leaving that `ur_attack` had. Decks: Magda,
  Brazen Outlaw is in no deck of the eight; it is in prosper-rakdos-exile-treasure, so it reaches emet_selch, gix, karn_gilded,
  jin_gitaxias, sheoldred and trostani as an opponent at t4. Status: ticket (JD 2026-11-26; on the unmerged branch). Source: that
  branch's FINDINGS:161.
- UD-3 - other attack hooks count their attackers when they resolve instead of as the attack was declared and could adopt
  `attack_counts`, each after an Oracle check: `kindred_attack` (`impls/mine.rs`), `linden_attack` (`t45_heliod_zur.rs`), `t3.rs`
  FableGoblin, `t0_giada.rs`, `titania.rs`, `t12_isshin.rs`, `cloud.rs`. Decks: scion (Isshin, by card name) and, as an opponent, Giada (aurelia-boros-extra-combats, t3: emet_selch, sheoldred, trostani)
  and Titania (t3 and t4 pool decks); the other hooks were not looked up. Status: ticket (JD 2026-11-26; on the unmerged branch). Source: that branch's FINDINGS:161.
- UD-4 - the guards on `hoard_etb` and `other_nontoken_dragon` read the battlefield when the trigger resolves. Decks: scion (Lathliss, Miirym) and, as an opponent at t5 (miirym-temur-dragons: Dragon's Hoard, Lathliss,
  Miirym), gix, karn_gilded, jin_gitaxias, tymna_esior and scion. Status: ticket (JD 2026-11-26; on the unmerged branch). Source:
  that branch's FINDINGS:161.
- HORN-AJANI - Herald's Horn looked at the top card too early, and Ajani Fells the Godsire added a lore counter in the probe. Decks:
  Herald's Horn is in edgar-markov-mardu-vampires, so it reaches emet_selch, gix, karn_gilded, jin_gitaxias, sheoldred and trostani as
  an opponent at t4 (the Horn fix moves their t4 tables; gix's L-C1 names it); Ajani Fells the Godsire is in no listed deck. Status:
  fixed in PR4 (unmerged, in progress). Source: /tmp/handoff/pr4-build.md; documents/audit/gix/FINDINGS.md:57-60.

Death, leaving play and replacement effects:
- GIX-L-D1 - Falkenrath Noble does not drain on its own death (the same gap in Cordial Vampire, Vengeful Bloodwitch, Rundvelt
  Hordemaster, Butcher of Malakir). Decks: gix. Status: accepted by JD 2026-12-02 as an interim; fixed in PR3 (#452, open, commit
  3cf1a33c, "dying permanent's own trigger fires"). Source: documents/audit/gix/FINDINGS.md:63-65; `adv_gix_d.rs:1166`.
- SURV-RIP - surveil does not fire the graveyard event and puts cards into the graveyard under Rest in Peace; Gamble and Mardu
  Charm discarded by hand and skipped the discard path. Decks: scion (Gamble), at tables with an
  opposing Rest in Peace (gix left this line when Doom Whisperer left its list 2026-12-06). Status: surveil event and Gamble and Mardu Charm discards fixed in PR3 (#452, open); surveil under Rest in
  Peace fixed in PR3 (#452, 3bc42ea6); Gamble and surveil skipping Tergrid, Raven Man and Tinybones fixed in PR3. Source: `adv_gix_d.rs:412`;
  /tmp/handoff/opus-pr3-final.md:332.
- TINYBONES - Tinybones, Trinket Thief was modelled as another card's ability, and its "lose 1 life" read as damage. Decks: as an
  opponent at t3 (tergrid-mono-black-disruption): emet_selch, sheoldred, trostani; no deck of the eight holds it. Status: fixed in
  PR3 (#452, open, commits 08b4c2ac and 05a868ee). Source: /tmp/handoff/opus-pr3-final.md:201.
- RUNDVELT - the Rundvelt Hordemaster record was corrected to Approximate (a data override and re-export; a ticket to model it properly
  stays open). Decks: as an opponent at t4 (krenko-mono-red-goblins): emet_selch, gix, karn_gilded, jin_gitaxias, sheoldred, trostani.
  Status: record fixed in PR3 (#452, open; decision 4 of /tmp/handoff/overnight-decisions-2026-12-06.md); the full model is a ticket.
  Source: /tmp/handoff/engine-plan-opus-brief.md:33.
- RIP-MILL - `zones::mill` and discards put cards into the graveyard under Rest in Peace (no `repl::no_graveyard` check), so Tergrid
  can take a card discarded under it at gix t5 against Zur, and Liliana the Repentant's mills see cards the real game exiles. Decks:
  gix (t5 table), emet_selch (LIL-L7). Status: ticket (Karn engine PR graveyard step). Source: documents/audit/noctis/FINDINGS.md:220,224;
  /tmp/handoff/opus-pr3-final.md:361-364.
- RIP-SAC - Rest in Peace and Hushbringer drop the sacrifice event for every card that listens to it on the death path (Mirkwood Bats
  misses its drain). Decks: gix (Mirkwood Bats, moved from emet_selch 2026-12-06), emet_selch (as an opponent at t3 and t4: Mirkwood Bats in korvold-jund-sacrifice and prosper-rakdos-exile-treasure). Status: accepted by JD 2026-12-02 (named L3 of the Thraximundar note) and 2026-11-30 (Bats).
  Source: documents/audit/noctis/FINDINGS.md:254,350-351; `adv_thraximundar.rs:94,105,462,474`.
- LIFE-DMG - some "loses life" triggers are treated as damage, so damage prevention and Phyrexian Unlife wrongly apply (Marionette
  Apprentice among them; Tinybones fixed in PR3). Decks: emet_selch. Status: ticket (a short census-and-fix PR). Source:
  /tmp/handoff/opus-pr3-final.md:365-368.
- MIK-CMD - Mikaeus's undying on a commander: a destroy wipe that kills Mikaeus first loses the undying; the return overwrites Doubling
  Season and Solemnity effects; a borrowed commander cannot use that player's Mikaeus; the AI cannot undie it a second time; a person
  is not offered the command-zone choice. Decks: gix (Mikaeus, the Unhallowed, moved from emet_selch 2026-12-06; the commander is now Gix). Status: accepted by JD 2026-12-02 (named
  for Thraximundar; same path, JD has not re-confirmed for Emet-Selch). Source: documents/audit/noctis/FINDINGS.md:251-259;
  `adv_thraximundar.rs:72,130,142,166,178,190,548,630`.
- CMD-RETURN - a graveyard-exile effect (Bojuka Bog) before the end step strands a commander in exile with no command-zone choice, and
  a commander that returns and dies again before the same end step can be returned again. Decks: emet_selch. Status: open
  (named in the findings, no acceptance recorded). Source: documents/audit/noctis/FINDINGS.md:489-491.
- GIX-L7 - a commander discarded from the hand always goes to the command zone (the owner may legally leave it in the graveyard);
  a discarded commander skips the graveyard (CR 903.9a). Decks: gix. Status: accepted by JD 2026-12-02. Source:
  documents/audit/gix/FINDINGS.md:48-49.
- STOLEN-CMD - a stolen opponent's commander turns on the Karn Reforged Forge bonus (`Atom::CmdOut` reads `perm.is_cmd` of any
  permanent the player controls). Decks: jin_gitaxias (rare). Status: open. Source: `adv_e2.rs:846`.
- DEVOTION-CMC - `CardDef::cmc` differs from the printed mana value for 9 cards (Spite // Malice, Wear // Tear, Gitaxian Probe among
  them), so Grim Servant's devotion and tutor read wrongly in a library holding one. Decks: gix (Grim Servant, moved from emet_selch 2026-12-06) only if its library holds one
  of the nine (the three named are not in the list). Status: open. Source: `adv_e2.rs:173`.

Ward, protection, targeting:
- WARD-ALL - ward is paid per target inside `engine/removal.rs` `apply_removal`, which returns success after an unpaid ward, so an
  unpaid ward counters only the warded target of a multi-target ability, and the AI picks the warded permanent although "up to one"
  would let it skip it. Decks: scion (The Theorist), karn_gilded (Hexing Squelcher), jin_gitaxias (Emrakul, the Exigent Doom,
  ward). Status: accepted by JD 2026-11-21 (three engine-wide limits); plan item 2f fixes it together with the Karn Eldrazi ward limit. Source:
  `theorist_adversarial.rs:265,279,292`.
- ELD-L7 - ward paid as the effect lands (the same root as the limit above), for Ulamog and Emrakul. Decks: jin_gitaxias. Status:
  proposed by Opus 2026-12-02, not accepted; closed by the ward fix. Source: memory ledger (Karn Eldrazi proposals).
- KG-ward - Hexing Squelcher's ward and "can't be countered" are applied where a targeted effect lands, and about 185 card-code
  `untargetable` call sites were not audited one by one. Decks: scion (the card is in the Scion list since 2026-12-12; karn_gilded is retired). Status: accepted by JD 2026-11-05 for the Karn Gilded deck; carried over to the Scion deck by JD 2026-12-12. Source:
  documents/audit/karn_gilded/FINDINGS.md (Hexing Squelcher note); documents/engine-support.md.
- PROT-RECHECK - `apply_removal` does not recheck protection from the spell's colour at resolution (Unsummon). Decks: none of the
  eight (Unsummon left the emet_selch list 2026-12-05). Status: open. Source: `cards_unsummon.rs:265`.
- WALK-neut - walker options ignore `neutered`. Decks: scion, jin_gitaxias, karn_gilded, tymna_esior (walkers at a table with
  an opposing effect). Status: accepted by JD 2026-11-21. Source: memory (theorist-map-bauble-swaps-2026-11-21).
- TURNSTAMP - loyalty uses are stamped by round and seat, so a consecutive extra turn of the same seat is not a new turn and a
  planeswalker used the turn before cannot activate on it. Decks: scion (Emrakul, the Aeons Torn's extra turn), jin_gitaxias
  (Emrakul, the Exigent Doom). Status: accepted by JD 2026-11-21 (loyalty stamp); proposed as limit L1 of the Karn Eldrazi build, not
  accepted; build it with the Emrakul card (plan item 3b). Source: `adv_molecule_man.rs:269`; `theorist_adversarial.rs:571,577`.

Casting, costs, mana:
- SNAP - Snapcaster Mage grants flashback but `do_cast_with` pays only the printed flashback cost, so a card with its own printed
  flashback (Forbidden Alchemy) is cast at {6}{B}, not {2}{U}; the AI's option generation hides the granted cost; a person's cast
  cannot select it; the printed life cost blocks the mana-only grant. A marked counterspell is never cast as a counter, and an X spell
  the AI casts from the graveyard has X = 0. Decks: emet_selch (Snapcaster Mage, Forbidden Alchemy). Status: open (three of the four
  ignored tests are on the AI and payment side; fixing moves emet_selch sims); plan item 2e. Source: `adv_snapcaster.rs:78,90,101,114`;
  documents/audit/noctis/FINDINGS.md:99.
- AETHER - Aetherflux Reservoir triggers only on instants and sorceries (`engine/cast.rs`), even for an ordinary paid cast. Decks:
  trostani. Status: ticket; plan item 2e. Source: `adv2_molecule_man.rs:182`.
- GSZ - the generic creature tutor (Green Sun's Zenith) ends in the graveyard instead of shuffling back into the library. Decks:
  trostani. Status: ticket T20; changes every deck that plays it, so same-seed checks first. Source: `adv_trostani_mirri.rs:389`;
  documents/audit/captain_sisay/FINDINGS.md:226.
- STAGE2 - colour indicators are ignored when a card has no coloured mana cost (Dryad Arbor, Pact of Negation), "other" excludes by
  CardId not by name (Morcant's Loyalist), Intuition's search does not require different names, and cancelling an opponent's pile split
  loses the pile. Decks: emet_selch (Intuition, in its own list since 2026-12-06); as an opponent: Intuition (kraum-tymna-blue-breach-midrange, t6) and Dryad Arbor (rograkh-thrasios-creature-combo,
  t6) reach tymna_esior; Pact of Negation (five t5 and t6 pool decks) reaches gix, karn_gilded, jin_gitaxias, scion at t5 and
  tymna_esior at t5 and t6; Morcant's Loyalist is in lathril-golgari-elves (t1) and reaches none. The pile tutor's other users were
  not checked. Status: ticket. Source: `adv_stage2_filters.rs:183,194`; `adv_stage2_piles.rs:89,95,166`.
- MIRRI - Mirri's "each opponent can't block with more than one creature" is a block hook tied to her being on the battlefield, so it
  ends if she leaves before blockers (T18), and it restricts only the opponent she attacks in a split attack (T19). Decks: trostani.
  Status: ticket, open (put to JD, not accepted). Source: `adv_trostani_mirri.rs:262,279`; documents/audit/captain_sisay/FINDINGS.md:222-225.
- REAPER-KING - Living Death returns creatures one at a time so King misses the simultaneous Scarecrow (named limit 2). Decks:
  karn_gilded. Status: ticket; plan item 2e. Source: `adv2_reaper_king.rs:590`. Reaper King's selected target in its stack context
  is closed by T-tgt step 2a-5a (the stack item carries it; `adv2_reaper_king.rs:576` passes).
- DIAMOND-MARE - three bugs: `spell_has_color` ignores devoid (gains life for a colourless spell), a prepared Bloodletting cast fires no
  cast event and misses the Mare's life gain, and a fused Wear // Tear is read as red only. Decks: sheoldred (Diamond Mare, Leech
  Collector). Status: open. Source: `adv_diamond_mare.rs:313,338,593`.
- LIL-F - Liliana the Repentant's five defects found by the adversarial pass: F1 Tishana's Tidebinder's response skips the whole enters
  event, F2 `zones::mill` ignores Rest in Peace, F3 under Rest in Peace the rule's sacrifice was counted twice, F4 `lili_enters` was
  counted in a hook Hushbringer or Elesh Norn can blank, F5 a 0-toughness token that dies as a state-based action gives no trigger.
  Decks: emet_selch. Status: F1, F2 and F5 accepted by JD 2026-12-02 as named limits L6, L7 and L8 of the Repentant note (no deck holds
  Tidebinder or a 0-toughness token; L5 there is the Orc Army, not an F item); F3 and F4 are fixed on main and pass (`self_mill.rs:149-155`,
  `self_mill.rs:464-470`). Ticket: the stale `#[ignore = "F3..."]` and `"F4..."` attributes at `adv_liliana_repentant.rs:548,562`
  should be removed after a run confirms the two tests pass; test-only, for the next engine PR that touches self_mill. Source:
  `adv_liliana_repentant.rs:216,299,548,562,702`; documents/audit/noctis/FINDINGS.md:211-222.
- KUPKEEP - Karn's upkeep artifact counter misses Constructs (`DataKey::Artifact`). Decks: jin_gitaxias. Status: open; JD reserved
  this fix. Source: `cards_mycosynth_golem.rs:156`.
- HYDRA-DATA - Genesis Hydra is exported as 0/1 instead of 0/0, so every Hydra is X/(X+1) and survives a blink; the fix is one tag and
  a `cardgen export`. Decks: trostani. Status: ticket; waiting on JD's OK for the export. Source: `adv_trostani_choices.rs:501`;
  documents/audit/captain_sisay/FINDINGS.md:204-206.
- TR-T1..T5 - counter-replacement tickets and a last-known-information gap: T1 replacements can revive a zero-counter placement, T2
  above six counter modifiers the order is not the best one, T3 changeling list lacks Hydra, T4 face-down creature subtypes, T5 no
  general last-known information (equipped bonus lost before the dies trigger; also Trostani's last known toughness). Decks: trostani.
  Status: open (pending JD; the deck reaches T5 only). Source: `adv_trostani_counters.rs:103,117,227,238,339`;
  `adv_trostani_life.rs:163`; documents/audit/captain_sisay/FINDINGS.md:208-215.
- TR-A - Hushbringer / Torpor Orb and Panharmonicon with Wildwood Scourge: whether counters put on a creature as it enters count as
  "caused by entering" (A5, A7), and the 2^16 cap on seventeen Branching Evolutions (A14). Decks: trostani (one Branching Evolution,
  no Panharmonicon). Status: open (rules question pending JD). Source: `adv_trostani_counters.rs:191,204,544`;
  documents/audit/captain_sisay/FINDINGS.md:195-200.
- TR-C - Trostani engine tickets: C4 (T8) block triggers bypass trigger-copier extras (Roaming Throne), C8 (T9) Sphere of Safety counts
  itself but not a phased enchantment, C2/C5 Cloudshift in practice, T10 a non-lethal Dismember ignores its -5/-5 so Hydra
  distributes anyway (`adv_trostani_guiding.rs:467`). Decks: trostani (Sphere of Safety, Guiding Hydra). Status: open (pending JD).
  Source: `adv_trostani_misc.rs:165,568`; documents/audit/captain_sisay/FINDINGS.md:216-217.
- TR-ANIM - `Perm.plus` is the only store for a land's +1/+1 counters, so counters put on an animated land's stand-in are lost when it
  ends and proliferate cannot find them. Decks: trostani (no animate or proliferate card today). Status: open (put to JD, not accepted).
  Source: documents/audit/captain_sisay/FINDINGS.md:52-55.

Mana and payment (the shared planner):
- MANA-LANTERN - Chromatic Lantern's granted ability: the payment planner checks life per land, not the combined cost of several
  life-cost lands (two Mana Confluences at 2 life), and Blood Moon switches off the Lantern's granted ability. Decks:
  tymna_esior (Lantern, Mana Confluence), karn_gilded (Mana Confluence; Blood Moon at krenko t4). Status: accepted by JD
  2026-11-26 (a, b, c); tickets for the is_pain tiebreak and Mount Doom. Source: `adv_arzakon_mana.rs:85,196`;
  documents/audit/tymna_esior/FINDINGS.md:90.
- MANA-LANTERN2 - further Lantern limits: Mana Confluence at 1 life or with a locked life total makes no mana even when Urborg gives a
  free {B} ability, a Lantern's one-mana alternative on a multi-mana land drops Nyxbloom Ancient's multiplier and Nissa's bonus,
  the planner's choice among several such sources depends on pip order, Damping Sphere hides the alternative, Crypt Ghast and Dryad of
  the Ilysian Grove recolour, and City of Brass and painlands have no low-life guard. Decks: tymna_esior (Urborg, Mana Confluence,
  City of Brass, Ancient Tomb); karn_gilded (Confluence, City of Brass). Status: open (found by Sol's second review, not approved by
  JD). Source: `adv_arzakon_mana2.rs:163,178,189,200,223,235,292,358,375`; documents/audit/tymna_esior/FINDINGS.md:91.
- MANA-LEYLINE - Leyline of the Guildpact's gained-mana alternative: 14 ignored FAIL probes (Vibrance, Workshop restriction, Karoo,
  Cradle, Coffers, Damping Sphere, Nyxbloom, Crypt Ghast, Blood Moon timestamp, last-known colour). Decks: karn_gilded (Leyline), and
  only at tables with an opposing Blood Moon or Damping Sphere; none of the interacting cards is in the deck. Status: open. Source:
  `adv_kyodai_leyline.rs:405-889`; documents/audit/tymna_esior/FINDINGS.md:217.
- BRG-L8 - Planar Bridge can be tapped for Urza's mana and again for its own {T}; needs the shared mana planner to reserve the source.
  Decks: jin_gitaxias. Status: open (named limit, see the PR text). Source: `adv2_planar_bridge.rs:310`.
- BRG-L10 - a Bridge-fetched fetch land ignores an opponent's nonbasic-lands-enter-tapped effect. Decks: jin_gitaxias (rare; the deck
  holds no fetch land). Status: open (named limit). Source: `adv2_planar_bridge.rs:123`.
- KR-art-cost - Power Artifact's {2} reduction: an {X} cost is overcharged, and so is a hybrid or Phyrexian cost; a compiled ability of an
  artifact only through an effect keeps the printed check; the AI never pays Walking Ballista's {4}; ward is not paid when the Aura is
  aimed at an opponent's warded artifact; the Staff of Domination + Faeburrow Elder loop and Thrasios or the Staff as mana sinks
  are not modelled. Decks: tymna_esior (Power Artifact), jin_gitaxias (the charge reaches its artifacts). Status: open (none
  accepted). Source: `code/data/card_overrides.toml` (Power Artifact note, line 3801); documents/audit/tymna_esior/FINDINGS.md:423,438.

Combat:
- COMBAT-1 - combat models one blocker per attacker (`engine/combat.rs` `assign`). Decks: all eight (engine-wide). Status: open (the
  ignored test says accepted, the findings say JD to accept; no date). Source: `adv_kr_model.rs:99`.
- COMBAT-WALKER - planeswalker attacks are assigned after blockers, opponents' generic burn never aims at planeswalkers, damage to a
  noncreature planeswalker skips prevention and ward, and opponents over-value a walker whose ultimate reads as game-ending.
  Decks: scion (Arzakon, Sarkhan), jin_gitaxias and tymna_esior (walkers). Status: accepted by JD 2026-11-23. Source:
  documents/audit/tymna_esior/FINDINGS.md:154-157.
- KR-jitte - Umezawa's Jitte: no trigger for Pariah-redirected damage, Gisela's halving not applied, and the counters are added at once
  instead of by a stack trigger (the opponent gets no priority, lifelink comes after). Decks: jin_gitaxias. Status: open (the
  ignored tests say accepted limit; the findings say JD to accept; no date). Source: `adv_kr_model.rs:225,288,627,646`;
  documents/audit/retired/jin_gitaxias/FINDINGS.md:59.
- GIX-L1 - vehicles crew only on their controller's turn, before combat, to attack: Smuggler's Copter never loots when it blocks and
  Cryptcaller Chariot never blocks. Decks: gix (Smuggler's Copter left the deck 2026-12-06; the Chariot stays). Status: accepted by JD 2026-12-02. Source: documents/audit/gix/FINDINGS.md:43-44.
- GIX-L4 - Drana's first-strike counters arrive after this combat's regular damage (combat damage is one step). Decks: as an opponent at t4 (Drana, Liberator of Malakir in edgar-markov-mardu-vampires): sheoldred, emet_selch, trostani, karn_gilded, jin_gitaxias, gix. Left gix 2026-12-06.
  (Approximate). Status: accepted by JD (earlier; date not recorded). Source: documents/audit/gix/FINDINGS.md:45-46.
- TT-fblthp - Fblthp with first or double strike: end-of-combat cleanup is skipped for a defender eliminated after the first-strike
  step, blocker damage carried between the steps leaves out `flare_star`, and other combat-damage triggers resolve before Fblthp's.
  Decks: tymna_esior. Status: accepted by JD 2026-12-04 (#437). Source: documents/audit/tymna_esior/FINDINGS.md:474 (reads "Named limits, for
  JD"); memory tymna-thrasios-novel-wins-2026-12-04.md:14 (the acceptance).

Engine facts of the Gix package:
- GIX-L6 - Bitter Triumph's 3 life is paid as it resolves, so a countered Triumph costs none. Decks: gix, sheoldred, emet_selch.
  Status: accepted by JD 2026-12-02. Source: documents/audit/gix/FINDINGS.md:47.
- GIX-L8b - graveyard cards have no object identity, so Necropotence's, Moonstone's and Containment Construct's "that card" triggers can
  find a card that left the graveyard and came back before the trigger resolves. Decks: gix (Necropotence and Containment Construct; Moonstone, Harsh Mistress left the list 2026-12-06). Status: accepted by JD 2026-12-02.
  Source: `adv_gix_a2.rs:515`; documents/audit/gix/FINDINGS.md:50-52.
- GIX-L-A - copies of one card cannot be told apart (an exiled-and-playable Swamp and a real one in hand). Decks: gix. Status:
  accepted by JD 2026-12-02. Source: documents/audit/gix/FINDINGS.md:53-54.
- GIX-L9 - Tergrid's steal is inline, not a trigger, so it always beats an opponent's own Necropotence trigger. Decks: gix. Status:
  accepted by JD 2026-12-02, re-accepted 2026-12-03. Source: documents/audit/gix/FINDINGS.md:66-67.
- GIX-L-C2 - Hypnotic Specter triggers on combat damage only (Oracle: any damage to an opponent). Decks: gix. Status: accepted by JD
  2026-12-02. Source: documents/audit/gix/FINDINGS.md:61-62.
- GIX-L8res - Necropotence matched the discarded card by id, so after Tergrid took a discarded basic it could exile an older copy.
  Decks: gix. Status: accepted by JD 2026-12-03; fixed in PR2 (#431, per the running ledger). Source: memory ledger.
- P3 - modal lands (Fell the Profane // Fell Mire, Witch Enchanter // Witch-Blessed Meadow, Malakir Rebirth // Malakir Mire) are tapped a
  moment after they enter, so a card that watches lands enter sees them untapped. Decks: gix, trostani, sheoldred. Status: accepted
  by JD 2026-12-03; fixed in PR3 (#452, open, commits 1d9a4855 and 1ec6bed9). Source: documents/audit/gix/FINDINGS.md:77-79.
- MOON-LANDS - under Blood Moon, Haven of the Harvest and Malakir Mire did not enter untapped. Decks: sheoldred (Malakir Mire), at a
  table with an opposing Blood Moon. Status: fixed in PR3 (#452, open, commit 6ea96818). Source: /tmp/handoff/opus-pr3-final.md.

Emet-Selch engine limits (accepted):
- LIL-L - Liliana the Repentant: L1 catalogued loops (Mikaeus + Triskelion, Yawgmoth) resolve as one result, so her mill is never
  applied per iteration; L2 the AI removes her only through a free sacrifice outlet; L3 other self-mill ignores the library size; L4
  Syr Konrad's "creature card leaves your graveyard" clause; L5 a new Orc Army fires no enters event for other cards; L6 Tishana's
  Tidebinder silences other enters hooks; L7 mill ignores Rest in Peace; L8 a 0-toughness token gives no trigger; L9 a person's Unmarked
  Grave, Entomb or Buried Alive ignores Opposition Agent (see the practice-gaps section). Decks: emet_selch (Liliana the Repentant; the L1 Mikaeus and Yawgmoth examples and the L4 Syr Konrad clause moved to gix 2026-12-06 (Konrad left gix 2026-12-09), so those parts reach emet_selch only as an opponent's cards at t3: Yawgmoth, Thran Physician and Syr Konrad in korvold-jund-sacrifice; Mikaeus is in no t3 or t4 pool deck). Status: accepted by JD 2026-12-02 (L1-L9).
  Tickets T1-T6 from Opus's final review follow the same numbers. Source: documents/audit/noctis/FINDINGS.md:213-229.
- MON-M - Eldrazi Monument: M1 the sacrifice resolves after the controller's other upkeep triggers, M2 the Monument-aware reads are gated
  on a live Monument, M3 an AI Toxic Deluge still kills every creature, M4 the AI reads Ruinous Ultimatum as creature-only, M5 no
  in-response sacrifice, M6 damage does not accumulate, M7-M16 AI reads and gating (the Stairwell's AI reads only its own controller's
  Monument). Decks: gix (moved from emet_selch 2026-12-06). Status: accepted by JD 2026-12-01 (M1-M16); carried over to the Bontu and Ulamog lists by JD 2026-12-12. Source: documents/audit/noctis/FINDINGS.md:269.
- STW-L - Tombstone Stairwell: L1 the World rule is not modelled, L2 Tombspawn stay if their Stairwell's controller is eliminated, L3
  the two upkeep triggers always resolve tokens first, L4 the AI's in-response sacrifices happen as the end-step trigger resolves, L6
  the AI's danger reading counts opposing Tombspawn, L8 Divine Visitation's Angels, L9 token names in log lines, L10 every AI constant is
  provisional, L11 Marionette Apprentice's drain counts only in the Stairwell's value; U1 no end step when the active player is
  eliminated, U2 a person with too few lands makes Altar mana in the trigger window, U3 token hooks run as a player's tokens enter.
  Decks: gix (moved from emet_selch 2026-12-06). Status: accepted by JD 2026-12-01 for L1-L4, L9-L11 and U1-U3 (carried over to the Bontu list by JD 2026-12-12); L6 and L8 are not in that acceptance ("L1 to L4, L9 to L11"), so they
  are open. Source: documents/audit/noctis/FINDINGS.md:286-298.
- BATS - Mirkwood Bats: one drain per batch of tokens, Powerstone and land copies do not tell Bats, counter-token sacrifices and a Rest
  in Peace token sacrifice fire no sacrifice event, animated-land stand-ins read as tokens, artifact-enters listeners do not hear a
  Servo or Thopter made through `make_tokens`. Decks: gix (moved from emet_selch 2026-12-06), emet_selch (as an opponent at t3 and t4: Mirkwood Bats in korvold-jund-sacrifice and prosper-rakdos-exile-treasure). Status: accepted by JD 2026-11-30 (items marked ticket stay
  tickets: Pia Nalaar and Marvin tokens, Rest in Peace, animated lands, TokenCreated listeners). Source:
  documents/audit/noctis/FINDINGS.md:346-355.
- EM-altars - Goblin Bombardment (none in the deck) and the two Altars: both Altars' person mana goes through a response window (a mana
  ability should not use the stack). Decks: gix (Ashnod's Altar, Phyrexian Altar, moved from emet_selch 2026-12-06), emet_selch (as an opponent at t3: both Altars in korvold-jund-sacrifice). Status: accepted by JD 2026-11-30. Source:
  documents/audit/noctis/FINDINGS.md:356.
- EM-braids - Braids's Frightful Return: lore counters come at your upkeep, not after the draw; the AI's proliferate never adds a lore
  counter (a person's does); at chapter III the AI opponent gives up only a permanent of mana value 0 or 1. Decks: emet_selch. Status:
  accepted by JD 2026-12-03 (the narrower wording). Source: documents/audit/noctis/FINDINGS.md:168-184; documents/engine-support.md.
- EM-yawgmoth - the Yawgmoth loop needs two nontoken undying creatures, as the rules do; a graveyard-exile effect before the end step
  strands a commander (CMD-RETURN). Decks: gix (Yawgmoth, Thran Physician and the undying creatures of Mikaeus, moved from emet_selch 2026-12-06), emet_selch (as an opponent at t3: Yawgmoth, Thran Physician in korvold-jund-sacrifice; the CMD-RETURN part through Bojuka Bog in its own list). Status: engine fix in #408 (merged); see CMD-RETURN for the open part.
  Source: documents/audit/noctis/FINDINGS.md:480-493.

Karn Gilded and Karn Reforged engine facts:
- KG-fire-crystal - The Fire Crystal: 14 named limits (animated land not a copy target, a token copy inherits a one-shot indestructible
  grant, Divine Visitation and Jinnie Fay replace the copy, the AI keeps the card over a marked copy in the legend rule, a doomed
  turn kills another player's copy one end step late, the AI's attack estimates read raw `sick`, every `FC_` constant is provisional)
  and five tickets (copy makers moved to `token_copy_of`, raw `sick` sites, the AI's response and lethal lines, animated lands, constant
  tuning). Decks: karn_gilded. Status: accepted by JD 2026-11-25 (memory karn-fire-crystal-swap-2026-11-25, "the 15 named Fire Crystal
  limits and tickets"; FINDINGS.md:122 still reads "JD to accept" and lists 14, so it is stale); tickets open. Source:
  documents/audit/karn_gilded/FINDINGS.md:122-138; memory karn-fire-crystal-swap-2026-11-25.md:15.
- KG-misc - an opponent's Flickerwisp on Karn sends him to the command zone without asking and keeps only the primary commander in
  exile; Cursed Mirror never copies a commander; the AI does not cast Karn at instant speed under Gandalf; Breya's 3-damage mode takes
  a player only; Restoration Angel double-blinks Karn whenever it saves a creature (flatters a baseline); Iron Man's counter is put as
  the card is drawn, not as a stack trigger. Decks: karn_gilded. Status: Iron Man accepted by JD 2026-11-25; the rest open (the
  findings say JD-accepted or open, no dates). Source: documents/audit/karn_gilded/FINDINGS.md:30-40.
- KR-weaponry - Thran Weaponry and Galvanic Key named limits (Swat-style untap redirect, untap and re-tap in one resolution, ward as the
  ability resolves, Mycosynth Lattice, the AI's lethal sum, the loop gate L1-L5, `hand_key_locked` drift). Decks: jin_gitaxias.
  Status: accepted by JD 2026-11-29 (#412). Source: documents/audit/retired/jin_gitaxias/FINDINGS.md:175-176; memory ledger.
- KR-kozilek-cmd - Kozilek's Command pays its {C}{C} with any two mana (the card data has no {C} pips); the AI spends all spare mana
  on X. Decks: jin_gitaxias. Status: open (named in the findings, no acceptance). Source: documents/audit/retired/jin_gitaxias/FINDINGS.md:121;
  documents/engine-support.md.
- KR-misc - Karn's mana is modelled to cast only artifact spells and pay ability costs; no infinite line ends the game; Sword of the
  Animist fetches only Wastes; Buster Sword's free cast needs combat damage to a player. Decks: jin_gitaxias. Status: open (the
  guide's list, no acceptance dates). Source: documents/engine-support.md (Karn, Legacy Reforged).
- ELD - Karn Eldrazi engine PR (Ulamog the Defiler and Infinite Gyre, Kozilek, Emrakul the Exigent Doom, Eye of Ugin, Zhulodok):
  proposed limits L2 annihilator sacrifices are one batch but earlier ones do not see later ones die (the simultaneous-death ticket), L3 Ulamog's exile census
  may miss a store, L4 Kozilek's Command {C}{C} generic in the data, L5 Rest in Peace only modelled for dying creatures, L6 Urza's
  Incubator discounts only its controller's spells (L1, the extra-turn stamp, and L7, ward, have their own bullets above). Decks: jin_gitaxias. Status: proposed
  by Opus 2026-12-02; JD has accepted none; the engine is not built. Source: memory ledger.

Teferi's Protection, Rings, power artifacts, spellbook (Tymna/Thrasios):
- TT-limits - the novel-win lines: no end-step Vault under Teferi, Time Raveler's +1; the NDE and Triskaidekaphile intervening "if" read at
  trigger processing; the active player's simultaneous triggers resolve before opponents' when nobody can respond (the trigger-order ticket); the Near-Death
  Experience dry run is an approximation; `protect_before_go` is not set; Teferi's Protection is not on the stack while Necropotence's
  ability resolves in the end-step line (ignored test). Decks: tymna_esior. Status: accepted by JD 2026-12-04 (#437 "accept all
  the limits"); the gate caveats (NO_CHOICE +2, one new ignored test) were not ruled. Source: documents/audit/tymna_esior/FINDINGS.md:466-476
  (reads "Named limits, for JD"); memory tymna-thrasios-novel-wins-2026-12-04.md:14 (the acceptance); `adv_tymna_b.rs:468`.
- TT-necro-lock - any deck's AI Necropotence pays nothing under a life lock. Decks: gix, tymna_esior. Status: accepted by JD
  2026-12-04. Source: documents/audit/tymna_esior/FINDINGS.md:476 (reads "Named limits, for JD"); memory
  tymna-thrasios-novel-wins-2026-12-04.md:14 (the acceptance).

Sheoldred engine facts:
- SH-krrik - K'rrik, Son of Yawgmoth: prepared copy casts (Leech Collector's Bloodletting) do not trigger it, since
  `mine::cast_copy_with` never fires the cast event (L1), and it reads printed colours, so a spell whose colour changed on the stack is
  read wrongly (L2). Decks: sheoldred. Status: proposed by Opus, JD has not accepted. Source: documents/audit/sheoldred/FINDINGS.md:83.

## Card-model limits (below Full)

Counts from `code/scripts/cardgen audit --mine` on origin/main (2026-12-06): 40 entries, 39 unique cards; on the 2026-12-06 and 12-07 reallocation branch (Emet-Selch spells engine, Gix sacrifice, Sheoldred swaps; Mystic Sanctuary for Thought Scour is Full and adds no entry): 50 entries, 49 unique cards. Every one goes to JD in one list
before it is accepted.

sheoldred (9):
- CM-feign - FIXED in the Mikaeus recursion PR (Feign Death is Full; returns through sheoldred::returns_when_dies). Remove this line after merge. Original: the return-on-death effect and target were unparsed. Decks: mikaeus.
  Source: `practice_choice_probe.rs:262`.
- CM-malice - Undying Malice (Unmodeled): same as Feign Death. Decks: sheoldred. Status: open; plan item 3a. Source:
  `practice_choice_probe.rs:263`.
- CM-lich - Lich's Mastery (Unmodeled): "can't lose the game", life-gain draw and life-loss cost are unparsed. Decks: sheoldred. Status:
  open; plan item 3b. Source: `cardgen audit --mine`.
- CM-wound - Wound Reflection (Unmodeled): the end-step life loss is unparsed. Decks: sheoldred. Status: open; plan item 3b. Source:
  `cardgen audit --mine`.
- CM-necrologia - Necrologia (Partial): "cast only during your end step" is not enforced. Decks: sheoldred. Status: open; plan item 3b.
  Source: `cardgen audit --mine`.
- CM-starscape - Starscape Cleric (Partial): offspring is not modelled. Decks: sheoldred. Status: open; plan item 3b. Source:
  `cardgen audit --mine`.
- CM-blackgate - The Black Gate (Partial): the land utility ability is ignored. Decks: sheoldred. Status: open; plan items 2c and 3b.
  Source: `cardgen audit --mine`.
- CM-dread - Dread Presence: FIXED in the Mikaeus cards PR (Full; the Swamp trigger is modelled, modal, event-time). Decks: mikaeus. Proposed limits PL-6 (AI thresholds), PL-7 (a token copy of a Swamp is judged as its trigger is handled), not accepted. Status: fixed on branch engine-mikaeus-cards-2026-12-11, remove this line after merge.
- CM-priest - Priest of Yawgmoth: FIXED in the Mikaeus cards PR (Full; the old free "dork" tag was a free-mana bug; sacrifice-as-mana is a new mana source). Decks: mikaeus. Proposed limits (none accepted): PL-1 the AI never sacrifices an artifact as a death-trigger outlet; PL-2 the AI sacrifices only a spare artifact of mana value 2 or more, one per Priest; PL-3/PL-8 the automatic payment never sacrifices, a ward or tax offers one sacrifice at a time and the look-ahead can overcount a shared artifact. Status: fixed on branch engine-mikaeus-cards-2026-12-11, remove this line after merge.
- CM-priest-grant - proposed ticket: effects that make creatures tap for mana skip a creature only if it has a `Source::Perm` unit, so a Priest of Yawgmoth could also get a granted unit and tap twice (Rishkar impls/fixes.rs:649, the Elf grant impls/rules2.rs:943, Tyvar impls/t12_lathril.rs:655, Relic of Legends impls/mine.rs:4613, Trostani's sunblast_prio impls/trostani_misc.rs:171; Enduring Vitality is fixed). No owned list has both. Status: open; proposed, not accepted.
  `cardgen audit --mine`.

emet_selch (15; the old Emet-Selch list, now the test seat `emet_selch_retired`):
- CM-emet - Emet-Selch of the Third Seat (Partial): body only, so neither the {2} discount on spells cast from the graveyard nor the
  once-each-turn recast when an opponent loses life exists; a paired sim measures a commander that does nothing. Decks: emet_selch.
  Status: open; plan item 3a (parked, no build approved). Source: documents/engine-support.md (Emet-Selch);
  documents/audit/noctis/FINDINGS.md:142.
- CM-dralnu - Dralnu, Lich Lord (Partial): the damage-to-sacrifice replacement and the {T} flashback grant are not built. Decks:
  emet_selch. Status: open; plan item 3a. Source: documents/audit/noctis/FINDINGS.md:97.
- CM-forbidden - Forbidden Alchemy (Approximate): regex-tagged draw and flashback; see the Snapcaster bullet for its flashback cost. Decks:
  emet_selch. Status: open. Source: `cardgen audit --mine`.
- CM-dissection - Dissection Practice (Partial): the -1/-1 mode on up to one target creature is unparsed. Decks: lurrus (moved from emet_selch 2026-12-17). Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`.
- CM-drown - Drown in the Loch (Unmodeled): JD chose overrides 2026-12-07. The compiler had kept only an invented "exile every player's graveyard" mode; the override removes it (`dsl = []`), so the card now has no effect: the counter mode and the destroy mode (each limited by mana value against the cards in the spell controller's graveyard) are not built. Decks: emet_selch. Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`; code/data/card_overrides.toml (override 2026-12-07).
- CM-ebony - Ebony Charm (Partial): JD chose overrides 2026-12-07. Only the first mode (target opponent loses 1 life and you gain 1 life) is built; the graveyard mode (exile up to three target cards from a single graveyard) and fear are not. The compiled "exile every player's whole graveyard" mode was removed. Decks: emet_selch. Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`; code/data/card_overrides.toml (override 2026-12-07).
- CM-leechridden - Leechridden Swamp (Partial): the audit's land-utility label; the {B}, {T} drain (each opponent loses 1 life) is compiled and offered to the AI and a person, but its condition (two or more black permanents) is not compiled, and its use is unmeasured; it is one of the deck's enablers for Emet-Selch's trigger. Decks: emet_selch. Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`; code/data/card_overrides.toml (paths_ok).
- PA-obnixilis - Ob Nixilis, the Hate-Twisted: the practice ability probe offers a person no activation in its driven state, although the -2 is compiled; the cause is not found. Decks: emet_selch. Status: open; ticket. Source: `practice_ability_probe.rs` (TO_FIX).
- CM-obnixilis - Ob Nixilis, the Hate-Twisted (Partial): the ping on each opponent's draw is unparsed. Decks: emet_selch. Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`.
- CM-misery - Misery Charm (Approximate): JD chose overrides 2026-12-07. The destroy and regrow modes now carry the Cleric filter and the card's tags no longer aim it at any nonland permanent; its status is Approximate (regex tags) until hand-verified. Decks: emet_selch. Status: open; ticket. Source: `cardgen audit --mine`; code/data/card_overrides.toml.
- CM-hazel - Hazel's Nocturne (Approximate): JD chose overrides 2026-12-07. The record now returns up to two creature cards (two regrows) and keeps the drain; its status is Approximate until hand-verified. Decks: emet_selch. Status: open; ticket. Source: `cardgen audit --mine`; code/data/card_overrides.toml.
- CM-rona - Rona, Sheoldred's Faithful (Partial): casting her from the graveyard by discarding two cards is unparsed. Decks: emet_selch. Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`.
- CM-vohar - Vohar, Vodalian Desecrator (Partial): the {T} loot and the {2}, sacrifice recast from the graveyard are unparsed. Decks: emet_selch. Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`.
- CM-donate - Donate (Unmodeled): the control-change effect and its target choice are unparsed. Decks: emet_selch. Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`.
- CM-ritual - Ritual of the Machine (Unmodeled): the steal is not modelled; the sacrifice cost is. Decks: emet_selch. Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`.
- CM-illusions - Illusions of Grandeur (Partial): the 20-life loss when it leaves the battlefield is unparsed. Decks: emet_selch. Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`.

tymna_esior (2) and karn_gilded (7):
- CM-power - Power Artifact (Partial): see KR-art-cost; the ward and non-artifact host gaps and the unreduced {X} costs remain. Decks:
  tymna_esior. Status: open. Source: `code/data/card_overrides.toml:3801`.
- CM-teferi - Teferi's Protection (Approximate): the caster's lands are tapped, not phased out, and floating mana is emptied (PX-teferi-lands).
  Decks: tymna_esior, karn_gilded. Status: open; the 2026-11-24 waiver of Full is superseded, JD approved building the phasing
  design on 2026-12-06. Source: `code/data/card_overrides.toml:5067-5069`; documents/audit/tymna_esior/FINDINGS.md:132.
- CM-bruvac - Bruvac the Grandiloquent (Partial): body only, the double-mill replacement is not modelled. Decks: karn_gilded. Status:
  open; plan item 3b. Source: `cardgen audit --mine`.
- CM-jidoor - Jidoor, Aristocratic Capital // Overture (Partial): the back-face mill utility is ignored. Decks: noctis (in the Noctis list since 2026-12-12; karn_gilded is retired). Status:
  accepted by JD 2026-12-12 for the Noctis list; plan item 3b stays as the ticket for building it. Source: `cardgen audit --mine`.
- CM-cacophony - Maddening Cacophony (Partial): kicker is not modelled. Decks: karn_gilded. Status: open; plan item 3b. Source:
  `cardgen audit --mine`.
- CM-sphinx - Sphinx's Tutelage (Partial): the nonland-card clause and the person's draw-trigger choices are pending (PT-sphinx).
  Decks: karn_gilded. Status: open; plan items 2c and 3b. Source: `practice_trigger_probe.rs:1012`.
- CM-squelcher - Hexing Squelcher (Approximate): ward and uncounterability applied at the listed sites only (KG-ward). Decks:
  scion (karn_gilded is retired). Status: accepted by JD 2026-11-05 for the Karn Gilded deck; carried over to the Scion deck by JD 2026-12-12. Source: documents/audit/karn_gilded/FINDINGS.md.
- CM-mindstone - The Mind Stone (Approximate): the stone never picks Infinite Guideline Station or The One Ring. Decks: karn_gilded.
  Status: open. Source: documents/audit/karn_gilded/FINDINGS.md:30.

scion (1), molecule_man (1), noctis (3), docs sync 2026-12-12 (all accepted by JD 2026-12-12):
- CM-teeka - Teeka's Dragon (Partial): body only, rampage 4 is not modelled (flying and trample are). Decks: scion (in since 2026-12-12). Status:
  accepted by JD 2026-12-12. Source: `cardgen audit --mine`; PR #505.
- CM-portal - Phyrexian Portal (Unmodeled): the {3} dig (an opponent splits the top ten into two piles, we exile one and search the other) is unparsed. Decks:
  molecule_man (in since 2026-12-12, for Mind's Eye, which was Unmodeled as well). Status: accepted by JD 2026-12-12. A practice probe row, if
  `practice_ability_probe.rs` finds one, is written after the pre-merge test run. Source: `cardgen audit --mine`; PR #507.
- CM-noctis - Noctis, Prince of Lucis (Partial): body only; casting artifact spells from the graveyard for 3 life and the finality counter are not
  modelled. Decks: noctis (the commander since 2026-12-12). Status: accepted by JD 2026-12-12; no paired sim can measure the list until it is built. Source:
  `cardgen audit --mine`; PR #503.
- CM-lurrus - Lurrus of the Dream-Den (Partial in this ledger; `cardgen find` reports Full since 2026-12-17: recheck at the docs sync): body only; the once-a-turn recast of a permanent of mana value 2 or less and the companion clause are not modelled. Decks: lurrus (the commander since 2026-12-17).
  Decks: noctis (since 2026-12-12). Status: accepted by JD 2026-12-12. Source: `cardgen audit --mine`; PR #503.
- CM-whip - Whip of Erebos (Partial): the engine's version returns the creature for good, with no haste and no end-step exile. Decks: lurrus (since 2026-12-12).
  Status: accepted by JD 2026-12-12. Source: `cardgen audit --mine`; PR #503.

scion (3), jin_gitaxias (8), gix (6):
- CM-emrakul-at - Emrakul, the Aeons Torn (Partial): annihilator 6, the extra-turn cast trigger, protection from coloured spells and the
  graveyard shuffle are not modelled, and `code/data/plans/scion_dragons_retired.toml` has no Sneak Attack rule for it. Decks: none now (the card left the Scion list on 2026-12-09). Status: open;
  JD approved modelling annihilator and an AI rule 2026-12-03, work stopped; plan item 3b with the extra-turn stamp fix. Source:
  documents/engine-support.md (State on 2026-12-03).
- CM-tantalite - Mox Tantalite (Partial): suspend 3 is not modelled. Decks: scion. Status: open; plan item 3b. Source:
  `cardgen audit --mine`.
- CM-sarkhan - Sarkhan, Dragonsoul (Partial): the 1-damage-to-each-opponent-and-their-creatures ability is not modelled. Decks:
  scion. Status: open; plan items 2c and 3b. Source: `cardgen audit --mine`.
- CM-klegacy - Karn, Living Legacy (Unmodeled): stub record, no abilities (PA-klegacy). Decks: jin_gitaxias. Status: open; plan item
  3a. Source: `cardgen audit --mine`.
- CM-exigent - Emrakul, the Exigent Doom (was Partial): untap-all-lands cast trigger and ward--sacrifice three permanents are not
  modelled. Decks: jin_gitaxias. Status: fixed in PR #456 (Full, with the limits LX-D04, LX-D05a, LX-D08,
  LX-D09 and the T-wipe observer case). Source: `cardgen audit --mine`;
  documents/engine-support.md (State on 2026-12-03).
- CM-eye - Eye of Ugin (Partial): the cost reduction and the {7},{T} tutor are not modelled. Decks: jin_gitaxias. Status: open; Karn
  Eldrazi engine PR (ELD). Source: `cardgen audit --mine`.
- CM-kozilek - Kozilek, Butcher of Truth (Partial): body only (draw four, annihilator 4, graveyard shuffle). Decks: jin_gitaxias.
  Status: open; ELD. Source: `cardgen audit --mine`.
- CM-ulamog-d - Ulamog, the Defiler (Partial): body only (the exile-half cast trigger, annihilator). Decks: jin_gitaxias. Status: open;
  ELD. Source: `cardgen audit --mine`.
- CM-ulamog-g - Ulamog, the Infinite Gyre (Partial): body only (destroy cast trigger, annihilator 4, graveyard shuffle). Decks:
  jin_gitaxias. Status: open; ELD. Source: `cardgen audit --mine`; documents/audit/retired/jin_gitaxias/FINDINGS.md:299.
- CM-zhulodok - Zhulodok, Void Gorger (Partial): body only (the colourless cost reduction). Decks: jin_gitaxias. Status: open; ELD.
  Source: `cardgen audit --mine`.
- CM-stage - Thespian's Stage (Approximate): a hand-written copy of Dark Depths only (PA-stage). Decks: jin_gitaxias. Status: open;
  plan item 2b. Source: `cardgen audit --mine`.
- CM-winnower - Void Winnower (Approximate): hand-written; see its override note. Decks: jin_gitaxias. Status: open. Source:
  `cardgen audit --mine`.
- CM-lili-lh - Liliana, the Last Hope (Partial): the +1 and the -7 emblem are unparsed (PA-liliana-lh). Decks: gix. Status: fixed in PR #456
  (Full). Source: `cardgen audit --mine`.
- CM-varragoth - Varragoth, Bloodsky Sire (Partial): body only; Boast is not built. Decks: lurrus (in for Diabolic Tutor 2026-12-11 later; it was in the retired gix box). Status: open; plan item 3a. Source:
  documents/audit/gix/FINDINGS.md:235.
- CM-monument - Eldrazi Monument (Approximate): the AI numbers are provisional; see MON-M. Decks: bontu and molecule_man (gix is a retired seat; moved from emet_selch 2026-12-06). Status: accepted by JD
  2026-12-01 for the Gix list; carried over to the Bontu and Ulamog lists by JD 2026-12-12. Source: `cardgen audit --mine`.
- CM-konrad - Syr Konrad, the Grim (Approximate): the "creature card leaves your graveyard" clause is not modelled, so undying returns,
  Liliana's exhaust, Rewrite Regrets and Sauron's attack ping nothing (in the Gix deck the misses are undying returns, Liliana, the Last Hope's -2 and Reassembling Skeleton's return). Decks: lurrus (in the list since 2026-12-12, when it was the Noctis list; he left gix 2026-12-09, for Recurring Nightmare; moved from emet_selch 2026-12-06); he is still in the pool decks teysa-orzhov-aristocrats (t1), meren-golgari-recursion (t2), korvold-jund-sacrifice (t3) and tergrid-mono-black-disruption (t3), none in the tiers of gix (t4-t5), and in the t3 pool that sheoldred and emet_selch face. Status: accepted by JD 2026-12-02 (LIL-L L4); carried over to the Noctis list by JD 2026-12-12.
  Source: documents/engine-support.md (Gix).
- CM-nightmare - FIXED in the Mikaeus recursion PR (Recurring Nightmare is Full; JD's Unmodeled acceptance is no longer needed; the card has left the Bontu deck and its house waiver is gone). Remove this line after merge. Original: a Scryfall stub record; the activated ability (sacrifice a creature, return the card to hand, return a creature card from the graveyard to the battlefield, sorcery timing) is unparsed, so the simulator never activates it and cannot find the infinite loop with Priest of Gix, Pawn of Ulamog and Ashnod's Altar. Decks: none in the live lists since 2026-12-11 (later): it left the Bontu deck (key mikaeus; moved there from gix 2026-12-11) when JD stopped wanting a banned card in it; the retired gix seat still has it. Status: accepted by JD 2026-12-09 for gix and for mikaeus 2026-12-11; no longer applies to a live deck. Source: documents/engine-support.md (Mikaeus).
- CM-stairwell - Tombstone Stairwell (Approximate): the AI's cast and pay rules are provisional; see STW-L. Decks: bontu (gix is a retired seat; moved from emet_selch 2026-12-06). Status:
  accepted by JD 2026-12-01 for the Gix list; carried over to the Bontu list by JD 2026-12-12. Source: `cardgen audit --mine`.
- CM-jadar - Jadar, Ghoulcaller of Nephalia (Approximate): regex-tagged token maker (tok, tokp), not hand-built. Decks: gix. Status: open; ticket (JD 2026-12-06: below-Full cards kept as tickets for later). Source: `cardgen audit --mine`.
- CM-drana - Drana, Liberator of Malakir (Approximate): see GIX-L4. Decks: as an opponent at t4 (Drana, Liberator of Malakir in edgar-markov-mardu-vampires): sheoldred, emet_selch, trostani, karn_gilded, jin_gitaxias, gix. Left gix 2026-12-06.. Status: accepted by JD (earlier, no date). Source:
  documents/audit/gix/FINDINGS.md:45-46.
- CM-volrath - Volrath's Stronghold: FIXED in the Mikaeus cards PR (Full; the {1}{B}, {T} ability is offered to a person and the AI at the end of turn). Decks: mikaeus. Proposed limits PL-5 (its target is chosen on activation and rechecked at resolution, not tracked as a stack target), PL-6 (AI rule thresholds), PL-9 (a Rings copy's target is chosen at activation), not accepted. Status: fixed on branch engine-mikaeus-cards-2026-12-11, remove this line after merge.

## AI-only limits

These change what the AI opponents and the AI seats do, not what a person is offered. A person can do each of them.

- AI-rings - the AI never copies a loyalty ability with Rings of Brighthearth (it copies only inside the Basalt Monolith loop). Decks:
  tymna_esior. Status: accepted by JD 2026-11-23 and 2026-11-24 (design in documents/design-ai-rings-copies.md); plan item 4. Source:
  documents/audit/tymna_esior/FINDINGS.md:153.
- T7b - the AI orders its own simultaneous triggers differently on the fast and stack paths (the fast path uses queue order). Decks:
  all eight. Status: ticket. Source: /tmp/handoff/opus-pr4-design.md:47.
- AI-discard - `discard_bonus` is not step-aware and the AI's cleanup chooser is a heuristic. Decks: gix, sheoldred (discard
  engines; emet_selch plays none of them since 2026-12-06). Status: ticket. Source: `impls/discard_engine.rs:526`; `ai::cleanup_discard`.
- ELD-L8 - the AI rules for the Eldrazi titans are provisional (the engine is not built). Decks: jin_gitaxias. Status: proposed by
  Opus 2026-12-02, not accepted. Source: memory ledger.
- AI-gix-deal - the AI never casts Dark Deal (its only AI play needs Sheoldred, the Apocalypse out) and never returns Reassembling
  Skeleton (needs a free sacrifice outlet; the list now has Viscera Seer, Carrion Feeder, the Altars and Yawgmoth, so whether the AI uses them is unmeasured); a person can do both. Decks: gix (Reassembling Skeleton; Dark Deal left the list 2026-12-06). Status: accepted by JD 2026-12-03.
  Source: documents/audit/gix/FINDINGS.md:73; documents/engine-support.md (Gix).
- AI-lantern - the AI casts Tergrid's creature face and never Tergrid's Lantern; a person can cast and use it. Decks: gix. Status:
  accepted by JD 2026-12-02, re-accepted 2026-12-03. Source: documents/audit/gix/FINDINGS.md:68-69.
- AI-scry - AI scry and surveil with a tiny library: `topdeck::scry` has no library-size guard. Decks: all eight at a thin library.
  Status: ticket. Source: documents/audit/gix/FINDINGS.md:28,308.
- AI-opp-remove - AI opponents remove permanents only at combo steps, so a Doctor Doom or Necropotence is rarely answered outside the
  lines' own windows. Decks: tymna_esior. Status: accepted by JD 2026-12-04 (existing engine behaviour). Source:
  documents/audit/tymna_esior/FINDINGS.md:471.
- AI-necro-gate - Necropotence under a life lock: the AI pays nothing (TT-necro-lock). Decks: gix, tymna_esior. Status: accepted by
  JD 2026-12-04. Source: documents/audit/tymna_esior/FINDINGS.md:476.
- AI-braids - the AI starts Braids's Frightful Return on a chapter chosen by its own rule, and its proliferate adds no lore counter
  (EM-braids). Decks: emet_selch. Status: accepted by JD 2026-12-03. Source: documents/audit/noctis/FINDINGS.md:169.
- AI-trostani - the AI plays Trostani from card code and a small plan: Emiel's mana reserve is not built, Austere Command's mode choice
  is not tuned, Guiding Hydra moves a counter on totals only (T14, a protective blink of a Hydra or Wildwood Scourge is not checked),
  Prayer of Binding is never cast at an opponent's end step or against a lethal attacker (T21), Sunpearl Kirin returns a Detention Sphere
  that holds a card (T22), Prayer's combo-response target is not what its trigger uses (T24), Mirri's block cap is not weighed, and the
  AI flashback grant bypasses Rule of Law and the noncreature tax (T11-T13; no deck card grants flashback). Decks: trostani. Status: open
  (put to JD, not accepted). Source: documents/audit/captain_sisay/FINDINGS.md:214-246; `adv_trostani_prayer.rs:258,271,441`;
  `adv_trostani_conclave.rs:430,448,465`.
- AI-gix-seer - the Gix AI sacrifices Eldrazi-Monument-shielded Tombspawn (indestructible 3/3 flying haste) to Viscera Seer's scry when no Blood Artist is out; `doomed()` in `impls/marchesa.rs` excludes indestructible tokens, so the sacrifice comes from the general outlet rule. The a15 test (`ai_eldrazi_monument.rs`) uses seed 8, where the AI never draws Seer. Decks: gix. Status: open; found in the 2026-12-07 review (weigh a scry against a shielded army that is not doomed and the next Monument upkeep). Source: `ai_eldrazi_monument.rs` a15.
- AI-sheoldred - the AI aims Sign in Blood only at itself, the AI's draw-punisher count (`draw_toll`) omits Orcish Bowmasters, the
  rocks-first priority names only Arcane Signet and Jet Medallion, and the AI never casts Yawgmoth's Will. Decks: sheoldred, emet_selch (Sign in Blood and Yawgmoth's Will, moved from sheoldred 2026-12-06) and tymna_esior (Yawgmoth's Will). Status: open (for JD to accept or fix). Source: documents/audit/sheoldred/FINDINGS.md:122.
- AI-numbers - provisional untuned AI constants: Tombstone Stairwell and Eldrazi Monument (MON-M, STW-L, accepted 2026-12-01), the Fire
  Crystal (accepted 2026-11-25), the Arzakon rules (accepted 2026-11-23), the Fblthp and Doomsday lines (accepted 2026-12-04), the Gix
  and Karn Gilded plan files (open). Decks: karn_gilded, scion, tymna_esior, gix (emet_selch left this line when Stairwell and Monument moved 2026-12-06). Status: as listed. Source: the
  FINDINGS lines above.
- AI-karn-r - the AI loops Thran Weaponry only when it kills the last opponent, with Unwinding Clock out, or with one Key held back;
  the AI uses Nevinyrral's Disk when the opponents lose clearly more, and spends Jitte counters only after blocks and in its own main
  phase. Decks: jin_gitaxias. Status: Weaponry accepted by JD 2026-11-29; the Disk and Jitte AI rules open. Source:
  documents/audit/retired/jin_gitaxias/FINDINGS.md:59,121,175; documents/engine-support.md.
- AI-mikaeus - the AI cannot undie a commander a second time after its counter is removed; the AI declines the Emet-Selch counter
  while its own Mikaeus is out. Decks: gix (Mikaeus, the Unhallowed, moved from emet_selch 2026-12-06; the Emet-Selch counter half needs Emet-Selch and Mikaeus in one list, and no deck of the eight has both). Status: accepted by JD 2026-12-02 (named for Thraximundar). Source:
  documents/audit/noctis/FINDINGS.md:257-259.

## Ledgered: reaches none of the eight decks

Listed so the ledger is complete. By the reach rule in the header, none of these reaches one of the eight decks (not in a deck's own
list, and not in a pool deck it plays against at its tiers, or only on a path no AI opponent takes); each is recorded where it was found.

- KAROO - practice mode: a Karoo (bounceland) under a Chromatic Lantern gives its pair, not the single colour picked. Decks: none (no
  Karoo in the eight; the only Lantern deck is tymna_esior). Status: open (named limit, JD to approve 2026-11-26). Source:
  `adv_arzakon_mana2.rs:334`.
- OATH - practice loyalty uses are the binary `pw_use` stamp (`human/cards.rs`, `impls/mine.rs`), not the Oath-aware count (ignored test
  `oath_allows_exactly_two_human_activations`). Decks: none of the eight hold Oath of Teferi, and a person's
  seat never plays atraxa-infect's copy (it is in that t3 pool deck, an AI opponent for emet_selch, sheoldred and trostani); the
  ignored test names the practice path only. Status: accepted by JD 2026-11-21. Source: `theorist_adversarial.rs:541`.
- BRG-L9 - a Bridge-fetched shock land enters untapped without paying or asking. Decks: none (jin_gitaxias, the only Bridge deck, holds
  no shock land). Status: open (named limit L9, see the PR text). Source: `adv2_planar_bridge.rs:172,184`.
- DEATH-CULTIST - a compiled sacrifice-cost ability with a target (Death Cultist, Grima Wormtongue) should ask the target at activation,
  with a cancel. Decks: none (Death Cultist is in no deck). Status: ticket (practice-UX list). Source: documents/audit/gix/FINDINGS.md:310.
- MASKWOOD - Maskwood Nexus is not read for cards in zones. Decks: none. Status: ticket. Source: `adv_stage2_filters.rs:206,222`.
- BRG-L11 - two same-owner ordinary legendary lands skip the legend rule (unreachable in a singleton format). Decks: none. Status:
  open (named limit L11). Source: `adv2_legend_gate.rs:106`.
- CAPTAIN-AMERICA - crewing Esika's Chariot, Strixhaven Skycoach, Smoldering Stagecoach or Ribskiff did not call his tap hook, and his
  untap is inline. Decks: none (t0 pool deck only). Status: fixed in PR3 (#452, open, e88cf0d3); had been ticketed, not accepted. Source:
  /tmp/handoff/engine-plan-opus.md:53-56.
- THRAX - Thraximundar's counter choice, sacrifice event and undying edges (L1-L6 and 13 ignored tests): the commander left the list
  on 2026-12-04, so these reach gix only through MIK-CMD and RIP-SAC (Mikaeus and Mirkwood Bats moved there from emet_selch 2026-12-06). Decks: scion (Thraximundar joined its list 2026-12-07; the edges apply to its attack edict and counters). Status: accepted by JD 2026-12-02.
  Source: documents/audit/noctis/FINDINGS.md:251-259; `adv_thraximundar.rs`.
- TIDEBINDER - Tishana's Tidebinder's response skips every enters hook (LIL-F F1). Decks: none (no Tidebinder in any deck). Status:
  accepted by JD 2026-12-02. Source: documents/audit/noctis/FINDINGS.md:219.
- UD-garth - the Ur-Dragon AI's Garth One-Eye / Twinflame lethal-release limits (L1-L9), Twinflame's hold with no timeout, and the
  Spark Double ordering gap. Decks: none of the eight hold Garth or Twinflame today; the release logic is keyed to the scion seat.
  Twinflame is also in miirym-temur-dragons (t5) and kaalia-mardu-creature-cheat (t2); whether it reaches the t5 decks as an opponent
  was not checked (see Open questions in the handoff). Status: open. Source: documents/audit/retired/scion_dragons/FINDINGS.md:315-328 (moved 2026-12-19).
- GIX-pr-only - L10 (cards exiled with permission held in the hand list), L-B (one taken card per card id), L-C (other raw-hand choosers
  can use an exiled card), L-D (Gitrog misses milled lands), L-E (discard triggers from a mana ability's cost resolve early). Decks:
  none of the eight. Status: accepted by JD 2026-12-02 (named in the PR text only). Source: documents/audit/gix/FINDINGS.md:81-83.
- T-S5-11 - serde's derived readers accept the positional array form, and sim-core reads `"ai": []` as the defaults; only a hand-edited
  `decks.json` reaches it. Decks: none. Status: accepted by JD 2026-11-24. Source: `adv_cali4_ai_format.rs:158`.
- S3-1 - a worn Equipment is never moved by the plan (no `[equip]` section). Decks: none established (a Yoshimaru plan-file test).
  Status: ticket T-S3-1. Source: `adv_yoshimaru_equip.rs:241`.
- CARDGEN-ignored - 62 ignored cardgen tests need `code/data/knowledge/oracle.json` (run `cardgen bulk-sync`) and are not engine limits.
  Decks: none. Status: n/a. Source: `code/rust/crates/cardgen/tests`.
- LX-D04 - two grants of Emrakul, the Exigent Doom's exile ability on one land share one slot (`DataKey::ExigentGrant` holds one owner/object pair),
  so casting the second player's copy ends the first copy's grant too; it needs two players each exiling their own Emrakul at the same land.
  Decks: jin_gitaxias (one Emrakul in the list; reached only when an opponent also plays one: no pool deck does, so no sim reaches it). Status: accepted by JD 2026-12-06. Source:
  `adv_lili2_emrakul.rs` (`two_independent_grants_on_one_land_survive_either_cast_order`, ignored).
- LX-D05a - a granted land whose own ability already makes three or more mana (Lotus Field, Gaea's Cradle at three or more creatures), or two mana of any one colour,
  hides Emrakul's granted {C}{C}, so the grant cannot pay a {C} pip from it; generic payments are unaffected. Under Damping Sphere a granted
  coloured land can make its own colour but not the grant's single {C} for a {C} pip. Decks: jin_gitaxias. Reach: none in sims (the AI gives the
  grant only to a land making less than two mana; jin_gitaxias's lands are colourless); a person aiming the grant at such a land only. Status:
  accepted by JD 2026-12-06 (Damping Sphere case noted by the builder, not yet put to JD). Source: `adv_lili2_fix2_mana.rs`
  (`granted_lotus_field_pays_a_colourless_pip_with_the_grant`, `granted_forest_under_damping_sphere_pays_a_colourless_pip_with_the_grant`, both ignored).
- LX-D08 - animating the target land (Mutavault) in response parks the original land handle behind the animated representation, so Emrakul's
  exile ability fizzles (no grant, no casting permission), which strands that Emrakul in exile uncastable. Decks: jin_gitaxias (the cost,
  exiling Emrakul, is still paid). Reach: none in sims (the AI never aims the grant at Mutavault or Hall of Echoes: `UTILITY_LANDS` scores
  them below 0; no other jin_gitaxias land animates); a person aiming the ability at an animatable land only. Status: accepted by
  JD 2026-12-06. Source: `adv_lili2_emrakul.rs` (`animated_mutavault_is_still_a_legal_target_land`, ignored).
- LX-D09 - the grant can reappear on an animated land: casting Emrakul from exile while the granted land is animated misses the parked land, and
  the land has the grant again after the animation ends. Decks: jin_gitaxias. Reach: none in sims (as LX-D08). Status: accepted by JD 2026-12-06. Source: `adv_lili2_emrakul.rs`
  (`animating_granted_land_does_not_restart_ended_grant`, ignored).
- T7c - event batching: compiled triggers are flushed one at a time outside a resolution, and inline upkeep effects run in fixed
  order, so one event's triggers do not all go into one batch. Decks: none (left every deck 2026-12-06; it was gix, through Asylum Visitor against an opponent's inline delayed draw
  such as Mishra's Bauble, which is in urza-mono-blue-artifacts at t5: it misses a draw only when that draw fills an empty hand first). Status: ticket; the narrower L-C1 wording was
  accepted 2026-12-03 once PR4 lands. Source: /tmp/handoff/opus-pr4-design.md:50-63.
- GIX-L-C1 - Asylum Visitor's "no cards in hand" check runs as the trigger resolves, and the active player's upkeep triggers resolve
  first, so it misses a draw when an opponent's upkeep trigger (Herald's Horn, Padeem) fills their empty hand. Decks: none (left every deck 2026-12-06: Asylum Visitor left gix). Status:
  accepted by JD 2026-12-02; the narrower wording (only an inline delayed draw such as Mishra's Bauble) accepted 2026-12-03 once PR4
  lands. Source: documents/audit/gix/FINDINGS.md:57-60; `adv_gix_c.rs:586`.
- PA-bolas - Nicol Bolas, Dragon-God: no person activation in the driven state. Decks: none (left every deck 2026-12-06: Nicol Bolas, Dragon-God left karn_gilded; Approximate). Status: open;
  plan item 2c. Source: `practice_ability_probe.rs` (the entry was removed when Bolas left every list).
- CM-bolas - Nicol Bolas, Dragon-God (Approximate): only the +1 is modelled, exile replaced by discard; the -3, -8 and borrowed loyalty
  abilities are ignored. Decks: none (left every deck 2026-12-06: Nicol Bolas, Dragon-God left karn_gilded). Status: open; plan item 2c. Source: documents/engine-support.md (Karn, Gilded Guardian).
- CM-beast - Beast of Burden (Partial): an amount the compiler could not name runs as 3. Decks: none (left every deck 2026-12-06: Beast of Burden left gix). Status: open. Source:
  `cardgen audit --mine`.
- SPELLBOOK-GAPS - two Commander Spellbook combos have no engine line (Walking Ballista + Mikaeus; Priest of Gix + Nim Deathmantle +
  Phyrexian Altar) and Karn the Great Creator + Aetherflux Reservoir. Decks: none (left every deck 2026-12-06; it was emet_selch and jin_gitaxias, as a missing AI line, not a rules defect: Walking Ballista is in jin_gitaxias and tymna_esior, Mikaeus, Priest of Gix and Phyrexian Altar in gix, Karn the Great Creator in jin_gitaxias, Aetherflux Reservoir in trostani and Nim Deathmantle in no list, so no list holds both cards of any of the three combos). Status: open (listed in `KNOWN_GAPS` in
  `spellbook.rs`). Source: documents/audit/noctis/FINDINGS.md:492; documents/audit/retired/jin_gitaxias/FINDINGS.md:64.

## Emiel engine PR (engine-emiel-cards-2026-12-07): proposed, none accepted

Found while modelling Village Bell-Ringer, Eyeless Watcher and Kozilek's Predator for the Emiel Bracket 4 list (key `trostani` until the
rename PR). "Decks" is the Emiel list unless it says more. Tests: `cards_emiel_cards.rs`, `adv_emiel_interactions.rs`, `adv_emiel_loops.rs`,
`adv_emiel_sol_rules.rs`, `adv_emiel_sol_loops.rs`.

- EM-L1 - Emiel's blink loops end because the AI's use of any compiled mana-cost ability is capped at three a round for each source
  (`dsl::activated_utility`, `act_uses`), not by a rule of their own: Emiel + Bell-Ringer, Watcher or Predator blinks at most three times a
  round (the AI's own turn, the end-step window before it, and response windows on opponents' turns), so a loop that is infinite on paper makes finitely many tokens, life, counters or mana in the sim, and with Guardian Project three
  draws a round at most (no deck-out in the test). The brief's "no cap" reading was wrong; no lower cap was added. A person is uncapped.
  Decks: Emiel list. Status: proposed (JD picks: keep 3, or a smaller Emiel-only cap, or combo lines). Source: `adv_emiel_loops.rs`.
- EM-L2 - Emiel's AI pays {G/W} for every creature and token that enters (JD decided 2026-12-07 to record it, not change it). With
  Craterhoof Behemoth in hand and exactly {G}{G}{G} + {5}, Predator and its two Spawn take all three Forests and Craterhoof cannot be cast.
  Decks: Emiel list. Status: proposed. Source: `adv_emiel_interactions.rs` (`emiel_policy_spends_the_green_a_finisher_needs`).
- EM-L3 - the AI's Aura Shards destroys only an opposing permanent it values at 1 or more (`pval`): it picks the highest-valued target and stops when that is
  below 1 (in a scratch run with Sol Ring, Mind Stone and Arcane Signet against three Aura Shards triggers it destroyed only Mind Stone),
  so the AI can leave useful rocks, and an opposing Treasure is a counter on the player, not a permanent, so it is never
  hit. A person chooses any artifact or enchantment, and may decline. Decks: Emiel list. Status: proposed. Source:
  `adv_emiel_interactions.rs` (`aura_shards_cannot_hit_an_opposing_treasure`).
- EM-L4 - in practice mode, declining the first Aura Shards trigger of a batch of tokens ends the rest of that batch (the rules ask for each
  trigger on its own). Decks: Emiel list, a person's seat only. Status: proposed. Source: `engine/zones.rs` `shards_trigger`.
- EM-L5 - Dionus's once-a-turn untap is kept per Elf (`once_per_turn("dionus_{elf}")`), so blinking Dionus with Emiel gives no second untap.
  Whether the rules reset it is JD's open ruling; the line "Emiel + Dionus + Elves" is therefore not playable by the sim. The AI also never
  blinks Dionus (no enters value). Decks: Emiel list. Status: open (ruling pending). Source: `blinking_dionus_does_not_give_an_elf_a_second_untap`.
- EM-L6 - no combo lines exist for Emiel + Bell-Ringer, Emiel + Watcher or Predator + a doubler, so the sim measures the fair game only; the
  AI blinks the creature with the best enters value, three times at most, and never plans the loop as a win. The blink target is picked again at resolution by the static enters score (`dsl::etb_value`: all three new cards
  score 3, ties go to play order), not by the target aimed at activation and not by whether the Ringer would untap anything now (a person also
  picks at resolution); this holds for every compiled blink. Decks: Emiel list. Status:
  proposed (JD's decision 2026-12-07: records and a cap, not combo lines). Source: `adv_emiel_loops.rs`.
- EM-L7 - the AI casts Village Bell-Ringer in its main phase only when its tapped mana creatures would refund {3} or more (either main
  phase) or, after combat, when two or more of its creatures are tapped; otherwise the generic end-of-turn flash window casts it. It does
  not hold the Ringer for a loop or to answer a combat trick. Decks: Emiel list. Status: proposed. Source: `cards_emiel_cards.rs`.
- EM-L8 - the devoid fix (colourless in every zone) also changes every other devoid card: see the handoff's "Engine drift". JD accepted the
  Sowing Mycospawn change (Green Sun's Zenith can no longer find it) as a rules correction 2026-12-07. Status: accepted for that card; the
  rest listed for JD. Also: a devoid card needs no colour where `colors` stands in for castability (keep logic `t6_keep.rs`
  116/320/347/354 and the practice advisor's "hand-castable" `mulligan.rs:215`: only plans that ask for it, none holds a devoid card), and sites
  that read cost pips as colour still treat a devoid card as coloured (`stack.rs` `blue_card` pitch, `t3.rs` `ugin_hit`, `ai/pool.rs:169,402` Chrome
  Mox spare count, which now disagrees with the imprint in `tutors.rs:546`: Chrome Mox + Sowing Mycospawn in `rograkh-thrasios-creature-combo`).
  Sifter of Skulls gets no K'rrik counter in `yawgmoth-mono-black-aristocrats`.
- EM-L9 - the AI's 3-uses-a-round cap on mana-cost abilities does not look at mandatory draws left in the library: Eyeless Watcher + Doubling
  Season + Guardian Project with three cards in the library lets Emiel blink three times and deck its own player (Wall of Omens does the same
  on main). Not a cap bypass; it needs a tiny library. Decks: Emiel list. Status: proposed (pre-existing). Source: ignored tests
  `guardian_project_loop_does_not_deck_its_ai_with_a_small_library` and its control in `adv_emiel_sol_loops.rs`.
- EM-L10 - a morph or disguise creature cast face down (`galadriel::enter_face_down`) runs its printed enters abilities (Wall of Omens draws;
  a forced test shows Eyeless Watcher making its two Scions, but the engine has no manifest or cloak path, so Watcher cannot enter face down in
  a game). Unchanged from main. Decks: no list known to be affected. Status: proposed (pre-existing). Source: ignored tests `face_down_watcher_has_no_enters_trigger` and its control in `adv_emiel_sol_rules.rs`.

## Lurrus and Noctis rework (2026-12-17): proposed, none accepted

Found by the probe and census tests when the Lurrus deck (the old Noctis list) took new cards. No engine or card code was changed; each is a row in a test allow-list marked "proposed, not accepted (JD, 2026-12-17: pending)". Ids use the prefix LR; none is in another open PR's text.

- LR-1 - Cartel Aristocrat: the person is offered no activation (the sacrifice ability) in the driven moments of the ability probe. Decks: lurrus. Status: proposed, none accepted. Source: `practice_ability_probe.rs` (TO_FIX row `lurrus: Cartel Aristocrat`).
- LR-2 - Silent Clearing: the person is offered no activation (the sacrifice-for-a-card ability) in the ability probe. Decks: none since 2026-12-21 (Silent Clearing => Vivid Meadow in Lurrus). Status: closed with the card's removal (never accepted); the TO_FIX row is gone. Source: `practice_ability_probe.rs` (formerly TO_FIX row `lurrus: Silent Clearing`).
- LR-3 - Vault of the Archangel: the person is offered no activation (deathtouch and lifelink for creatures) in the ability probe. Decks: none since 2026-12-21 (Vault of the Archangel => Rogue's Passage in Lurrus). Status: closed with the card's removal (never accepted); the TO_FIX row is gone. Source: `practice_ability_probe.rs` (formerly TO_FIX row `lurrus: Vault of the Archangel`).
- LR-4 - Archon of Cruelty: under an own entry doubler the additional instance of its enter trigger changes none of the census metrics 12, 13, 15 and 19, though the first instance does; the cause is not investigated. Decks: none since 2026-12-28 (it left with the old Lurrus list). Status: closed with the card (never accepted); the cause is still not investigated.
- LR-5 - Kitesail Freebooter (Partial, body only): its enter trigger resolves without asking the person, and the census sees no difference under an opposing Elesh Norn or a doubler; in sims it takes nothing from a hand. Decks: lurrus. Status: proposed, none accepted (deferred). Source: `practice_choice_probe.rs` (row `lurrus: Kitesail Freebooter`), `enters_census_allow.txt:64`, `enters_census_double_allow.txt:63`.
- LR-6 - Midnight Reaper with Vault of the Archangel: the Reaper's damage site does not read the lifelink the Vault grants. Decks: none since 2026-12-21 (Vault left Lurrus). Status: closed with the pair (never accepted); the site itself is unchanged, so the pair returns if a deck plays both again. Source: `cards_lifelink.rs` (formerly KNOWN_OPEN).
- LR-7 - Syr Konrad, the Grim with Vault of the Archangel: Konrad's damage site does not read the granted lifelink. Decks: none since 2026-12-21 (Vault left Lurrus). Status: closed with the pair (never accepted); the site itself is unchanged, so the pair returns if a deck plays both again. Source: `cards_lifelink.rs` (formerly KNOWN_OPEN).
- LR-8 - Syr Konrad, the Grim with Vito, Thorn of the Dusk Rose: Vito's {3}{B}{B} gives creatures you control lifelink until end of turn, but Konrad's damage site does not read it, so his pings gain no life. Decks: lurrus (since 2026-12-28). Status: proposed, not accepted (JD). Source: `cards_lifelink.rs` (KNOWN_OPEN).

## Test tickets

- T-PRACTICE-PIN - rework `code/rust/crates/practice/tests/commander_practice_fixture.rs` (`commander_practice_is_as_recorded`). Parked 2026-12-09 (JD):
  the test is `#[ignore]`d because its `sessions` and `save` pins hash whole bot-played games, so every deck-list swap, card-code or AI change
  fails it and has needed the fixture regenerated (it turned the pipeline red on the Karn Reforged list PR, #474). Rework: pin what practice
  itself does (seating, save format, request and view shapes) without hashing games that depend on deck lists and the AI, or regenerate the
  fixture automatically; keep `legacy_save` (the backward-compatibility proof) loaded either way. Until then nothing proves that Commander
  practice is unchanged by a practice PR: run `-- --ignored` on a practice change. The fixture predates the 2026-12-09 deck-key rename (`tymna_thrasios` => `tymna_esior`): only its key text was renamed, its hashes were not regenerated, and it is regenerated on the base commit as its header says. Status: ticket, not started (JD: "a proper rework later").
- CM-ulamog-g, CM-kozilek, CM-crusher, CM-artisan, CM-darksteel - FIXED in the Eldrazi core PR (Full; remove these lines after merge). Engine pieces: annihilator tag and hook, GyShuffle, target_window_card, queue_triggers_no_flush, gy_arrival and the gy-arrival inventory (tests/gy_arrivals_inventory.txt), public ward::sacrifice_all.
- ELD-AI, ELD-CAST, ELD-INV, ELD-TOK, ELD-CMD, ELD-L2, ELD-COL-616, ELD-TAX - proposed limits of the Eldrazi core PR, none accepted, in the order JD should hear them: ELD-AI every AI number is provisional and untuned (defender's sacrifice order, Ulamog's target pick, Artisan always returning a creature, the annihilator press which overrides the plan's hold-back, Crusher on the none plan, trigger importances); ELD-CAST every "when you cast" trigger (engine-wide) goes on the stack and resolves before its spell is put on the stack: two windows instead of one, nobody can counter the spell while its trigger waits, fixed rather than APNAP order, a person sees the trigger with no spell under it (the test is ignored: tests/adv_e1a_rules.rs); ELD-INV direct graveyard pushes (opponent's wheel, Entomb, discard effects) skip the shuffle trigger and the Colossus replacement (inventory in tests/gy_arrivals_inventory.txt; a new caller of an existing wrapper such as gy_push passes the guard unseen); ELD-TOK Treasure, Food, Clue and Blood tokens are counts so they cannot be targeted but can be sacrificed to annihilator; ELD-CMD a dying, countered or discarded commander always goes to the command zone (the owner is not offered leaving it in the graveyard, CR 903.9a); ELD-L2 two or more drain observers among one annihilator's sacrifices: an observer that is itself sacrificed misses the later deaths; ELD-COL-616 against Rest in Peace or Dauthi Voidwalker the owner is not asked which replacement applies; ELD-TAX Crusher at a table where only some opponents tax attacks can be sent at a taxed opponent (CR 508.1d). Look-ahead drift: a non-commander spell countered by Dissipate or Force of Negation now goes to exile in settle_stack (matches the live path); Remand, Lapse and bounce still go to the graveyard there. The spec.recheck in target_window_card is untested (defence in depth). The ELD-TEYSA claim was withdrawn: one trigger is correct.
- T2-1 to T2-10 - proposed limits from the hand-verification of the Full-auto cards (tests/cards_fullauto_verify.rs, ignored defect tests; none accepted): T2-1 Butcher of Malakir and T2-8 Pitiless Plunderer and T2-10 Grave Pact and Dictate of Erebos lose their triggers for creatures that die after them in the same wipe (dsl fire_inner takes listeners from current permanents; CR 603.10a); T2-2 Chainer's Edict and T2-3 Diabolic Edict: the caster is not offered the target player and cannot target themselves (dsl players_from); T2-4 Raise Dead's graveyard target is chosen at resolution, not on cast; T2-5 Read the Bones: a person cannot order both bottomed cards; T2-6 Sheoldred's Edict: token mode lets a person sacrifice a nontoken, mode labels identical, the AI always takes the first mode; T2-7 Stroke of Genius: AI pays only the base cost and an opponent draws, a person has no target-player choice, X=0 draws 3; T2-9 Ulamog's Dreadsire's ward is absent. Fixes planned in the T3 PR.
- T2-2, T2-3, T2-4, T2-5, T2-6, T2-7, T2-9 - FIXED in the T3a PR (Chainer's Edict, Diabolic Edict, Raise Dead, Read the Bones, Sheoldred's Edict, Stroke of Genius, Ulamog's Dreadsire); remove these from the T2 line after merge. T2-1, T2-8 and T2-10 (a wipe loses the triggers of creatures that die after the listener) remain for the T3b PR.
- T3-AI-RES, T3-ORDER, T3-MODE-RES, T3-STROKE-AI, T3-SAC-AI, T3-EDICT-EMPTY, T3-RAISE-COPY, T3-WARD-AI, T3-WARD-DSL - proposed limits of the T3a PR, none accepted, in order of impact on sims and play: T3-EDICT-EMPTY the AI casts Chainer's Edict, Diabolic Edict and Sheoldred's Edict at a table where no opponent can sacrifice anything (cast priority is value_of; this was so before T3a; noctis; the three tests are ignored); T3-SAC-AI the sacrifice-mode values SAC_MODE_HIT and SAC_MODE_LOSS_W are untuned (noctis and the t3 tergrid opponent, which reaches emet_selch); T3-STROKE-AI the AI casts Stroke of Genius by the generic draw priority for its spare mana, never at an opponent, keeping 5 cards in its library (not at X = 0); T3-AI-RES the AI chooses the edicts' target player and Raise Dead's card as the spell resolves, not as it is cast; T3-WARD-AI an AI targeting Ulamog's Dreadsire pays the ward with its cheapest permanent of mana value 1 or more only when that is worth less than the Dreadsire; T3-WARD-DSL the AI's compiled targeted effects can aim at a Dreadsire whose ward it cannot pay (the same for Valgavoth and Emrakul, the Exigent Doom; a candidate for the ward sweep); T3-MODE-RES Sheoldred's Edict's mode is chosen on resolution, by a person and the AI (CR 601.2b says on cast), so the card stays Full-auto unless JD accepts it; T3-ORDER a person names Stroke's target before X (same outcomes); T3-RAISE-COPY a copy of Raise Dead keeps the original's chosen card (CR 707.10c lets the copier choose; no deck reaches it). T3-WARD-TARGETING was found and closed in this PR. Drift for the same-seed check JD must approve: noctis (Stroke pays X and is not cast at X = 0; Sheoldred's Edict's mode follows mode_value and the token mode takes only tokens), the t3 tergrid opponent's Sheoldred's Edict (reaches the t3 games of noctis AND emet_selch), molecule_man (opponents' targeting of the Dreadsire and the ward payments), t0 (Grand Crescendo at X = 0 now makes no token).
- M1-L1 to M1-L14 - proposed limits of the Mikaeus recursion PR, none accepted (details in the PR text): M1-L1 fixed return order on death: `zones::die_rest` resolves Mikaeus's undying, the card's own undying, persist, Kaya's Ghostform and Ferocity of the Hunt before the returns_when_dies grants (Feign Death, then Malakir Rebirth, Presumed Dead, Perigee Beckoner); a person cannot choose the order (CR 603.3b); effect: an undying creature comes back untapped instead of tapped, a persist creature untapped with a -1/-1 counter instead of tapped with +1/+1; needs zones.rs work after the Eldrazi PR (its adversarial test is #[ignore]d until then); M1-L2 Feign Death returns as part of the death (only a Stifle-type window, no exile-the-card window); M1-L3 AI Nightmare value activations at most one a turn; M1-L4 the AI casts Feign Death only in response to removal or a destroy or damage wipe, on its own creatures; M1-L5 Pawn of Ulamog is not in the loop's groups (already a global piece through the Teysa line, cheap to flip); M1-L6 loop 3 is abstract after its first pair and runs only when it kills; M1-L7 no person shortcut for the loop; M1-L8 the AI never sacrifices a death payoff as the loop's other creature; M1-L9 the AI's commander with Feign Death always stays in the graveyard; M1-L10 until-end-of-turn grants clear at the next step_start; M1-L11 at most four Feign Death grants on one creature in one turn are told apart; M1-L12 the tapped entry uses a stand-in permanent in g.hooks for one enter call (ticket: replace with an `Enter.tapped` field in zones.rs); M1-L13 the loop's mana check uses printed amounts and today's prices (mana doublers not counted; Damping Sphere's escalating tax is priced only at today's count, so the line could claim a false win against dack-fayden, t6, outside mikaeus's tiers); M1-L14 the commander's stay-or-command-zone question for Feign Death comes after the trigger resolves, not while it is on the stack. Plunderer variant of the loop not built (JD question Q1).
- T1-L1 to T1-L15 (there is no L4) - proposed limits of the T1 PR (Exhume, Cornered by Black Mages, Impulse, Phyrexian Metamorph, Birthing Pod, Phyrexian payment), none accepted, in order of impact on sims and play: L2 the AI pays Phyrexian life only when no mana (Treasures, Priest sacrifices counted) can pay the pip and only while its life is above 10 before the payment, never to save mana (reaches Dismember in emet_selch, Metamorph, the Pod); L6 Exhume's AI numbers (EXHUME_MIN_EDGE 3.0, EXHUME_MIN_WORTH 4.0, prio 55, measured by bval) are unmeasured and the AI never fills its graveyard to prepare; L1 Cornered's Wizard ping is dealt as the spell is cast, not as a trigger on the stack (no response, Stifle or ordering; the source is the player); L10 Cornered's target opponent is the engine's pick, a person is not asked (same gap as Chainer's and Diabolic Edict, fixed by T3a); L7 Metamorph cannot copy a cardless token (Treasure, plain Soldier) for a person; L9 an artifact land cannot be copied (lands are not in perms; includes an Astral Dragon land token); L3 the AI's Metamorph never copies a commander; L8 the AI's cast priority for Metamorph does not look for something to copy; L5 the AI's Pod never sacrifices a token or its commander; L12 Impulse's AI pick is card_worth, unmeasured; L13 the AI's use of the Pod is unmeasured; L14 as-enters choices (a type, colour or opponent) are made in the place pass, after earlier simultaneous entrants are placed; L15 if the creature sacrificed to the Pod leaves during the payment, the mana is spent and nothing is activated; L11 K'rrik's life payment for {B} and Norn's Annex still ignore CR 119.8 (out of scope). Cornered and Metamorph are Partial while L1, L7, L9 and L10 stay open. CR 119.8 (no life payment while the life total cannot change) is now enforced for every Phyrexian payment; this reaches Dismember in emet_selch. Cornered by Black Mages left the Thraximundar list on 2026-12-12 (#503): T1-L1 and T1-L10 reach no live deck now.
