# Thanos, the Mad Titan (deck key `thanos`, Tier 6)

(This folder was `audit/thanos/` and the deck key `thanos` until 2026-11-22; `audit/arzakon/FINDINGS.md` is the current list.)

The list is Scion v1 minus Scion, Ancient Copper Dragon, Korvold and Prismari, plus Fierce Guardianship, Deflecting
Swat and Deadly Rollick (`decklists/JD/thanos-five-colour-turbo.md`). Thanos took Scion's seat, plan file and tests on
2026-10-30. Scion's history is in `audit/scion_retired/`.

## 2026-11-04: AI change, not simulated: Ragavan's exiled card no longer counts as a card in hand
Ragavan, Nimble Pilferer's exiled card waits in the hand for the turn (the engine's way to let it be cast). Counting
effects now read the real hand (`engine::values::hand_proper`): the maximum hand size at cleanup, wheels' draw counts
(Windfall), Jace's Archivist, Jeska's Will and the DSL's "cards in hand". The AI keeps one more card at cleanup on a
Ragavan turn and a Windfall draws one fewer. The results below predate it; a re-run over t6 would show the effect.

## Result (loose, 2000 games, seeds 500000-501999)
- **t6: 29.6% (CI 27.6-31.6).** Scion's last result was 30.1% (CI 28.1-32.1) on the same seeds; the two are within
  noise.
- **After the power-up fix (once per Thanos object, 2026-10-30): t6 30.8% (CI 28.8-32.8)**, same seeds; within noise of
  29.6%. Thassa's Oracle lines 79% of wins.
- **Goldfish:** median kill turn 11 (mean 11.1); 35.2% of kills come by turn 8; 82% of kills held protection.

## How it wins
- Thassa's Oracle + Demonic Consultation / Tainted Pact: 81% of wins (464 of 592). Damage: 15%. A few wins come from
  Underworld Breach and other combos. 20 wins came at the round cap.
- Median win round 7. The plan is ready in 36% of games and goes for a line in 35%. In the goldfish, the Oracle line
  converts 99.4% of tries.
- The free spells are live: Fierce Guardianship resolved 251 counters and Deadly Rollick 212 removals.
- Thanos's power-up resolved 415 times (about one game in five).

## How it dies
- Finishing blows: Kraum/Tymna 14.8% of games, Sisay 13.7%, Kinnan 11.2%, Dack Fayden 11.1%.
- Its lines are stopped mostly with no card named (a cost, a ward or a lock: 80 times). After that come about 20 each
  from Force of Will, Swan Song, Mental Misstep, Fierce Guardianship and Force of Negation.
- It mulligans 43.5% of hands. The keep rule is provisional, carried over from Scion; JD's mulligan decision is
  still open (D11).

## Strengths
- A cheap commander: in the goldfish he is cast in 80.5% of games, at a median own turn of 3. That turns on the three
  free spells.
- The same combo core and speed as Scion.

## Weaknesses
- No third plan once the Oracle and Breach lines are stopped. Scion's Prismari and Copper Dragon backups are gone.
- Casting Thanos when the deck is one tutor away competes with holding mana for the win turn (73 decisions).

## Model status
- **Thanos: Approximate.**
  - Power-up costs {C}{W}{U}{B}{R}{G}, or {C}{U}{G} on the turn he entered. {C} must be paid with colourless mana.
  - He takes two +1/+1 counters, then each other creature with mana value of the chosen parity is destroyed (0 is
    even).
  - The AI picks the parity from the board: the opponents' value destroyed against 1.2 times its own.
  - Once per Thanos object: a blinked or recast Thanos is a new object (rule 113.7) and may power up again, at the
    reduced cost on the turn he returns (fixed 2026-10-30).
  - Approximation: a token's mana value is 0.
- **Fierce Guardianship, Deflecting Swat, Deadly Rollick: Full.** Each is free only with a commander on the
  battlefield.
- **Partial:** Orim's Chant, Redirect Lightning, Tinder Wall, Gemstone Caverns, Shifting Woodland.
- **Approximate:** Crop Rotation, Hexing Squelcher, Lotho.

## Tested
No swaps yet.

## 2026-10-31: card models (branch card-models-1; no sims until Phase 4 recalibration)

Orim's Chant, Gemstone Caverns, Tinder Wall: Partial -> Full (the kicked attack lock; begin the game with Caverns when not first, also for every t6 opponent; the blocking sacrifice). Still Partial: Redirect Lightning, Shifting Woodland. No new number yet.

## 2026-11-01: recalibration stage 2 remeasure

Thanos, t6: **29.6%** (CI 27.6-31.6) (2000 games, seeds 500000-501999, loose, look-ahead, defaults, rc=0; `audit/recal/stage2-2026-11-01.md` section 4, build efe45425). Stage 1, same seeds: 25.6% (earlier build). Fitted t6 knobs: 31.2% (level).

## 2026-11-01: Dragonlord Dromoka out, Deadly Rollick in (JD; not simulated)

Deadly Rollick ({3}{B}, free while you control a commander: exile target creature; modelled Full) replaces Dragonlord
Dromoka, a 6-mana lock that died to Thanos's own even wipe. Rollick adds a free instant-speed answer to creature stax
(Drannith Magistrate, Collector Ouphe, Lavinia, Opposition Agent, Archon of Emeria) and creature commanders. No new
number yet: the 29.6% above is the list before this swap. The pilot's guide in the deck file is updated.

## 2026-11-03 — revised Tier 6 opponent field

`commander-sim --deck thanos --pool t6 --games 2000 --seed 500000 --jobs 22 --ai lookahead --profile loose --quiet`
under a 24 GiB cap, code 2ea651e6: 31.2% (624/2000, approximate Wilson 95% CI 29.2–33.3), median win round 7.
Raw output: `audit/t6-lists/thanos-t6-2000.txt`. Thanos itself is unchanged; opponent lists and Kinnan combo guards
changed together, so this is not a paired deck-swap gain. Oracle/Consultation/Pact supplied 85% of decisive wins;
combo attempts still had interruption and no-card stops. The opponent pool remains too slow and internally uneven;
this result is simulator evidence, not a real-world win-rate prediction.

## 2026-11-04 (late): AI changes, not simulated (JD: no sims for this batch)

- **Ragavan, Nimble Pilferer**: the exiled card can be cast that turn whatever its type (only permanents were cast before); it is held in hand for the turn and goes back to its owner's exile at the end step.
- **Goldspan Dragon** (in opposing decks): a spell targeting it makes a Treasure.

The numbers above predate these changes; a re-run on the deck's own tiers would show their effect.
