# Gix, Yawgmoth's Bastard discard engine: findings (living file)

What the simulator has taught us about this deck: strengths, weaknesses, and what was tested and why. No paired run or
sim has been made for this list yet, so there are no numbers here; the sections below record what is unmeasured and what
JD has accepted. The guide is `decklists/JD/gix-discard-engine-evasive-swarm.md`; the plan file is `data/plans/gix.toml`.

## Provisional AI rules (unmeasured)

These are AI policy, not rules shortcuts: the card's rules are modelled in full, and the AI's choice of when to use it
is a named constant or a heuristic that no sim has tuned. The first paired run's explain output decides them.

- **Cycling and outlets:** when to cycle the tapped lands and Archfiend of Ifnir; when Bog Witch's plan is worth it
  (`witch_plan`: a net gain over 25 on `card_worth`, black pips payable by the {B}{B}{B}, other pips need their own
  sources); Gix's X (cards worth under 35 or paid for, needs 2); the spare-card rule's constants (35, 7) and its "bonus
  at least worth" test; the `discard_bonus` weights; Bone Shards' and Bitter Triumph's discard preference (a payoff out
  and any other card with a non-negative bonus; Triumph discards whenever a payoff is out).
- **Zombies and Vehicles:** the Zombie from Zombie Infestation (utility about 0.9 to 1.5);
  Smuggler's Copter's loot (not with a library of 5 or fewer); the crew choice.
- **Faith, Moonstone and Containment Construct:** Faith of the Devoted's payment; Faith is always ordered after Bone
  Miser; Moonstone's and Construct's accept rule; Construct is declined from the end step on; the cleanup discard keeps
  `ai::cleanup_discard`; the AI prefers a madness cast to Faith's drain when the mana covers only one.
- **Madness and Aclazotz:** a madness card the mana pays for is worth 0.9 of its value as a discard (and is spare for Gix
  whatever it is worth); the Temple of the Dead's transform has utility 2.0 in the first main phase whenever payable;
  Dark Withering's madness target needs `pval` of at least 1.5.
- **Doom Whisperer** (`impls/gix_backup.rs`): surveil only at 15 life or more (before the payment, `WHISPERER_LIFE_FLOOR`),
  only with 5 or more cards in the library (`WHISPERER_MIN_LIBRARY`: the surveil can bin both top cards), at most once a
  turn, only in the end-of-turn window before its own turn, utility 1.0. The general `topdeck::scry` (Kaito and other
  surveils) has no library-size guard yet (ticket below).
- **Fell the Profane // Fell Mire:** the AI plays it as a land only when short of lands (the shared modal-land rule
  `t6_lands::mdfc_land_opt`) and pays the 3 life by the shared land-payment rule.

## Accepted limitations

