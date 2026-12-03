# Gix, Yawgmoth Praetor — Discard Engine with an Evasive Swarm

A mono-black discard engine with a backup of evasive threats. The engine turns every discarded card into value: Archfiend of Ifnir puts a -1/-1 counter on each opposing creature, Bone Miser makes Zombies,
mana or cards, Cryptcaller Chariot makes Zombies, Faith of the Devoted and Feast of Sanity drain, and Moonstone, Harsh
Mistress and Containment Construct let you play the discarded card. Cheap outlets (Zombie
Infestation, Bog Witch, Urborg Syphon-Mage, the cycling lands) run the engine early; Gix's own {4}{B}{B}{B} ability is the late sink that discards a
whole hand at once. Behind it sits a package of small, mid and big evasive creatures, so that Gix's draw trigger fires on
every hit, Gonti, Lord of Luxury takes the best of four cards from an opponent's library, and Tergrid, God of Fright takes the
permanents the opponents discard or sacrifice. The deck is weak to a
sweeper that kills the creature payoffs before the outlets are out, to a table that races the life it pays, and to
a hand of payoffs with no outlet.

- **Commander:** Gix, Yawgmoth Praetor ({1}{B}{B}, 3/3 Phyrexian Praetor)
- **Bracket:** 4: nine Game Changers, no extra turns, no mass land destruction (see "Bracket and Rule 0")
- **Simulator:** deck key `gix` (tiers t4 and t5); plan file `data/plans/gix.toml`; findings in `audit/gix/FINDINGS.md`, history in `decklists/CHANGELOG.md`

## Strategy

### The commander

**Gix, Yawgmoth Praetor** ({1}{B}{B}, 3/3, Phyrexian Praetor). *Whenever a creature deals combat damage to one of your
opponents, its controller may pay 1 life. If they do, they draw a card. {4}{B}{B}{B}, Discard X cards: Exile the top X
cards of target opponent's library. You may play lands and cast spells from among cards exiled this way without paying
their mana costs.*

- **The draw trigger is symmetric.** It reads "its controller": your creatures that connect draw you cards, and so does
  an opposing creature that hits another opponent (that player draws). Orcish Bowmasters punishes those draws
  (it triggers on every card an opponent draws except the first in each of their draw steps), and so do Rankle's draw
  mode and Dark Deal (each opponent draws one card fewer than it discarded).
- **The ability is a late sink.** It costs seven mana plus X cards from the hand, and it plays the top X cards of one
  opponent's library for free (lands and spells). The engine itself does not wait for it: Zombie Infestation, the cycling lands and the
  cheap payoffs run from turn 2. The outlets that need a creature (Bog Witch, Urborg Syphon-Mage) cost three mana and
  start discarding the turn after they land: turn 4 on curve, turn 3 after a Sol Ring or Mox Diamond.
- **Rulings that matter for the engine:**
  - **The discard is part of the cost.** Payoff triggers go on the stack above Gix's ability and resolve first, so X
    discards put X counters on each opposing creature with Archfiend of Ifnir out (once per card) before any card is
    exiled from the library.
  - **Cycling a land is a discard.** Bone Miser adds {B}{B}; that mana comes from a triggered ability, so it does not
    refund the cycling cost. Archfiend of Ifnir and Faith of the Devoted trigger once per cycled or discarded card, not
    twice.
  - **Cryptcaller Chariot triggers once per discard event** ("one or more cards") and makes that many tapped 2/2
    Zombies, so X discards to Gix make one trigger and X Zombies.
  - **A madness card discarded to Gix's cost** is cast for its madness cost on top of the {4}{B}{B}{B}.
  - **Necropotence exiles every discarded card.** When Moonstone, Harsh Mistress or Containment Construct also trigger,
    order Necropotence's trigger to resolve last, or the card is gone before they find it. Sword of Light and Shadow can
    then return only creatures that died, never ones you discarded.
  - **Mox Diamond discards a land instead of entering,** which is a discard: every "whenever you discard" payoff
    triggers, and with Containment Construct out you can play that land again.
  - **Mana Vault** deals 1 damage in your draw step while it is tapped, and **The One Ring** costs 1 life per burden counter
    each upkeep.
  - **Lion's Eye Diamond is not in the list:** it empties the hand that Gix's X needs.
