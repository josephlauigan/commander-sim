# Ulamog, the Infinite Gyre (key `ulamog`): findings (living file)

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/ulamog_eldrazi.md`, registered 2026-12-11 (the four-deck reshuffle; JD's list). Commander plus 99: 32 land slots (21 nonbasic lands and 11 Wastes), 16 mana artifacts, 20 Eldrazi, five Game Changers. **Tiers:** t4 and t5 (`code/data/my_decks.toml`). **Ownership:** `code/data/ownership.toml` section `[deck.ulamog]` is PROVISIONAL and unconfirmed: the cards in `toprint` are proxies JD is printing (19), the rest follow `/tmp/handoff/reshuffle-moves.json`.

## Plan (what the deck is meant to do)
- **Engine:** colourless mana (rocks, the Urza lands, Wastes) and five cost reducers (Eye of Ugin, Urza's Incubator, Ugin, the Ineffable, Conduit of Ruin, Herald's Horn) make the {10}-{13} Eldrazi castable around turn five or six (an estimate, not measured).
- **Wins:** Ulamog, the Infinite Gyre, Kozilek, Butcher of Truth and the other annihilators; cast triggers that resolve even if countered; Emrakul, the Promised End's borrowed turn; All Is Dust and Ugin, the Spirit Dragon sweeping coloured permanents while the deck's colourless ones stay.
- **Recast engine (2026-12-12):** tutors (Eye of Ugin, Conduit of Ruin, Sanctum of Ugin, Planar Portal, Ring of Three Wishes) find the next big Eldrazi; sacrifice outlets (Altar of Dementia, Blasting Station, Helm of Possession, Eldrazi Monument) turn Scions and Spawn into a mill, damage or a stolen creature; Spawnbed Protector, Portal to Phyrexia and Artisan of Kozilek bring creatures back; Crystal Ball, Planetarium of Wan Shi Tong and five scry and surveil lands dig for the tutors.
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

## 2026-12-12: titan recast package, 15 for 15 (JD's choice, not simulated as a game)
- **Goal:** keep the heavy colourless ramp; sacrifice big Eldrazi (and Scions and Spawn) for effects on opponents and recast the titans; find a shuffled titan again with colourless tutors; a small recursion backup; scry and surveil to see more of the library.
- **In (15):** lands Sanctum of Ugin, Zhalfirin Void, Crystal Grotto, Conduit Pylons, Hidden Grotto, Surveillance Room; Planar Portal, Ring of Three Wishes, Crystal Ball, Planetarium of Wan Shi Tong, Altar of Dementia, Blasting Station, Helm of Possession, Spawnbed Protector, Portal to Phyrexia.
- **Out (15):** six Wastes, Nevinyrral's Disk, Pithing Needle, Mithril Coat, Sculpting Steel, Burnished Hart, Matter Reshaper, Duplicant, Coalition Relic, Idol of Oblivion. The pairs by job are in `decklists/CHANGELOG.md`.
- **Jobs lost:** the only mass answer to colourless artifacts (Disk); a permanent creature answer (Duplicant; Helm of Possession and Portal to Phyrexia's edict cover part); the planeswalker and manland answer (Needle); a little ramp (Steel, Hart, Relic); cheap self-replacing sacrifice fodder (Matter Reshaper); a conditional draw (Idol). Interaction 10 to 8, protection 5 to 4.
- **Weak points:** only Altar of Dementia, Blasting Station and Helm of Possession affect opponents when a creature is sacrificed (Portal to Phyrexia's edict is an enters trigger), and all three are poor with a titan as fodder, so the fodder is Scions and Spawn. Ulamog, the Infinite Gyre and Kozilek, Butcher of Truth shuffle the whole graveyard into the library, which removes the targets in our graveyard for Spawnbed Protector and Artisan of Kozilek (Portal to Phyrexia can still take a creature from an opponent's graveyard); as the commander, Ulamog goes to the command zone (with tax) or the library. Eleven Wastes instead of seventeen: more of the deck is hit by Wasteland, Strip Mine and Blood Moon.
- **Draw odds** (command: `python3 -I sim_final.py 40000` in `code/data/saves/2026-12-12-ulamog-recast/`, raw output `result_final.txt`, untracked; fixed seeds; the opening seven plus one draw a turn on the play, no mulligans; a card counts as seen when drawn or looked at by a scry or surveil; each metric hunts only its own target; noise about 0.3 points at 40,000 games; conditional toy-model visibility estimates, not floors and not a game sim: Crystal Ball is installed from turn 3 and Planetarium from turn 6 whenever in hand, with no mana check, and their scries cost nothing; surveil is treated as scry (a rejected card goes to the bottom); each metric keeps only its own target on top; Top, Mind's Eye, Skullclamp and Planetarium's free casts are left out). Turns 4 / 6 / 8, before then after:
  - titan finder (Eye of Ugin, Conduit of Ruin, Expedition Map; after: plus Sanctum of Ugin, Planar Portal, Ring of Three Wishes): 27% / 32% / 37%, then 51% / 59% / 67%;
  - sacrifice outlet (Eldrazi Monument; after: plus Altar of Dementia, Blasting Station, Helm of Possession): 10% / 12% / 14%, then 37% / 44% / 52%; outlets that affect opponents (the three new ones): none, then 29% / 35% / 42%;
  - a big Eldrazi (mana value 8 or more, 13 cards): 78% / 84% / 88%, then 79% / 86% / 91%; a big Eldrazi and an outlet together: 8% / 10% / 12%, then 29% / 37% / 46%;
  - one specific card (Mystic Forge): 10% / 12% / 14%, then 11% / 13% / 17%. Scry barely helps one card; the any-card tutors (Planar Portal, Ring of Three Wishes) are what reach it, at {6} and {5} per use after the cast.
- **Ownership:** the 15 incoming cards are `proxy`, PROVISIONAL (JD has not said which he owns); no printings recorded yet.
- **Engine facts (after the verdict; not part of it):** the PR commits a `cardgen export` (11 generated records added to `code/data/cards.json`) and `paths_ok` overrides for the enter-trigger lands Conduit Pylons, Crystal Grotto and Surveillance Room (`card_overrides.toml`, section `# --- ulamog-titan-recast`). Statuses afterwards: Planar Portal, Ring of Three Wishes, Crystal Ball and Blasting Station are Full-auto (compiled, not hand-verified, so below Full); Planetarium of Wan Shi Tong and Spawnbed Protector are Partial; Helm of Possession is Unmodeled; Sanctum of Ugin, Conduit Pylons, Crystal Grotto and Surveillance Room read Full (mana only), and Sanctum's tutor trigger is not modelled; Hidden Grotto, Zhalfirin Void, Altar of Dementia and Portal to Phyrexia are Full as recorded, but Altar of Dementia's record mills only the controller and Hidden Grotto's record does not mention the surveil. Ring of Three Wishes' generated record stores its wish-counter payment as a cost the DSL rejects, so its tutor does not activate yet, and Helm of Possession has no abilities parsed. Ulamog, the Infinite Gyre, Kozilek, Butcher of Truth and Artisan of Kozilek are already Full (Eldrazi core PR). A paired sim cannot measure the recast engine until the remaining gaps (the incoming cards above and the Partial Eldrazi) are modelled; the whole-package paired `--swap` run (tiers t4 and t5, loose profile, explain on) waits for that engine plan.