JD accepted these on 2026-12-02 (named limits L1, L6, L7, L8b, L-A, L-F, L-C1, L-C2 and L-D1 reach this list; the
guide's "What the simulator cannot do yet" states each in plain words). Drana's L4 was accepted
earlier and is in the guide too.

- **L1 (2026-12-02):** Vehicles crew only on their controller's turn, before combat, to attack. Smuggler's Copter never
  loots when it blocks and Cryptcaller Chariot never blocks.
- **L4 (accepted earlier):** Drana's first-strike counters arrive after this combat's regular damage (combat damage is one
  step). The engine status of Drana is Approximate.
- **L6 (2026-12-02):** Bitter Triumph's 3 life is paid as it resolves, so a countered Triumph costs none.
- **L7 (2026-12-02):** a commander discarded from the hand always goes to the command zone (the owner may legally leave it
  in the graveyard).
- **L8b (2026-12-02):** graveyard cards have no object identity. Necropotence's, Moonstone's and Containment Construct's
  "that card" triggers can find a card that left the graveyard and came back before the trigger resolves; only a person
  acting with the trigger on the stack can cause it. Its test is ignored with this reason (`adv_gix_a2`).
- **L-A (2026-12-02):** copies of one card can't be told apart: with 27 Swamps, an exiled-and-playable Swamp and a real one
  in hand are the same card.
- **L-F (2026-12-02):** nothing exiled "playable this turn" during cleanup can be cast in that cleanup (Containment
  Construct's card). The AI never casts in cleanup, so only a person loses the option.
- **L-C1 (2026-12-02):** Asylum Visitor under engine tickets T6 and T7: the fast path resolves the active player's upkeep
  triggers first, and the Visitor's "no cards in hand" check runs only as it resolves. It misses a draw only on an
  opponent's upkeep with an empty hand and an upkeep trigger that gives them a card (Herald's Horn in edgar t4, Padeem in
  urza t5). Its test is ignored with this reason (`adv_gix_c`).
- **L-C2 (2026-12-02):** Hypnotic Specter triggers on combat damage only (Oracle: any damage to an opponent). Size today:
  zero; nothing in any deck gives it noncombat damage.
- **L-D1 (2026-12-02, interim until PR3):** Falkenrath Noble does not drain on its own death (1 life each way per Noble
  death); the same gap exists in Cordial Vampire, Vengeful Bloodwitch, Rundvelt Hordemaster and Butcher of Malakir. Its
  test is ignored with the PR3 reason (`adv_gix_d`). The first Gix baseline waits on PR3, so no measured run has it.

Accepted by JD on 2026-12-03, practice only (no simulation reaches them):

- **P1 (practice):** a person is offered Reassembling Skeleton's return ({1}{B}) only in their own main phase with an empty
  stack; the card allows it whenever they have priority. The AI never returns it in this deck (accepted the same day).
- **P2 (practice):** when an AI controls Gix and a person's creature deals combat damage to one of that AI's opponents, the
  person is asked whether to pay 1 life and draw, with no chance to respond to the trigger first.
- **P3 (PR3 ticket, the shared modal-land rule):** Fell the Profane // Fell Mire and Witch Enchanter // Witch-Blessed Meadow
  are tapped a moment after they enter, so a card that watches lands enter sees them untapped. No card in any deck that
  meets them reads that.

Accepted too but not reaching this list (named in the PR text only): L10 (cards exiled with permission are held in the hand
list), L-B (one taken card per card id), L-C (other raw-hand choosers can use an exiled card), L-D (Gitrog misses milled
lands and counts land deaths singly), L-E (discard triggers from a mana ability's cost resolve early).

Fixed, not limits: L2 (AI opponents now choose their discards for a compiled "discards N") and L5 (Gix's draw for
opposing creatures); L3 does not occur (`adv_fell_mire_from_moonstone_exile`).

## List changes (JD's choices, not simulated)

### 2026-12-03: four pairs

JD's own choices, made on the registered list; no sim has run on either list, so there are no numbers. The deck guard fixture,
`data/decks.json`, the plan file, ownership and printings (`data/printings/gix.txt`) were updated together.

- **Tergrid, God of Fright // Tergrid's Lantern => Gonti, Lord of Luxury** (a package pair: the job changes, mana value 5 to 4).
  Job lost: the deck's only opponent-discard payoff (a 4/5 menace body that puts permanents the opponents sacrifice or discard
  onto your side, and a Lantern back face). Job gained: a cheap deathtouch blocker whose enter trigger takes the best of four
  cards from one opponent's library, castable with any mana. Delirium Skeins, Dark Deal, Liliana of the Veil, Hypnotic Specter, Rankle and Aclazotz keep their
  hand attack; what pays for the cards the opponents discard is Sangromancer's 3 life per card and Aclazotz's Bat per land.
  Game Changers 9 to 8.
- **Hymn to Tourach => Dark Deal** (a package pair: Hymn was a hand attack in the guide's "Support, other" row, Dark Deal is an
  outlet in "Engine outlets"; both are sorceries, mana value 2 to 3). Job lost: the
  turn-2 strip of two random cards from one opponent. Job gained: each player discards the whole hand, so every payoff
  (Archfiend of Ifnir, Faith of the Devoted, Feast of Sanity, Bone Miser, Cryptcaller Chariot) triggers once per card you
  discard and madness cards are cast; each player then draws one card fewer than they discarded, so your hand is refilled
  one card short (Delirium Skeins discards three and refills nothing). It belongs after the payoffs are out.
- **Bloodgift Demon => Urborg Syphon-Mage** (a package pair: mana value 5 to 3). Job lost: a 5/4 flier that draws a card every
  upkeep, one of the deck's three big fliers. Job gained: a repeatable discard outlet that needs no combat ({2}{B}, {T},
  discard a card: each other player loses 2 life and you gain the life lost, once each time it untaps).
- **Cryptbreaker => Reassembling Skeleton** (a package pair: mana value 1 to 2). Job lost: the one-mana repeatable outlet that
  also makes Zombies and draws by tapping three of them; no one-mana outlet remains, and the creature
  outlets (Bog Witch, Urborg Syphon-Mage) cost three and start on turn 4 on curve. Job gained: discard fodder that returns for
  {1}{B} (a discarded Skeleton still feeds Bone Miser) and, with Skullclamp, two cards for three mana, repeatably.
  Zombie-making cards 4 to 3 (Bone Miser, Cryptcaller Chariot, Zombie Infestation).