- **If he dies,** recast him from the command zone. Commander tax makes the seven-mana ability a turn later each time;
  Lightning Greaves keeps him from targeted removal (not from a sweeper).

### The packages

The 64 spells split as follows (Gix is the 100th card, the 35 lands the rest).

- **Engine payoffs (7):** Archfiend of Ifnir, Bone Miser, Containment Construct, Cryptcaller Chariot, Faith of the
  Devoted, Feast of Sanity, Moonstone, Harsh Mistress. The cards that turn a discard into value. Archfiend of Ifnir is the
  board-control payoff (a -1/-1 counter on each opposing creature for every other card cycled or discarded, one-sided);
  Bone Miser (a creature: a 2/2 Zombie; a land: {B}{B}; any other card: a draw) pays on every kind of discard; Cryptcaller
  Chariot is a 5/5 menace vehicle that makes tapped Zombies; Faith of the Devoted drains 2 for {1} per trigger;
  Feast of Sanity pings for 1 and gains 1; Moonstone and Containment Construct play the discarded card.
- **Engine outlets (10):** Bog Witch, Zombie Infestation, Urborg Syphon-Mage, Mask of Memory, Zephyr Boots, Smuggler's
  Copter, Liliana of the Veil, Delirium Skeins, Dark Deal, Bone Shards. The cards that discard. Bog Witch ({B}, {T},
  discard: {B}{B}{B}), Zombie Infestation (discard two: a 2/2 Zombie, instant speed, no mana), Urborg Syphon-Mage
  ({2}{B}, {T}, discard a card: each other player loses 2 life and you gain the life lost) and Liliana of the Veil (+1: each player
  discards) work without combat; Mask of Memory, Zephyr Boots and Smuggler's
  Copter loot when the creature connects or the Vehicle attacks; Bone Shards discards as a cost of removal; Delirium Skeins
  makes each player discard three cards and draw nothing back; Dark Deal makes each player discard the whole hand and then
  draw one card fewer than they discarded. Both give every payoff on the battlefield one trigger per card you discard and
  both cast madness cards. Skeins leaves your hand three cards smaller, which Gix's X wants to be large; Dark Deal leaves
  you one card fewer than you held and replaces the rest with new ones. Cast either once the payoffs are out.
- **Engine madness (3):** Kitchen Imp, Asylum Visitor, Dark Withering. Cards that are better discarded than cast:
  discarding one casts it for its madness cost ({B}, {1}{B}, {B}). Dark Withering costs six without a discard.
- **Engine fodder (1):** Reassembling Skeleton ({1}{B}, 1/1; {1}{B}: return it from your graveyard to the battlefield
  tapped). Discard fodder that comes back: a discarded Skeleton makes a Zombie with Bone Miser and
  can return to the battlefield; with Skullclamp, equip {1} kills it (2/0) for two cards and {1}{B} returns it, so three
  mana draws two cards, as often as the mana lasts.
- **Opponent-discard payoff (1):** Tergrid, God of Fright ({3}{B}{B}, 4/5 menace). Whenever an opponent sacrifices a
  nontoken permanent or discards a permanent card, you may put that card from a graveyard onto the battlefield under your
  control. Liliana of the Veil, Delirium Skeins, Dark Deal, Hypnotic Specter, Rankle, Aclazotz and Sword of Feast and Famine
  feed it. It can also be cast as Tergrid's Lantern ({3}{B}) instead.
