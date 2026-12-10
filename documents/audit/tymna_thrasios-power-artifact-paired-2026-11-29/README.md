# Paired test of The Mightstone and Weakstone => Power Artifact (Tymna/Thrasios), 2026-11-29

Raw output of the paired run on the branch `lists-2026-11-27`, built from commit `6b9d4e00` (in `commit.txt`; the tip after it only adds a regenerated practice fixture). `status.txt` has the disk check and the times (about 69 minutes), `run.sh` is the script that ran it. Loose profile, the deck's own tiers (t5 and t6, which are placeholders until JD picks), 3,000 games per list per tier, default seed 500000, look-ahead AI, explain on, same opponents and draws in both lists.

## What was run

The NEW list (Power Artifact in, The Mightstone and Weakstone out) is the BASELINE; the OLD list is the VARIANT (`--swap "Power Artifact=>The Mightstone and Weakstone"`). The printed `delta` is variant minus baseline: a printed negative number reads as the NEW list being better, and a printed `WORSE` is about the old list.

## Result (win rate, baseline new list -> variant old list)

- Tier 5: 19.4% -> 18.1%, delta -1.4, noise +-1.5: no clear effect. The game plan (the first combo attempt) came online in 18.9% of games with the new list and 17.6% with the old.
- Tier 6: 19.6% -> 17.8%, delta -1.8, noise +-1.4: the old list is worse under the loose profile, just outside its noise band; the by-axis table puts the win-rate change inside its wider band (+-2.0). The plan came online in 18.0% of games with the new list and 15.5% with the old (-2.4, +-1.9, starred).
- Power Artifact: drawn in 24.1% (t5) and 23.1% (t6) of games, cast in 28.6% and 31.6% of those (stuck in hand 71% and 68%: the plan holds it until the Basalt Monolith is on the battlefield), first cast on average in round 7.5 and 8.1. The Mightstone and Weakstone: drawn 23.7% and 21.6%, cast 60.1% and 56.5%, first cast in round 5.7.
- Read as: in this model the new list is about 1.4 (t5) and 1.8 (t6) points better, one is inside its noise, and the gain comes from more games where the combo plan comes online.

## Limits (read before using the number)

- The simulator treats Power Artifact as a combo piece, not an Aura: it chooses and attaches no artifact, reduces no cost, has no lock check, and has no line for the Staff of Domination + Faeburrow Elder + Power Artifact loop; it also misses Thrasios and the Staff as mana outlets. The credit is biased both ways and the net sign is not known (audit/tymna_thrasios/FINDINGS.md, 2026-11-29 (later, second)). The result is not a measurement of the card.
- One seed and one profile (loose): a single draw of 3,000 games per list per tier. The tiers are placeholders.
- The plan rows for Power Artifact are untuned; its cast rate is low by design (it waits for the Monolith).