Counts before and after (computed from `data/decks.json` and the Scryfall cache): creatures 27 and 27; sorceries 8 and 8;
instants 10 and 10; artifacts 14 and 14; enchantments 5 and 5; planeswalkers 1 and 1; 34 lands and the Fell the Profane slot
unchanged. The 64 spells average 2.91 before and 2.89 after (curve 1 at 0, 9 at 1, 20 at 2, 12 at 3, 12 at 4, 7 at 5 and 3 at 6
before; 1 at 0, 8 at 1, 20 at 2, 14 at 3, 13 at 4, 5 at 5 and 3 at 6 after); cards costing 5 or more 10 and 8. Game Changers
9 and 8. Evasive creatures (flying, menace, fear, intimidate or shadow) 17 and 15 (Bloodgift Demon and Tergrid out). Big fliers
(Aclazotz, Doom Whisperer, Bloodgift Demon, Archfiend of Ifnir) 4 and 3. Discard outlets (the nine-card outlet row, Hymn not
counted) 9 and 10; repeatable outlets that need no combat (Gix, Cryptbreaker or Syphon-Mage, Bog Witch, Zombie Infestation,
Liliana of the Veil) 5 and 5; cards that discard, with Gix, the cycling lands and Takenuma, about 14 and 15. Engine payoffs
unchanged at 7. Black spells with a generic part for Jet Medallion 41 and 43.

Ownership (JD's tags, 2026-12-03; see `data/ownership.toml`): Gonti, Dark Deal, Urborg Syphon-Mage and Reassembling Skeleton are
all `Have`, so `have`.

### Engine facts about two incoming cards (accepted by JD 2026-12-03)

- **Dark Deal:** the AI never casts it in this deck. Its only AI play (`sheoldred::deal_options`) is written for the Sheoldred
  deck: it returns nothing unless this deck's plan lists the card under `plays` and Sheoldred, the Apocalypse is on the
  battlefield, and its card priority is `zero_prio`, so the general cast path skips it. A person can cast it. A throwaway
  test (deleted) put it in a Gix AI seat's hand: the AI's decision lines never listed it and it was not cast.
- **Reassembling Skeleton:** the AI returns it from the graveyard only through `t3::skeleton`, which needs a free sacrifice outlet
  (`common::outlets`) on its side; the Gix list has none, so the AI never returns it and never plays the Skullclamp line. A
  person is offered the return through `human::alt::gy_alts` (at sorcery timing only) (`practice_ability_probe`, `reassembling_skeleton_in_the_graveyard_is_offered_to_a_person`). A
  throwaway test (deleted) showed the AI's decision lines list "return Reassembling Skeleton" with an Ashnod's Altar out and
  never without one.

### No longer in this deck

Tergrid's card code, Aclazotz and the discard engine stay in the engine (other decks and the engine tests use them), but
these accepted limits no longer touch this deck: the Lantern policy (the AI never casts Tergrid's Lantern; a person can) and
L9 (Tergrid's steal is inline, not a trigger, so it always beats an opponent's own Necropotence even where APNAP would let
Necropotence resolve first). Cryptbreaker's draw rule (3 untapped Zombies, life over 10, library over 5) is also out of this
deck's provisional AI rules.

## Engine tickets that touch this deck

- **PR3 (engine correctness, before any baseline):**
  - the dies look-back: delete the `fire_inner` guard so a dying permanent's non-self triggers fire (Falkenrath Noble's own
    death); `adv_falkenrath_its_own_death_drains_for_the_ai` is ignored on it;
  - surveil fires `CardsToGy` on the AI's and a person's path (`adv_doom_whisperer_surveil_to_graveyard_fires_cards_to_gy`
    is ignored on it);
  - one `LandFace` rule for every non-land card entering as a land, `mdfc_land_go` on the shared pay-3-life helper
    (Spelunking, Blood Moon, Thalia and Archon, `life_locked`), and `tapped` passed into the land play instead of tapping
    the land afterwards.
- **PR4 (T6 and T7):** Batch C's recommendation (Asylum Visitor, L-C1); Opus design consult first.
- **T-wipe:** creatures in a wipe die one at a time, so a "whenever a creature dies" creature that dies early is no longer a
  source for the later ones (CR 603.10a).
- **AI scry and surveil with a tiny library:** `topdeck::scry` has no library-size guard.
- **Practice-UX list:** compiled sacrifice-cost abilities with a target (Death Cultist, Grima Wormtongue) should ask the
  target at activation, with a cancel, as Blightspeaker does; Rankle's modes are asked at resolution, not as the trigger
  goes on the stack.
