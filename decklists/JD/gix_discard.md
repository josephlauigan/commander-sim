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
    order Necropotence's trigger to resolve last, or the card is gone before they find it. Liliana, the Last Hope's -2
    then finds only creatures that died or were milled, never ones you discarded.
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
- **Support, card advantage and recursion (2):** Gonti, Lord of Luxury and Liliana, the Last Hope.
  - **Gonti** ({2}{B}{B}, 2/3 deathtouch). When it enters, look at the top four cards of target opponent's library, exile
    one face down and put the rest on the bottom in a random order; you may cast the exiled card for as long as it stays
    exiled, with mana of any type. A deathtouch blocker that also takes the best of four cards from one opponent (any
    nonland card of the four is castable with black mana, whatever its colour; a land cannot be cast from Gonti's exile).
  - **Liliana, the Last Hope** ({1}{B}{B}, loyalty 3). +1: up to one target creature gets -2/-1 until your next turn, which
    kills an X/1 (the one-toughness creatures listed under Orcish Bowmasters, a 1/1 Vampire or Goblin token) and shrinks a
    first-striker or an attacker for a turn. -2: mill two cards, then you may return a creature card from your graveyard to
    your hand: a creature that died, one that was milled, or a discarded one when Necropotence is not out (it exiles
    each discard). -7: an emblem that makes Zombies every end step. Her +1 and -2 give the deck cheap removal for small
    creatures and a way to return an Archfiend of Ifnir, Bone Miser, Tergrid or Priest of Gix that died or was milled; she
    discards nothing, so no payoff triggers off her, and she survives a creature sweeper. Play her on turn 3 or 4 and +1
    a creature that would block or race, or -2 when a creature in the graveyard is worth a card. She is weak under
    Necropotence (nothing discarded is left to return), against Rest in Peace and Bojuka Bog (graveyards exiled) and
    against Dauthi Voidwalker (your milled and dead cards go to exile).
- **Backup, small evasive (3):** Changeling Outcast, Bitterblossom, Bitterbloom Bearer. Cheap evasive pieces (an
  unblockable 1/1; Bitterblossom and Bitterbloom Bearer each cost 1 life and make a 1/1 flying Faerie every upkeep) that
  connect early for Gix's draw, carry equipment and crew Smuggler's Copter.
- **Backup, mid evasive (6):** Vampire Nighthawk, Hypnotic Specter, Drana, Liberator of Malakir, Rankle, Master of Pranks,
  Bloodline Keeper, Falkenrath Noble. Fliers that win the race and feed the table's
  discards: Hypnotic Specter and Rankle make opponents discard, Nighthawk and Noble gain life, Bloodline Keeper makes a flying Vampire each turn,
  and Drana puts a counter on each attacker.
- **Backup, big evasive and Skullclamp (3):** Aclazotz, Deepest Betrayal, Doom Whisperer, Skullclamp. Two
  4/4-to-6/6 fliers (Aclazotz makes each opponent discard when it attacks and returns as a land when it dies; Archfiend of
  Ifnir, a third big flier, is counted with the payoffs) and Skullclamp, which draws two for each creature that dies (it
  gives +1/-1, so a Faerie token or a Skeleton dies when equipped).
- **Support, mana (5):** Sol Ring, Priest of Yawgmoth, Priest of Gix, Mana Vault, Mox Diamond. Acceleration for the
  three-drops and the seven-mana ability. Mox Diamond is also a one-shot discard of a land.
  - **Priest of Yawgmoth** ({1}{B}, 1/2; {T}, sacrifice an artifact: add {B} for each point of the sacrificed
    artifact's mana value) is a burst, not steady ramp: sacrificing Sol Ring or Mana Vault nets you one {B} and costs the
    mana they make every turn. Sacrifice the big ones (Cryptcaller Chariot or The One Ring, 4; Noxious Gearhulk, 6; Beast of
    Burden, 6; Sword of Feast and Famine, 3) toward the seven mana of Gix's ability, or sacrifice any artifact in response
    to removal aimed at it.
  - **Priest of Gix** ({2}{B}, 2/1). When it enters, add {B}{B}{B}. That is a triggered ability, not a mana ability: it goes
    on the stack and the mana is added when it resolves, so cast Priest in a main phase with a black card ready to spend
    it on, because unspent mana empties at the end of the phase.
  - **Turn 3:** three lands pay for Priest and its {B}{B}{B} pays for a second three-drop the same turn: Gix, Necropotence,
    Liliana, the Last Hope, Faith of the Devoted, Bog Witch, Urborg Syphon-Mage, Hypnotic Specter or Vampire Nighthawk.
  - **The ability turn:** Priest is free. Three lands pay for it, and its {B}{B}{B} plus four more lands pay for Gix's
    {4}{B}{B}{B}, so seven lands make a 2/1 body and the discard.
  - **A spare Priest is a creature card to discard:** Bone Miser turns it into a Zombie, Liliana, the Last Hope's -2 returns
    it (not under Necropotence), and Skullclamp on the 2/1 (it becomes 3/0) draws two cards. Its {B} also adds to the
    devotion Gray Merchant counts.
- **Support, removal (10):** Infernal Grasp, Bitter Triumph, Feed the Swarm, Hero's Downfall, Baleful
  Mastery, Dismember, Ravenous Chupacabra, Terror, Noxious Gearhulk, Massacre Wurm. Spot removal for the creature that
  would block or race (Bitter Triumph discards as a cost), and Massacre Wurm as a one-sided sweeper of small creatures.
  Baleful Mastery's alternative cost gives an opponent a card, which Orcish Bowmasters punishes.
- **Support, tutors and card flow (7):** Demonic Tutor, Vampiric Tutor, Imperial Seal, Necropotence, The One Ring,
  Dark Confidant, Sign in Blood. Find the missing engine piece and refill the hand the outlets empty. Necropotence
  turns life into cards and exiles each discarded card (see the rulings). Dark Confidant ({1}{B}, 2/1) reveals the top
  card of your library at each upkeep and puts it into your hand, and you lose life equal to its mana value: about 2 a turn
  on average, and 6 for Massacre Wurm, Noxious Gearhulk, Dark Withering or Beast of Burden. It is not a draw, so Sheoldred,
  Consecrated Sphinx and Narset do not see it. It puts a card you tutored to the top into your hand at upkeep, in time to cast it this turn, for life equal to its mana value
  (under Necropotence that card would wait for the end step and cost 1 life). Put Skullclamp on it (it dies
  and draws two) when the life it costs is too much.
- **Tutor body (1):** Varragoth, Bloodsky Sire ({2}{B}, 2/3 deathtouch). Boast {1}{B}: target player searches their library
  for a card, then shuffles and puts that card on top; it can be activated only if Varragoth attacked this turn, and
  once each turn. Aim it at yourself: it is a second Vampiric Tutor that costs {1}{B} and an attack in place of a life
  payment. He attacks as a ground creature with no evasion, but deathtouch makes a blocker pay for stopping him, and the
  boast can be activated as soon as he is declared an attacker, before blockers, so it does not wait for him to survive
  combat. A creature that enters attacking (a token put onto the battlefield attacking) did not attack and cannot
  boast, and extra combats add no extra activation. He needs to attack, so cheap removal for the one blocker that would
  stop him matters, and Lightning Greaves (haste) lets him boast the turn he lands. See "What to tutor for" for what to
  find and how the card reaches the hand.
- **Support, other (5):** Sword of Feast and Famine, Orcish Bowmasters, Gray Merchant of Asphodel, Lightning Greaves,
  Beast of Burden. The Sword makes a creature a threat (+2/+2, protection from black and green, a discard and an untap of
  your lands on a hit); Bowmasters punishes the draws the table makes; Gray Merchant drains for the devotion the engine
  builds; Greaves protects Gix from targeted removal. Beast of Burden ({6}, an artifact creature with no other abilities) has power and toughness each equal to the number
  of creatures on the battlefield, yours and theirs: Faeries, Zombies and Skeletons grow it, and a board wipe or your own
  Massacre Wurm and Archfiend of Ifnir shrink it. It does not fly, so it does not connect for Gix's draw through blockers; use
  it as a blocker and a threat on a board with many creatures, or sacrifice it to Priest of Yawgmoth for {B}{B}{B}{B}{B}{B}.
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
   from Nighthawk, Falkenrath Noble and Aclazotz pays for it. Tergrid takes what the
   opponents discard or sacrifice on the way.

### Game plan

1. **Turns 1-2: mana and the cheapest pieces.** Sol Ring, Mox Diamond (discarding a spare land), Changeling Outcast,
   Bitterblossom, Reassembling Skeleton, Zombie Infestation, a cycling land. Bog Witch and Urborg Syphon-Mage are three-drops that
   discard from turn 4 on curve, so the first discards come from Zombie Infestation, the cycling lands and Mox Diamond. Hold Delirium Skeins and Dark Deal until the payoffs or Tergrid are out: they discard your own cards too.
2. **Turn 3: Gix, or an engine piece and a payoff.** Gix on curve starts the draw trigger; Bog Witch, Urborg Syphon-Mage, Liliana of the Veil,
   Faith of the Devoted and Containment Construct are the cheap payoffs and outlets. Priest of Gix makes it two of them:
   cast Priest first and spend its {B}{B}{B} on the second three-drop in the same main phase. Liliana, the Last Hope
   comes down on turn 3 or 4 and uses her +1 on the creature that would block or race.
3. **Turns 4-5: the payoffs and the backup.** Archfiend of Ifnir, Bone Miser, Tergrid, Cryptcaller Chariot, Gonti (a deathtouch
   blocker that takes a card from an opponent's top four); the mid evasive creatures, Varragoth (attack, then boast) and an Equipment; removal for the blocker that would stop the evasive damage.
4. **Turn 7: Gix's ability,** discarding the cards the hand can spare. Bog Witch with Bone Miser out gets there
   earlier: a land discarded to Bog Witch makes {B}{B}{B}{B}{B} for {B}.
5. **Order the triggers.** When the discard triggers several payoffs, put Necropotence's trigger on the stack first so it
   resolves last; pay Faith of the Devoted's {1} for each trigger you can afford.
6. **Keep life above the table's reach.** Gix, Necropotence, Vampiric Tutor, Imperial Seal, The One Ring, Mana Vault,
   Bitterblossom, Dark Confidant (every upkeep), Sign in Blood, Bitter Triumph and Dismember all cost life; Vampire
   Nighthawk, Falkenrath Noble, Aclazotz, Feast of Sanity, Faith of the Devoted and Gray Merchant gain it.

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
- **Vampiric Tutor, Imperial Seal and Varragoth's boast put the card on top of the library:** with Necropotence out you
  skip your draw step, so pay 1 life to take it. Dark Confidant's upkeep reveal puts that card into your hand at upkeep, in time to cast it
  this turn, and you lose life equal to its mana value instead of 1.
- **Varragoth, Bloodsky Sire ({1}{B} boast, once he has attacked):** the same targets as above, aimed at yourself. The
  card goes on top, so you have it at your next draw step, or sooner from any other draw: Gix's combat-damage draw (an
  evasive creature that connects in the same combat), a cycled land (Barren Moor, Polluted Mire, Desert of the
  Glorified), Sign in Blood, Bone Miser (a discarded noncreature, nonland card draws one), Skullclamp,
  The One Ring, Castle Locthwain, or a loot from Smuggler's Copter, Mask of Memory or Zephyr Boots. Necropotence's skipped
  draw step is the same trap as with Vampiric Tutor. Boast in the declare attackers step, once you know which of the
  tutor's targets the turn needs.

### Protecting the engine

- **The non-creature engine survives a sweeper:** Faith of the Devoted, Feast of Sanity, Bitterblossom, Necropotence, The
  One Ring, Zombie Infestation, Cryptcaller Chariot (a Vehicle) and the two Lilianas stay. Aclazotz returns as a land, Skullclamp turns the
  deaths into cards, and Gix returns from the command zone.
- **Lightning Greaves** gives Gix shroud (against targeted removal only; it does not stop a wipe) and haste for the attack.
- **Archfiend and Massacre Wurm are the deck's own sweepers,** both one-sided: cast them before the table's board gets large.
- **Keep removal for the creature that stops the evasive damage or races, or that would block Varragoth;** Infernal Grasp,
  Terror and Hero's Downfall are cheap enough to hold up with an outlet.

### Interaction on opponents' turns

The discard engine runs on your own turn, but most of the removal and several engine pieces work at instant speed. On a turn where there is nothing worth casting at sorcery speed, leave mana up for these.

- **Removal, cheapest first:**
  - **Infernal Grasp** ({1}{B}, instant): destroy target creature, and you lose 2 life. The default answer for a commander or a creature that wins the game; it hits every colour and artifacts.
  - **Terror** ({1}{B}, instant): destroy target nonartifact, nonblack creature. It is live against Chulane, Krenko, Kinnan, Miirym and Urza; against Edgar, Prosper, Yuriko, Yawgmoth and Zur it only hits their non-black creatures.
  - **Bitter Triumph** ({1}{B}, instant): destroy target creature or planeswalker; as an additional cost, discard a card or pay 3 life. Discard Kitchen Imp, Asylum Visitor or Dark Withering (each is cast for its madness cost, which makes the discard free) or a spare land, so that every payoff triggers. Pay the life only when the hand has nothing to spare.
  - **Hero's Downfall** ({1}{B}{B}, instant) and **Fell the Profane** ({2}{B}{B}, instant): destroy target creature or planeswalker. These are the answers to Oko, Narset, Tezzeret and Liliana, Dreadhorde General. Fell the Profane is also a land (Fell Mire), so keep it in hand late as a spell.
  - **Baleful Mastery** ({3}{B}, or {1}{B} if an opponent draws a card): exile target creature or planeswalker. Exile is the answer to creatures that come back from the graveyard (Bloodghast, Gravecrawler, Earthquake Dragon). With Orcish Bowmasters on the battlefield, the card the opponent draws outside their draw step makes it deal 1 damage to any target.
  - **Dismember** ({1}{B/P}{B/P}, instant): target creature gets -5/-5. With {B} available it costs {1}{B}{B}; tapped out it costs {1} and 4 life. It also kills an indestructible creature of toughness 5 or less.
  - **Dark Withering** ({4}{B}{B}, instant): destroy target nonblack creature. At six mana it is rarely cast from the hand. The use is the discard: Bitter Triumph's cost, Zombie Infestation, Bog Witch or Urborg Syphon-Mage puts it in exile, and it is cast for {B}.
  - **Sorcery speed only:** Feed the Swarm (creature or enchantment, you lose life equal to its mana value), Bone Shards, Ravenous Chupacabra, Noxious Gearhulk, Massacre Wurm, Liliana of the Veil's -2 and Liliana, the Last Hope's +1 and -2. Plan these for your own turn.
- **Flash and instant-speed creatures:**
  - **Orcish Bowmasters** ({1}{B}, flash): when it enters, 1 damage to any target, then amass Orcs 1. It also triggers on every card an opponent draws except the first in their draw step. Cast it in the declare attackers step on a 1-toughness attacker, on a mana creature in their end step, after the table has tapped out, or with a draw trigger of theirs on the stack (Rhystic Study, Mystic Remora, Consecrated Sphinx) so that the draw pings. One-toughness targets in the tier lists: Birds of Paradise, Elvish Mystic, Llanowar Elves, Fyndhorn Elves, Lotus Cobra, Faerie Seer, Spectral Sailor, Esper Sentinel, Bloodghast, Gravecrawler, Zulaport Cutthroat.
  - **Bitterbloom Bearer** ({B}{B}, flash, 1/1 flying): a flying blocker, or cast it in an opponent's end step so that the first Faerie arrives in your next upkeep and the Bearer can attack that turn.
  - **Zombie Infestation** (discard two cards, no mana): a 2/2 Zombie at instant speed. Make it after attackers are declared to put a blocker in front of a ground attacker; with Cryptcaller Chariot the two discards make two more tapped Zombies.
  - **Smuggler's Copter** ({2}, crew 1): crew it on their turn with any creature of power 1 or more (Changeling Outcast cannot block but can crew) for a 3/3 flying blocker that loots when it blocks.
  - **Bloodline Keeper** ({T}: a 2/2 flying Vampire): activate it in the opponent's end step, so the token can attack on your turn and the Keeper untaps in your untap step. Keep the Keeper untapped as a blocker until then.
- **Instant-speed discards:**
  - **Cycling lands:** Barren Moor ({B}), Desert of the Glorified ({1}{B}) and Polluted Mire ({2}) cycle at instant speed. In the opponent's end step, spend spare mana on a cycle: each one triggers Archfiend of Ifnir, Faith of the Devoted, Feast of Sanity and Bone Miser. Takenuma, Abandoned Mire's channel ({3}{B}) works the same way and returns a creature or planeswalker from the graveyard.
  - **Urborg Syphon-Mage** ({2}{B}, {T}, discard a card: each other player loses 2 life and you gain the life lost): use it in the opponent's end step so it untaps in your untap step, or in response to removal aimed at it.
  - **Bog Witch** ({B}, {T}, discard a card: {B}{B}{B}): a mana ability that turns one untapped land and a card into {B}{B}{B}, enough for Hero's Downfall at instant speed.
  - **Reassembling Skeleton** ({1}{B}: return it from the graveyard to the battlefield tapped): chump block with it, then return it in the end step so it untaps for your turn; it is also the card to discard to an outlet.
  - **Moonstone, Harsh Mistress** lets you play a discarded card until the end of your next turn, so a discard in the opponent's end step is playable on your turn. **Containment Construct** only allows the card this turn: keep its discards for your own turn.
- **Lightning Greaves** (equip {0}) attaches only on your turn, like every Equipment, so it cannot be attached in response to a removal spell: put it on Gix before you pass the turn if the table has targeted removal.
- **What to hold:** from turn 3, keep {1}{B} up for a two-mana removal spell when the table has a commander or engine creature you must answer and your hand has no better play. Keep {1}{B}{B} (or Bowmasters' {1}{B}) up when the table has a planeswalker or a mana creature that matters. Spend everything on the engine on a turn where no answer is needed.

### Matchups (Tiers 4 and 5)

Your tiers are t4 (Chulane, Edgar Markov, Krenko, Prosper, Yuriko) and t5 (Kinnan, Miirym, Urza, Yawgmoth, Zur). The notes below are what each commander and list does and the answer in this deck.

**Against every table**

- **Counterspell decks** (Counterspell is in six of the ten lists: Chulane, Yuriko, Kinnan, Miirym, Urza, Zur; Mana Drain in four, Force of Will in four, Fierce Guardianship in six, Rhystic Study in six): cast the cheap engine piece first as bait, and keep Hypnotic Specter, Rankle, Liliana of the Veil, Delirium Skeins and Dark Deal for the turn the hand is full of counters. Cast Orcish Bowmasters and Bitterbloom Bearer after they tap out. Pay {1} for Rhystic Study when the spell matters.
- **Sweepers** (Toxic Deluge in Prosper, Yawgmoth and Zur; Blasphemous Act in Krenko, Prosper and Miirym; Damnation in Yawgmoth; Supreme Verdict and Winds of Rath in Zur; Damn and Ruinous Ultimatum in Edgar): hold creatures that are not needed, and rely on Faith of the Devoted, Feast of Sanity, Bitterblossom, Necropotence, Zombie Infestation and Cryptcaller Chariot, which survive a creature sweeper (Ruinous Ultimatum destroys them too).
- **Dauthi Voidwalker** (Prosper, Yuriko, Yawgmoth): while it is out, every card of yours that would go to the graveyard goes to exile with a void counter, and its controller can sacrifice it to play one of those cards for free. Discard only cards you can afford to give (a land, Reassembling Skeleton), and kill it (Infernal Grasp, Hero's Downfall, Bitter Triumph; Terror cannot, it is black).
- **Opposition Agent** (Prosper, Zur; flash, {2}{B}): while an opponent searches their library, its controller takes the card. Cast Demonic Tutor, Vampiric Tutor and Imperial Seal, and boast with Varragoth, only when the Agent is dead and they do not have {2}{B} open to flash it in.

**Tier 4**

- **Chulane, Teller of Tales** (Bant creatures, Aluren and counters):
  - Their plan: Chulane draws a card for every creature spell they cast. Aluren lets any player cast creature spells with mana value 3 or less for free and with flash, so a chain of cheap creatures draws the library out. Thassa's Oracle and Laboratory Maniac win on an empty library; Finale of Devastation and Craterhoof Behemoth finish on the board. Worldly Tutor, Eladamri's Call and Enlightened Tutor find the pieces; Counterspell, Fierce Guardianship, Swan Song and Dovin's Veto stop yours.
  - Your plan: take the hand first (Hypnotic Specter, Rankle, Liliana of the Veil), because their tutors and counters are in it. While Chulane is out, every creature spell they cast draws a card outside their draw step, so Orcish Bowmasters pings once for each one. Aluren works for you too: with it out, Gix (still paying his commander tax), Bog Witch, Urborg Syphon-Mage, Vampire Nighthawk and Hypnotic Specter cost nothing and have flash. Feed the Swarm destroys it (you lose 4 life).
  - Cards that matter: Terror (their creatures are nonblack), Feed the Swarm, Orcish Bowmasters. Kill these first: Drannith Magistrate (you cannot cast spells from anywhere but your hand, so madness, Moonstone, Containment Construct, Gonti's card and Gix's ability cast nothing; lands still play), Grand Abolisher (on their turn you cannot cast spells or activate artifact, creature or enchantment abilities; cycling still works) and Aven Mindcensor (flash: your tutors and Varragoth's boast look at only the top four cards).
- **Edgar Markov** (Mardu Vampires and a drain loop):
  - Their plan: Edgar's eminence makes a 1/1 Vampire each time they cast another Vampire spell, from the command zone. The loop is Exquisite Blood or Bloodthirsty Conqueror (whenever an opponent loses life, they gain that much) with Sanguine Bond or Vito, Thorn of the Dusk Rose (whenever they gain life, an opponent loses that much): once both halves are out, any life you lose is the loop, and Blood Artist and Vengeful Bloodwitch add drains. Their sweepers are Damn and Ruinous Ultimatum; Teferi's Protection stops your drains and your attackers' damage for a turn.
  - Your plan: do not pay life when one half of the loop is on the battlefield: decline Gix's draw, do not cast Vampiric Tutor, Imperial Seal or Sign in Blood, put Skullclamp on Dark Confidant (its upkeep loss is mandatory), pay Bitter Triumph with a discard and Dismember with {B}. Break the loop with Feed the Swarm on Exquisite Blood or Sanguine Bond (the life you lose to Feed the Swarm is paid after the permanent is gone), or with creature removal on Bloodthirsty Conqueror or Vito. Archfiend of Ifnir and Massacre Wurm clear the 1/1 Vampire tokens, and Liliana, the Last Hope's +1 kills one of them each turn or takes 2 power off an attacking Vampire.
  - Cards that matter: Feed the Swarm, Liliana, the Last Hope, Archfiend of Ifnir, Massacre Wurm, Infernal Grasp, Hero's Downfall. Terror and Dark Withering cannot target Edgar or their black Vampires. Bojuka Bog exiles your graveyard (Reassembling Skeleton).
- **Krenko, Mob Boss** (mono-red Goblin tokens):
  - Their plan: Krenko ({T}: create a 1/1 red Goblin for each Goblin they control) doubles the army each turn; Goblin Bombardment (sacrifice a creature: 1 damage to any target), Impact Tremors, Purphoros, Siege-Gang Commander, Goblin Chieftain, Coat of Arms and Kiki-Jiki turn the tokens into damage. Blasphemous Act and Vandalblast (artifacts) are their answers; Blood Moon makes your nonbasic lands Mountains (on the battlefield they tap only for {R}; the cycling lands still cycle from your hand), and the 27 Swamps are not affected.
  - Your plan: kill Krenko before its first activation (Terror, Infernal Grasp). It cannot tap the turn it enters, so an answer on your own turn is in time, unless they equip it with Lightning Greaves (haste and shroud): kill it in response to the equip. Archfiend of Ifnir kills the tokens a counter at a time, and every discard is another counter; Massacre Wurm kills all the 1/1 tokens and costs their controller 2 life for each one; Falkenrath Noble drains for each death. Goblin Bombardment shoots your X/1 creatures (Faerie tokens, Changeling Outcast, Orcish Bowmasters).
  - Cards that matter: Archfiend of Ifnir, Massacre Wurm, Falkenrath Noble, Terror, Orcish Bowmasters and Liliana, the Last Hope's +1 (each kills a token).
- **Prosper, Tome-Bound** (Rakdos exile and Treasure):
  - Their plan: Prosper makes a Treasure each time they play a card from exile; Ob Nixilis, Captive Kingpin grows and exiles a card each time you lose exactly 1 life; Opposition Agent takes your tutor targets; Dauthi Voidwalker exiles your discards; Aetherflux Reservoir (pay 50 life: 50 damage to any target), Bolas's Citadel and Underworld Breach finish; Toxic Deluge, Blasphemous Act and Delayed Blast Fireball (2 damage to each of your creatures, 5 when cast from exile, foretold or from Prosper) sweep.
  - Your plan: kill Ob Nixilis before you pay 1 life again (Gix's draw, Necropotence, Bitterblossom and Bitterbloom Bearer each cost exactly 1 life, and a Dark Confidant reveal of mana value 1 costs it too: Skullclamp the Confidant), then the Agent and the Voidwalker as soon as they land. Against a sweeper deck keep the non-creature engine and the Zombie tokens as your board; Delayed Blast Fireball kills Faerie tokens and other small creatures in one cast.
  - Cards that matter: Infernal Grasp, Hero's Downfall (Terror cannot hit Prosper, Ob Nixilis, the Agent or the Voidwalker: they are black), Bitterblossom, Zombie Infestation, Faith of the Devoted.
- **Yuriko, the Tiger's Shadow** (Dimir ninjas):
  - Their plan: cheap evasive attackers (Faerie Seer, Spectral Sailor, Ornithopter) then ninjutsu (Yuriko from the command zone for {U}{B}, Ninja of the Deep Hours, Mistblade Shinobi, Skullsnatcher): each Ninja that connects reveals their top card and you lose life equal to its mana value. Counterspell, Force of Will, Fierce Guardianship, Flare of Denial, Misdirection and An Offer You Can't Refuse protect it; Cyclonic Rift, Rhystic Study and Mystic Remora slow you down.
  - Your plan: ninjutsu needs an unblocked attacker, so kill the attacker in the declare attackers step (Orcish Bowmasters kills Faerie Seer and Spectral Sailor) or keep fliers untapped to block them: Vampire Nighthawk, Bitterbloom Bearer, Bitterblossom Faeries, Falkenrath Noble. Keep life high: Nighthawk and Gray Merchant gain it. Bait the counters with a cheap engine piece before the payoff.
  - Cards that matter: Orcish Bowmasters, Vampire Nighthawk, Infernal Grasp, Hero's Downfall. Terror cannot hit Yuriko, Satoru, Skullsnatcher or Dauthi Voidwalker.

**Tier 5**

- **Kinnan, Bonder Prodigy** (Simic mana combo and counters):
  - Their plan: whenever they tap a nonland permanent for mana, Kinnan adds one more mana of a type it produced; Basalt Monolith (it taps for {C}{C}{C} and untaps for {3}) then makes colourless mana without end, which is lethal through Walking Ballista. Hullbreaker Horror (flash, cannot be countered) and Tidespout Tyrant bounce your spells and permanents whenever they cast a spell. Consecrated Sphinx draws them two cards whenever you draw. Force of Will, Mana Drain, Counterspell, Force of Negation, Pact of Negation, Flusterstorm and Fierce Guardianship protect the turn; Cyclonic Rift and Spellskite answer yours.
  - Your plan: kill Kinnan and their mana creatures early (Orcish Bowmasters kills Birds of Paradise, Elvish Mystic, Llanowar Elves and Fyndhorn Elves). With Kinnan out, hold {1}{B} on their turn. Take their hand before the combo turn (Hypnotic Specter, Rankle, Liliana of the Veil, Delirium Skeins), and do not draw into Consecrated Sphinx: decline Gix's draw and skip Sign in Blood until it is dead (Dark Confidant is not a draw, so Sphinx does not see it).
  - Cards that matter: Infernal Grasp, Terror (not Walking Ballista or Spellskite), Orcish Bowmasters, Liliana, the Last Hope (her +1 kills a mana creature with 1 toughness), Hypnotic Specter, Rankle, Liliana of the Veil.
- **Miirym, Sentinel Wyrm** (Temur Dragons):
  - Their plan: Miirym (flying, ward {2}) makes a token copy of each nontoken Dragon that enters under their control. The Dragons: Terror of the Peaks (damage equal to the power of each other creature that enters), Goldspan Dragon, Old Gnawbone, Thrakkus the Butcher, Scourge of Valkas (damage when a Dragon enters; Dragon Tempest, an enchantment, does the same). Sarkhan, Soul Aflame makes Dragon spells cost {1} less and Dracogenesis lets them cast Dragons free. Mana Drain, Counterspell and Fierce Guardianship protect it; Blasphemous Act sweeps.
  - Your plan: kill Miirym before the next Dragon is cast (killing it in response to the copy trigger does not stop that copy); pay {2} extra for ward. Most of their Dragons fly, so your fliers are the board: Vampire Nighthawk (deathtouch), Doom Whisperer, Aclazotz, Drana and Bloodline Keeper's tokens. Every spell that targets Terror of the Peaks costs you 3 more life; pay Dismember with {B}{B}, not life, when it is the target.
  - Cards that matter: Terror, Infernal Grasp, Dismember, Vampire Nighthawk, Doom Whisperer.
- **Urza, Lord High Artificer** (mono-blue artifacts and counters):
  - Their plan: Urza makes a Construct token that grows with each artifact; Isochron Scepter holding Dramatic Reversal untaps their mana rocks each time it is used, which makes mana without end with enough of them; Mystic Forge, Tezzeret the Seeker, Sai, Master Thopterist and Padeem add card flow; Winter Orb, Static Orb and Back to Basics limit your untaps; Narset, Parter of Veils stops you drawing more than one card each turn, which blanks Gix's draw, Bone Miser, Skullclamp and Sign in Blood (Necropotence and Dark Confidant are not draws and still work). Mana Drain, Force of Will, Force of Negation, Counterspell and Pact of Negation cover the turn; Windfall makes each player discard their hand.
  - Your plan: kill Narset (Hero's Downfall, Bitter Triumph, Fell the Profane, or attack her) before the draw payoffs matter. Under Winter Orb or Static Orb, spend your few untaps on the cheapest engine pieces and use Zombie Infestation, which needs no mana. Windfall triggers every payoff once for each card in your hand.
  - Cards that matter: Hero's Downfall, Infernal Grasp (it hits the artifact Construct and Walking Ballista), Orcish Bowmasters (kills a Thopter), Archfiend of Ifnir. Terror cannot hit their artifact creatures but kills Urza, Padeem and Sai.
- **Yawgmoth, Thran Physician** (mono-black aristocrats):
  - Their plan: Yawgmoth (protection from Humans; pay 1 life and sacrifice another creature: a -1/-1 counter and a card) with Bloodghast, Gravecrawler, Blood Artist, Zulaport Cutthroat and Grave Pact (whenever a creature they control dies, each other player sacrifices a creature of their choice). Sheoldred, the Apocalypse makes each card you draw cost 2 life. Yawgmoth's counters kill your 1/1 Faeries and the 2/1 Dark Confidant. The Meathook Massacre, Toxic Deluge and Damnation sweep; Orcish Bowmasters (their own) pings the extra cards you draw; Dauthi Voidwalker and Bojuka Bog hit your graveyard.
  - Your plan: Terror and Dark Withering are dead here (their creatures are black). Kill Sheoldred at once (Infernal Grasp, Hero's Downfall, Dismember) and decline Gix's draw until she is gone: it costs 1 life plus 2. Keep a Zombie or Faerie token on the battlefield for Grave Pact, and destroy Grave Pact with Feed the Swarm before Massacre Wurm or Archfiend of Ifnir kills a row of their creatures. Archfiend's counters kill their 2/1 Bloodghast and Gravecrawler, but both return (landfall, or cast from the graveyard while they control a Zombie), so exile them with Baleful Mastery.
  - Cards that matter: Infernal Grasp, Hero's Downfall, Baleful Mastery, Feed the Swarm, Archfiend of Ifnir, Gray Merchant of Asphodel.
- **Zur the Enchanter** (Esper enchantment control):
  - Their plan: each time Zur attacks it fetches an enchantment of mana value 3 or less onto the battlefield: Propaganda or Ghostly Prison (a creature cannot attack you unless its controller pays {2}), Rule of Law (each player can cast one spell a turn; Eidolon of Rhetoric is a creature with the same text), Solemnity (no counters: Archfiend's -1/-1 counters and Drana's +1/+1 counters do nothing), Rest in Peace (cards that would go to a graveyard are exiled). Opposition Agent, Narset, Drannith Magistrate and Grand Abolisher attack your plays, and Blind Obedience makes your artifacts and creatures enter tapped (a flash blocker cannot block); Supreme Verdict, Winds of Rath and Toxic Deluge sweep; Mana Drain, Counterspell and Force of Will cover the turn.
  - Your plan: kill Zur (Infernal Grasp, Hero's Downfall, Bitter Triumph; he is 1/4 with flying) before his first attack. Win by drain, not by combat: Faith of the Devoted, Feast of Sanity, Urborg Syphon-Mage and Gray Merchant need no attack. Feed the Swarm is your only enchantment removal: take Solemnity if Archfiend is the plan, Rule of Law if you need two spells a turn, Propaganda otherwise. Under Rest in Peace, discards are exiled: Moonstone, Containment Construct, Tergrid and Reassembling Skeleton get nothing, but madness and the payoffs still trigger.
  - Cards that matter: Feed the Swarm, Infernal Grasp, Hero's Downfall, Faith of the Devoted, Feast of Sanity, Urborg Syphon-Mage, Gray Merchant of Asphodel.

### Common mistakes

1. Casting Delirium Skeins or Dark Deal before a payoff or Tergrid is on the battlefield: you discard your own cards for nothing. Cast them once Archfiend of Ifnir, Bone Miser or Faith of the Devoted is out.
2. Playing a cycling land (Barren Moor, Polluted Mire, Desert of the Glorified) as a land when the hand already holds enough lands: it enters tapped and a cycle is a discard that triggers the payoffs.
3. Letting Necropotence's trigger resolve before Moonstone, Harsh Mistress or Containment Construct finds the discarded card: put Necropotence's trigger on the stack first.
4. Paying 1 life for Gix's draw, or casting a life-cost spell, when the table has Sheoldred, Exquisite Blood, Bloodthirsty Conqueror, Consecrated Sphinx or Ob Nixilis, Captive Kingpin: each turns your life or your draws into their gain. Dark Confidant's upkeep loss is mandatory, so with one half of the Exquisite Blood loop out, Skullclamp it; a reveal of mana value 1 also triggers Ob Nixilis.
5. Casting Demonic Tutor, Vampiric Tutor or Imperial Seal, or boasting with Varragoth, with Opposition Agent on the battlefield, or into {2}{B} open against Prosper or Zur (it has flash).
6. Discarding your best card to an outlet while Dauthi Voidwalker is out: it goes to exile and they can play it for free.
7. Aiming Terror at a black or artifact creature (Walking Ballista, Baleful Strix, Esper Sentinel, Spellskite, Ornithopter), or Dark Withering at a black creature.
8. Casting Orcish Bowmasters in your main phase for nothing: its ping and its flash are the point. Keep it for a 1-toughness creature, a draw trigger or an open end step.
9. Spending seven mana on Gix's ability for one or two cards when the same mana casts two engine pieces. Use it with a full hand.
10. Casting Dark Withering from the hand for {4}{B}{B}, or discarding it with no {B} open to cast it for its madness cost.
11. Attacking with Gix himself into untapped blockers. Gix is a 3/3 with no evasion: attack with the evasive creatures so that his trigger fires, and give him Lightning Greaves before an attack or a turn where the table has removal.
12. Leaving Lightning Greaves unattached when you pass the turn against a table with targeted removal; it attaches only on your turn.
13. Forgetting Faith of the Devoted's {1}: keep one mana per discard you expect, and order the triggers so that Bone Miser's mana comes first.
14. Equipping Skullclamp to a creature you want to keep. It gives +1/-1, so put it on a 1-toughness body (a Faerie token, Reassembling Skeleton, Changeling Outcast, or Dark Confidant when its life loss is too much) that dies and draws two cards.
15. Sweeping a row of their creatures with Massacre Wurm or Archfiend of Ifnir into Grave Pact with no token on your side: each death makes you sacrifice a creature.
16. Letting life payments pile up (Bitterblossom, Bitterbloom Bearer, Dark Confidant's reveals, Gix's draws, Necropotence, the tutors) against a table that drains: Edgar's loop, Krenko's Impact Tremors and Purphoros, Yawgmoth's Blood Artist and The Meathook Massacre. Count next turn's payments before you spend the life.

## Mana

35 land slots (34 lands and one modal double-faced card): 27 Swamp, Barren Moor, Polluted Mire, Desert of the Glorified,
Urborg, Tomb of Yawgmoth, Cabal Coffers, Takenuma, Abandoned Mire, Castle Locthwain and Fell the Profane // Fell Mire.
Thirty-four lands tap for {B} on their own; Cabal Coffers ({2}, {T}: {B} for each Swamp you control) is the thirty-fifth.
Mox Diamond makes {B} too, so the deck has 35 black sources before Cabal Coffers (Bog Witch turns {B}
and a discarded card into {B}{B}{B}). Sol Ring and Mana Vault make colourless mana only, Priest of Gix adds {B}{B}{B} once, when it enters,
and Priest of Yawgmoth turns a sacrificed artifact into {B} for each point of its mana value.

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
- **Mana value:** the 64 spells average 2.97 (counting Mox Diamond as 0): 1 at 0, 8 at 1, 18 at 2, 16 at 3, 11 at 4, 6 at
  5 and 4 at 6; ten cards cost 5 or more.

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

**Creatures (31).** Aclazotz Deepest Betrayal // Temple of the Dead, Archfiend of Ifnir, Asylum Visitor, Beast of Burden, Bitterbloom Bearer, Bloodline Keeper // Lord of Lineage, Bog Witch, Bone Miser, Changeling Outcast, Containment Construct, Dark Confidant, Doom Whisperer, Drana Liberator of Malakir, Falkenrath Noble, Gonti Lord of Luxury, Gray Merchant of Asphodel, Hypnotic Specter, Kitchen Imp, Massacre Wurm, Moonstone Harsh Mistress, Noxious Gearhulk, Orcish Bowmasters, Priest of Gix, Priest of Yawgmoth, Rankle Master of Pranks, Ravenous Chupacabra, Reassembling Skeleton, Tergrid God of Fright // Tergrid's Lantern, Urborg Syphon-Mage, Vampire Nighthawk, Varragoth Bloodsky Sire

**Planeswalkers (2).** Liliana of the Veil, Liliana the Last Hope

**Enchantments (5).** Bitterblossom, Faith of the Devoted, Feast of Sanity, Necropotence, Zombie Infestation

**Artifacts (11).** Cryptcaller Chariot, Lightning Greaves, Mana Vault, Mask of Memory, Mox Diamond, Skullclamp, Smuggler's Copter, Sol Ring, Sword of Feast and Famine, The One Ring, Zephyr Boots

**Sorceries (7).** Bone Shards, Dark Deal, Delirium Skeins, Demonic Tutor, Feed the Swarm, Imperial Seal, Sign in Blood

**Instants (9).** Baleful Mastery, Bitter Triumph, Dark Withering, Dismember, Fell the Profane // Fell Mire, Hero's Downfall, Infernal Grasp, Terror, Vampiric Tutor

## Import list (100)

```
1 Aclazotz, Deepest Betrayal // Temple of the Dead
1 Archfiend of Ifnir
1 Asylum Visitor
1 Baleful Mastery
1 Barren Moor
1 Beast of Burden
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
1 Dark Confidant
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
1 Gonti, Lord of Luxury
1 Gray Merchant of Asphodel
1 Hero's Downfall
1 Hypnotic Specter
1 Imperial Seal
1 Infernal Grasp
1 Kitchen Imp
1 Lightning Greaves
1 Liliana of the Veil
1 Liliana, the Last Hope
1 Mana Vault
1 Mask of Memory
1 Massacre Wurm
1 Moonstone, Harsh Mistress
1 Mox Diamond
1 Necropotence
1 Noxious Gearhulk
1 Orcish Bowmasters
1 Polluted Mire
1 Priest of Gix
1 Priest of Yawgmoth
1 Rankle, Master of Pranks
1 Ravenous Chupacabra
1 Reassembling Skeleton
1 Sign in Blood
1 Skullclamp
1 Smuggler's Copter
1 Sol Ring
1 Sword of Feast and Famine
1 Takenuma, Abandoned Mire
1 Tergrid, God of Fright // Tergrid's Lantern
1 Terror
1 The One Ring
1 Urborg Syphon-Mage
1 Urborg, Tomb of Yawgmoth
1 Vampire Nighthawk
1 Vampiric Tutor
1 Varragoth, Bloodsky Sire
1 Zephyr Boots
1 Zombie Infestation
27 Swamp
```
