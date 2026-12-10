# Gix, Yawgmoth Praetor (key `gix`): findings (living file)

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

## Targets chosen as triggers go on the stack (T-tgt, step 2a-5a)

Gix's own hook has no target or mode choice, so it is not converted and is not in `impls/push_choice.rs`. What changes for this deck's opponents and for the
discard engine's own payoffs: Feast of Sanity's "1 damage to any target" now names its target when the trigger goes on the
stack and checks it again as it resolves (CR 601.2c, 608.2b); with the target gone, neither the damage nor the life gain
happens. Feast's pick is the one it made before, taken earlier, and a pick that would have been an illegal target (an opponent
under Leyline of Sanctity or Shalai) goes to a legal opposing target, or, when none can be named, the trigger is skipped until
the flip PR. The `Game::ttgt_full` flag stays off until the flip PR, but sims on
the no-response path are not unchanged: the engine-wide changes listed in `documents/engine-limits.md` (T-tgt) apply to
them (state-based actions between the enters triggers of one source, token triggers queued one per token, corrected
source-presence guards, damage marked on a survivor, the controller's own shroud, the trigger controller's targetability).
The stack path (a person seated) now chooses at the push for the converted hooks too.

## Accepted limitations

JD accepted these on 2026-12-02 (named limits L1, L6, L7, L8b, L9, L-A, L-F, L-C1, L-C2 and the Lantern policy reach this list; JD re-accepted L9 and the Lantern policy on 2026-12-03 when Tergrid came back; the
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
- **L-C1 (2026-12-02):** Asylum Visitor draws correctly against Herald's Horn and Padeem (the non-active player's
  triggers resolve before the active player's, as on the stack path). What remains is an inline delayed draw: Mishra's
  Bauble (urza t5) fills the hand as the upkeep begins, before the batch the Visitor's trigger is in, so the Visitor does not
  trigger. Ticket T7c.
- **L-C2 (2026-12-02):** Hypnotic Specter triggers on combat damage only (Oracle: any damage to an opponent). Size today:
  zero; nothing in any deck gives it noncombat damage.
- **L9 (2026-12-02, re-accepted 2026-12-03 when Tergrid came back):** Tergrid's steal is inline, not a trigger, so it always beats an
  opponent's own Necropotence even where APNAP would let Necropotence resolve first.
- **Lantern policy (2026-12-02, re-accepted 2026-12-03):** the AI casts Tergrid's creature face and never Tergrid's Lantern; a
  person can cast and use the Lantern.

Accepted by JD on 2026-12-03, practice only (no simulation reaches them):

- **P1 (practice):** a person is offered Reassembling Skeleton's return ({1}{B}) only in their own main phase with an empty
  stack; the card allows it whenever they have priority. The AI never returns it in this deck (accepted the same day).
- **P2 (practice):** when an AI controls Gix and a person's creature deals combat damage to one of that AI's opponents, the
  person is asked whether to pay 1 life and draw, with no chance to respond to the trigger first.

Accepted too but not reaching this list (named in the PR text only): L10 (cards exiled with permission are held in the hand
list), L-B (one taken card per card id), L-C (other raw-hand choosers can use an exiled card), L-D (Gitrog misses milled
lands and counts land deaths singly), L-E (discard triggers from a mana ability's cost resolve early).

Fixed, not limits: L2 (AI opponents now choose their discards for a compiled "discards N"), L5 (Gix's draw for
opposing creatures), L-D1 (a dying permanent's own "this creature or another dies" trigger now fires: Falkenrath Noble
drains on its own death, and so do Cordial Vampire, Vengeful Bloodwitch, Rundvelt Hordemaster and Butcher of Malakir) and
P3 (Fell Mire and Witch-Blessed Meadow entered tapped a moment late: the land play now takes the tapped state, so the
land is tapped as it enters, for all modal lands); L3 does not occur (`adv_fell_mire_from_moonstone_exile`).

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
- **Spellbook file:** `data/spellbook/gix.json` was refetched after both 2026-12-04 swaps (0 included combos, 11 almost included; no combo uses Mirkwood Bats, Arcane Signet, Priest of Yawgmoth or Beast of Burden).
- **Engine status (separate from the verdict):** Partial: the export runs its power and toughness as 3 instead of the creature count.
  JD chose to skip the engine work; a sim of this list would play Beast as a 3/3 and measure nothing about the card. The plan file
  has no row for it.

### 2026-12-05: Go for the Throat => Varragoth, Bloodsky Sire (JD's choice, not simulated)

JD chose the pair himself on 2026-12-05. Not simulated: no command, seed, game count or noise band, and no paired test. Commander (Gix, Yawgmoth Praetor) and every other card stay.

Opus was consulted on 2026-12-05. It recommended Varragoth for the Gix deck (with Isshin for the Scion deck and Nicol Bolas for the Karn, Gilded Guardian deck); the cut of Go for the Throat is JD's.

- **Go for the Throat => Varragoth, Bloodsky Sire** (package change, not slot for slot: a removal spell becomes a creature that tutors; mana value 2 to 3). Job lost: a {1}{B} instant that destroys one target nonartifact creature, cast on the opponent's turn or in response, one of four two-mana answers (Infernal Grasp, Bitter Triumph and Terror are the instants that remain; Feed the Swarm is a sorcery). It could not hit an artifact creature (the guide's Walking Ballista and Spellskite note), and the deck keeps ten other removal cards. Job gained: a {2}{B} 2/3 legendary Demon Rogue with deathtouch (a blocker that trades up) and Boast, {1}{B}: target player searches their library for a card, then shuffles and puts that card on top (only if it attacked this turn, once each turn); aimed at yourself it is a repeatable second Vampiric Tutor without the life loss, so the cost is an attack each turn; Lightning Greaves gives it haste to boast the turn it lands. When it connects, Gix's trigger lets its controller pay 1 life and draw a card, like any other creature. The deck's to-top tutors are Vampiric Tutor and Imperial Seal; Demonic Tutor goes to hand.

**Verdict (JD's choice; no evidence either way).** The deck swaps one of its four two-mana answers (three instants remain: Infernal Grasp, Bitter Triumph, Terror) for a repeatable tutor body: removal 11 to 10 (the guide's own row: Infernal Grasp, Bitter Triumph, Feed the Swarm, Hero's Downfall, Baleful Mastery, Dismember, Ravenous Chupacabra, Terror, Noxious Gearhulk, Massacre Wurm) and tutors 3 to 4 (Demonic Tutor, Vampiric Tutor, Imperial Seal, and Varragoth's boast). A 2/3 deathtouch body is also one more creature that makes Gix's draw trigger fire, and its boast is a tutor that Opposition Agent steals (the guide's rule: boast only when the Agent is dead or cannot be flashed in). What the tutor does for the deck's engine lines and what the missing instant answer costs against the table archetypes in the guide's matchup notes is untested.

