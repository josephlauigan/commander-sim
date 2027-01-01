# Korvold, Fae-Cursed King (key `korvold`, since 2026-12-30): findings (living file)

**Retired 2027-01-01 (JD):** the Garth One-Eye deck takes this deck's place (`decklists/CHANGELOG.md`, `documents/audit/garth/FINDINGS.md`). The list is `decklists/pool/retired/korvold_retired.md` (it was `decklists/JD/korvold_treasure_hoard.md`); it is not a test seat. Paths below are as they were.

The deck's living list of strengths and weaknesses and what was tested. (The pool deck `korvold-jund-sacrifice` is a different list with its own folder.)

**List:** `decklists/JD/korvold_treasure_hoard.md`, registered 2026-12-30 (JD's design, built from the broken-up Loot and Arzakon decks). B/R/G, Bracket 4, 36 lands. **Tiers:** t4 and t5 (`code/data/my_decks.toml`), chosen from the bracket, PROVISIONAL. **Ownership:** 62 `have`, 10 `borrow`, 8 `proxy`, none missing (basics excluded); confirmed 2026-12-31 (JD's own tagged list).

## Plan (what the deck is meant to do)
- **Engine:** Treasure makers and multipliers; each Treasure sacrificed draws a card and grows Korvold.
- **Wins:** a huge Korvold, Kiki-Jiki with Zealous Conscripts, Hellkite Tyrant, and Mirkwood Bats, Nadier's Nightblade or Marionette Apprentice with many Treasures.
- **Rule 0:** one included Commander Spellbook variant and 171 near-misses (fetched 2026-12-31): Kiki-Jiki with Zealous Conscripts (618-1537). Three Commander-banned cards under JD's house rule: Dockside Extortionist, Mana Crypt, Yawgmoth's Bargain.

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

## Tested

### 2026-12-31 (later): Treasure Vault => Riveteers Overlook (JD's choice; list change only, not simulated)
- **Why:** a proxy gives way to a cheap real card.
- **Swaps:** Treasure Vault => Riveteers Overlook.
- **Jobs lost:** X Treasures for {X}{X} late; one artifact toward Hellkite Tyrant's twenty; untapped {C}. **Jobs gained:** a sacrifice on the land drop (a Korvold trigger), colour fixing and 1 life.
- **Counts:** lands 36 unchanged; every minimum holds with no number changed.
- **Ownership:** Vault was a proxy; Overlook is ordered. 62 have, 10 borrow, 8 proxy. **Spellbook:** refetched, 1 included and 171 near-misses, unchanged.
- **Engine facts (after the verdict):** Riveteers Overlook is Full.
- **KB:** `cardgen find --name NAME --full` for the cards in and out; `cardgen census --deck korvold` on the new list (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2026-12-31: seven cards JD did not have (JD's choice; list change only, not simulated)
- **Why:** JD had neither the card nor a proxy. Cheap cards in stock locally, one card JD owns, and two real cards shared with other decks.
- **Swaps:** Mayhem Devil => Nadier's Nightblade; Academy Manufactor => Peregrin Took; Xorn => Storm-Kiln Artist; Tireless Provisioner => Tireless Tracker (borrowed from Captain Sisay); Revel in Riches => Marionette Apprentice (borrowed from Noctis); Sulfurous Springs => Smoldering Marsh; Undergrowth Stadium => Vernal Fen.
- **Jobs lost:** the ten-Treasure win and its two listed two-card combos; two of three multipliers' full effect (Took adds one Food an event, not a Food and a Clue a Treasure); damage that can hit a creature; Treasures from land drops. **Jobs gained:** two drains that hit every opponent for each Treasure spent; a Treasure for each of 21 instants and sorceries; a free sacrifice of three Foods; cards from land drops; two lands that Farseek finds.
- **Counts:** Treasure makers 11 => 11, multipliers 3 => 2, sacrifice payoffs 2 => 3 (23% => 33% to see one in 12 cards), upkeep wins 2 => 1, lands 36 and sources (18 red, 17 black, 17 green) unchanged, average mana value 2.97 => 2.94. JD lowered the "Upkeep wins" minimum to 1; the others hold.
- **Considered:** buying Revel in Riches. JD chose the shared Apprentice.
- **Spellbook:** refetched, included 3 => 1, near-misses 176 => 171.
- **Engine facts (after the verdict):** below Full: Peregrin Took (Partial: the body only), Nadier's Nightblade (Approximate: a token that is exiled or bounced does not count). Open for JD, not accepted.
- **KB:** `cardgen find --name NAME --full` for the cards in and out; `cardgen census --deck korvold` on the new list (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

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
Eleven Treasure makers, two multipliers, the two-card combo, one upkeep win, three sacrifice payoffs, five tutors, six removal cards (minimum 5, sweepers not counted), five Game Changers. They are recorded in `code/data/knowledge/deck_invariants.toml`; JD confirmed the minimums on 2026-12-30 and lowered "Upkeep wins" from 2 to 1 on 2026-12-31.
