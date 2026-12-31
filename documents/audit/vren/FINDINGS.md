# Vren, the Relentless (key `vren`, since 2026-12-30): findings (living file)

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/vren_gift_and_switch.md`, registered 2026-12-30 (JD's design, built from the broken-up Loot and Arzakon decks). U/B, Bracket 3, 36 lands. **Tiers:** t3 and t4 (`code/data/my_decks.toml`), chosen from the bracket, PROVISIONAL. **Ownership:** 46 `have`, 31 `proxy`, none missing (basics excluded); confirmed 2026-12-30 (JD's own tagged list).

## Plan (what the deck is meant to do)
- **Engine:** cheap removal on opponents' creatures; with Vren out each one also makes a Rat at the next end step.
- **Switch:** Polymorph, Proteus Staff, Mass Polymorph and Synthetic Destiny turn tokens into Hullbreaker Horror, Tidespout Tyrant or Toxrill, the Corrosive, the only creature cards in the 99.
- **Wins:** a giant on an answered board, a wide team of Rats, and the two-rock loop with both bounce giants.
- **Rule 0:** two included Commander Spellbook variants and 16 near-misses (fetched 2026-12-30): each bounce giant with Sol Ring and a permanent that costs at most one (Retrofitter Foundry). In this list the mana only breaks even, so they win only with the other giant or Shark Typhoon.

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

## Tested

### 2026-12-30 (later): Bitter Triumph, Impulse, Innocent Blood (JD's choice, from JD's leftover cards; list change only, not simulated)
- **Swaps:** Infernal Grasp => Bitter Triumph (slot for slot; also hits planeswalkers; 3 life or a discard for 2 life); Frantic Search => Impulse (sees four cards for two mana, one card less, no discard); Baleful Mastery => Innocent Blood.
- **Jobs lost:** an instant that exiles, or costs {1}{B} if an opponent draws. **Jobs gained:** an edict on each opponent for {B}, up to three Rats with Vren out. It also takes a creature of ours, so it wants a token ready.
- **Counts:** removal 10 => 10, card flow 9 => 9, average mana value 2.89 => 2.83; every draft minimum holds with no number changed.
- **Ownership:** the three out were proxies, the three in are JD's own. Shark Typhoon, a proxy until now, is JD's own copy from the Tymna deck. Proxies 35 => 31. **Spellbook:** refetched, 2 included and 16 near-misses, unchanged.
- **Engine facts (after the verdict):** none of the three is below Full.
- **KB:** `cardgen find --name NAME --full` for the cards in and out; `cardgen census --deck vren` on the new list (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

## Counts
Four creature cards (exactly), four switches, five tutors, six gift removal cards, four token makers, four ways to use a drawn giant, three Game Changers. They are recorded in `code/data/knowledge/deck_invariants.toml`; JD confirmed the minimums on 2026-12-30.