**Checks (`scripts/cardgen find --name NAME --full`, catalog data 2026-11-22):** Varragoth, Bloodsky Sire is Commander-legal (`legalities.commander` legal), colour identity B (inside the deck's B), not a Game Changer. Go for the Throat was in the `gix` entry of `data/decks.json` on origin/main `4e695a91` and on this branch (checked by script). The new list is 100 cards, singleton except 27 Swamps, with no other card changed.

**Counts after (before), commander not counted, computed from `data/decks.json` and `data/scryfall_cache.json` (front face for double-faced cards; a creature counts as a creature even when it is also an artifact; X counts as 0; "before" is the list after the two 2026-12-04 swaps above, Arcane Signet => Priest of Yawgmoth and Mirkwood Bats => Beast of Burden):** spells 65 (65); lands 34 (34); creatures 29 (28), of which artifact creatures 3 (3); non-creature artifacts 13 (13); instants 9 (10); sorceries 8 (8); enchantments 5 (5); planeswalkers 1 (1). Curve by mana value: 0: 1 (1), 1: 8 (8), 2: 19 (20), 3: 15 (14), 4: 12 (12), 5: 6 (6), 6 or more: 4 (4); total 193 (192), average 2.97 (2.95) (the guide counts 64 spells, with Fell the Profane // Fell Mire as a land slot: 189 over 64, average 2.95; before 188, 2.94). Cards of mana value 5 or more 10 (10). Pips B75 (75). Every land makes black mana (27 Swamps, the cycling lands, Castle Locthwain, Takenuma, Urborg and Cabal Coffers with {2}); 34 black sources of 34 lands, unchanged. Game Changers 9 (9): Demonic Tutor, Imperial Seal, Mana Vault, Mox Diamond, Necropotence, Orcish Bowmasters, Tergrid, God of Fright // Tergrid's Lantern, The One Ring, Vampiric Tutor. Black spells whose cost has a generic part, for Jet Medallion, 44 (44) over the 65 spells, Fell the Profane // Fell Mire included (the 2026-12-04 entries count 43 over the guide's 64 spells, without it; both cards are black with a generic part). Removal 10 (11); tutors 4 (3). Creatures with deathtouch in their Oracle text 3 (2): Gonti, Lord of Luxury, Vampire Nighthawk, Varragoth.

**Ownership (`data/ownership.toml`, `[deck.gix]`, JD 2026-12-05):** JD owns Varragoth, Bloodsky Sire: `have`. Go for the Throat (`proxy`) leaves the record. Printings (`data/printings/gix.txt`): the Go for the Throat line leaves; Varragoth has no printing line (JD has not given one).

**Plan file:** `data/plans/gix.toml` is unchanged: no row names Go for the Throat or Varragoth.

**Engine facts (after the verdict; none of it counts for or against a card):**
- Below Full: Varragoth had no record in `data/cards.json` (`find` printed NO RECORD); `cardgen export` now adds a compiled record that models the body only (2/3 deathtouch), so `find` prints Partial ("body only, abilities not modeled": Boast is not built). This goes to JD in the below-Full list.
- Leaving the list: Go for the Throat is Full.
- What a build involves: Boast ({1}{B}, only after attacking, once each turn, target player searches and puts the card on top) and the AI rule that aims it. Until it is built a paired sim would play a vanilla 2/3 deathtouch creature and would say nothing about the tutor. Limits accepted: none recorded for this change.

KB: `scripts/cardgen find --name NAME --full` for Varragoth, Bloodsky Sire, Go for the Throat, Gix, Yawgmoth Praetor, Orcish Bowmasters and Lightning Greaves (data 2026-11-22; role tags rules-only, unreviewed, not used for any claim); `scripts/cardgen deck gix LIST --dry-run` and `deck` plus `export --out` on a scratch copy, and `cardgen ownership --check`.

### 2026-12-05 (later): Jet Medallion => Liliana, the Last Hope; Sword of Light and Shadow => Priest of Gix (JD's choice, not simulated)

JD chose both pairs himself on 2026-12-05, after the Go for the Throat => Varragoth entry above. Not simulated: no command, seed, game count or noise band, and no paired test. Commander (Gix, Yawgmoth Praetor) and every other card stay. Both cuts are proxies here.

Opus was consulted on 2026-12-05 (`/tmp/handoff/opus-final-pairs.md`) and rated both pairs good. For Liliana the earlier consult stands unchanged. For Priest of Gix the earlier consult had said the card fits Gix better than the Karn, Gilded Guardian deck and named Sword of Light and Shadow as the Gix cut if Priest came here; that is now the pair. The entry records Opus's read and JD's decision; JD's choice stands.

**What changed (Out => In)**
- **Jet Medallion => Liliana, the Last Hope** (package change, not slot for slot: a mana artifact becomes a planeswalker; mana value 2 to 3, but a different role family, so not slot for slot; the support-mana row would fall from 5 to 4, and Priest of Gix, in the same change, keeps it at 5). Lost: a {2} artifact that makes black spells cost {1} less; it does not discount Gix's ability, which is not a spell. Gained: a {1}{B}{B} planeswalker (loyalty 3): +1 gives up to one target creature -2/-1 until your next turn (it kills a creature with toughness 1 and shrinks a first-striker); -2 mills two cards and then lets you return a creature card from your graveyard to your hand (the discard engine and the mill fill the graveyard; it is a repeatable creature regrowth); -7 is an emblem that makes 2/2 Zombies each end step. Black pips +2.
- **Sword of Light and Shadow => Priest of Gix** (package change: an Equipment becomes a burst-mana creature; mana value 3 to 3). Lost: protection from white and from black, which is the Edgar Markov matchup card (their Vampires cannot block the carrier and white or black removal cannot target it); +2/+2 on an evasive creature and 3 life per hit; and a creature regrowth on a combat hit (Liliana's -2, in the same change, keeps that job at one card). Gained: a {2}{B} 2/1 that adds {B}{B}{B} when it enters. A turn-three Priest pays for Gix, Necropotence, Liliana, the Last Hope, Faith of the Devoted, Bog Witch or Urborg Syphon-Mage the same turn. On the turn of Gix's ability it is a free body: with seven lands, three pay for Priest and the other four plus {B}{B}{B} pay {4}{B}{B}{B}. It is a creature card, so a discarded Priest makes a Bone Miser Zombie, Liliana's -2 returns it, and Skullclamp on it (2/1 becomes 3/0) draws two. It adds one black pip for Gray Merchant of Asphodel (Sword added none); with Liliana, the two incoming cards raise the deck's black devotion by 3.

**Verdict (JD's choice; no evidence either way; Opus: both good).** The deck swaps a cost reducer and an Equipment for a walker that regrows creatures and a creature that pays for the turn. The mana support stays at five cards (Priest of Gix takes Jet Medallion's place), the Equipment count falls from 6 to 5, and the creature regrowth stays at one card. The cost is the Edgar matchup: the Sword's protection from white and black was the named card there, and Liliana's +1 (a 1/1 Vampire token dies to -2/-1) is the partial replacement. Priest should be cast when its {B}{B}{B} pays for a second spell or for Gix's ability in the same main phase, and a spare Priest is discard fodder for Bone Miser and a regrowth target for Liliana. What the mana does for the engine's turn and what Liliana's regrowth does for the discard plan is untested.

**Checks (`scripts/cardgen find --name NAME --full`, catalog data 2026-11-22):** Liliana, the Last Hope and Priest of Gix are Commander-legal (`legalities.commander` legal), colour identity B (inside the deck's B), and neither is a Game Changer. Jet Medallion and Sword of Light and Shadow were in the `gix` entry of `data/decks.json` on origin/main `4e695a91`, on this branch's committed list and in the working tree as it stood before this change (checked by script). The new list is 100 cards, singleton except 27 Swamps, and no card is outside black.

**Counts after (before), commander not counted, computed from `data/decks.json` and `data/scryfall_cache.json` (front face for double-faced cards; a creature counts as a creature even when it is also an artifact; X counts as 0; "before" is the list after the Varragoth pair above; script `/tmp/handoff/lists2-data-count2.py`):** spells 65 (65); lands 34 (34); creatures 30 (29), of which artifact creatures 3 (3); non-creature artifacts 11 (13); instants 9 (9); sorceries 8 (8); enchantments 5 (5); planeswalkers 2 (1). Curve by mana value: 0: 1 (1), 1: 8 (8), 2: 18 (19), 3: 16 (15), 4: 12 (12), 5: 6 (6), 6 or more: 4 (4); total 194 (193), average 2.98 (2.97) (the guide counts 64 spells and 35 land slots, with Fell the Profane // Fell Mire as a land slot: 190 over 64, average 2.97; before 189, 2.95). Cards of mana value 5 or more 10 (10). Pips B78 (75): Liliana {B}{B} and Priest {B}. Every land makes black mana (34 of 34), unchanged. Game Changers 9 (9), the same nine as the entry above (neither incoming card is one); Bracket 4. Removal 10 (10, the guide's row: Infernal Grasp, Bitter Triumph, Feed the Swarm, Hero's Downfall, Baleful Mastery, Dismember, Ravenous Chupacabra, Terror, Noxious Gearhulk, Massacre Wurm); tutors 4 (4: Demonic Tutor, Vampiric Tutor, Imperial Seal, Varragoth); support mana 5 (5: Sol Ring, Priest of Yawgmoth, Mana Vault, Mox Diamond and Priest of Gix, in place of Jet Medallion). Equipment 5 (6): Sword of Feast and Famine, Skullclamp, Mask of Memory, Zephyr Boots, Lightning Greaves. Creature regrowth to hand 1 (1): Liliana's -2 in place of the Sword's hit trigger. Black spells whose cost has a generic part 46 (44) over the 65 spells, Fell included as in the entry above: Liliana and Priest of Gix each have one (Jet Medallion is no longer in the deck to discount them). Creatures with deathtouch in their Oracle text 3 (3).

**Ownership (`data/ownership.toml`, `[deck.gix]`, JD 2026-12-05):** Priest of Gix is JD's own copy, `have`, moving here from the Thraximundar (Emet-Selch) deck (printing `plst` DDE-7, copied from that deck's printings file). Liliana, the Last Hope is `proxy` here, PROVISIONAL: it was a proxy in the Thraximundar deck, which dropped it in the Emet-Selch change, and JD has not said whether he owns it ("i can proxy any card"); its printing line (`2x2` 81) moved here from the Thraximundar printings file. Jet Medallion and Sword of Light and Shadow (both `proxy` here) leave the record and their printing lines go; no spares file. The Emet-Selch change removed Priest of Gix (and An Offer You Can't Refuse, which went to the Karn deck) from the Thraximundar records, so each sits in one deck.

**Side effects.** The Edgar matchup loses its named card (see the verdict). The guide's mana row and its "43 of the 64 spells have a generic part to discount" sentence belong to Jet Medallion and go with it. Priest of Gix is a Phyrexian Human Cleric Minion, so it is also a body for Gix's draw trigger and for Skullclamp.

**Plan file:** `data/plans/gix.toml`: Jet Medallion is removed from the header comment and from the "Mana first" row (the row is now Sol Ring, Mana Vault, Mox Diamond; Arcane Signet had already left it in the 2026-12-04 swap above). No row named Sword of Light and Shadow. No row is added for Liliana, the Last Hope or Priest of Gix: plan rows are provisional and not measured. The tests that name Jet Medallion put it on the battlefield (`perm`) and do not use the plan row, so removing it breaks none of them.

**Engine facts (after the verdict; none of it counts for or against a card):**
- Priest of Gix is Full (adds {B}{B}{B} right away; a flicker or Nim Deathmantle gets it again).
- Liliana, the Last Hope is Partial: her -2 (mill two, then return a creature card) is compiled; her +1 (-2/-1 until your next turn) and her -7 emblem are not modelled (`find --full` lists them as the unmodelled text). It goes to JD in the below-Full list, with Varragoth, Bloodsky Sire (Partial, body only; entry above). A paired sim can measure the regrowth but not the +1, the guide's answer to X/1 creatures (Edgar's Vampire tokens, Krenko's Goblins, Kinnan's mana creatures). Under the judging rule, a delta would not be evidence about her either way while she is below Full-auto.
- Leaving the list: Jet Medallion and Sword of Light and Shadow are Full. Limits accepted: none recorded for this change.

KB: `scripts/cardgen find --name NAME --full` for Liliana, the Last Hope, Priest of Gix, Jet Medallion, Sword of Light and Shadow, Gix, Yawgmoth Praetor, Necropotence, Bone Miser, Skullclamp, Gray Merchant of Asphodel, Faith of the Devoted, Bog Witch, Urborg Syphon-Mage, Varragoth, Bloodsky Sire, Sword of Feast and Famine, Mask of Memory, Zephyr Boots, Lightning Greaves, Edgar Markov and the removal, tutor and mana cards of the guide's rows (Infernal Grasp, Bitter Triumph, Feed the Swarm, Hero's Downfall, Baleful Mastery, Dismember, Ravenous Chupacabra, Terror, Noxious Gearhulk, Massacre Wurm, Demonic Tutor, Vampiric Tutor, Imperial Seal, Sol Ring, Arcane Signet, Mana Vault, Mox Diamond) (data 2026-11-22; role tags rules-only, unreviewed, not used for any claim); `cardgen ownership --check`, `cardgen validate`.

### 2026-12-05 (latest): Night's Whisper => Dark Confidant (JD's choice, not simulated)

JD chose the swap on 2026-12-05 after a review (Opus, 2026-12-05) and said engine work can wait ("I only want list and document changes for now").
No command, seed, game count or noise band: nothing was simulated, so there are no numbers. The guide, `data/decks.json`, ownership, printings, the
guard fixture and the changelog were updated together; the plan file `data/plans/gix.toml` names neither card, so it is unchanged.

- **Night's Whisper => Dark Confidant. Slot for slot:** card flow for card flow, mana value 2 each, no land change, and no count the plan relies on moves
  (the guide's "Support, tutors and card flow (7)" row stays at 7).
  - Job lost: a one-shot draw two for 2 life, owned (his second copy stays in the Sheoldred deck).
  - Job gained: {1}{B} 2/1 Human Wizard: at each upkeep reveal the top card, put it into your hand and lose life equal to its mana value. A repeatable card
    that is also a body for Skullclamp, Zephyr Boots and Mask of Memory. Skullclamp kills it (an X/1) and draws two cards.
  - Why this was an upgrade of an owned card: a repeatable card and a body against two cards once. Sign in Blood stays over Night's Whisper because it can aim at an opponent.
- **Cost, in life:** about 2 a turn on average (the library's mana values total 194 over 99 cards, lands at 0); the highest reveals are 6 (Massacre Wurm,
  Noxious Gearhulk, Dark Withering, Beast of Burden). The loss is mandatory, which feeds Edgar's Exquisite Blood and Bloodthirsty Conqueror
  loops and triggers Ob Nixilis, Captive Kingpin on a mana value 1 reveal. Skullclamp it when one half of a loop is out.
- **Not a draw:** Sheoldred, Consecrated Sphinx and Narset do not see it, and Gix's trigger and the discard payoffs are unaffected. Under Necropotence it
  puts a card tutored to the top (Vampiric Tutor, Imperial Seal, Varragoth's boast) into your hand at upkeep, in time to cast it that turn, for life equal to its mana value (Necropotence's card waits for the end step and costs 1 life).
- **Checks (`scripts/cardgen find --name NAME --full`, catalog data 2026-11-22):** Dark Confidant is `legal` in Commander, colour identity B (inside the deck's B),
  not a Game Changer; Night's Whisper was in the `gix` entry of `data/decks.json` on origin/main (37e1ca63).
- **Counts after (before), commander not counted, from `data/decks.json` and `data/scryfall_cache.json`:** creatures 31 (30), sorceries 7 (8), Humans 6 (5);
  nonland cards 65 (65), lands 34 (34); the curve (0: 1, 1: 8, 2: 18, 3: 16, 4: 12, 5: 6, 6 or more: 4), total mana value 194 and average 2.98 are unchanged; Game Changers 9 (9).
- **Ownership:** Dark Confidant is `proxy`, PROVISIONAL (JD has not said whether he owns it); Night's Whisper's `have` record leaves the Gix section, and the
  Sheoldred record's `copies` falls from 2 to 1. The printing line for Dark Confidant waits for JD.
- **Second choice (not made):** Tymna/Thrasios, Hangarback Walker => Dark Confidant, ranked second; its Near-Death Experience, Triskaidekaphile and Doomsday interactions are manageable (order the triggers).
- **Engine facts (after the verdict; not part of it):** Dark Confidant is Full. A paired run could measure it; none has been made.

- **KB:** `scripts/cardgen find --name NAME --full` for Dark Confidant, Night's Whisper, Sign in Blood, Skullclamp, Necropotence, Narset, Parter of Veils, Consecrated Sphinx, Ob Nixilis, Captive Kingpin and the reveals named above (catalog data 2026-11-22, roles rules-only; no role tag used); `cardgen validate`, `ownership --check`, `audit --mine` and `export --offline` in the worktree.

### 2026-12-08: Infernal Grasp => Fatal Push (JD's choice on Opus's recommendation; list change only, not simulated)

JD's choice, so that a proxy gives way to a card he owns. No command, seed, game count or noise band: nothing was simulated, so there are no numbers. Opus was consulted on 2026-12-08 (`/tmp/handoff/opus-scion-push.md`): of JD's six decks with black in their identity it named this pair the best home for the second Fatal Push; the first copy plays in the Emet-Selch deck, which is singleton.

- **Pair:** Out: Infernal Grasp (`proxy`, {1}{B} instant, mana value 2). In: Fatal Push (JD's second copy, `have`, {B} instant, mana value 1). Slot for slot by the project rule: instant creature removal for instant creature removal, mana value 2 to 1, no land, and none of the counts the plan uses moves (removal 5 (5), instants 4 (4), Game Changers unchanged).
- **Why Gix:** revolt is nearly free here. The free sacrifice outlets (Viscera Seer, Carrion Feeder, Ashnod's Altar, Phyrexian Altar, Phyrexian Tower, Yawgmoth, Priest of Forgotten Gods) and steady fodder (Bitterblossom, Jadar, Pawn of Ulamog's Spawn, Reassembling Skeleton, Grave Titan, Bloodline Keeper) make "a permanent left the battlefield under your control this turn" true on demand, and Eldrazi Monument's upkeep sacrifice and Tombstone Stairwell's end-step token deaths also turn it on. With an outlet out, sacrifice a token in response, then cast Push: {B} kills a creature of mana value 4 or less.
- **Job gained:** one mana less, and no 2 life (the guide lists Infernal Grasp among the deck's life costs, next to Necropotence, Dark Confidant, Bitterblossom and Yawgmoth).
- **Job lost:** unconditional reach. Fatal Push kills mana value 2 or less, or 4 or less with revolt. In the t4-t5 pools about 42% of creatures are mana value 2 or less and 80% are 4 or less. Of the ten t4-t5 commanders, revolt reaches seven (Kinnan 2; Yuriko 3; Krenko, Prosper, Urza, Yawgmoth and Zur 4) and misses Chulane (5), Edgar Markov (6) and Miirym (6); with no outlet on the battlefield it reaches mana value 2 or less only (Kinnan). Cover for the big ones stays: Bitter Triumph and Fell the Profane (instants), Feed the Swarm, Ravenous Chupacabra, Bone Shards, Liliana's and Fleshbag Marauder's edicts, Priest of Forgotten Gods and Grave Pact. The guide's matchup lines for those three commanders no longer name Push.
- **Why not the other pairs:** Gix's other removal proxy, Fell the Profane // Fell Mire, is a modal land (it would move the land count), and Orcish Bowmasters and Rankle are other jobs. Opus's reasons against putting this Push elsewhere: Scion's Swords to Plowshares exiles any creature (Push is a clear downgrade at t5), Tymna/Thrasios's Assassin's Trophy hits any permanent (the 2026-12-05 pick for stax pieces), and Sheoldred and Karn, Gilded Guardian have no removal proxy.
- **Counts after (before), commander counted (it is one of the 100 cards in `data/decks.json`), from that file and `data/scryfall_cache.json` (front face, X as 0):** nonland cards 66 (66); curve 0/1/2/3/4/5/6/7+ = 1/9/16/18/13/6/3/0 (1/8/17/18/13/6/3/0); average mana value 2.95 (2.97); instants 4 (4); removal 5 (5); lands 34 (34).
- **Checks (`scripts/cardgen find --name NAME --full`, catalog data 2026-11-22):** Fatal Push is `legal` in Commander, colour identity B (inside the deck's B), not a Game Changer; it was not in the `gix` list. Infernal Grasp was in the `gix` entry of `data/decks.json` on origin/main `8dc96573` and is `proxy` in `[deck.gix]`; it stays in the Sheoldred deck (`have`).
- **Ownership and printings:** Fatal Push joins `[deck.gix]` `have` as JD's second copy (the first stays `have` in the Emet-Selch deck); Infernal Grasp leaves this deck's `proxy`. The Infernal Grasp printing line leaves `data/printings/gix.txt`; the second Push has no printing line yet (JD has not given one; the Emet-Selch copy is fca 9).
- **Plan file:** `data/plans/gix.toml` is unchanged: no row names Infernal Grasp or Fatal Push.
- **Documents:** the guide (`decklists/JD/gix_discard.md`) names Fatal Push in the removal list, the life-cost list, the instant-speed section (with its revolt rule and mana-value limit), the sacrifice-outlet line, the Dauthi Voidwalker note, the matchup lines (mana values stated for Krenko, Prosper, Yuriko, Kinnan, Urza, Sheoldred and Zur; Chulane, Edgar and Miirym marked out of reach), the "what to hold" and mana-value lines, the type line and the import list; the fixture follows.
- **Engine facts (after the verdict; not part of it).** Fatal Push is Full (revolt modelled as a permanent of yours leaving the battlefield this turn); Infernal Grasp is Full. Whether the Gix AI sequences "sacrifice, then Push" on purpose has not been checked, so a paired run would show how often Push finds its revolt, not what it is worth.
- **KB:** `scripts/cardgen find --name NAME --full` for Fatal Push, Infernal Grasp, Assassin's Trophy, Swords to Plowshares, Go for the Throat, Fell the Profane // Fell Mire and the opposing commanders named above (data 2026-11-22, roles rules-only; no role tag used for any claim).

### 2026-12-07: Swamp => Volrath's Stronghold (JD's choice; from the Emet-Selch deck; list change only, not simulated)

- **Pair:** Out: Swamp. In: Volrath's Stronghold. Land for land: a basic black source becomes a colourless legendary land that puts a creature card from the graveyard on top of the library for {1}{B}, {T}.
- **What it does here:** the next draw takes the creature (Gix's own combat-damage draw, Yawgmoth's ability), so Grave Titan, Syr Konrad or a creature a sweeper or discard binned comes back; a creature card leaving the graveyard is also a Syr Konrad ping for each opponent. A mill can bury it before the draw, and in response to graveyard exile it saves one creature card.
- **Cost:** one black source: Swamps 25 (26), land slots that tap for {B} on their own 32 (33), black sources 33 (34) before Cabal Coffers and Phyrexian Tower. Blood Moon turns it off like the Tower.
- **Ownership:** JD's single copy (`have`, printing sth 143) moves here from the Emet-Selch deck.
- **Engine facts (after the verdict; not part of it).** Volrath's Stronghold is Partial (its {1}{B}, {T} ability is not modelled), so this deck gains one below-Full card (six now, not counting Full-auto cards); a paired run cannot measure the ability.

### 2026-12-06: the sacrifice package comes over from the Emet-Selch deck; Yawgmoth, Thran Physician is the tutored second engine (JD's choices, not simulated)

A three-deck reallocation (Emet-Selch, Gix, Sheoldred) with JD's rules: one new strategy package across the three (the Emet-Selch spells engine), any package that
leaves a deck moves to another deck, and a card with no slot becomes a named limit. Opus (2026-12-06, three consults) designed it; JD changed six of its choices
and accepted the result. No command, seed, game count or noise band: nothing was simulated, so there are no numbers. The guide, `data/decks.json`, ownership,
printings, the guard fixture, the plan file, the changelog and the engine-limits ledger were updated together.

- **What the deck is now:** Gix stays the declared commander, and Yawgmoth, Thran Physician is the second engine the tutors dig for. The discard engine is unchanged;
  the sacrifice strategy (outlets, altars, death payoffs, Mikaeus, Eldrazi Monument, Tombstone Stairwell, Grave Titan, Pawn of Ulamog, Sorin) now runs on the
  fodder the discard engine and the token makers make. 26 pairs.
  - **Outlets in:** Yawgmoth, Thran Physician; Viscera Seer; Carrion Feeder; Ashnod's Altar; Phyrexian Altar; Priest of Forgotten Gods; Phyrexian Tower (for a Swamp);
    Fleshbag Marauder (an edict body that undying returns). Out for them: Mask of Memory, Zephyr Boots, Smuggler's Copter, Sword of Feast and Famine, Beast of Burden,
    Asylum Visitor, Terror.
  - **Payoffs in:** Blood Artist, Zulaport Cutthroat, Bastion of Remembrance, Mirkwood Bats, Susurian Voidborn, Syr Konrad, Grave Pact. Out: Changeling Outcast, Priest of
    Yawgmoth, Feast of Sanity, Drana, Vampire Nighthawk, Moonstone, Delirium Skeins.
  - **Loop and finishers in:** Sorin, Imperious Bloodlord; Mikaeus, the Unhallowed; Eldrazi Monument; Tombstone Stairwell; Grave Titan; Pawn of Ulamog; Jadar, Ghoulcaller of
    Nephalia (JD's token maker; for Kitchen Imp). Out: Hero's Downfall, Aclazotz, Doom Whisperer, Dark Withering, Noxious Gearhulk, Gonti.
  - **Tutors in:** Grim Tutor, Grim Servant, Diabolic Intent, Beseech the Mirror (for Sign in Blood, Dark Deal, Baleful Mastery, Dismember).
- **JD's choices against the first design:** Hypnotic Specter, Bitterbloom Bearer, Dark Confidant, Necropotence and Lightning Greaves stay; Sorin and Pawn of Ulamog are in;
  Beseech the Mirror replaces Emeritus of Woe // Demonic Tutor; Jadar replaces Kitchen Imp ("more token makers in a sac deck is very useful").
- **Cards with no home (JD accepted this limit list 2026-12-06; kept as tickets):** 21 from this deck, with the job each did.
  - Combat loot and value: Mask of Memory (loot on a hit), Zephyr Boots (flying, loot), Smuggler's Copter (loot vehicle), Sword of Feast and Famine (protection, discard, untap).
  - Bodies and fliers: Beast of Burden, Asylum Visitor (madness draw), Changeling Outcast (unblockable 1-drop), Drana, Vampire Nighthawk, Aclazotz, Doom Whisperer.
  - Discard and value: Feast of Sanity (a ping per discard), Moonstone (replays discards), Delirium Skeins (mass discard of three), Dark Deal (mass discard and refill), Gonti (card theft; both of JD's copies now leave every deck), Kitchen Imp (the last madness body).
  - Removal: Terror, Hero's Downfall, Dark Withering, Noxious Gearhulk.
  - Moved to other decks instead: Sign in Blood, Baleful Mastery and Dismember (to Emet-Selch as ammo) and Priest of Yawgmoth (to Sheoldred).
- **Tutor odds for Yawgmoth (hypergeometric, 99 cards):** nine ways to reach him (Yawgmoth, Demonic Tutor, Vampiric Tutor, Imperial Seal, Varragoth, Diabolic Intent,
  Grim Tutor, Beseech the Mirror, Grim Servant): 63% within 10 cards seen, 70% within 12, 76% within 14. Dark Confidant adds a card each upkeep; a bargained Beseech puts him
  onto the battlefield the turn it is cast. Varragoth needs an attack and Grim Servant needs devotion 4.
- **Rule 0 (the guide's "no infinite combo" is gone):** Yawgmoth + Mikaeus + two non-Human bodies (Gix is always one; with Pawn of Ulamog out it also makes unlimited Spawn
  mana, and with Fleshbag Marauder as a body it edicts every opponent each cycle), and Reassembling Skeleton + Phyrexian Altar + Pawn of Ulamog + any death payoff.
  Also named: Grave Pact with Eldrazi Monument, Tergrid with the edicts, the Stairwell army.
- **Risks the guide now names:**
  - Necropotence exiles each discard, so the Stairwell count and Liliana, the Last Hope's -2 lose those cards (order its trigger last); Syr Konrad is not hurt, since it pings as the card enters the graveyard and again as it is exiled.
  - Nine Humans (Yawgmoth, Priest of Forgotten Gods, Zulaport Cutthroat, Syr Konrad, Jadar, Dark Confidant, Bog Witch, Urborg Syphon-Mage, Priest of Gix) get no undying and are never loop bodies.
  - Sorin's first +1 puts a +1/+1 counter on a Vampire, which switches off that body's undying under Mikaeus.
  - Life: Dark Confidant (about 2 a turn), Bitterblossom and Bitterbloom Bearer, Yawgmoth, Grim Tutor, Grim Servant, Vampiric Tutor, Imperial Seal, Infernal Grasp, Necropotence.
  - Instant-speed removal is thin: Infernal Grasp, Bitter Triumph and Fell the Profane, plus Priest of Forgotten Gods, Yawgmoth's counters and Bowmasters' flash.
  - Lightning Greaves is Yawgmoth's only protection from targeted removal.
- **Counts after (before), commander not counted, Fell the Profane counted as a spell:** creatures 34 (31), instants 4 (9), sorceries 7 (7), artifacts 10 (11), enchantments 7 (5),
  planeswalkers 3 (2), lands 34 (34); curve 0: 1, 1: 8, 2: 17, 3: 17, 4: 13, 5: 6, 6 or more: 3 (before 1, 8, 18, 16, 12, 6, 4); total mana value 193 (194), average 2.97 (2.98);
  Humans 9 (6); Game Changers 9 (9). The guide counts Fell the Profane with the lands, so its average is 2.95.
- **Ownership:** the 22 cards that came from Emet-Selch and Priest of Yawgmoth's move keep their recorded status; Beseech the Mirror, Diabolic Intent, Grim Tutor and Jadar are `proxy`,
  PROVISIONAL (JD will send ownership details later). Printing lines for those four wait for JD.
- **Plan file:** `data/plans/gix.toml` rows follow the new list (Viscera Seer and Carrion Feeder in the cheap group; Yawgmoth, Priest of Forgotten Gods in the outlets; Blood Artist and
  Zulaport Cutthroat in the payoffs); no wish row sends the tutors for Yawgmoth (ticket). Everything in it is unmeasured.
- **Engine facts (after the verdict; not part of it):** Eldrazi Monument, Tombstone Stairwell, Syr Konrad and Jadar are Approximate; Varragoth is Partial; the rest are Full or Full-auto.
  The tickets are in `documents/engine-limits.md`. A paired run could measure the cards at Full; none has been made.

- **KB:** `scripts/cardgen find --name NAME --full` for every card named above (catalog data 2026-11-22, roles rules-only; no role tag used); `cardgen export`, `validate`,
  `ownership --check` and `audit --mine` in the worktree; Opus's queries are listed in `/tmp/handoff/opus-gix-sacrifice.md` and `/tmp/handoff/opus-gix-followup.md`.

### 2026-12-09: Syr Konrad, the Grim => Recurring Nightmare (JD's choice of card, Opus's choice of cut; list change only, not simulated)

JD owns Recurring Nightmare and asked where it would fit; Opus chose the cut (`/tmp/handoff/opus-gix-nightmare.md`; the cut and the counts are its). No simulation was run: no command, seed, game count or noise band, so nothing below is a measured effect. The Nightmare is **banned in Commander**; JD plays it by house rule, so `[gix]` in `code/data/my_decks.toml` carries `allow_banned = ["Recurring Nightmare"]` (JD approved the waiver on 2026-12-09). Identity B, fits the deck; not a Game Changer.
- **Pair (package, not slot for slot): Syr Konrad, the Grim => Recurring Nightmare** (mana value 5 to 3). A proxy death payoff becomes a sorcery-speed sacrifice-and-reanimate engine that is also a sacrifice outlet.
- **Job gained:** the deck's thinnest role is putting creatures from the graveyard back onto the battlefield; only Liliana, the Last Hope returned them (to hand) before. Each activation is a death for the other nine payoffs, makes a Pawn of Ulamog Spawn for a nontoken sacrifice, costs nothing in bodies under Mikaeus (undying), and replays an enters effect (Grave Titan, Gray Merchant of Asphodel, Massacre Wurm, Ravenous Chupacabra, Fleshbag Marauder, Grim Servant, Priest of Gix), or rebuilds a dead Yawgmoth or Mikaeus.
- **Job lost (Konrad):** ten death payoffs become nine. Konrad pinged each opponent when an opponent's creature died (Archfiend of Ifnir, Massacre Wurm and Grave Pact deaths), was the only payoff that pinged when a creature card was discarded or milled, pinged when a creature card left the graveyard (twice per Nightmare activation had he stayed), his {1}{B} milled a card from each player for Liliana's -2 and Tombstone Stairwell, and he was a 5/4 body.
- **Why Konrad:** he is the dearest death payoff, a Human (never a loop body) and a proxy. Runner-ups: Lightning Greaves (a proxy, but Yawgmoth's only shroud and Priest of Forgotten Gods' haste), Containment Construct (owned: needs a true upgrade), Pawn of Ulamog (loop 2 and the unlimited mana), Tombstone Stairwell (owned, a different job).
- **Counts after (before), commander not counted:** creatures 33 (34); enchantments 8 (7); non-creature artifacts 10 (10); planeswalkers 3 (3); sorceries 7 (7); instants 4 (4); lands unchanged; the 64 spells' total mana value 186 (188), average 2.91 (2.94); cards at mana value 5 or more 8 (9); Humans 8 (9); Game Changers 9 (9). Guide rows: death payoffs 9 (10), recursion 2 (1); sacrifice outlets 7 (7: the Nightmare is listed as recursion, not an outlet, because it works at sorcery speed); tutors 8 with Yawgmoth the ninth out (unchanged). One new infinite loop (Opus's final review corrected the first read): Recurring Nightmare + Priest of Gix + Pawn of Ulamog + Ashnod's Altar + one other nontoken creature, Priest in the graveyard (two activations take in {B}{B}{B} and four {C}, and spend two {2}{B} recasts: +1 mana, four deaths); also Grave Titan + Pawn + both Altars + one other nontoken creature. Without Ashnod's Altar the Priest line falls {1} short every two activations. The guide names it as infinite loop 3 at Rule 0.
- **Ownership (`code/data/ownership.toml`):** Syr Konrad leaves the proxy list; Recurring Nightmare joins `have` (JD owns it; no other deck holds it). `code/data/printings/gix.txt` loses the Konrad line; there is no line for the Nightmare yet (JD has not named the printing; the catalog default is Tempest Remastered).
- **Plan file:** `code/data/plans/gix.toml` is unchanged (no row names Konrad; the Nightmare is not a keep-rule outlet because it needs a graveyard target).
- **Risks:** graveyard hate (Rest in Peace, Dauthi Voidwalker, Bojuka Bog; Zur's enchantment control at t5) switches off the Nightmare together with every death payoff, so the deck leans on the graveyard more; Necropotence exiles discarded creature cards, so the discard engine stops feeding the Nightmare while it is out; Liliana's -2, Volrath's Stronghold, Takenuma and Tombstone Stairwell's count draw on the same graveyard; each activation needs a body; a table that does not accept the house rule leaves a hole in the list.
- **Engine facts (after the verdict; not part of it):** Recurring Nightmare is Unmodeled (a Scryfall stub record in `code/data/cards.json`, its ability unparsed; it had no record before this change), so a paired sim measures nothing about it until it is built; JD approved the plan; the below-Full limit itself is not yet accepted and goes to him in the below-Full list. Syr Konrad leaves the Approximate list. `documents/engine-support.md` and the test `adv_the_engine_document_names_the_below_full_cards_and_the_two_full_auto_cards` follow the new list.
- **KB:** `code/scripts/cardgen find --name NAME --full` for Recurring Nightmare (`--legal any`), Syr Konrad, the Grim, Containment Construct, Pawn of Ulamog, Tombstone Stairwell, Lightning Greaves and the cards named above (data 2026-11-22, roles rules-only; no role tag used).

## Engine tickets that touch this deck

- **PR3 (engine correctness): done.** The dies look-back, surveil heard in the graveyard (`zones::surveil_bin`,
  `heard_in_gy`), one `LandFace` rule in `cardcode::land_etb`, `tapped` passed into the land play, the shared pay-3-life
  rule for the modal lands (`turn::modal_land_pay3_tapped`), Gamble's and Mardu Charm's discards through
  `discard_cards`, Tinybones' real end-step trigger, Atzal and Itlimoc as land faces with Growing Rites' trigger window,
  and the crew taps of Captain America, Living Legend. Tickets it leaves:
  - surveil skips `put_in_gy` (Blightsteel Colossus is not shuffled back, a flashback mark is not forgotten);
    `zones::surveil_bin` is the hook point for the graveyard-arrival rule the Karn engine will need;
  - Rest in Peace is not checked when a card is discarded or milled (`put_in_gy` and `mill` put it in the graveyard), so
    Tergrid can take a card discarded under it (zur-esper-enchantment-control, t5, meets this
    deck at t5; Syr Konrad, who pinged for it, left the deck on 2026-12-09); surveil checks it;
  - T-ctl: a hand-written trigger already on the stack is run again from its source as it resolves and reads its
    controller then, so if the source changed control in between the new controller gets the effect (CR 603.3a; Tinybones,
    The Raven Man; compiled triggers keep theirs); fixed for the named hooks in step 2a-1 (the stack item keeps its
    trigger-time controller; Tinybones, The Raven Man, Growing Rites, Gleaming Splendor, The Cabbage Merchant, Map, Linvala,
    Keeper, Pestilence and Valakut read `trigger_controller`; the `adv_pr3_edges` repro runs); the rest of the hooks are the
    2a-4 sweep;
  - life loss passed as damage (the `"triggers"` kind) in hand-written triggers, e.g. Marionette Apprentice
    (`t3_korvold.rs`), `t4.rs` `each_opp_loses`, `fixes.rs`, `rules.rs`, `t0_anikthea.rs`, `human/marvin_hooks.rs`:
    damage prevention, Phyrexian Unlife and the damage multipliers apply to it;
  - Blood Moon is checked before an opposing Thalia, Heretic Cathar or Archon of Emeria, so a nonbasic land enters
    untapped under both (`turn::land_enters_tapped`, `turn::modal_land_pay3_tapped`); no deck holds Thalia or Archon;
  - `kefka::surveil` (Corroding Dragonstorm, Grave Researcher) chooses for a person by the AI rule (no deck holds either);
  - other graveyard arrivals fire no `CardsToGy`: `human/choices.rs` `fill` (Entomb, Buried Alive, Unmarked Grave, Grisly
    Salvage), the `ai/pool.rs` and `ai/mod.rs` direct pushes, and `mill` fires before it moves its cards;
  - `mardu_discard_value` counts the raw hand (L-C);
  - modal cards whose land face is never played (Sink into Stupor, Emeria's Call);
  - Rundvelt Hordemaster's dies trigger draws a card; Oracle exiles the top card and lets you cast it until the end of your next
    turn if it is a Goblin creature card (compiled data; its record is Approximate since this PR; krenko-mono-red-goblins, t4);
  - Captain America, Living Legend's untap is inline, not a trigger.
- **T6s:** the stack path (a person seated, or an ability answer in hand) probes every hook: windowless hooks run their
  effect in the probe, some pre-window guards read a resolution-time condition, the probe can flush a nested batch, and some
  hooks write statistics before their window (Garland). Step 2a-1 (the engine core) added the safety nets: a probe holds what
  it fires (no nested batch, no phantom triggers), a stack-path probe's statistics and RNG draws are undone, a question to a
  person before the window ends the probe as "it triggers" (the person is asked once, as it resolves), a hook with an
  intervening "if" per ability has a window per ability (`trigger_ability_window`), and a forced-stack census
  (`stack_path_probes_change_nothing_and_drop_only_what_the_rules_drop`, reporting only) lists what is left. The hooks it
  still lists (Brokers Ascendancy, Contagion Engine, Ezuri, Leech Collector, The Eldest Reborn, Weftstalker Ardent as impure;
  Gix's combat-damage trigger as dropped, seeds 1-2) are the 2a-2 sweep.
- **T6r-map, T6r-valakut, T6r-pestilence, T6r-linvala (Keeper of the Accord too):** fixed in step 2a-1 and flagged.
  Map's trigger-time check is the opponent's land count and the land choice is after the window; Valakut reads "cards exiled
  with it" before and after its window and no longer clears its pile before one (the played cards leave the pile at the
  controller's cleanup); Pestilence has its window and re-reads its "if", and its sacrifice is a sacrifice now (payoffs hear
  it); Linvala and Keeper have a window per ability, so each ability is its own trigger and a copy of one runs only that
  ability. Map's land choice and Keeper's "you may search" for a person are practice items (2d).
- **T6c:** CR 603.3d (a trigger with no legal target as the batch begins) on the no-response path.
- **T6b:** "trigger time" is when the batch is flushed, not the moment of the event, on both paths. Gleaming Splendor's part is
  fixed in branch engine-splendor-t6b-2026-12-06: it had been wrong in both directions (`zones::draw` fires one Draw event per
  card and inside a resolution they are held until the flush, so every queued trigger read the final `draw_n`: two cards drawn in
  one resolution gave two Treasures; an opponent who drew in their draw step and then resolved "draw two", or a wheel, gave none;
  the correct answer is one). The draw ordinal is now stamped into the trigger at event time (`Call::Draw { ord }`,
  `Game::draw_ord`), as `discard_ev` does for Discard, and Splendor tests it (`tests/splendor_t6b.rs`, test
  `splendor_two_draws_in_one_resolution_create_exactly_one_treasure`). It reached karn_gilded at t4-t5 (its own card) and
  tymna_thrasios at t6 through pool decks dack-fayden-white-stax, kraum-tymna-blue-breach-midrange and sisay-legends-toolbox, so
  sims of those before this fix measured a wrong Splendor. The ordinal is read beside the `draw_n` increment, before any card
  effect runs, so a draw trigger that causes another draw (Niv-Mizzet, Parun plus Vilis; Psychosis Crawler plus Vilis) cannot
  change the original card's ordinal: Splendor's T6b part is fixed in full (it is still affected by T-extra-turn-stamp). The rest
  of T6b stays open: Black Widow, Agile Avenger (`tymna_cards.rs:230`), Consecrated Sphinx (`t4.rs:980`) and Trouble in Pairs
  (`t3_aurelia.rs:160`) read `draw_n` when held triggers flush; Faerie Mastermind (`partials.rs:2102`) runs at once and is hit
  only by a nested draw. The fix path is `Game::draw_ord`.
- **T-extra-turn-stamp:** same root as TURNSTAMP in `documents/engine-limits.md`: `Game::turn_stamp` is round and active player
  only, so any extra turn a seat takes right after its own turn reuses the previous turn's per-turn counters (the draw count among them: Splendor misses its second card on the later turn). Pre-existing, touches
  every per-turn counter, not changed here.
- **T6r-valakut-bounce:** Valakut Exploration's pile is per player and card id, so a card played from it and bounced to hand
  the same turn is still read as exiled at cleanup (CR 400.7: it is a new object) and can be put into the graveyard with
  damage (ignored test `valakut_played_then_bounced_card_is_not_still_exiled_at_cleanup`). Pool lord-windgrace-jund-lands t2;
  no JD deck faces t2. Fix sketch: remove a card from `valakut_cards` when it leaves the hand by being played
  (`turn::play_land_card` and the cast-from-hand path); card id equality is then enough.
- **T-transform-ctl:** Growing Rites of Itlimoc's transform is `leave` plus `add_land`, so a stolen Rites becomes a land owned
  by the thief and a control duration keyed to the old PermId is lost. Pre-existing; needs a control change. Pool marwyn (t3)
  and rograkh (t6).
- **T-probe-swallow (2a-2):** the four callers that swallow the probe's stop signal (`t0_stella.rs:1050`, `engine/repl.rs:546`,
  `impls/common.rs:2491`, `dsl/mod.rs:452`) must re-raise `Stop::Probe` and `Stop::Cancelled`. Effect paths only; reached by
  a probe through a pre-window write the audit lists. Design verification item 3 (`practice_trigger_probe` with `probe_audit`
  on and `prompt_in_probe` empty) moves to 2a-2.
- **Step 2a-1 fix pass (Sol's adversarial review):** Growing Rites transforms under the permanent's current controller;
  Keeper of the Accord and Gleaming Splendor resolve after their source left (CR 113.7a); Pestilence's old controller
  does not sacrifice a permanent it no longer controls (CR 603.3a, 701.21a).
- **T7b:** the AI orders its own simultaneous triggers differently on the two paths (queue order on the no-response
  path, reverse queue order on the stack path).
- **T7c:** event batching: compiled triggers fired outside a resolution are flushed one at a time, and the engine's inline
  upkeep effects (the delayed draws of Mishra's Bauble and Arcane Denial) run around the hook batch (L-C1).
- **T-wipe:** creatures in a wipe die one at a time, so a "whenever a creature dies" creature that dies early is no longer a
  source for the later ones (CR 603.10a). Its repro in `adv_pr3_edges` is ignored on it; PR3 makes the dying source count
  its own death, not the later ones.
- **AI scry and surveil with a tiny library:** `topdeck::scry` has no library-size guard.
- **Practice-UX list:** compiled sacrifice-cost abilities with a target (Death Cultist, Grima Wormtongue) should ask the
  target at activation, with a cancel, as Blightspeaker does; Rankle's modes are asked at resolution, not as the trigger
  goes on the stack.
