# Opponent Pools

Twenty-five outside decks for the pod simulator, in five power tiers of five. They replace Joseph's own four decks as opponents, so a change to one of his decks is measured against a fixed field instead of against his other decks (which made every result zero-sum).

## How the pools are meant to be used

For each game, seat the deck under test plus **three opponents drawn at random without replacement from one tier's pool**, with seat order randomized, from a seeded RNG so runs are reproducible and A/B comparisons can be paired (same seeds, same opponent draws). Report the test deck's win rate against the 25% even-share baseline, and break results out per opponent.

Within each tier, the five decks cover different axes: a combat/aggro deck, a grind or value deck, a combo or one-turn-kill threat, an interaction-heavy or control deck, and a pillowfort, stax, or disruption deck. Archetypes that overlap Joseph's own decks (Grixis spellslinger, reanimator, 5-color tokens, amass) are deliberately avoided.

## Tiers

| Tier | Folder | Target | Rules used to build it |
| --- | --- | --- | --- |
| 1 | `t1-high-b2-low-b3/` | High Bracket 2 / Low Bracket 3 | 0 Game Changers, no two-card infinite combos. Upgraded-precon power: focused synergy, some tutors, modest interaction. |
| 2 | `t2-mid-b3/` | Mid Bracket 3 | 1–2 Game Changers, no two-card infinite combos, no mass land denial or chained extra turns. Tuned synergy and real interaction. |
| 3 | `t3-high-b3/` | High Bracket 3 | Exactly 3 Game Changers. Late-game combos allowed (none that assemble early); efficient tutors and removal. |
| 4 | `t4-low-b4/` | Low Bracket 4 | Unrestricted Game Changers (typically 3–7). Compact combos allowed. Limited fast mana (Ancient Tomb at most; no zero-mana Moxen, Mana Vault, or Lotus Petal). |
| 5 | `t5-high-b4/` | High Bracket 4 | Unrestricted. Fast mana (Mana Vault, Chrome Mox, Mox Diamond, Lotus Petal), free counterspells, tutored compact combos. Just under cEDH. |
| 6 | `t6-cedh/` | cEDH (Bracket 5) | Unrestricted. The full cEDH toolkit: fast mana, free interaction, tutors and compact combos; partner pairs allowed (two commanders). |

**Tier names are strength labels for the simulator, not brackets.** They, the folder names and the rules above come from
the older bracket definitions and stay as they are, because results are measured against these tiers. The bracket each
deck has under Wizards' 2026-12-14 Brackets update is in the table below and in its file: Bracket 3 now allows no two-card
combo and no Permanent Fast Mana, Bracket 4 allows six Game Changers (three of them Permanent Fast Mana) and no mass land
denial, and Bracket 5 has no limits and is not only cEDH. The five Tier 0 decks (`t0-b2-precons/`, not in the table) are
unmodified precons, Bracket 2.

## Decks

