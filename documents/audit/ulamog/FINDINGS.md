# Ulamog, the Infinite Gyre (key `ulamog`): findings (living file)

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/ulamog_eldrazi.md`, registered 2026-12-11 (the four-deck reshuffle; JD's list). Commander plus 99: 32 land slots (15 nonbasic lands and 17 Wastes), 17 mana artifacts, 20 Eldrazi, five Game Changers. **Tiers:** t4 and t5 (`code/data/my_decks.toml`). **Ownership:** `code/data/ownership.toml` section `[deck.ulamog]` is PROVISIONAL and unconfirmed: the cards in `toprint` are proxies JD is printing (19), the rest follow `/tmp/handoff/reshuffle-moves.json`.

## Plan (what the deck is meant to do)
- **Engine:** colourless mana (rocks, the Urza lands, Wastes) and five cost reducers (Eye of Ugin, Urza's Incubator, Ugin, the Ineffable, Conduit of Ruin, Herald's Horn) make the {10}-{13} Eldrazi castable around turn five or six (an estimate, not measured).
- **Wins:** Ulamog, the Infinite Gyre, Kozilek, Butcher of Truth and the other annihilators; cast triggers that resolve even if countered; Emrakul, the Promised End's borrowed turn; All Is Dust and Ugin, the Spirit Dragon sweeping coloured permanents while the deck's colourless ones stay.
- **Rule 0:** two infinite lines (Basalt Monolith with Forsaken Monument; Sensei's Divining Top with Mystic Forge and Ugin, the Ineffable); Commander Spellbook variants 4131-4547 and 985-2604-5078 (`code/data/spellbook/ulamog.json`).

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

## Tested

### The registered list (2026-12-11): NOT simulated
**Goal:** a colourless Eldrazi ramp deck with Ulamog, the Infinite Gyre as commander.
**What came from where (package by package):**
- **The Eldrazi package, ten cards from Karn Reforged:** Ulamog, the Infinite Gyre; Ulamog, the Defiler; Kozilek, Butcher of Truth; Emrakul, the Exigent Doom; Void Winnower; Zhulodok, Void Gorger; Kozilek's Command; All Is Dust; Urza's Incubator; Eye of Ugin. The Karn Reforged deck loses them (`documents/audit/karn_reforged/FINDINGS.md`, 2026-12-11).
- **Loose cards (four) and cards from the Gix (one: Mox Diamond) and Karn Gilded (one: Reliquary Tower) lists:** the same cards, moved.
- **A new stack:** Reality Smasher, Endbringer, Artisan of Kozilek, Oblivion Sower, Spawnsire of Ulamog, Desolation Twin, Ulamog's Crusher, Warping Wail, the mana artifacts, the lands and the protection cards; 19 are printed as proxies (`toprint`).
**Counts:** 100 cards, 32 lands, 17 mana artifacts, 20 Eldrazi, five Game Changers (Ancient Tomb, Grim Monolith, Mana Vault, Mox Diamond, The One Ring). Bracket 4.
**Job lost in the decks the cards left (Out):** Karn Reforged loses its colourless finishers and the Eye of Ugin tutor (replaced by artifact finishers); the Gix list loses Mox Diamond; the Karn Gilded list loses Reliquary Tower.

### Engine facts (after the verdict; not part of it)
`code/scripts/cardgen audit --mine` on 2026-12-11: of the 84 unique cards, 26 are below Full. Most Eldrazi are body-only (their cast triggers and annihilator are unparsed), so a paired sim cannot measure them: Artisan of Kozilek, Conduit of Ruin, Emrakul, the Promised End, Endbringer, Eye of Ugin (land utility ignored), Forsaken Monument, It That Betrays, Kozilek, Butcher of Truth, Kozilek, the Great Distortion, Matter Reshaper, Oblivion Sower, Reality Smasher, Spawnsire of Ulamog, Thought-Knot Seer, Ulamog's Crusher, Ulamog, the Ceaseless Hunger, Ulamog, the Defiler, Ulamog, the Infinite Gyre, Warping Wail, Zhulodok, Void Gorger (Partial); Desolation Twin, Eldrazi Monument, Ur-Golem's Eye, Void Winnower (Approximate); Ulamog's Dreadsire (Full-auto); Mind's Eye (Unmodeled). They are open gaps for a later engine commit (census and probe allow rows); no sims for this deck until they are modelled.

## Limits and open items
- No plan file (`code/data/plans/ulamog.toml`) yet; engine work comes later (Commit C).
- Ownership is confirmed 2026-12-11 (JD's lists with Have and proxy marks and printings; the earlier PROVISIONAL notes in this file are superseded).

## 2026-12-11 (later): Ghost Quarter => War Room (JD's choice, not simulated)
- **Job:** a colourless utility land, land for land. War Room draws a card for {3} and {T}, at no life (the commander is colourless); Ghost Quarter was a land-destruction land.
- **What the deck loses:** the third land-destruction land (Strip Mine and Wasteland remain); the clean answer to a nonbasic utility land that costs no life.
- **Ownership:** War Room recorded `proxy`, PROVISIONAL (it is also in the Karn Reforged list; JD has not said whether this is a second copy).
- **Engine facts (after the verdict):** War Room is Full ({3},{T}, life = commander colours, draw).
