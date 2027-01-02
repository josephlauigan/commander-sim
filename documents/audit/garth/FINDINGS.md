# Garth One-Eye (key `garth`, since 2027-01-01): findings (living file)

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/garth_treasure_blink.md`, registered 2027-01-01 (JD's design). It takes the place of the Korvold deck (`documents/audit/retired/korvold/FINDINGS.md`) and keeps most of its Treasure list. Five colours, Bracket 4, 36 lands, every card name unique. **Tiers:** t4 and t5 (`code/data/my_decks.toml`), a placeholder: JD to confirm.

The key `garth` was used once before, for the Arzakon deck (2026-12-14 to 2026-12-16). Results under that key belong to that list.

## Plan (what the deck is meant to do)
- **Engine:** Garth's six copies, opened again by a blink; Treasure makers pay for them.
- **Wins:** the Deadeye Navigator loop with Garth and Lightning Greaves, Kiki-Jiki with Zealous Conscripts or Restoration Angel, Reflection of Kiki-Jiki with Conscripts and either Doubling Season or Pitiless Plunderer and Goblin Bombardment, Hellkite Tyrant, and Mirkwood Bats, Nadier's Nightblade or Marionette Apprentice.
- **Rule 0:** three included Commander Spellbook variants and 339 near-misses (fetched 2027-01-02): 618-1537, 618-1090, 876-1171-1409. The two Reflection of Kiki-Jiki lines are not among them (read from card text). No Commander-banned card.

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

## Tested

### 2027-01-02: Glacial Fortress => Hallowed Fountain; Fortified Village => Temple Garden (JD's decision; list change only, not simulated)
- **Why:** JD ordered both lands for Tymna/Esior and Captain Sisay, and Garth can borrow them in place of two lands it already borrows there.
- **Out => In:** land for land, the same two colours each.
- **Job lost:** none; each costs 2 life to enter untapped. Glacial Fortress entered untapped only beside Plains, Island, Watery Grave or Godless Shrine, and Fortified Village only with a Forest or Plains card to show.
- **Job gained:** Farseek finds both. Temple Garden is the first white source that Nature's Lore and Wood Elves find, and white is the thinnest colour. Both turn on Hinterland Harbor and Sunpetal Grove.
- **Counts:** lands 36, basics 5, colour sources unchanged (white 14, blue 15, black 18, red 17, green 20). Every recorded minimum holds.
- **Ownership:** both are borrowed (homes Tymna/Esior and Captain Sisay; ordered, no printing line yet). 63 have, 23 borrow, 9 proxy.
- **Engine facts (after the verdict):** both lands are Full. No sim.
- **KB:** `cardgen find --name NAME --full` for both lands and the two they replace (data 2026-12-27).

### 2027-01-01 (Shrine): Sandsteppe Citadel => Godless Shrine (JD's decision; list change only, not simulated)
- **Why:** JD bought the Shrine; it takes the place of a proxy that always enters tapped.
- **Out => In:** land for land.
- **Job lost:** a green source (21 => 20).
- **Job gained:** a Plains Swamp: untapped for 2 life, found by Farseek, and it turns on Glacial Fortress. White sources 14 and black 18 unchanged.
- **Ownership:** borrowed from Tymna/Esior, its home (eoe 280). 63 have, 23 borrow, 9 proxy.
- **Engine facts (after the verdict):** Godless Shrine is Full. No sim.
- **KB:** `cardgen find --name "Godless Shrine" --full` (data 2026-12-27).

### 2027-01-01 (Fable): Kura, the Boundless Sky => Fable of the Mirror-Breaker (JD's decision; list change only, not simulated)
- **Why:** JD's choice. JD's one Kura moves to Captain Sisay.
- **Out => In:** Kura, the Boundless Sky => Fable of the Mirror-Breaker // Reflection of Kiki-Jiki (mana value 5 => 3, creature => Saga). Not slot for slot.
- **Job lost:** a 4/4 flying deathtouch body that pays three lands or a large Spirit when it dies; a Sneak Attack creature that stays worth something after the end step.
- **Job gained:** a Goblin that makes Treasures when it attacks, a loot of up to two cards, then the Reflection: {1}, {T}, a hasty copy of another nonlegendary creature (never Garth). With Zealous Conscripts each {1} is another 3/3; with Doubling Season too it is unbounded, and with Pitiless Plunderer and Goblin Bombardment it is unbounded damage. It does not loop with Restoration Angel.
- **Risks:** it takes two draw steps to turn over, then waits a turn to tap unless something gives it haste; enchantment removal takes the Saga before that.
- **Counts** (census, chance of at least one in 12 of 99 cards): copy 2 => 3 (23% => 32%), selection 1 => 2 (12% => 23%), nonland ramp 22 => 23 (96% => 97%), fixing 11 => 10 (78% => 74%); creatures 29 => 28; average nonland mana value 3.05 => 3.02; pips {R} 24 => 25, {G} 19 => 17. Every recorded minimum holds with no number changed.
- **Ownership:** Fable is `have` (printing neo 141). From JD's tagged list the same day, Secluded Courtyard is confirmed and every card has a printing. 63 have, 22 borrowed, 10 proxies, nothing to buy. **Spellbook:** refetched; included 3 => 3, near-misses 327 => 339.
- **Engine facts (after the verdict):** both are recorded Full. By its code, though, the engine flips Fable into the Reflection and never uses the copy ability, for the AI or for a person at the practice table, so the sim plays none of the new Conscripts lines. The recorded status is wrong on that point. Open for JD, not accepted. No sim.
- **KB:** `cardgen find --name NAME --full` for both cards, Zealous Conscripts, Doubling Season, Pitiless Plunderer, Goblin Bombardment, Lightning Greaves and Delighted Halfling; `cardgen census --deck garth` on the old and new lists (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2027-01-01 (lands): four land swaps (JD's decision; list change only, not simulated)
- **Why:** blue sources 12 => 15. A scratch mana calculator, not the simulator, put Garth castable by turn 5 at about 76% => just under 80%. That is not a sim result and no verdict on the deck.
- **Out => In:** Riveteers Overlook => Yavimaya Coast, Dragonskull Summit => Shivan Reef, Snow-Covered Forest => Hinterland Harbor, Sunlit Marsh => Secluded Courtyard (land for land, 36 lands).
- **Job lost:** a fetch of a basic Swamp, Mountain or Forest; a second basic Forest (five basics now); a Plains Swamp dual that Farseek finds; one black or red check land.
- **Job gained:** two untapped blue pain lands (with green, with red), a green/blue check land, and any colour for Human creature spells (Secluded Courtyard, naming Human; Garth is one). It does not pay for Garth's six copies.
- **Colour sources (lands):** white 15 => 14, blue 12 => 15, black 21 => 18, red 18 => 17, green 21 => 21. Courtyard is counted in no colour.
- **Ownership:** 63 have, 5 basics, 22 borrowed, 10 proxies, nothing to buy. Coast, Reef and Harbor are the real copies from the broken-up Loot deck. JD thinks they have a Secluded Courtyard; no printing line yet. Sunlit Marsh stays in Tymna/Esior.
- **Engine facts (after the verdict):** all four incoming cards are Full.
- **KB:** `cardgen find --name NAME --full` for the four incoming cards, Glacial Fortress, Riveteers Overlook and Sunlit Marsh; `cardgen census --deck garth` (data 2026-12-27, roles rules-only; Secluded Courtyard's role tags are unreviewed).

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
Nine Treasure makers, two multipliers, four blink cards, two two-card combos, two three-card combos and one four-card combo, one upkeep win, three sacrifice payoffs, five tutors, five removal cards (sweepers and Garth's copies not counted), six Game Changers by the current catalog (`cardgen validate` counts five: its Scryfall record of Tainted Pact is older).