- **Support, card advantage (1):** Gonti, Lord of Luxury ({2}{B}{B}, 2/3 deathtouch). When it enters, look at the top
  four cards of target opponent's library, exile one face down and put the rest on the bottom in a random order; you may
  cast the exiled card for as long as it stays exiled, with mana of any type. A deathtouch blocker that also takes the
  best of four cards from one opponent (any nonland card of the four is castable with black mana, whatever its colour; a land cannot be cast from Gonti's exile).
- **Backup, small evasive (3):** Changeling Outcast, Bitterblossom, Bitterbloom Bearer. Cheap evasive pieces (an
  unblockable 1/1; Bitterblossom and Bitterbloom Bearer each cost 1 life and make a 1/1 flying Faerie every upkeep) that
  connect early for Gix's draw, carry equipment and crew Smuggler's Copter.
- **Backup, mid evasive (7):** Vampire Nighthawk, Hypnotic Specter, Drana, Liberator of Malakir, Rankle, Master of Pranks,
  Bloodline Keeper, Falkenrath Noble, Mirkwood Bats. Fliers that win the race and feed the table's
  discards: Hypnotic Specter and Rankle make opponents discard, Nighthawk and Noble gain life, Bloodline Keeper makes a flying Vampire each turn, Mirkwood Bats
  drains for each token you create or sacrifice, and Drana puts a counter on each attacker.
- **Backup, big evasive and Skullclamp (3):** Aclazotz, Deepest Betrayal, Doom Whisperer, Skullclamp. Two
  4/4-to-6/6 fliers (Aclazotz makes each opponent discard when it attacks and returns as a land when it dies; Archfiend of
  Ifnir, a third big flier, is counted with the payoffs) and Skullclamp, which draws two for each creature that dies (it
  gives +1/-1, so a Faerie token or a Skeleton dies when equipped).
- **Support, mana (5):** Sol Ring, Arcane Signet, Jet Medallion, Mana Vault, Mox Diamond. Acceleration for the
  three-drops and the seven-mana ability; Jet Medallion makes black spells cost {1} less (43 of the 64 spells have a
  generic part to discount) but does not discount Gix's ability, which is not a spell. Mox Diamond is also a one-shot
  discard of a land.
- **Support, removal (11):** Infernal Grasp, Go for the Throat, Bitter Triumph, Feed the Swarm, Hero's Downfall, Baleful
  Mastery, Dismember, Ravenous Chupacabra, Terror, Noxious Gearhulk, Massacre Wurm. Spot removal for the creature that
  would block or race (Bitter Triumph discards as a cost), and Massacre Wurm as a one-sided sweeper of small creatures.
  Baleful Mastery's alternative cost gives an opponent a card, which Orcish Bowmasters punishes.
- **Support, tutors and card flow (7):** Demonic Tutor, Vampiric Tutor, Imperial Seal, Necropotence, The One Ring,
  Night's Whisper, Sign in Blood. Find the missing engine piece and refill the hand the outlets empty. Necropotence
  turns life into cards and exiles each discarded card (see the rulings).
- **Support, other (5):** Sword of Light and Shadow, Sword of Feast and Famine, Orcish Bowmasters, Gray Merchant of
  Asphodel, Lightning Greaves. Equipment that makes a creature a threat and drains or gains life; Bowmasters punishes
  the draws the table makes; Gray Merchant drains for the devotion the engine builds; Greaves protects Gix from
  targeted removal.
- **Lands (35):** 27 Swamp, Barren Moor, Polluted Mire, Desert of the Glorified, Urborg, Tomb of Yawgmoth, Cabal Coffers,
  Fell the Profane // Fell Mire, Takenuma, Abandoned Mire, Castle Locthwain. See "Mana".

### How the deck wins

Four lines. Line 1 and line 2 are the plan; lines 3 and 4 are what the engine produces.

1. **Archfiend of Ifnir with outlets.** Each cycled or discarded card puts a -1/-1 counter on each creature the opponents
   control. With two or three outlets (Gix's ability, Zombie Infestation, Liliana, Urborg Syphon-Mage, the cycling lands) the table's
   small creatures die and the larger ones shrink, one-sided; Massacre Wurm finishes the rest,
   and each creature that dies costs its controller 2 life.
2. **The drain and the Zombie engine.** Faith of the Devoted (2 drained per card for {1}), Feast of Sanity (1 damage and 1
   life per discard), Cryptcaller Chariot, Bone Miser and Zombie Infestation make Zombies (Chariot's Zombies enter tapped); Urborg Syphon-Mage
   drains 2 from each other player once each time it untaps ({2}{B}, {T}, discard a card); Gray Merchant drains for the devotion on the board.
3. **Gix's ability.** Seven mana and X cards from the hand turn into the top X cards of an opponent's library, played
   free (lands and spells), one opponent at a time. Madness cards and the payoffs on the battlefield make the same
   discards worth more.
4. **Evasive damage.** The backup creatures hit through blockers; each hit draws a card for 1 life, and the life gained
   from Nighthawk, Falkenrath Noble, Aclazotz and Sword of Light and Shadow pays for it. Tergrid takes what the
   opponents discard or sacrifice on the way.

### Game plan

1. **Turns 1-2: mana and the cheapest pieces.** Sol Ring, Mox Diamond (discarding a spare land), Changeling Outcast,
   Bitterblossom, Reassembling Skeleton, Zombie Infestation, a cycling land. Bog Witch and Urborg Syphon-Mage are three-drops that
   discard from turn 4 on curve, so the first discards come from Zombie Infestation, the cycling lands and Mox Diamond. Hold Delirium Skeins and Dark Deal until the payoffs or Tergrid are out: they discard your own cards too.
2. **Turn 3: Gix, or an engine piece and a payoff.** Gix on curve starts the draw trigger; Bog Witch, Urborg Syphon-Mage, Liliana of the Veil,
   Faith of the Devoted and Containment Construct are the cheap payoffs and outlets.
3. **Turns 4-5: the payoffs and the backup.** Archfiend of Ifnir, Bone Miser, Tergrid, Cryptcaller Chariot, Gonti (a deathtouch
   blocker that takes a card from an opponent's top four); the mid evasive creatures and an Equipment; removal for the blocker that would stop the evasive damage.
4. **Turn 7: Gix's ability,** discarding the cards the hand can spare. Bog Witch with Bone Miser out gets there
   earlier: a land discarded to Bog Witch makes {B}{B}{B}{B}{B} for {B}.
5. **Order the triggers.** When the discard triggers several payoffs, put Necropotence's trigger on the stack first so it
   resolves last; pay Faith of the Devoted's {1} for each trigger you can afford.
6. **Keep life above the table's reach.** Gix, Necropotence, Vampiric Tutor, Imperial Seal, The One Ring, Mana Vault,
   Bitterblossom, Night's Whisper, Sign in Blood, Bitter Triumph and Dismember all cost life; Vampire
   Nighthawk, Falkenrath Noble, Aclazotz, Feast of Sanity, Faith of the Devoted, Gray Merchant and Sword of Light and
   Shadow gain it.

### Mulligans

Keep a hand with two to four lands (a cycling land counts) and an outlet or a payoff, or a mana source and a cheap
evasive creature. A payoff with no outlet is a dead draw: about 15 cards discard (five of them repeatedly without combat:
Gix, Bog Witch, Zombie Infestation, Liliana of the Veil, Urborg Syphon-Mage), so a hand of only Faith, Feast and Archfiend is
a mulligan unless lands and a cycling card make an outlet. A hand of lands and no spell is a mulligan.

### What to tutor for

- **Demonic Tutor, Vampiric Tutor, Imperial Seal:** Archfiend of Ifnir when two or more outlets are in hand or on the
  battlefield (it wins the board by itself); otherwise Bone Miser or Tergrid (a draw, a Zombie or mana per discard; or a permanent taken from an opponent's discard). Bog Witch or Urborg Syphon-Mage when the hand holds
  payoffs and no outlet (or Zombie Infestation, which needs no mana);
  Necropotence when the hand is a few good cards and life is high.
- **Vampiric Tutor and Imperial Seal put the card on top of the library:** with Necropotence out you skip your draw
  step, so pay 1 life to take it.

### Protecting the engine

- **The non-creature engine survives a sweeper:** Faith of the Devoted, Feast of Sanity, Bitterblossom, Necropotence, The
  One Ring, Zombie Infestation and Cryptcaller Chariot (a Vehicle) stay. Aclazotz returns as a land, Skullclamp turns the
  deaths into cards, and Gix returns from the command zone.
- **Lightning Greaves** gives Gix shroud (against targeted removal only; it does not stop a wipe) and haste for the attack.
- **Archfiend and Massacre Wurm are the deck's own sweepers,** both one-sided: cast them before the table's board gets large.
- **Keep removal for the creature that stops the evasive damage or races;** Infernal Grasp, Go for the Throat and Hero's
  Downfall are cheap enough to hold up with an outlet.

## What the simulator cannot do yet

- **The AI plays the deck from card code and a small plan, not a full strategy.** `data/plans/gix.toml` holds the
  priorities (mana first, Gix on curve, the cheap outlets and payoffs before the late ones), the keep rule (lands plus an
  outlet or a payoff) and the tutor wishes; none of them has been measured.
- **Engine status of the list (`scripts/cardgen audit --mine`).** Of the 74 unique cards (Swamp included), one is below
  Full: Drana, Liberator of Malakir (Approximate).
- **Drana, Liberator of Malakir.** Combat damage is one step in the simulator, so her +1/+1 counters arrive after this
  combat's regular damage: each other attacker deals 1 less than it would with a first-strike damage step, in the combat
  she connects. The counters themselves, on every attacking creature of yours, are right.
- **Dark Deal.** The AI never casts it in this deck: its only AI play is written for the Sheoldred deck and needs Sheoldred, the
  Apocalypse on the battlefield, and the general cast path skips it. A person can cast it.
- **Tergrid, God of Fright // Tergrid's Lantern.** The AI casts the creature and never the Lantern back face; a person
  can cast and use the Lantern.
- **Reassembling Skeleton.** The AI returns it from the graveyard only when it controls a free sacrifice outlet, and this
  list has none, so the AI never returns it and never plays the Skullclamp line above. In practice a person is offered the return ({1}{B})
  only in their own main phase with an empty stack; the card allows it whenever they have priority.
- **Gix's draw, in practice.** When an AI controls Gix and your creature deals combat damage to one of that AI's opponents,
  you are asked whether to pay 1 life and draw, but you get no chance to respond to the trigger first.
- **Fell Mire and landfall.** Fell the Profane // Fell Mire that enters tapped is tapped a moment after it enters, so a card
  that watches lands enter sees it untapped. No card in any deck that meets this list reads that.
- **Madness** (Kitchen Imp, Asylum Visitor, Dark Withering) is cast from exile when the card is discarded, for the
  madness cost plus whatever paid for the discard. The AI casts a creature whenever it can pay, and Dark Withering at an
  opposing nonblack creature worth killing.
- **Vehicles crew only on your own turn, to attack.** Smuggler's Copter never loots when it blocks, and Cryptcaller
  Chariot never blocks.
- **Bitter Triumph's 3 life is paid as it resolves,** so a Triumph that is countered costs no life.
- **A discarded Gix always goes to the command zone.** The simulator never leaves him in the graveyard, where Moonstone
  could have exiled him to cast.
- **"That card" triggers find the card by name.** If the discarded card leaves the graveyard and comes back before
  Necropotence's, Moonstone's or Containment Construct's trigger resolves, the trigger can find it again.
- **Tergrid's steal always comes first.** It beats an opponent's Necropotence trigger even where turn order would let
  Necropotence resolve first.
- **Copies of one card are the same card.** With 27 Swamps, a Swamp that was exiled with permission to play and a real
  Swamp in your hand cannot be told apart.
- **A card Containment Construct exiles during the cleanup step can't be cast in that step,** so an instant or a flash
  card exiled there is lost.
- **Asylum Visitor's "if that player has no cards in hand" is checked only when the trigger resolves,** and in a
  simulation the active player's upkeep triggers resolve before the Visitor's. So the Visitor can miss its draw when an
  opponent's upkeep trigger (Herald's Horn, Padeem) puts a card in their empty hand first.
- **Hypnotic Specter's discard triggers on combat damage only,** not on other damage to an opponent. Nothing in the
  decks it plays against deals that damage today.
- **Falkenrath Noble does not drain when it dies itself.** Every other creature's death still drains: 1 life lost and
  1 gained.

## Mana

35 land slots (34 lands and one modal double-faced card): 27 Swamp, Barren Moor, Polluted Mire, Desert of the Glorified,
Urborg, Tomb of Yawgmoth, Cabal Coffers, Takenuma, Abandoned Mire, Castle Locthwain and Fell the Profane // Fell Mire.
Thirty-four lands tap for {B} on their own; Cabal Coffers ({2}, {T}: {B} for each Swamp you control) is the thirty-fifth.
Arcane Signet and Mox Diamond make {B} too, so the deck has 36 black sources before Cabal Coffers (Bog Witch turns {B}
and a discarded card into {B}{B}{B}). Sol Ring and Mana Vault make colourless mana only, and Jet Medallion makes none.

- **Tapped lands:** Barren Moor, Polluted Mire and Desert of the Glorified always enter tapped; each has cycling
  ({B}, {2} and {1}{B}) and is a discard outlet, so on a hand that has enough lands cycle it instead of playing it. Castle
  Locthwain enters tapped unless you control a Swamp (27 Swamps and Urborg make that nearly always). Fell Mire enters
  tapped unless you pay 3 life.
- **Urborg, Tomb of Yawgmoth** makes every land a Swamp: Cabal Coffers counts all of your lands and Castle Locthwain
  enters untapped.
- **Fell the Profane // Fell Mire** is a spell (an instant that destroys a creature or planeswalker for {2}{B}{B}) or a
  land, so the land slot doubles as a late removal spell.
- **Takenuma, Abandoned Mire** taps for {B} and has channel ({3}{B}, discard it: mill three, then return a creature or
  planeswalker card to your hand; it costs {1} less for each legendary creature you control). Channel is a discard
  outlet.
- **Castle Locthwain** ({1}{B}{B}, {T}: draw a card, then lose life equal to the cards in your hand) is a late draw.
- **Heavy black:** Gix and Vampire Nighthawk ({1}{B}{B}), Necropotence ({B}{B}{B}), Massacre Wurm ({3}{B}{B}{B}) and
  Gix's ability ({4}{B}{B}{B}) are the hardest costs.
- **Mana value:** the 64 spells average 2.91 (counting Mox Diamond as 0): 1 at 0, 8 at 1, 20 at 2, 14 at 3, 12 at 4, 6 at
  5 and 3 at 6; nine cards cost 5 or more.

## Bracket and Rule 0

Bracket 4. Nine Game Changers: Tergrid, God of Fright, Mana Vault, Mox Diamond, Demonic Tutor, Vampiric Tutor, Imperial
Seal, Necropotence, The One Ring and Orcish Bowmasters. The deck has no extra turns, no mass land destruction and no
infinite combo; its tutors find any card (Demonic Tutor into the hand, Vampiric Tutor and Imperial Seal onto the library).
Tell the table before the game that the deck discards its own hand as an engine, that Archfiend of Ifnir
can shrink or kill every creature on the table, and that Gix's draw trigger also draws a card for the opponent whose
creature hits another opponent. Life is a resource: expect the deck to pay it.

- **Ownership:** Gix, Yawgmoth Praetor is also in JD's Sheoldred deck, so this deck needs a second copy or a proxy of him.

## Decklist by type (100)
**Commander (1).** Gix, Yawgmoth Praetor

**Lands (34).** Barren Moor, Cabal Coffers, Castle Locthwain, Desert of the Glorified, Polluted Mire, Takenuma Abandoned Mire, Urborg Tomb of Yawgmoth, 27 Swamp

**Creatures (27).** Aclazotz Deepest Betrayal // Temple of the Dead, Archfiend of Ifnir, Asylum Visitor, Bitterbloom Bearer, Bloodline Keeper // Lord of Lineage, Bog Witch, Bone Miser, Changeling Outcast, Containment Construct, Doom Whisperer, Drana Liberator of Malakir, Falkenrath Noble, Gonti Lord of Luxury, Gray Merchant of Asphodel, Hypnotic Specter, Kitchen Imp, Massacre Wurm, Mirkwood Bats, Moonstone Harsh Mistress, Noxious Gearhulk, Orcish Bowmasters, Rankle Master of Pranks, Ravenous Chupacabra, Reassembling Skeleton, Tergrid God of Fright // Tergrid's Lantern, Urborg Syphon-Mage, Vampire Nighthawk

**Planeswalkers (1).** Liliana of the Veil

**Enchantments (5).** Bitterblossom, Faith of the Devoted, Feast of Sanity, Necropotence, Zombie Infestation

**Artifacts (14).** Arcane Signet, Cryptcaller Chariot, Jet Medallion, Lightning Greaves, Mana Vault, Mask of Memory, Mox Diamond, Skullclamp, Smuggler's Copter, Sol Ring, Sword of Feast and Famine, Sword of Light and Shadow, The One Ring, Zephyr Boots

**Sorceries (8).** Bone Shards, Dark Deal, Delirium Skeins, Demonic Tutor, Feed the Swarm, Imperial Seal, Night's Whisper, Sign in Blood

**Instants (10).** Baleful Mastery, Bitter Triumph, Dark Withering, Dismember, Fell the Profane // Fell Mire, Go for the Throat, Hero's Downfall, Infernal Grasp, Terror, Vampiric Tutor

## Import list (100)

```
1 Aclazotz, Deepest Betrayal // Temple of the Dead
1 Arcane Signet
1 Archfiend of Ifnir
1 Asylum Visitor
1 Baleful Mastery
1 Barren Moor
1 Bitter Triumph
1 Bitterbloom Bearer
1 Bitterblossom
1 Bloodline Keeper // Lord of Lineage
1 Bog Witch
1 Bone Miser
1 Bone Shards
1 Cabal Coffers
1 Castle Locthwain
1 Changeling Outcast
1 Containment Construct
1 Cryptcaller Chariot
1 Dark Deal
1 Dark Withering
1 Delirium Skeins
1 Demonic Tutor
1 Desert of the Glorified
1 Dismember
1 Doom Whisperer
1 Drana, Liberator of Malakir
1 Faith of the Devoted
1 Falkenrath Noble
1 Feast of Sanity
1 Feed the Swarm
1 Fell the Profane // Fell Mire
1 Gix, Yawgmoth Praetor
1 Go for the Throat
1 Gonti, Lord of Luxury
1 Gray Merchant of Asphodel
1 Hero's Downfall
1 Hypnotic Specter
1 Imperial Seal
1 Infernal Grasp
1 Jet Medallion
1 Kitchen Imp
1 Lightning Greaves
1 Liliana of the Veil
1 Mana Vault
1 Mask of Memory
1 Massacre Wurm
1 Mirkwood Bats
1 Moonstone, Harsh Mistress
1 Mox Diamond
1 Necropotence
1 Night's Whisper
1 Noxious Gearhulk
1 Orcish Bowmasters
1 Polluted Mire
1 Rankle, Master of Pranks
1 Ravenous Chupacabra
1 Reassembling Skeleton
1 Sign in Blood
1 Skullclamp
1 Smuggler's Copter
1 Sol Ring
1 Sword of Feast and Famine
1 Sword of Light and Shadow
1 Takenuma, Abandoned Mire
1 Tergrid, God of Fright // Tergrid's Lantern
1 Terror
1 The One Ring
1 Urborg Syphon-Mage
1 Urborg, Tomb of Yawgmoth
1 Vampire Nighthawk
1 Vampiric Tutor
1 Zephyr Boots
1 Zombie Infestation
27 Swamp
```