| Tier | Deck | Commander | Axis | Bracket | GCs | Lands | Combo |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | [Isshin — Mardu Attack Triggers](t1-high-b2-low-b3/isshin-mardu-attack-triggers.md) | Isshin, Two Heavens as One | Aggro / combat pressure | 2 | 0 | 35 | No |
| 1 | [Tatyova — Simic Landfall Ramp](t1-high-b2-low-b3/tatyova-simic-landfall.md) | Tatyova, Benthic Druid | Ramp / goldfish value | 2 | 0 | 38 | No |
| 1 | [Teysa Karlov — Orzhov Aristocrats](t1-high-b2-low-b3/teysa-orzhov-aristocrats.md) | Teysa Karlov | Aristocrats / incremental drain | 2 | 0 | 37 | No |
| 1 | [Light-Paws — Mono-White Aura Voltron](t1-high-b2-low-b3/light-paws-aura-voltron.md) | Light-Paws, Emperor's Voice | Voltron (commander damage) | 2 | 0 | 35 | No |
| 1 | [Lathril — Golgari Elves](t1-high-b2-low-b3/lathril-golgari-elves.md) | Lathril, Blade of the Elves | Go-wide creatures | 2 | 0 | 34 | No |
| 2 | [Kaalia of the Vast — Mardu Angels, Demons & Dragons](t2-mid-b3/kaalia-mardu-creature-cheat.md) | Kaalia of the Vast | Fast threats / combat | 4 | 2 | 37 | Yes |
| 2 | [Meren of Clan Nel Toth — Golgari Recursion](t2-mid-b3/meren-golgari-recursion.md) | Meren of Clan Nel Toth | Grind / recursion value | 3 | 2 | 36 | No |
| 2 | [Sythis — Selesnya Enchantress Pillowfort](t2-mid-b3/sythis-selesnya-enchantress.md) | Sythis, Harvest's Hand | Pillowfort / enchantress | 3 | 1 | 36 | No |
| 2 | [Brago — Azorius Blink Control](t2-mid-b3/brago-azorius-blink-control.md) | Brago, King Eternal | Control / interaction-heavy | 3 | 3 | 36 | No |
| 2 | [Lord Windgrace — Jund Lands](t2-mid-b3/lord-windgrace-jund-lands.md) | Lord Windgrace | Lands / ramp value | 3 | 1 | 41 | No |
| 3 | [Korvold — Jund Sacrifice & Treasure](t3-high-b3/korvold-jund-sacrifice.md) | Korvold, Fae-Cursed King | Sacrifice value engine | 4 | 3 | 35 | Yes |
| 3 | [Marwyn — Mono-Green Elves](t3-high-b3/marwyn-mono-green-elves.md) | Marwyn, the Nurturer | Go-wide / Craterhoof finish | 4 | 3 | 33 | Yes |
| 3 | [Atraxa — Four-Color Infect & Proliferate](t3-high-b3/atraxa-infect.md) | Atraxa, Praetors' Voice | Proliferate: infect and planeswalkers | 4 | 3 | 35 | Yes |
| 3 | [Aurelia — Boros Extra Combats](t3-high-b3/aurelia-boros-extra-combats.md) | Aurelia, the Warleader | Aggro / extra combats | 4 | 3 | 35 | Yes |
| 3 | [Tergrid — Mono-Black Discard & Edicts](t3-high-b3/tergrid-mono-black-disruption.md) | Tergrid, God of Fright | Disruption / discard & edicts | 3 | 3 | 36 | No |
| 4 | [Yuriko — Dimir Ninja Tempo](t4-low-b4/yuriko-dimir-ninjas.md) | Yuriko, the Tiger's Shadow | Tempo / evasive chip damage | 5 | 8 | 34 | No |
| 4 | [Krenko, Mob Boss — Mono-Red Goblins](t4-low-b4/krenko-mono-red-goblins.md) | Krenko, Mob Boss | Explosive go-wide / combo | 5 | 2 | 34 | Yes |
| 4 | [Chulane — Bant Value & Aluren](t4-low-b4/chulane-bant-value-combo.md) | Chulane, Teller of Tales | Value engine / Aluren combo | 5 | 9 | 34 | Yes |
| 4 | [Prosper — Rakdos Exile & Treasure](t4-low-b4/prosper-rakdos-exile-treasure.md) | Prosper, Tome-Bound | Treasure / impulse-draw value | 5 | 7 | 35 | Yes |
| 4 | [Edgar Markov — Mardu Vampires](t4-low-b4/edgar-markov-mardu-vampires.md) | Edgar Markov | Vampire tribal aggro | 4 | 2 | 35 | Yes |
| 5 | [Urza, Lord High Artificer — Mono-Blue Artifacts](t5-high-b4/urza-mono-blue-artifacts.md) | Urza, Lord High Artificer | Artifact combo + stax | 5 | 13 | 29 | Yes |
| 5 | [Kinnan — Simic Mana Combo](t5-high-b4/kinnan-simic-mana-combo.md) | Kinnan, Bonder Prodigy | Mana combo | 5 | 11 | 30 | Yes |
| 5 | [Miirym, Sentinel Wyrm — Temur Dragons](t5-high-b4/miirym-temur-dragons.md) | Miirym, Sentinel Wyrm | Dragon tribal ramp and token copies | 4 | 6 | 35 | Yes |
| 5 | [Zur the Enchanter — Esper Control & Oracle](t5-high-b4/zur-esper-enchantment-control.md) | Zur the Enchanter | Control + compact combo | 5 | 16 | 31 | Yes |
| 5 | [Yawgmoth — Mono-Black Undying Combo](t5-high-b4/yawgmoth-mono-black-aristocrats.md) | Yawgmoth, Thran Physician | Aristocrats combo | 5 | 8 | 31 | Yes |
| 6 | [Dack Fayden — White Stax](t6-cedh/dack-fayden-white-stax.md) | Dack Fayden, Helping Hand | Stax | 5 | 13 | 27 | No |
| 6 | [Kinnan — Mana-Creature Combo](t6-cedh/kinnan-bonder-mana-combo.md) | Kinnan, Bonder Prodigy | Mana combo with creatures | 5 | 14 | 24 | Yes |
| 6 | [Kraum & Tymna — Blue Breach Midrange](t6-cedh/kraum-tymna-blue-breach-midrange.md) | Kraum, Ludevic's Opus / Tymna the Weaver | Blue midrange: interaction first, Oracle and Breach wins | 5 | 26 | 25 | Yes |
| 6 | [Rograkh & Silas — Turbo Oracle and Breach](t6-cedh/rograkh-silas-turbo-breach.md) | Rograkh, Son of Rohgahh / Silas Renn, Seeker Adept | Turbo combo | 5 | 24 | 23 | Yes |
| 6 | [Rograkh & Thrasios — Green Creature Combo](t6-cedh/rograkh-thrasios-creature-combo.md) | Rograkh, Son of Rohgahh / Thrasios, Triton Hero | Creature engine combo | 5 | 13 | 27 | Yes |
| 6 | [Sisay — Legends Toolbox and Taxes](t6-cedh/sisay-legends-toolbox.md) | Sisay, Weatherlight Captain | Taxing toolbox | 5 | 18 | 28 | No |

