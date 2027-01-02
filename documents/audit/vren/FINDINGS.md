# Vren, the Relentless (key `vren`, since 2026-12-30): findings (living file)

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/vren_gift_and_switch.md`, registered 2026-12-30 (JD's design, built from the broken-up Loot and Arzakon decks). U/B, Bracket 3, 36 lands. **Tiers:** t3 and t4 (`code/data/my_decks.toml`), chosen from the bracket, PROVISIONAL. **Ownership:** 71 `have`, 4 `borrow`, 2 `proxy`, none missing (basics excluded); confirmed 2027-01-01 (JD's own tagged list).

## Plan (what the deck is meant to do)
- **Engine:** cheap removal on opponents' creatures; with Vren out each one also makes a Rat at the next end step.
- **Switch:** Polymorph, Proteus Staff, Mass Polymorph and Synthetic Destiny turn tokens into Hullbreaker Horror, Tidespout Tyrant or Toxrill, the Corrosive, the only creature cards in the 99.
- **Wins:** a giant on an answered board, a wide team of Rats, and the two-rock loop with both bounce giants.
- **Rule 0:** two included Commander Spellbook variants and 14 near-misses (fetched 2026-12-31): each bounce giant with Sol Ring and a permanent that costs at most one (Retrofitter Foundry). In this list the mana only breaks even, so they win only with the other giant or Shark Typhoon.

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

## Tested

### 2026-12-31 (later): River of Tears, Spell Pierce, Creeping Tar Pit (JD's choice; list change only, not simulated)
- **Why:** three proxies give way to cheap real cards.
- **Swaps:** Darkslick Shores => River of Tears; Swan Song => Spell Pierce; Drowned Catacomb => Creeping Tar Pit.
- **Jobs lost:** a one-mana hard counter for enchantments, instants and sorceries; an untapped two-colour land on turns one to three, and one next to an Island or Swamp. **Jobs gained:** a one-mana counter for artifacts and planeswalkers too (soft: they may pay {2}); a land that attacks late.
- **Counts:** counterspells 9, lands 36 and sources (23 of each colour, River of Tears counted for both though it makes one at a time) unchanged; lands that always enter tapped 2 => 3. Every minimum holds with no number changed.
- **Ownership:** the three out were proxies, the three in are ordered. 70 have, 4 borrow, 3 proxy. **Spellbook:** refetched, 2 included and 14 near-misses, unchanged.
- **Engine facts (after the verdict):** Spell Pierce is Full. Creeping Tar Pit is Partial (becoming a creature). River of Tears is listed as Full (mana only) but its record makes {U} or {B} at any time, not {B} only on a turn a land was played: too generous. Open for JD, not accepted.
- **KB:** `cardgen find --name NAME --full` for the cards in and out; `cardgen census --deck vren` on the new list (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2026-12-31: eight cards JD did not have (JD's choice; list change only, not simulated)
- **Why:** JD had neither the card nor a proxy, and wanted cheap cards in stock at a local store.
- **Swaps:** The Meathook Massacre => Black Sun's Zenith; Lazotep Plating => Dreadhorde Invasion; Three Steps Ahead => Disallow; Personal Tutor => Mastermind's Acquisition; Archmage's Charm => Neutralize; Forbidden Orchard => Darkwater Catacombs; Clearwater Pathway => Fetid Pools; Shipwreck Marsh => Temple of Deceit.
- **Jobs lost:** a hexproof instant that protects a switch; the draw modes of two counterspells and the steal mode of one; a one-mana tutor; a sweeper that also drains; three lands that can enter untapped. **Jobs gained:** fodder that comes back each upkeep; a tutor for any card, to hand; a counterspell for abilities; a sweeper that returns to the library.
- **Counts:** sweepers 6, tutors 5, counterspells 9, lands 36 and sources (24 of each colour) unchanged; token makers 4 => 5 (41% => 49% to see one in 12 cards); average mana value 2.83 => 2.90. Every minimum holds with no number changed.
- **Ownership:** Dreadhorde Invasion is JD's own; the other seven are being bought. **Spellbook:** refetched, 2 included as before, near-misses 16 => 14.
- **Engine facts (after the verdict):** below Full: Black Sun's Zenith (Unmodeled), Disallow (Approximate), Mastermind's Acquisition (Partial: the outside-the-game mode), Neutralize (Partial: cycling). Open for JD, not accepted. Darkwater Catacombs made its two mana without paying the {1}; it is now in the engine's table of mana abilities that cost mana (`engine/activation.rs`), beside Skycloud Expanse.
- **KB:** `cardgen find --name NAME --full` for the cards in and out; `cardgen census --deck vren` on the new list (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2026-12-30 (later): Bitter Triumph, Impulse, Innocent Blood (JD's choice, from JD's leftover cards; list change only, not simulated)
- **Swaps:** Infernal Grasp => Bitter Triumph (slot for slot; also hits planeswalkers; 3 life or a discard for 2 life); Frantic Search => Impulse (sees four cards for two mana, one card less, no discard); Baleful Mastery => Innocent Blood.
- **Jobs lost:** an instant that exiles, or costs {1}{B} if an opponent draws. **Jobs gained:** an edict on each opponent for {B}, up to three Rats with Vren out. It also takes a creature of ours, so it wants a token ready.
- **Counts:** removal 10 => 10, card flow 9 => 9, average mana value 2.89 => 2.83; every draft minimum holds with no number changed.
- **Ownership:** the three out were proxies, the three in are JD's own. Shark Typhoon, a proxy until now, is JD's own copy from the Tymna deck. Proxies 35 => 31. **Spellbook:** refetched, 2 included and 16 near-misses, unchanged.
- **Engine facts (after the verdict):** none of the three is below Full.
- **KB:** `cardgen find --name NAME --full` for the cards in and out; `cardgen census --deck vren` on the new list (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

## Counts
Four creature cards (exactly), four switches, five tutors, six gift removal cards, five token makers, four ways to use a drawn giant, three Game Changers. They are recorded in `code/data/knowledge/deck_invariants.toml`; JD confirmed the minimums on 2026-12-30.
