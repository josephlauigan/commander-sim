# Paired tests of the Karn, Legacy Reforged package changes, 2026-11-29

Raw output of two paired runs on the branch `karn-amulet-2026-11-29`, built from commit `214ab4f6` (`commit.txt`; `status.txt` has the disk check, the build and the start and end times; `run.sh` has the exact commands).

## What was run

3,000 games per list per tier, tiers t4 and t5 (the deck's own tiers; `--pool all`), loose profile (the only one run), default seed 500000, explain on, the same games for both lists. The NEW list is the BASELINE and the OLD cards are the VARIANT, so a positive printed delta, and the printed verdict "BETTER", mean the OLD cards did better in the simulator.
- `amulet-old-vs-new.txt`: Quicksilver Amulet (new) against Hammer of Nazahn (old).
- `weaponry-old-vs-new.txt`: Voltaic Key, Galvanic Key and Thran Weaponry (new) against Sword of War and Peace, Sword of Truth and Justice and Mazemind Tome (old). The Amulet is in both lists.
- The `exit=0` figures in `status.txt` are the exit status of the `date` call that prints them, not of the sim; both output files hold both tiers' complete reports, so both runs finished.

## Result (win rate, baseline new list -> variant old cards; quoted noise is the paired 2 standard errors)

- Weaponry package, t4: 20.3% -> 22.8% (+2.5, noise +-1.7). Holds up after allowing for the four comparisons run (about p 0.003 before the correction, about 0.013 after it); its size is uncertain (about +0.8 to +4.2). The old cards drew about half a card more per game (Mazemind Tome) and their combat-damage triggers show up; commander resolution and mana were unchanged.
- Weaponry package, t5: 20.7% -> 20.9% (+0.2, noise +-1.7): no difference. Over t4 and t5 together the old cards are about 1.4 points ahead (+-1.2).
- Amulet, t4: 20.3% -> 21.7% (+1.4, noise +-1.3). Nominally clear, but it does not survive allowing for the four comparisons, and no axis moved. t5: 20.7% -> 20.8% (+0.1). Read as no clear difference, at most a small edge to the Hammer at t4.
- Thran Weaponry was drawn in 16.6% (t4) and 18.0% (t5) of games and cast in 23.9% and 21.7% of those (stuck in hand 76% and 78%), so it was on the battlefield in about 4% of games. Its gate is the cause of most of that: the AI casts it only with Karn on the battlefield and a Key on the battlefield or in hand. Galvanic Key was cast in 69% and 63% of its draws, Voltaic Key in 96% and 93%. Each old card was cast in about 15-16% of all games.
- Quicksilver Amulet was cast in 68% (t4) and 65% (t5) of its draws, first cast round 7.0 and 7.2; Hammer of Nazahn in 81% and 82%, round 6.4 and 6.6.

## Limits (read before using the numbers)

- The variant is the OLD cards: a plus and "BETTER" mean the old cards beat the new list.
- Loose profile only; the tiers t4 and t5 only; one seed; 3,000 games per list per tier; four win-rate comparisons with no multiple-comparison correction in the verdicts. The by-axis bands are unpaired and wider than the paired band (about 40 axes per run, so one or two stars can appear by chance).
- Both tests share one baseline sample (the same list and the same games, identical to every printed digit), so the two t4 results are correlated, not two independent confirmations.
- The report's "Reading it" text says "both profiles" although only loose ran (a report label error), and "game plan for karn_reforged" is blank. "Games where the game plan came online" is, for this deck, the first attempt at the Karn, the Great Creator + Mycosynth Lattice lock (the only modelled combo), not the equipment-on-Karn plan, so the package is not expected to move it; do not read it as the plan improving.
- The output has no count of Thran Weaponry activations, loop fires or pump kills, and none of Quicksilver Amulet activations. A pump kill is combat damage, counted inside "wins by damage". `win%cast` and `stuck%` are correlations, not effects: Weaponry is cast only on strong boards.
- The AI's use of the new cards is provisional and untuned: Thran Weaponry (cast value 40 only with Karn out and a Key, never otherwise; pumps only when lethal; always untaps; the loop gate and its approved limits), Galvanic Key (45 with Karn out; used only in the Weaponry loop), Quicksilver Amulet (the generic cast priority; activated only for a creature costing more than four that cannot be cast now, and only when no other play wants the mana). The results measure the model's play of these cards, not the real cards.
- A measurement of how often the Weaponry loop fired and won in these games is not part of this record; it needs a run of the simulator and JD's approval.
