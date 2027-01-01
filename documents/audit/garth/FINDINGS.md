# Garth One-Eye (key `garth`, since 2027-01-01): findings (living file)

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/garth_treasure_blink.md`, registered 2027-01-01 (JD's design). It takes the place of the Korvold deck (`documents/audit/retired/korvold/FINDINGS.md`) and keeps most of its Treasure list. Five colours, Bracket 4, 36 lands, every card name unique. **Tiers:** t4 and t5 (`code/data/my_decks.toml`), a placeholder: JD to confirm.

The key `garth` was used once before, for the Arzakon deck (2026-12-14 to 2026-12-16). Results under that key belong to that list.

## Plan (what the deck is meant to do)
- **Engine:** Garth's six copies, opened again by a blink; Treasure makers pay for them.
- **Wins:** the Deadeye Navigator loop with Garth and Lightning Greaves, Kiki-Jiki with Zealous Conscripts or Restoration Angel, Hellkite Tyrant, and Mirkwood Bats, Nadier's Nightblade or Marionette Apprentice.
- **Rule 0:** three included Commander Spellbook variants and 327 near-misses (fetched 2027-01-01): 618-1537, 618-1090, 876-1171-1409. No Commander-banned card.

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

## Tested

### 2027-01-01 (later): Mana Crypt => Delighted Halfling, Yawgmoth's Bargain => Rhystic Study (JD's decision; list change only, not simulated)
- **Why:** JD took the two Commander-banned cards out. The deck now needs no house rule.
- **Out => In:** Mana Crypt => Delighted Halfling (mana value 0 => 1, artifact => creature); Yawgmoth's Bargain => Rhystic Study (6 => 3, enchantment for enchantment).
- **Job lost:** two colourless mana for no cost from turn one; cards on demand, one for each 1 life, at any time. The tutor target for a burst of cards is gone.
- **Job gained:** a one-mana creature that makes any colour for the ten legendary spells (Garth and nine others), which then cannot be countered; {C} for the rest. A card for each opposing spell whose caster does not pay {1}. Halfling's coloured mana does not pay for Garth's six copies or for abilities.
- **Census (`cardgen census --deck garth`):** ramp and rocks 13 (min 11; now 8 ramp and 5 rocks), Game Changers 5 => 6 (max 6), no minimum or maximum crossed. Nonland fixing 10 => 11 (74% => 78% to see one in 12 cards), stax 1 => 2, nonland ramp 22, draw 11 and the cards family 12 unchanged. Average mana value 3.08 => 3.05. Pips {U} 6 => 7, {B} 16 => 14, {G} 18 => 19.
- **Ownership:** 61 have, 6 basics, 23 borrowed (Delighted Halfling from Captain Sisay, Rhystic Study from Tymna/Esior), 10 proxies, nothing to buy. Mana Crypt and Yawgmoth's Bargain are JD's copies, now in no deck.
- **Engine facts (after the verdict):** Delighted Halfling and Rhystic Study are Full. Below Full on `cardgen audit --mine` (garth): Breeches, Brazen Plunderer, Peregrin Took, Sakashima the Impostor and Thassa, Deep-Dwelling (Partial), Hexing Squelcher and Nadier's Nightblade (Approximate). Open for JD, not accepted.
- **KB:** `cardgen find --name NAME --full` for Delighted Halfling, Rhystic Study, Mana Crypt and Yawgmoth's Bargain; `cardgen census --deck garth`, `cardgen audit --mine` (data 2026-12-27, roles rules-only; Rhystic Study's role tags are unreviewed).

### 2027-01-01: the list is registered (JD's decision; list only, not simulated)
- **Ownership:** 63 have, 6 basics, 21 borrowed, 10 proxies, nothing to buy.
- **Minimums** (`code/data/knowledge/deck_invariants.toml`): confirmed by JD 2027-01-01, with multipliers at least 1 (was 2) and a new floor of 11 for ramp and rocks (has 13).
- **Engine facts (after the verdict):** below Full on `cardgen audit --mine` (garth): Breeches, Brazen Plunderer, Peregrin Took, Sakashima the Impostor, Thassa, Deep-Dwelling and Yawgmoth's Bargain (Partial), Hexing Squelcher and Nadier's Nightblade (Approximate). Beast Within and Wood Elves are Full-auto. So the sim does not play Breeches's exiled cards, Sakashima's copy or Thassa's blink and tap, and it does not make Bargain's owner skip the draw step (the paid draw is modelled). Results would say nothing about those abilities. Open for JD, not accepted.
- **Engine facts, Garth and the loops:** Garth is Full, with the sorcery names offered only in a main phase. By its code, the engine models no soulbond pairing and Deadeye Navigator's blink picks only creatures for their enters effects, never a commander, so the sim does not play the Navigator loop, and a person at the practice table is offered no Deadeye blink. Whether the AI plays the Kiki-Jiki lines has not been checked.
- **KB:** `cardgen find --name NAME` for every card in the list (`--full` or `--json`); `cardgen census --deck garth` and `cardgen audit --deck garth` (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

## Counts
Nine Treasure makers, two multipliers, four blink cards, two two-card combos and one three-card combo, one upkeep win, three sacrifice payoffs, five tutors, five removal cards (sweepers and Garth's copies not counted), six Game Changers by the current catalog (`cardgen validate` counts five: its Scryfall record of Tainted Pact is older).
