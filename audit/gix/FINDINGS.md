# Gix, Yawgmoth's Bastard discard engine: findings (living file)

What the simulator has taught us about this deck: strengths, weaknesses, and what was tested and why. No paired run or
sim has been made for this list yet, so there are no numbers here; the sections below record what is unmeasured and what
JD has accepted. The guide is `decklists/JD/gix_discard.md`; the plan file is `data/plans/gix.toml`.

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
- **Tergrid, God of Fright:** the plan rows are the 2026-12-02 values, restored with the card (an engine for the tutors, a late
  payoff at priority 55 with the other late payoffs, and a tutor wish at 80 with Bone Miser); the AI casts the creature face
  only and always takes the steal (a person is asked). When a person's Tergrid's Lantern targets an AI, the AI loses the 3
  life above 12 life, else discards a card worth under 30, else sacrifices a nonland permanent worth under 2, else discards,
  else sacrifices, else loses the life (`opp_discard::lantern_effect`).
- **Fell the Profane // Fell Mire:** the AI plays it as a land only when short of lands (the shared modal-land rule
  `t6_lands::mdfc_land_opt`) and pays the 3 life by the shared land-payment rule.

## Accepted limitations

JD accepted these on 2026-12-02 (named limits L1, L6, L7, L8b, L9, L-A, L-F, L-C1, L-C2, L-D1 and the Lantern policy reach this list; JD re-accepted L9 and the Lantern policy on 2026-12-03 when Tergrid came back; the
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
- **L9 (2026-12-02, re-accepted 2026-12-03 when Tergrid came back):** Tergrid's steal is inline, not a trigger, so it always beats an
  opponent's own Necropotence even where APNAP would let Necropotence resolve first.
- **Lantern policy (2026-12-02, re-accepted 2026-12-03):** the AI casts Tergrid's creature face and never Tergrid's Lantern; a
  person can cast and use the Lantern.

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

### 2026-12-03 (later): Sangromancer => Tergrid

JD's own choice, made on the registered list; no sim has run on either list, so there are no numbers. The deck guard fixture,
`data/decks.json`, the plan file, ownership and printings (`data/printings/gix.txt`) were updated together.

- **Sangromancer => Tergrid, God of Fright // Tergrid's Lantern** (a package pair: the job changes, mana value 4 to 5). Job lost:
  a 3/3 flier that connects for Gix's draw, and the 3 life per opponent discard or opposing creature death that pays for the
  deck's life costs. Job gained: the opponent-discard payoff. Whenever an opponent sacrifices a nontoken permanent or discards a
  permanent card, Tergrid puts that card from a graveyard onto the battlefield under your control (the steal is a "you may" and a
  person is asked); Liliana of the Veil, Delirium Skeins, Dark Deal, Hypnotic Specter, Rankle, Aclazotz and Sword of Feast and
  Famine feed it. It is a 4/5 menace creature, and its back face, Tergrid's Lantern ({3}{B}), is for a person to cast.

Counts before and after: creatures 27 and 27; other types unchanged. The 64 spells average 2.89 before and 2.91 after (curve 4:
13 to 12, 5: 5 to 6); cards costing 5 or more 8 and 9. Game Changers 8 and 9 (Tergrid is one; Bracket 4 has no limit). Evasive
creatures (flying, menace, fear, intimidate or shadow) 15 and 15 (a flier out, a menace creature in). Discard outlets and engine
payoffs unchanged. Black spells with a generic part for Jet Medallion 43 and 43. Engine status of the incoming card: Full.

Ownership (JD's tags, 2026-12-03): Tergrid is `Have`, so `have` (khm 307). His new list also re-tags two cards, Bitterbloom Bearer
(to_print to Have) and Liliana of the Veil (to_print dmu 373 to Have pdmu 97p); neither is in another deck.

### Back in this deck (2026-12-03)

Tergrid is in the list again, so two accepted limits touch this deck again (JD re-accepted both with the swap on 2026-12-03): the
Lantern policy and L9 (both in the list of accepted limitations above). Cryptbreaker's draw rule (3 untapped Zombies, life
over 10, library over 5) stays out of this deck's provisional AI rules.

### 2026-12-04: Arcane Signet => Priest of Yawgmoth

JD's own choice, made on the registered list; no sim has run, so there are no numbers. The deck guard fixture, `data/decks.json`,
ownership, printings (`data/printings/gix.txt`) and the plan file (Arcane Signet leaves its first-priority mana row) were updated together. Slot for slot in role family: a two-mana mana source
(mana value 2 for 2), land count and spell count unchanged.

- **Arcane Signet => Priest of Yawgmoth** ({1}{B}, 1/2 creature; {T}, sacrifice an artifact: add {B} for each point of the
  sacrificed artifact's mana value). Job lost: a steady {B} from turn 2 that needs nothing else. Job gained: a burst of black mana
  toward Gix's {4}{B}{B}{B} from the deck's expensive artifacts (Cryptcaller Chariot and The One Ring, mana value 4; Noxious Gearhulk,
  6; the two Swords, 3), and an answer to artifact removal (sacrifice the target in response). Sacrificing Sol Ring, Mana Vault or
  another one-mana artifact nets one {B} and gives up the mana it makes every turn, so the Priest is not ramp by itself.
- **Counts after (before), commander not counted:** creatures 28 (27); artifacts 13 (14); black sources before Cabal Coffers 35
  (36); black spells with a generic part for Jet Medallion 44 (43: Priest of Yawgmoth is one, Arcane Signet was not); lands, spells and Game Changers (9) unchanged.
- **Checks (`scripts/cardgen find --name ... --full`):** Priest of Yawgmoth is Commander-legal, black (inside the deck's `B`), not a
  Game Changer; Arcane Signet was in the `gix` entry of `data/decks.json`.
- **Ownership:** Priest of Yawgmoth is `have` (JD owns it; `atq` 19, PROVISIONAL: the Scryfall printing, to be changed if his copy differs).
  Arcane Signet was a `proxy` and leaves the list.
- **Paired test: not run.** JD chose to skip the engine work. The Priest has no engine record: the export gives it a regex "mana
  creature" tag only, so a sim would treat it as a dork without its sacrifice cost and would overstate it. Any delta for this pair is
  not evidence about the card until a hand-verified record exists.

### 2026-12-04 (later): Mirkwood Bats => Beast of Burden

JD's own choice, made on the list after the Priest swap; no sim has run, so there are no numbers. The deck guard fixture,
`data/decks.json`, ownership and printings (`data/printings/gix.txt`) were updated together.

- **Mirkwood Bats => Beast of Burden** (a package pair: a flier for a big ground body, mana value 4 to 6). Job lost: a 2/3 flier that
  connects for Gix's draw, and the drain of 1 for each token you create or sacrifice (Bitterblossom's Faeries, Zombie
  Infestation's and Bone Miser's Zombies, Bloodline Keeper's Vampires, Cryptcaller Chariot's Zombies, among others). Job gained: a colourless
  artifact creature whose power and toughness each equal the number of creatures on the battlefield; a blocker and a threat on a
  crowded board; and a mana value 6 artifact for Priest of Yawgmoth to sacrifice for six {B}, which with one land pays Gix's
  {4}{B}{B}{B} ability. It has no evasion, so it does not connect for Gix's draw through blockers, and it shrinks whenever the
  table's creatures die (Massacre Wurm, Archfiend of Ifnir, spot removal, a wipe).
- **Why Bats was the cut:** the pair is not slot for slot (two more mana value), so it is a package change; Bats was a `proxy` here
  (Gray Merchant of Asphodel, JD's two copies, would have been an owned card cut). Bats stays in the Thraximundar deck.
- **Counts after (before), commander not counted:** creatures 28 (28); non-creature artifacts 13 (13); artifacts counting artifact
  creatures (Beast of Burden, Containment Construct, Noxious Gearhulk) 16 (15); cards costing 5 or more 10 (9); mana value 6 cards 4
  (3); average mana value 2.94 (2.91) over the 64 spells; black spells with a generic part for Jet Medallion 43 (44: Bats was one,
  Beast is colourless); evasive creatures one fewer; Game Changers 9 (9).
- **Checks (`scripts/cardgen find --name ... --full`):** Beast of Burden is Commander-legal, colourless (inside the deck's `B`), not a
  Game Changer; Mirkwood Bats was in the `gix` entry of `data/decks.json`.
- **Ownership:** Beast of Burden is `have` (JD owns it; `9ed` 288, PROVISIONAL: the Scryfall printing, to be changed if his copy differs).
- **Spellbook file:** `data/spellbook/gix.json` was not refetched for either 2026-12-04 swap: one `almost_included` variant still assumes Mirkwood Bats, and it has no entries for Priest of Yawgmoth or Beast of Burden.
- **Engine status (separate from the verdict):** Partial: the export runs its power and toughness as 3 instead of the creature count.
  JD chose to skip the engine work; a sim of this list would play Beast as a 3/3 and measure nothing about the card. The plan file
  has no row for it.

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