## Notes on the lists

- Every list is exactly 100 cards, singleton, color-identity legal and free of banned cards. The Bracket and GCs columns count the 59-card Game Changers list of Wizards' 2026-12-14 Brackets update. The **Game Changers (N)** line in each deck file and `cardgen validate` still use the older list in the repo's card data; where they differ, the file's Bracket line says so. On the current list Brago has three, one over the Tier 2 rule. Card names were validated against a card database; re-verify against Scryfall if anything fails to resolve.
- Tier 1 and 2 decks have no two-card infinite combos. Tier 3 decks have exactly three Game Changers and only late-game combos. Krenko sits in Tier 4 despite three Game Changers because Kiki-Jiki + Zealous Conscripts is an early two-card combo.
- Several decks carry graveyard hate on purpose (Rest in Peace, Bojuka Bog, Dauthi Voidwalker, Tormod's Crypt, Scavenger Grounds) so Sephiroth faces a realistic amount of it. Winota's Magus of the Moon and the stax pieces in Heliod and Urza test the multicolor mana bases.
- Grand Arbiter Augustin IV (Azorius stax) was Tier 4's stax deck until September 2026. It is kept in `retired/` and is no longer drawn. Its rules checked out, but the list had no reliable way to win in the sim: it won about 4% against Tier 3, 7.5% even when it could not lose life, and the same with its stax effects switched off. Heliod, Sun-Crowned took the slot (see pool-results.md).
- Heliod, Sun-Crowned (Tier 4) and Winota, Joiner of Forces (Tier 5) were retired on 2026-10-25 (JD) and are kept in `retired/`. On EDHREC's bracket-4 lists, Heliod won 61% of its Tier 4 games, almost all with Walking Ballista or Triskelion (the commander is half of the combo), while Playgroup's Heliod is mostly casual life gain, so its target and its list described different decks. Winota won 40% of its Tier 5 games with Myrel, Goldnight Commander, Windcrag Siege and damage doublers. Edgar Markov and The Ur-Dragon took their slots (`documents/audit/realism/t45-targets-2026-10-24.md`). The Ur-Dragon was retired the same day once it became one of JD's own commanders; Miirym, Sentinel Wyrm took the Tier 5 slot.
- JD's own Omnath (landfall) and Godo (cEDH equipment) decks were retired on 2026-10-25 when JD built The Ur-Dragon from them. Their lists are kept in `retired/` only so the Rust tests can seat them (`testkit::retired_decks`); they are not pool decks and are never drawn.
- JD's Sephiroth, Fabled SOLDIER deck (`sephfs`) was retired on 2026-10-27; its cards went to Seph/Atraxa and Sheoldred. Its list is kept in `retired/` only so the Rust tests can seat it (`testkit::retired_decks`); it is not a pool deck and is never drawn.
- JD's Scion of the Ur-Dragon cEDH deck (`scion`) was retired on 2026-10-30 when Thanos, the Mad Titan took its seat (the same list minus Scion's three Dragons, plus three free spells). Its list is kept in `retired/` only so the Rust tests of Scion's card code can seat it (`testkit::retired_decks`); it is not a pool deck and is never drawn.
- JD's Seph/Atraxa reanimator (`seph`) was retired on 2026-10-30 when Ghave, Guru of Spores took its seat (the same deck rebuilt around Ghave). Its list is kept in `retired/` only so the Rust tests of its card code can seat it (`testkit::retired_decks`); it is not a pool deck and is never drawn.
- JD's Ghave, Guru of Spores deck (`ghave`) was broken up on 2026-11-02 (its cards went to eight other decks and the binder) and its key left the simulator the same day. Its list is kept in `retired/` as history only: no test seats it, it is not a pool deck and is never drawn.
- The Aragorn, the Uniter deck (`aragorn`) was retired on 2026-11-13; its guide moved to `retired/aragorn-uniter.md` on 2026-11-14 and its key left the simulator and practice catalog on 2026-11-15. Its list is kept in `retired/` only so the Rust tests of its card code can seat it (`testkit::retired_decks`); it is not a pool deck and is never drawn.
- The Tymna/Thrasios Doomsday list (`thrasios`, retired 2026-11-14) moved to `retired/` on 2026-11-14. Its key left the simulator and practice catalog on 2026-11-21. Its list is kept in `retired/` only so the Rust tests of its card code can seat it (`testkit::retired_decks`); it is not a pool deck and is never drawn.
- JD's Sheoldred drain list (`sheoldred`), Gix discard list (`gix`) and Karn, Gilded Guardian artifacts list (`karn_gilded`) were retired on 2026-12-11 in the four-deck reshuffle, when the Ulamog, Thraximundar and Mikaeus decks took their seats. Their lists are kept in `retired/` (`sheoldred_drain.md`, `gix_discard.md`, `karn_gilded_artifacts.md`) only so the Rust tests of their card code can seat them (`testkit::retired_decks`); they are not pool decks and are never drawn.
- JD's Trostani, Selesnya's Voice counters, blink and lifegain list (`trostani`) was retired on 2026-12-08 when the deck became the Emiel the Blessed tokens deck (key `emiel`; it became the Captain Sisay deck, key `captain_sisay`, on 2026-12-20). Its list is kept in `retired/trostani-counters.md` only so the Rust tests of its card code can seat it (`testkit::retired_decks`, key `trostani_retired`); it is not a pool deck and is never drawn. `--deck trostani` is refused.
- JD's Tymna/Thrasios artifact-combo list was replaced on 2026-12-09 by the Tymna/Esior Replenish list (live key `tymna_esior`, `tymna_thrasios` until 2026-12-09). The old list is kept in `retired/tymna-thrasios-artifact-combo.md` only so the Rust tests of its card code can seat it (`testkit::retired_decks`, key `tymna_thrasios_retired`); it is not a pool deck and is never drawn.
- JD's Karn, Legacy Reforged (`karn`) and The Ur-Dragon (`urdragon`) decks were broken up on 2026-11-05 and their keys retired the same day (27 and 67 of their cards went to the new Thanos deck, the rest to the binder). The old Tymna/Thrasios (`thrasios`) and Thanos (`thanos`) lists were replaced the same day by the Doomsday rebuild (t6) and the artifacts-and-Dragons deck (t5); the keys stay. All four old lists are kept in `retired/` as history only: no test seats them, they are not pool decks and are never drawn.
- Six lists were tuned in September 2026 (with the user's approval) to bring within-tier balance into 15-35% under the look-ahead AI: Meren, Atraxa and Sythis were trimmed, Brago, Marwyn and Yawgmoth strengthened. Each file's notes list the swaps; the old lists are in git history.
- These are reasonable, representative builds rather than tuned tournament lists. If the sim shows one pool deck winning far more or less than 25% against its own tier, suspect card modeling first, then the list.
