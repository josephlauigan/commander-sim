# Korvold, Fae-Cursed King (key `korvold`, since 2026-12-30): findings (living file)

The deck's living list of strengths and weaknesses and what was tested. (The pool deck `korvold-jund-sacrifice` is a different list with its own folder.)

**List:** `decklists/JD/korvold_treasure_hoard.md`, registered 2026-12-30 (JD's design, built from the broken-up Loot and Arzakon decks). B/R/G, Bracket 4, 36 lands. **Tiers:** t4 and t5 (`code/data/my_decks.toml`), chosen from the bracket, PROVISIONAL. **Ownership:** 53 `have`, 27 `proxy`, none missing (basics excluded); confirmed 2026-12-30 (JD's own tagged list).

## Plan (what the deck is meant to do)
- **Engine:** Treasure makers and multipliers; each Treasure sacrificed draws a card and grows Korvold.
- **Wins:** a huge Korvold, Kiki-Jiki with Zealous Conscripts, Revel in Riches, Hellkite Tyrant, and Mayhem Devil or Mirkwood Bats with many Treasures.
- **Rule 0:** three included Commander Spellbook variants and 176 near-misses (fetched 2026-12-30): Kiki-Jiki with Zealous Conscripts (618-1537), Revel in Riches with Old Gnawbone (1800-2429) or Dockside Extortionist (914-2429). Three Commander-banned cards under JD's house rule: Dockside Extortionist, Mana Crypt, Yawgmoth's Bargain.

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

## Tested

### 2026-12-30 (later): Lash of the Balrog, Grub's Command (JD's choice, from JD's leftover cards; list change only, not simulated)
- **Swaps:** Infernal Grasp => Lash of the Balrog (slot for slot; {B} and a creature, or {4}{B}); Assassin's Trophy => Grub's Command (removal for removal, mana value 2 => 5, so not slot for slot).
- **Jobs lost:** an instant that destroys any permanent: answers to an enchantment 3 => 2 (33% => 23% to see one in 12 cards); two instants become sorceries. **Jobs gained:** a sacrifice that draws with Korvold; a copy of Dockside Extortionist with a removal in one cast.
- **Counts:** removal 6 => 6, instants 12 => 10, average mana value 2.94 => 2.97; every draft minimum holds with no number changed.
- **Ownership:** both out were proxies, both in are JD's own. Proxies 29 => 27. **Spellbook:** refetched, 3 included and 176 near-misses, unchanged.
- **Engine facts (after the verdict):** Grub's Command is Partial (the Goblin copy and the +1/+1 and haste modes are not modeled); open for JD, not accepted.
- **KB:** `cardgen find --name NAME --full` for the cards in and out; `cardgen census --deck korvold` on the new list (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2026-12-30: Atsushi, the Blazing Sky => Big Score (JD's choice; list change only, not simulated)
- **Why:** JD traded the foil Atsushi and owns Big Score.
- **Job lost:** a 4/4 flying body that pays three Treasures or two cards when it dies. **Job gained:** two cards and two Treasures at once, at instant speed, for a discard.
- **Considered:** Jolene, the Plunder Queen (a fourth multiplier and a free outlet for five Treasures; to buy). JD chose the card already owned.
- **Counts:** Treasure makers 11 => 11, creatures 28 => 27, mana value 4 => 4; every other draft minimum unchanged. Cards to buy 22 => 21.
- **Spellbook:** refetched, included combinations 3 => 3, near-misses 176 => 176.
- **Engine facts (after the verdict):** Big Score is Full.
- **KB:** `cardgen find --name NAME --full` for the cards in, out and considered; `cardgen census --deck korvold` (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

## Counts
Eleven Treasure makers, three multipliers, the two-card combo, two upkeep wins, two sacrifice payoffs, five tutors, six removal cards (minimum 5, sweepers not counted), five Game Changers. They are recorded in `code/data/knowledge/deck_invariants.toml`; JD confirmed the minimums on 2026-12-30.
