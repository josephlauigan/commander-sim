# Gix, Yawgmoth Praetor — Discard Engine and Sacrifice Aristocrats

**Retired 2026-12-11 (JD).** The deck is dismantled in the four-deck reshuffle: the Gix, Yawgmoth Praetor box became the Mikaeus, the Unhallowed deck (`decklists/JD/mikaeus_aristocrats.md`); its edict and removal cards went to the Thraximundar deck (`decklists/JD/noctis_artifact_recursion.md`). This guide moved here from `decklists/JD/` on 2026-12-11. The `gix` key left the simulator and practice catalog the same day and stays only as a testkit seat of its card code and deck AI (`testkit::retired_decks`), seated with this guide's Import list, which is the deck's last list in `data/decks.json` order (name, identity and card order kept: the tests read it with `include_str!`, so editing or moving this file changes or breaks them). Findings: `documents/audit/retired/gix/FINDINGS.md`; plan file `data/plans/gix.toml` (`retired = true`).


A mono-black deck with two engines that feed each other: every discarded card becomes value, and every dying creature becomes damage.

---

## At a glance

> - **Commander:** Gix, Yawgmoth Praetor ({1}{B}{B}, 3/3 Phyrexian Praetor).
> - **Second engine:** Yawgmoth, Thran Physician ({2}{B}{B}, 2/4 Human Cleric), reached by eight tutors.
> - **Bracket:** 4. Nine Game Changers, no extra turns, no mass land destruction, three infinite combos to name, and one banned card by house rule (Recurring Nightmare).
> - **Discard engine:** cheap outlets (Zombie Infestation, Bog Witch, Urborg Syphon-Mage, the cycling lands) run it early.
>   Gix's own {4}{B}{B}{B} ability is the late sink that discards a whole hand at once.
>   - **Payoffs:** Archfiend of Ifnir (-1/-1 counters on opposing creatures), Bone Miser (Zombies, mana or cards),
>     Cryptcaller Chariot (Zombies), Faith of the Devoted (drain), Containment Construct (play the discarded card).
> - **Sacrifice engine:** free outlets (Viscera Seer, Carrion Feeder, the two Altars, Phyrexian Tower, Priest of Forgotten
>   Gods) sacrifice the fodder that Bitterblossom, Jadar, Reassembling Skeleton, Grave Titan and the Zombies make.
>   - **Payoffs:** Blood Artist, Zulaport Cutthroat, Falkenrath Noble, Susurian Voidborn and Bastion of Remembrance drain
>     for every death.
>   - **Recursion:** Recurring Nightmare sacrifices a fodder creature and returns Grave Titan, Gray Merchant of Asphodel,
>     Massacre Wurm, Mikaeus or Yawgmoth at sorcery speed; it returns to hand as part of the cost, to be recast.
> - **Yawgmoth** is the card the tutors dig for (nine outs). With Mikaeus, the Unhallowed he is an infinite loop.
> - **Backup:** Gix's draw trigger fires on evasive creatures (Hypnotic Specter, Rankle, the Faeries, Mirkwood Bats);
>   Tergrid, God of Fright takes what opponents discard or sacrifice.
> - **Wins:** Archfiend of Ifnir clearing the board, the drain, the Yawgmoth loop, the Stairwell and Monument finish
>   (see "How the deck wins").
> - ⚠️ **Weak to:**
>   - a sweeper that kills the creature payoffs before the outlets are out (the outlets answer it in response);
>   - graveyard hate, which switches off every death payoff and Recurring Nightmare;
>   - a table that races the life this deck pays;
>   - thin instant-speed removal;
>   - a hand of payoffs with no outlet or no fodder.

---

## Strategy

### The commander

**Gix, Yawgmoth Praetor** ({1}{B}{B}, 3/3, Phyrexian Praetor). *Whenever a creature deals combat damage to one of your
opponents, its controller may pay 1 life. If they do, they draw a card. {4}{B}{B}{B}, Discard X cards: Exile the top X
cards of target opponent's library. You may play lands and cast spells from among cards exiled this way without paying
their mana costs.*

- **The draw trigger is symmetric.** It reads "its controller": an opposing creature that hits another opponent draws that
  player a card. Orcish Bowmasters and Rankle's draw mode punish those draws.
- **The ability is a late sink:** seven mana plus X cards from hand, and it plays the top X cards of one opponent's library
  free. The engine does not wait for it: Zombie Infestation, the cycling lands and the cheap payoffs run from turn 2.
  Bog Witch and Urborg Syphon-Mage cost three and discard from the turn after they land (turn 4 on curve, turn 3 after a
  Sol Ring or Mox Diamond).
- **Gix is not a Human,** so he is a loop body for Mikaeus, the Unhallowed (undying). When he dies, leave him in the
  graveyard so undying returns him (with a +1/+1 counter, no commander tax). Otherwise move him to the command zone and
  recast him; tax delays the seven-mana ability a turn each time. Lightning Greaves stops targeted removal, not a sweeper.
- **Rulings that matter for the engine:**
  - **The discard is part of the cost.** Payoff triggers resolve before Gix's ability, so X discards put X counters on each
    opposing creature with Archfiend of Ifnir out before any card is exiled.
  - **Cycling a land is a discard.** Bone Miser's {B}{B} comes from a triggered ability, so it does not refund the cycling
    cost. Archfiend of Ifnir and Faith of the Devoted trigger once per card.
  - **Cryptcaller Chariot triggers once per discard event** and makes that many tapped 2/2 Zombies: X discards to Gix make
    one trigger and X Zombies.
  - **Necropotence exiles every discarded card.** Order its trigger to resolve last, or Containment Construct finds the card
    gone. Exiled cards are lost to graveyard payoffs too: Tombstone Stairwell counts only creature cards still in the
    graveyard, and Liliana, the Last Hope's -2 finds only creatures that died or were milled. Recurring Nightmare finds only
    creatures that died or were milled: a discarded creature card is exiled.
  - **Mox Diamond discards a land instead of entering:** every "whenever you discard" payoff triggers, and Containment
    Construct lets you play that land again.
  - **Mana Vault** deals 1 damage in your draw step while tapped; **The One Ring** costs 1 life per burden counter each
    upkeep.
  - **Lion's Eye Diamond is not in the list:** it empties the hand that Gix's X needs.

### Yawgmoth, Thran Physician: the second engine

**Yawgmoth, Thran Physician** ({2}{B}{B}, 2/4, Human Cleric). *Protection from Humans. Pay 1 life, Sacrifice another
creature: Put a -1/-1 counter on up to one target creature and draw a card. {B}{B}, Discard a card: Proliferate.* Nine outs
reach him (himself and eight tutors; see "What to tutor for"). Lightning Greaves is his only protection from targeted
removal; Recurring Nightmare returns him from the graveyard, at sorcery speed.

- **A free sacrifice outlet that draws.** Each sacrifice costs 1 life, draws a card, puts a -1/-1 counter on a creature (a mana creature or 1-toughness attacker dies, at instant speed) and is
  a death for every payoff. Sacrifice a token, Spawn or Skeleton in response to removal or a sweeper.
- **Proliferate** ({B}{B} and a discard) adds a counter of each kind to anything you choose: another -1/-1 counter on every
  opposing creature that has one, loyalty on Liliana of the Veil, Liliana, the Last Hope or Sorin, a +1/+1 counter. The
  discard also triggers every discard payoff, so Archfiend of Ifnir adds its counter and the proliferate a second. Leave
  Tombstone Stairwell's age counters and The One Ring's burden counters alone.
- **With Mikaeus, the Unhallowed he is a loop** (name it at Rule 0). You need Yawgmoth, Mikaeus and two non-Human bodies
  (Gix is always one):
  - Sacrifice the body with no +1/+1 counter and aim Yawgmoth's -1/-1 counter at the other body.
  - The sacrificed body returns by undying with a +1/+1 counter, and Yawgmoth's -1/-1 counter cancels the other body's counter; the
    next activation swaps the roles. The first activation just sacrifices a body so it returns with a counter.
  - Each pass costs 1 life, draws a card and is a death for every payoff, so any one of Blood Artist, Zulaport Cutthroat,
    Falkenrath Noble, Susurian Voidborn or Bastion of Remembrance offsets the life. Mirkwood Bats drains only with Pawn of
    Ulamog out, on each Spawn made and sacrificed.
  - Stop before the library runs out; the payoffs are the kill.
  - **Pawn of Ulamog** as a body also makes unlimited colourless mana.
  - **Fleshbag Marauder** as a body makes every opponent sacrifice a creature per cycle. You sacrifice one too, so keep a
    token or Spawn.
  - **Grave Titan** as a body makes two Zombies each time it returns.
- ⚠️ **Tokens and Humans are not loop bodies.** A token that dies is gone. Humans get no undying from Mikaeus: Yawgmoth,
  Priest of Forgotten Gods, Zulaport Cutthroat, Jadar, Dark Confidant, Bog Witch, Urborg Syphon-Mage, Priest of
  Gix and Bastion of Remembrance's Human Soldier token are fodder that stays dead. Loop bodies: Gix, Reassembling Skeleton,
  Carrion Feeder, Fleshbag Marauder, Pawn of Ulamog, Blood Artist, Viscera Seer, Grave Titan and the other non-Humans.
- **Mikaeus also protects:** whenever a Human deals damage to you, destroy it.

### The packages

64 spells (Gix is the 100th card, the 35 lands the rest).

- **Discard engine payoffs (5): Archfiend of Ifnir, Bone Miser, Containment Construct, Cryptcaller Chariot, Faith of the
  Devoted.** They turn a discard into value.
  - **Archfiend of Ifnir:** a -1/-1 counter on each opposing creature for every other card cycled or discarded, one-sided.
    The board-control payoff.
  - **Bone Miser:** a creature makes a 2/2 Zombie, a land makes {B}{B}, any other card draws. Pays on every kind of discard.
  - **Cryptcaller Chariot:** a 5/5 menace vehicle that makes tapped Zombies.
  - **Faith of the Devoted:** drains 2 for {1} per trigger.
  - **Containment Construct:** plays the discarded card, this turn only.
- **Discard outlets (5): Bog Witch, Zombie Infestation, Urborg Syphon-Mage, Liliana of the Veil, Bone Shards.**
  - **Bog Witch** ({B}, {T}, discard: {B}{B}{B}).
  - **Zombie Infestation:** discard two, a 2/2 Zombie, instant speed, no mana.
  - **Urborg Syphon-Mage** ({2}{B}, {T}, discard a card): each other player loses 2 and you gain the life lost.
  - **Liliana of the Veil:** +1 each player discards; -2 a target player sacrifices a creature.
  - **Bone Shards** discards or sacrifices as a cost of removal.
  - Bitter Triumph, Mox Diamond, the cycling lands, Takenuma's channel and Gix's ability are the other discards.
- **Opponent-discard payoff (1): Tergrid, God of Fright** ({3}{B}{B}, 4/5 menace). Whenever an opponent sacrifices a nontoken
  permanent or discards a permanent card, you may put it onto the battlefield under your control. Liliana of the Veil,
  Hypnotic Specter, Rankle, Fleshbag Marauder, Grave Pact and Priest of Forgotten Gods feed it. It can instead be cast as
  Tergrid's Lantern ({3}{B}).
- **Support, recursion (2): Liliana, the Last Hope and Recurring Nightmare.**
  - **Liliana, the Last Hope** ({1}{B}{B}, loyalty 3).
  - **+1:** up to one target creature gets -2/-1 until your next turn. It kills an X/1 (a 1/1 Vampire or Goblin token, the
    one-toughness creatures under Orcish Bowmasters) and shrinks a first-striker or attacker.
  - **-2:** mill two, then return a creature card to hand: one that died, one that was milled, or a discarded one when
    Necropotence is not out. Returns an Archfiend of Ifnir, Bone Miser, Tergrid, Mikaeus or Yawgmoth.
  - **-7:** an emblem that makes Zombies every end step.
  - She discards nothing, so no payoff triggers off her, and she survives a creature sweeper. Play her on turn 3 or 4 and
    +1 the creature that would block or race, or -2 when a creature in the graveyard is worth a card.
  - ⚠️ **Weak** under Necropotence (nothing discarded is left), against Rest in Peace and Bojuka Bog, and against Dauthi
    Voidwalker (your milled and dead cards are exiled).
  - **Recurring Nightmare** ({2}{B} enchantment; banned in Commander, played by house rule): *Sacrifice a creature, Return this
    enchantment to its owner's hand: Return target creature card from your graveyard to the battlefield. Activate only as a
    sorcery.*
    - The sacrifice and the return to hand are costs, so removing the enchantment in response does nothing; the target is
      chosen before the sacrifice, so it cannot return the creature it sacrifices. Graveyard exile in response wastes the
      activation, but the Nightmare is already in hand.
    - Every activation is a death for each payoff and replays an enters effect. The best returns: Gray Merchant of Asphodel
      (drains again), Grave Titan (two Zombies), Massacre Wurm (sweeps again), Ravenous Chupacabra (kills again), Fleshbag
      Marauder (an edict that feeds Tergrid), Grim Servant (tutors again), Priest of Gix (its {B}{B}{B} pays the recast),
      and a dead Yawgmoth or Mikaeus.
    - Under Mikaeus a nontoken non-Human with no +1/+1 counter comes back by undying when sacrificed; a nontoken sacrifice makes a Pawn of Ulamog Spawn.
    - Each activation needs a body, so it raises the demand for fodder. It is not an outlet for the keep rule: it needs a
      creature in the graveyard.
    - Infinite with Priest of Gix, Pawn of Ulamog and Ashnod's Altar (infinite loop 3, see Rule 0); without Ashnod's Altar it
      falls {1} short every two activations.
- **Sacrifice outlets and edicts (7): Yawgmoth, Thran Physician, Viscera Seer, Carrion Feeder, Ashnod's Altar, Phyrexian
  Altar, Priest of Forgotten Gods, Fleshbag Marauder.** Phyrexian Tower is a land; Skullclamp is under card flow.
  - **Viscera Seer** ({B}, 1/1 Vampire Wizard): sacrifice a creature: scry 1. A one-mana outlet that costs no life.
  - **Carrion Feeder** ({B}, 1/1 Zombie, cannot block): sacrifice a creature: a +1/+1 counter on it. A Feeder with a counter
    does not return from undying.
  - **Ashnod's Altar** ({3}): sacrifice a creature: {C}{C}. **Phyrexian Altar** ({3}): one mana of any colour.
    **Phyrexian Tower** (land): {T}: {C}, or {T}, sacrifice a creature: {B}{B}. All three are mana abilities: they work in
    response to removal or a sweeper and can pay for a spell at that moment.
  - **Priest of Forgotten Gods** ({1}{B}, 1/2 Human Cleric): {T}, sacrifice two other creatures: any number of target players
    each lose 2 and sacrifice a creature; you add {B}{B} and draw. Instant speed, but it must have been on the battlefield
    since your last turn (or have haste from Lightning Greaves). Feeds Tergrid.
  - **Fleshbag Marauder** ({2}{B}, 3/1 Zombie Warrior): each player sacrifices a creature when it enters. Also a loop body.
    Cast it with a token or spare creature on your side.
- **Death payoffs (9): Blood Artist, Zulaport Cutthroat, Bastion of Remembrance, Mirkwood Bats, Susurian
  Voidborn, Grave Pact, Falkenrath Noble, Gray Merchant of Asphodel, Pawn of Ulamog.**
  - **Blood Artist** ({1}{B}, 0/1) and **Falkenrath Noble** ({3}{B}, 2/2 flier): whenever this or another creature dies,
    target player loses 1 and you gain 1. Noble flies, so it also connects for Gix's draw.
  - **Zulaport Cutthroat** ({1}{B}, 1/1 Human): when it or another creature you control dies, each opponent loses 1 and you
    gain 1.
  - **Susurian Voidborn** ({2}{B}, 2/2): whenever it or another creature or artifact you control dies, target opponent
    loses 1 and you gain 1; warp {B} casts it for {B} and
    recasts it later.
  - **Bastion of Remembrance** ({2}{B}): makes a 1/1 Human Soldier; whenever a creature you control dies, each opponent loses
    1 and you gain 1. Survives a creature sweeper.
  - **Mirkwood Bats** ({3}{B}, 2/3 flier): whenever you create or sacrifice a token, each opponent loses 1. Bitterblossom,
    Bitterbloom Bearer, Jadar, Grave Titan, Bone Miser, Cryptcaller Chariot, Zombie Infestation and the Spawn all feed it.
  - **Grave Pact** ({1}{B}{B}{B}): whenever a creature you control dies, each other player sacrifices a creature. Every death
    you cause takes a creature from each opponent.
  - ⚠️ Do not sweep their row with Massacre Wurm into their own Grave Pact (see "Common mistakes").
  - **Gray Merchant of Asphodel** ({3}{B}{B}, 2/4): drains for your devotion to black.
  - **Pawn of Ulamog** ({1}{B}{B}, 2/2 Vampire Shaman): whenever it or another nontoken creature you control dies, you may make
    a 0/1 Eldrazi Spawn (sacrifice: {C}). Each Spawn is a body, mana, and a token for Mirkwood Bats.
- **Fodder and token makers (6): Bitterblossom, Bitterbloom Bearer, Jadar, Ghoulcaller of Nephalia, Grave Titan, Reassembling
  Skeleton, Bloodline Keeper.**
  - **Bitterblossom** and **Bitterbloom Bearer** ({B}{B}, flash, 1/1 flier): each costs 1 life at your upkeep and makes a 1/1
    flying Faerie. They connect early for Gix's draw and carry Skullclamp.
  - **Jadar** ({1}{B}, 1/1 Human Wizard): at your end step, if you control no creature with decayed, make a 2/2 Zombie with
    decayed (cannot block; sacrificed at end of combat when it attacks). A free body each turn, and a token for Mirkwood Bats.
  - **Grave Titan** ({4}{B}{B}, 6/6 deathtouch): two 2/2 Zombies on entering and each attack. Under Mikaeus it returns and
    makes two more.
  - **Reassembling Skeleton** ({1}{B}; {1}{B}: return it from the graveyard tapped): a discarded Skeleton makes a Zombie with
    Bone Miser and can return. With Skullclamp, equip {1} kills it for two cards and {1}{B} returns it: three mana draws two,
    as often as the mana lasts.
  - **Bloodline Keeper** ({2}{B}{B}, 3/3 flier): {T}: a 2/2 flying Vampire (a Vampire for Sorin). Transforms into Lord of
    Lineage ({B}, with five Vampires) to give them +2/+2.
- **Loop and finishers (4): Mikaeus, the Unhallowed, Eldrazi Monument, Tombstone Stairwell, Sorin, Imperious Bloodlord.**
  - **Mikaeus, the Unhallowed** ({3}{B}{B}{B}, 5/5 intimidate): other non-Humans get +1/+1 and undying.
  - **Eldrazi Monument** ({5}): your creatures get +1/+1, flying and indestructible; at your upkeep sacrifice a creature or
    the Monument. Tokens and Spawn pay the upkeep, and every creature flies for Gix's draw. Indestructible stops destroy
    effects and combat damage, not sacrifice, -X/-X or exile. With Grave Pact, the upkeep sacrifice edicts every opponent
    each turn.
  - **Tombstone Stairwell** ({2}{B}{B}, world enchantment): cumulative upkeep {1}{B}. At each upkeep every player makes a 2/2
    haste Tombspawn Zombie per creature card in their graveyard; they die at each end step (each a death, each a token for
    Mirkwood Bats). It is symmetric, so cast it when your graveyard is the bigger one. Eldrazi Monument keeps the tokens.
  - **Sorin, Imperious Bloodlord** ({2}{B}, loyalty 4): +1: a creature you control gains deathtouch and lifelink until end of turn
    (a Vampire also gets a +1/+1 counter that stays); +1: sacrifice a Vampire: 3 damage to any target and gain 3; -3: put a Vampire from hand onto
    the battlefield. Vampires: Bloodline Keeper and its tokens, Falkenrath Noble, Viscera Seer, Blood Artist, Susurian
    Voidborn, Pawn of Ulamog. The Keeper's token is each turn's sacrifice. ⚠️ The first +1's counter switches off a loop
    body's undying until Yawgmoth's -1/-1 counter removes it.
- **Backup, evasive (2): Hypnotic Specter, Rankle, Master of Pranks.** Fliers that connect for Gix's draw and make opponents
  discard (feeding Tergrid). Hypnotic Specter ({1}{B}{B}, 2/2) makes a random discard on each hit. Rankle (3/3 flying,
  haste) chooses any of: each player discards; each player loses 1 and draws; each player sacrifices a creature.
- **Tutors (8, Yawgmoth the ninth out): Demonic Tutor, Vampiric Tutor, Imperial Seal, Varragoth, Diabolic Intent, Grim Tutor,
  Beseech the Mirror, Grim Servant.** See "What to tutor for".
  - **Diabolic Intent** ({1}{B}): sacrifice a creature as an additional cost; search for any card. A loop body or Spawn pays.
  - **Grim Tutor** ({1}{B}{B}): search for any card; lose 3 life.
  - **Grim Servant** ({3}{B}, 3/2 menace): on entering, search for a card with mana value up to your devotion to black and
    lose 3 life. Yawgmoth needs devotion 4.
  - **Beseech the Mirror** ({1}{B}{B}{B}): bargain (sacrifice an artifact, enchantment or token); search and exile the card
    face down. Bargained, cast it free if its mana value is 4 or less, else it goes to hand. It casts Yawgmoth, Grave Pact,
    Tombstone Stairwell, Necropotence or Mirkwood Bats free; Mikaeus (6) goes to hand. Fodder: a token, or a spent Sol Ring,
    Mana Vault or Mox Diamond.
  - **Varragoth, Bloodsky Sire** ({2}{B}, 2/3 deathtouch): boast {1}{B} (only if he attacked, once each turn): target player
    searches for a card and puts it on top. Aim it at yourself: a second Vampiric Tutor that costs {1}{B} and an attack.
    - He has no evasion, but deathtouch makes a blocker pay. Boast as soon as he is declared an attacker, before blockers.
    - A creature that enters attacking did not attack and cannot boast; extra combats add no activation.
    - Keep cheap removal for the one blocker that would stop him. Lightning Greaves lets him boast the turn he lands;
      Eldrazi Monument gives him flying.
- **Card flow (4): Necropotence, The One Ring, Dark Confidant, Skullclamp.** They refill the hand the outlets empty.
  - **Necropotence** turns life into cards and exiles each discard (see the rulings).
  - **Dark Confidant** ({1}{B}, 2/1 Human): reveals your top card each upkeep into your hand, and you lose life equal to its
    mana value: about 2 a turn, 6 for Mikaeus, Grave Titan or Massacre Wurm, 5 for Archfiend of Ifnir, Bone Miser, Gray
    Merchant, Tergrid or Eldrazi Monument. It is not a draw (Sheoldred, Consecrated Sphinx and Narset do not see
    it). It puts a card you tutored on top into your hand at upkeep, in time to cast it (under Necropotence that card waits
    for the end step and costs 1 life). Put Skullclamp on it when the life is too much.
  - **Skullclamp** ({1}, +1/-1, draw two when the creature dies): turns each 1-toughness body that dies into two cards (a
    Faerie, Skeleton, Spawn, Blood Artist, Viscera Seer).
- **Removal (5): Fatal Push, Bitter Triumph, Feed the Swarm, Ravenous Chupacabra, Massacre Wurm.** Spot removal for the
  creature that would block or race, and Massacre Wurm as a one-sided sweeper of small creatures (each death costs its
  controller 2). Fell the Profane, in the land slots, is a sixth answer; Fleshbag Marauder and Priest of Forgotten Gods are
  edicts.
- **Protection and punishment (2): Orcish Bowmasters, Lightning Greaves.** Bowmasters punishes the draws the table makes.
  Greaves ({2}, equip {0}) gives haste and shroud: it protects Yawgmoth and Gix from targeted removal and gives a fresh
  outlet haste.
- **Support, mana (4): Sol Ring, Mana Vault, Mox Diamond, Priest of Gix.** Acceleration for the three-drops and the
  seven-mana ability. Mox Diamond is also a one-shot land discard. The Altars, Phyrexian Tower and Priest of Forgotten Gods
  turn creatures into mana.
  - **Priest of Gix** ({2}{B}, 2/1 Human): on entering, add {B}{B}{B}. This is a triggered ability, not a mana ability: the
    mana arrives when it resolves and empties at the end of the phase, so cast Priest in a main phase with a black card
    ready to spend it on.
  - **Turn 3:** Priest plus a second three-drop (Gix, Necropotence, Liliana, the Last Hope, Faith of the Devoted, Bog Witch,
    Urborg Syphon-Mage, Hypnotic Specter, Pawn of Ulamog, Phyrexian Altar, Sorin).
  - **The ability turn:** Priest is free, so seven lands make a 2/1 body and Gix's discard.
  - **A spare Priest is a creature card to discard:** Bone Miser makes a Zombie, Liliana, the Last Hope's -2 returns it (not
    under Necropotence), and Skullclamp draws two. It is a Human, so not a loop body.
- **Lands (35):** see "Mana".

### How the deck wins

Lines 1 and 2 are the discard plan; lines 3 to 5 are the sacrifice plan.

1. **Archfiend of Ifnir with outlets.** With two or three outlets (Gix's ability, Zombie Infestation, Liliana of the Veil,
   Urborg Syphon-Mage, the cycling lands) the table's small creatures die and the larger shrink, one-sided. Massacre Wurm
   finishes the rest and costs each controller 2 per death.
2. **The drain and the Zombie line.** Faith of the Devoted (2 per card for {1}), Cryptcaller Chariot (tapped Zombies), Bone
   Miser and Zombie Infestation make Zombies. Urborg Syphon-Mage drains 2 from each other player once each time it untaps.
   Gray Merchant drains for devotion.
3. **Yawgmoth, Mikaeus and the loop.** Each sacrifice is a card and a death trigger without limit, and any one death payoff
   drains the table. Add Pawn of Ulamog for unlimited colourless mana or Fleshbag Marauder to edict every opponent each cycle.
4. **The aristocrats drain.** Free outlets (Viscera Seer, Carrion Feeder, the Altars, Yawgmoth) sacrifice the fodder; the
   death payoffs drain for each death (Mirkwood Bats for each token made or sacrificed), and Grave Pact, Priest of Forgotten
   Gods and Fleshbag Marauder take a creature from each opponent. The second loop: Reassembling Skeleton, Phyrexian Altar,
   Pawn of Ulamog and any death payoff. Sacrifice the Skeleton to the Altar, the Spawn for {C}, and pay {1}{B} to return the
   Skeleton: no mana net, a death for every payoff each pass. Recurring Nightmare repeats it with the big bodies: sacrifice
   a fodder creature, return Gray Merchant of Asphodel, Grave Titan or Massacre Wurm, and recast it for {2}{B}.
5. **The Stairwell and Monument finish.** Tombstone Stairwell makes a Tombspawn per creature card in each graveyard; Eldrazi
   Monument gives flying and indestructible, and with Grave Pact edicts every opponent each turn. Gix's ability and the
   evasive creatures (Hypnotic Specter, Rankle, Bats, Faeries, Falkenrath Noble) add damage and cards, and the life gained
   from the payoffs pays for it. Tergrid takes what opponents discard or sacrifice on the way.

### Game plan

1. **Turns 1-2: mana and the cheapest pieces.** Sol Ring, Mox Diamond (discarding a spare land), Viscera Seer, Carrion
   Feeder, Bitterblossom, Reassembling Skeleton, Zombie Infestation, Jadar, a cycling land. Fodder first (Bitterblossom,
   Jadar, Skeleton), then the outlet. The first discards come from Zombie Infestation, the cycling lands and Mox Diamond.
2. **Turn 3: Gix, or an engine piece and a payoff.** Gix starts the draw trigger. Bog Witch, Urborg Syphon-Mage, Liliana of
   the Veil, Faith of the Devoted, Containment Construct, Phyrexian Altar, Pawn of Ulamog and Necropotence are the cheap
   payoffs and outlets. Priest of Gix makes it two: cast it first and spend its {B}{B}{B} on the second three-drop in the same
   main phase. Liliana, the Last Hope comes down on turn 3 or 4.
3. **Turns 4-5: payoffs and backup.** Archfiend of Ifnir, Bone Miser, Tergrid, Cryptcaller Chariot, Yawgmoth (tutored, or
   found by Dark Confidant), the death payoffs (Falkenrath Noble, Mirkwood Bats, Grave Pact), Hypnotic Specter or Rankle,
   Varragoth (attack, then boast), Lightning Greaves, Recurring Nightmare once a creature card worth returning is in the graveyard and fodder is out, and removal for the blocker that would stop the evasive damage. Cast
   payoffs before the outlets use the fodder, and Grave Pact before any sweeping.
4. **Turn 6 and later: Mikaeus, the loop and Gix's ability.** Mikaeus ({3}{B}{B}{B}) with Yawgmoth out starts the loop; with
   Pawn of Ulamog or Fleshbag Marauder it also makes mana or edicts. Gix's ability on turn 7 discards the cards the hand can
   spare. Bog Witch with Bone Miser out gets there earlier: a land discarded to Bog Witch makes {B}{B}{B}{B}{B} for {B}.
5. **Order the triggers.** Put Necropotence's trigger on the stack first so it resolves last; pay Faith of the Devoted's {1}
   for each trigger you can afford.
6. **Keep life above the table's reach.**
   - **Costs life:** Gix, Necropotence, Yawgmoth (1 per sacrifice), Grim Tutor and Grim Servant (3 each), Vampiric Tutor and
     Imperial Seal (2 each), The One Ring, Mana Vault, Bitterblossom and Bitterbloom Bearer (1 per upkeep), Dark Confidant
     (about 2 per upkeep), Bitter Triumph if you pay life.
   - **Gains life:** the death payoffs, Sorin, Faith of the Devoted, Urborg Syphon-Mage, Gray Merchant.
   - Count next turn's payments before you spend the life.

### Mulligans

- ✅ **Keep:** two to four lands (a cycling land counts) and an outlet, a cheap piece of fodder or a payoff; or a mana source
  and a cheap evasive creature.
- ✅ **Keep:** death payoffs (Blood Artist, Falkenrath Noble, Grave Pact) need only a creature to die, which combat, removal
  and the table's sweepers cause.
- ❌ **Ship:** only discard payoffs (Faith, Archfiend, Containment Construct) and no outlet, unless lands and a cycling card
  make one. A payoff with no outlet is a dead draw. The six repeatable outlets: Gix, Bog Witch, Zombie Infestation, Liliana
  of the Veil, Urborg Syphon-Mage, Yawgmoth ({B}{B} and a discard).
- ❌ **Ship:** lands and no spell.
- ⚠️ **Slow, not a mulligan:** an outlet with no fodder, or only death payoffs. Look for Bitterblossom, Jadar, Skeleton or a
  tutor.

### What to tutor for

Nine outs reach Yawgmoth: himself, Demonic Tutor, Vampiric Tutor, Imperial Seal, Varragoth, Diabolic Intent, Grim Tutor,
Beseech the Mirror and Grim Servant. Odds of at least one in the cards seen: 63% within 10, 70% within 12, 76% within 14
(Dark Confidant adds a card each upkeep, so turn 5 usually sees 14 or more). Varragoth needs an attack, Grim Servant needs
devotion 4, Diabolic Intent needs a creature to sacrifice. Bargained Beseech the Mirror puts Yawgmoth onto the battlefield
the turn it is cast.

- **Demonic Tutor, Vampiric Tutor, Imperial Seal, Grim Tutor, Diabolic Intent:**
  - Yawgmoth when two or more fodder bodies or an outlet are out and Mikaeus is in hand or out.
  - Mikaeus when Yawgmoth and two non-Human bodies are out.
  - Archfiend of Ifnir when two or more discard outlets are in hand or out (it wins the board by itself).
  - Otherwise Bone Miser or Tergrid.
  - A hand of payoffs with no outlet: Bog Witch or Urborg Syphon-Mage, Zombie Infestation (no mana), or a free outlet
    (Viscera Seer, Phyrexian Altar).
  - Grave Pact before the sweeping; Necropotence when the hand is a few good cards and life is high.
- ⚠️ **Vampiric Tutor, Imperial Seal and Varragoth put the card on top of the library.** With Necropotence out you skip your
  draw step, so pay 1 life to take it. Dark Confidant's upkeep reveal puts it into your hand in time to cast it, and you lose
  life equal to its mana value instead of 1.
- **Grim Servant and Beseech the Mirror:** Grim Servant takes a card up to your devotion to black (count black mana symbols
  on the battlefield, its own {B} included), so it finds Yawgmoth once a few black permanents are out. Beseech the Mirror
  needs {B}{B}{B}, which 33 of the 35 land slots make easily; bargain it with a token or spent artifact.
- **Recurring Nightmare:** when Grave Titan, Gray Merchant of Asphodel, Mikaeus or Yawgmoth is in the graveyard and a body is out. Bargained Beseech the Mirror casts it for free (mana value 3).
- **Varragoth's boast:** the same targets, aimed at yourself. The card is on top, so you have it at your next draw step or
  sooner from another draw: Gix's combat-damage draw, a cycled land (Barren Moor, Polluted Mire, Desert of the Glorified),
  Bone Miser (a discarded noncreature, nonland card), Yawgmoth's sacrifice, Skullclamp, The One Ring, Castle Locthwain or
  Priest of Forgotten Gods. Boast in the declare attackers step, once you know which target the turn needs.

### Protecting the engine

- **The non-creature engine survives a sweeper:** Faith of the Devoted, Bitterblossom, Necropotence, The One Ring, Grave Pact,
  Bastion of Remembrance, Zombie Infestation, the Altars, Phyrexian Tower, Cryptcaller Chariot, Recurring Nightmare and the
  three planeswalkers. Skullclamp turns the deaths into cards, Gix returns from the command zone, and Recurring Nightmare
  rebuilds the board from the graveyard after a sweeper once a body is out (a Bitterblossom Faerie, a Spawn, the recast
  commander): every activation needs a creature to sacrifice.
- **Answer a sweeper in response:** sacrifice what is about to die. Yawgmoth draws per creature, the Altars and the Tower
  make mana for an instant, Priest of Forgotten Gods and Viscera Seer turn them into value, and the death payoffs drain for
  each. With Mikaeus out the non-Humans return from a destroy-based sweeper.
- **Lightning Greaves** attaches only on your turn: put it on Yawgmoth or Gix before you pass against targeted removal.
- **Archfiend and Massacre Wurm are the deck's own one-sided sweepers.** Cast them before the table's board gets large, and
  not into their Grave Pact.
- **Keep removal** for the creature that stops the evasive damage, races, or would block Varragoth. Fatal Push and Bitter
  Triumph are cheap enough to hold up with an outlet.

### Interaction on opponents' turns

The deck runs on your own turn, but several pieces work at instant speed. There are three instant answers (Fatal Push, Bitter
Triumph, Fell the Profane) and three tricks (Priest of Forgotten Gods, Yawgmoth's counters, Orcish Bowmasters' flash).
Spend them on the creature or planeswalker that wins the game, and use the outlets to blunt the rest.

- **Removal, cheapest first:**
  - **Fatal Push** ({B}): mana value 2 or less, or 4 or less with revolt. Any sacrifice turns revolt on: sacrifice a token,
    Spawn or Skeleton, in response or just before. Costs no life; cannot kill mana value 5 or more.
  - **Bitter Triumph** ({1}{B}): creature or planeswalker; discard a card or pay 3 life. Discard a spare land or a creature
    (Bone Miser makes a Zombie), so every payoff triggers. Pay life only when the hand has nothing to spare.
  - **Fell the Profane** ({2}{B}{B}): creature or planeswalker, the answer to Oko, Narset, Tezzeret and Liliana, Dreadhorde
    General. It is also a land (Fell Mire), so keep it in hand late as a spell.
  - **Sorcery speed only:** Feed the Swarm (creature or enchantment, you lose life equal to its mana value), Bone Shards,
    Ravenous Chupacabra, Fleshbag Marauder, Massacre Wurm (all three also returned by Recurring Nightmare), Liliana of the Veil's -2, Liliana, the Last Hope's +1 and -2,
    Sorin's second +1.
- **Flash and instant-speed creatures:**
  - **Orcish Bowmasters** ({1}{B}, flash): 1 damage to any target on entering, then amass Orcs 1; it also triggers on every
    card an opponent draws except the first in their draw step. Cast it in the declare attackers step on a 1-toughness
    attacker, on a mana creature in their end step, after the table taps out, or with a draw trigger of theirs on the stack
    (Rhystic Study, Mystic Remora, Consecrated Sphinx). One-toughness targets in the tier lists: Birds of Paradise, Elvish
    Mystic, Llanowar Elves, Fyndhorn Elves, Lotus Cobra, Faerie Seer, Spectral Sailor, Esper Sentinel, Bloodghast,
    Gravecrawler, Zulaport Cutthroat.
  - **Bitterbloom Bearer:** cast it in an opponent's end step so the first Faerie arrives in your upkeep.
  - **Zombie Infestation:** a 2/2 Zombie at instant speed; make it after attackers are declared to put a blocker in front of
    a ground attacker. With Cryptcaller Chariot, the two discards make two more tapped Zombies.
  - **Bloodline Keeper:** activate it in the opponent's end step so the token can attack and the Keeper untaps. Keep it
    untapped as a blocker until then.
- **Instant-speed sacrifices and discards:**
  - **Sacrifice outlets** (Viscera Seer, Carrion Feeder, the Altars, Phyrexian Tower, Yawgmoth, Priest of Forgotten Gods): in
    response to removal, a sweeper or a block. Phyrexian Altar and the Tower add {B} on the spot (Ashnod's Altar {C}{C}),
    enough for Bitter Triumph with one other source, and any sacrifice turns revolt on.
  - **Cycling lands:** Barren Moor ({B}), Desert of the Glorified ({1}{B}) and Polluted Mire ({2}) cycle at instant speed. In
    the opponent's end step, spend spare mana on a cycle: each triggers Archfiend of Ifnir, Faith of the Devoted and Bone
    Miser. Takenuma's channel ({3}{B}) works the same way and returns a creature or planeswalker.
  - **Urborg Syphon-Mage:** use it in the opponent's end step so it untaps on your turn, or in response to removal on it.
  - **Reassembling Skeleton:** chump block, then return it in the opponent's end step so it untaps for your turn.
  - **Containment Construct:** its permission lasts only this turn, so keep its discards for your own turn.
- **What to hold:** from turn 3, keep {B} up for Fatal Push (with an outlet or token for revolt), {1}{B} for Bitter Triumph
  or Bowmasters, or {2}{B}{B} for a planeswalker, when your hand has no better play. Otherwise spend everything on the engine.

### Common mistakes

1. ⚠️ **Liliana of the Veil's +1 before a payoff or Tergrid is out:** you discard your own card for nothing. Wait for
   Archfiend of Ifnir, Bone Miser or Faith of the Devoted.
2. ⚠️ **Playing a cycling land (Barren Moor, Polluted Mire, Desert of the Glorified) as a land** when the hand has enough
   lands: it enters tapped, and a cycle is a discard that triggers the payoffs.
3. ⚠️ **Necropotence's trigger resolving before Containment Construct** finds the card: put it on the stack first.
4. ⚠️ **Paying life against a table that profits from it** (Sheoldred, Exquisite Blood, Bloodthirsty Conqueror, Consecrated
   Sphinx, Ob Nixilis, Captive Kingpin): Gix's draw, a Yawgmoth sacrifice or a life-cost spell turns your life or draws into
   their gain. Dark Confidant's loss is mandatory, so Skullclamp it; a reveal of mana value 1 also triggers Ob Nixilis.
5. ⚠️ **Tutoring into Opposition Agent:** do not cast Demonic Tutor, Vampiric Tutor, Imperial Seal, Grim Tutor, Diabolic
   Intent or Beseech the Mirror, boast with Varragoth or enter Grim Servant with the Agent out, or into {2}{B} open against
   Prosper or Zur (it has flash).
6. ⚠️ **Discarding or sacrificing your best card under Dauthi Voidwalker or Rest in Peace:** it is exiled, with no death
   trigger and no undying, and Voidwalker's controller can play the card for free.
7. ⚠️ **Spending seven mana on Gix's ability for one or two cards** when the same mana casts two engine pieces. Use it with a
   full hand.
8. ⚠️ **Attacking with Gix into untapped blockers:** he is a 3/3 with no evasion. Attack with the evasive creatures so his
   trigger fires, and give Yawgmoth Lightning Greaves before a turn where the table has removal.
9. **Forgetting Faith of the Devoted's {1}:** keep one mana per discard you expect, and order triggers so Bone Miser's mana
    comes first.
10. ⚠️ **Sweeping their row with Massacre Wurm or Archfiend of Ifnir into Grave Pact with no token on your side:** each death
    makes you sacrifice a creature.
11. ⚠️ **Letting life payments pile up** (Bitterblossom, Bitterbloom Bearer, Dark Confidant, Gix's draws, Yawgmoth, Necropotence,
    the tutors) against a table that drains: Edgar's loop, Krenko's Impact Tremors and Purphoros, Yawgmoth's Blood Artist and
    The Meathook Massacre. Count next turn's payments first.
12. ⚠️ **Fleshbag Marauder or Priest of Forgotten Gods with no token or spare creature on your side:** you sacrifice too.
    Edicts also do little against a token table (Krenko, Edgar): they sacrifice the token.
13. ⚠️ **Activating Recurring Nightmare under an opponent's Dauthi Voidwalker:** the sacrificed creature is exiled with a void
    counter (no death trigger, and they may cast it later). Under Rest in Peace the graveyard is empty, so there is no target at
    all. Under Necropotence the target has to be a creature that died or was milled, not one that was discarded.

---

## Mana

35 land slots (34 lands and one modal double-faced card): 25 Swamp, Barren Moor, Polluted Mire, Desert of the Glorified,
Urborg, Tomb of Yawgmoth, Cabal Coffers, Phyrexian Tower, Volrath's Stronghold, Takenuma, Abandoned Mire, Castle Locthwain and
Fell the Profane // Fell Mire.

- **Black sources:** 32 land slots tap for {B} on their own. Cabal Coffers ({2}, {T}: {B} per Swamp), Phyrexian Tower and
  Volrath's Stronghold are the other three. Mox Diamond makes {B} too (33 before Coffers and Tower). Bog Witch turns {B} and a
  discard into {B}{B}{B}.
- **Not black:** Sol Ring and Mana Vault make colourless only; Priest of Gix adds {B}{B}{B} once.
- **Tapped lands:** Barren Moor, Polluted Mire and Desert of the Glorified always enter tapped. Each has cycling ({B}, {2},
  {1}{B}) and is a discard outlet, so cycle it when the hand has enough lands. Castle Locthwain enters tapped unless you
  control a Swamp (nearly always). Fell Mire enters tapped unless you pay 3 life.
- **Urborg, Tomb of Yawgmoth** makes every land a Swamp: Cabal Coffers counts all your lands, Castle Locthwain enters untapped.
- **Phyrexian Tower:** a legendary land and a sacrifice outlet. Sacrificing swaps its {C} for {B}{B}, and the death triggers
  every payoff.
- **Volrath's Stronghold** ({T}: {C}; {1}{B}, {T}: put a creature card from your graveyard on top of your library). It is not
  a black source. A draw from Gix's trigger or Yawgmoth's ability takes the card: Grave Titan, Gray Merchant, or a creature a
  sweeper or discard binned. A mill (Liliana, the
  Last Hope's -2) can bury the card before you draw it; in response to graveyard exile it saves one card.
- **Takenuma, Abandoned Mire:** channel ({3}{B}, discard it; {1} less per legendary creature you control) mills three, then
  returns a creature or planeswalker (Yawgmoth, Mikaeus, Gray Merchant). It is a discard outlet.
- **Castle Locthwain** ({1}{B}{B}, {T}): draw, then lose life equal to the cards in your hand. A late draw.
- ⚠️ **Heavy black:** Gix and Hypnotic Specter ({1}{B}{B}), Necropotence ({B}{B}{B}), Grave Pact and Beseech the Mirror
  ({1}{B}{B}{B}), Massacre Wurm and Mikaeus ({3}{B}{B}{B}) and Gix's ability ({4}{B}{B}{B}).
- **Mana value:** the 64 spells average 2.91 (Mox Diamond as 0): 1 at 0, 9 at 1, 16 at 2, 18 at 3, 12 at 4, 5 at 5, 3 at 6.
  Eight cards cost 5 or more.

---

## Bracket and Rule 0

Bracket 4. Nine Game Changers: Tergrid, God of Fright, Mana Vault, Mox Diamond, Demonic Tutor, Vampiric Tutor, Imperial
Seal, Necropotence, The One Ring and Orcish Bowmasters. No extra turns and no mass land destruction. The tutors find any card
(Demonic Tutor, Grim Tutor, Diabolic Intent and Grim Servant into hand, Vampiric Tutor and Imperial Seal onto the library,
Beseech the Mirror into hand or onto the battlefield).

> **Tell the table before the game**
>
> - the deck discards its own hand as an engine;
> - Archfiend of Ifnir can shrink or kill every creature on the table;
> - Gix's draw trigger also draws a card for the opponent whose creature hits another opponent;
> - the deck has three infinite loops;
> - the deck plays Recurring Nightmare, banned in Commander, by house rule;
> - life is a resource, and the deck pays it.

- **Infinite loop 1:** Yawgmoth, Thran Physician + Mikaeus, the Unhallowed + two non-Human bodies, Gix always one. Each pass
  draws a card, costs 1 life and is a death for every payoff. With Pawn of Ulamog it makes unlimited Eldrazi Spawn mana; with
  Fleshbag Marauder as a body every opponent sacrifices a creature each cycle.
- **Infinite loop 2:** Reassembling Skeleton + Phyrexian Altar + Pawn of Ulamog + any death payoff (Mirkwood Bats counts too,
  on each Spawn made and sacrificed).
  - Each pass returns the Skeleton for {1}{B}, sacrifices it to the Altar for {B} and the Spawn for {C}: it pays for itself
    and does nothing without a payoff.
  - With Ashnod's Altar taking the Skeleton ({C}{C}) and Phyrexian Altar the Spawn ({B}), each pass nets {C}: infinite
    colourless mana.
- **Infinite loop 3:** Recurring Nightmare + Priest of Gix + Pawn of Ulamog + Ashnod's Altar + one other nontoken creature, with
  Priest of Gix in the graveyard.
  - Activate, sacrificing the other creature and returning Priest: its {B}{B}{B} and the Altar's {C}{C} for the Spawn pay the
    recast ({2}{B}). Activate again, sacrificing Priest and returning the creature, and recast. Two activations take in 7 mana
    and spend 6, so each pair nets 1 mana, four deaths for every payoff and one enters trigger of the returned creature.
  - Result: unlimited mana, a drain on every death payoff and, with Gray Merchant of Asphodel, Grave Titan, Massacre Wurm or
    Fleshbag Marauder as the returned creature, an unlimited enters effect.
  - Grave Titan, Pawn of Ulamog, both Altars and one other nontoken creature also loop: return Titan, then the other creature,
    and the two Zombies and two Spawns give 6 mana for the two {2}{B} recasts (unlimited deaths and Zombies).
- **Also name:**
  - Recurring Nightmare as a repeatable sacrifice-and-reanimate engine, sorcery speed, one creature per activation (loop 3 is the infinite case);
  - Grave Pact with Eldrazi Monument (every upkeep each opponent sacrifices a creature);
  - Tergrid with the edicts (Fleshbag Marauder, Priest of Forgotten Gods, Grave Pact, Liliana of the Veil): each opponent's
    sacrificed permanent comes to your side;
  - the Tombstone Stairwell army (every player makes a Tombspawn per creature card in their graveyard each upkeep).
- **Ownership:** Gix, Yawgmoth Praetor is also in JD's Sheoldred deck, so this deck needs a second copy or a proxy of him;
  Lightning Greaves is a proxy here.

---

## Decklist by type (100)
**Commander (1).** Gix, Yawgmoth Praetor

**Lands (34).** Barren Moor, Cabal Coffers, Castle Locthwain, Desert of the Glorified, Phyrexian Tower, Polluted Mire, Takenuma Abandoned Mire, Urborg Tomb of Yawgmoth, Volrath's Stronghold, 25 Swamp

**Creatures (33).** Archfiend of Ifnir, Bitterbloom Bearer, Blood Artist, Bloodline Keeper // Lord of Lineage, Bog Witch, Bone Miser, Carrion Feeder, Containment Construct, Dark Confidant, Falkenrath Noble, Fleshbag Marauder, Grave Titan, Gray Merchant of Asphodel, Grim Servant, Hypnotic Specter, Jadar Ghoulcaller of Nephalia, Massacre Wurm, Mikaeus the Unhallowed, Mirkwood Bats, Orcish Bowmasters, Pawn of Ulamog, Priest of Forgotten Gods, Priest of Gix, Rankle Master of Pranks, Ravenous Chupacabra, Reassembling Skeleton, Susurian Voidborn, Tergrid God of Fright // Tergrid's Lantern, Urborg Syphon-Mage, Varragoth Bloodsky Sire, Viscera Seer, Yawgmoth Thran Physician, Zulaport Cutthroat

**Planeswalkers (3).** Liliana of the Veil, Liliana the Last Hope, Sorin Imperious Bloodlord

**Enchantments (8).** Bastion of Remembrance, Bitterblossom, Faith of the Devoted, Grave Pact, Necropotence, Recurring Nightmare, Tombstone Stairwell, Zombie Infestation

**Artifacts (10).** Ashnod's Altar, Cryptcaller Chariot, Eldrazi Monument, Lightning Greaves, Mana Vault, Mox Diamond, Phyrexian Altar, Skullclamp, Sol Ring, The One Ring

**Sorceries (7).** Beseech the Mirror, Bone Shards, Demonic Tutor, Diabolic Intent, Feed the Swarm, Grim Tutor, Imperial Seal

**Instants (4).** Bitter Triumph, Fatal Push, Fell the Profane // Fell Mire, Vampiric Tutor

## Import list (100)

```
1 Archfiend of Ifnir
1 Ashnod's Altar
1 Barren Moor
1 Bastion of Remembrance
1 Beseech the Mirror
1 Bitter Triumph
1 Bitterbloom Bearer
1 Bitterblossom
1 Blood Artist
1 Bloodline Keeper // Lord of Lineage
1 Bog Witch
1 Bone Miser
1 Bone Shards
1 Cabal Coffers
1 Carrion Feeder
1 Castle Locthwain
1 Containment Construct
1 Cryptcaller Chariot
1 Dark Confidant
1 Demonic Tutor
1 Desert of the Glorified
1 Diabolic Intent
1 Eldrazi Monument
1 Faith of the Devoted
1 Falkenrath Noble
1 Fatal Push
1 Feed the Swarm
1 Fell the Profane // Fell Mire
1 Fleshbag Marauder
1 Gix, Yawgmoth Praetor
1 Grave Pact
1 Grave Titan
1 Gray Merchant of Asphodel
1 Grim Servant
1 Grim Tutor
1 Hypnotic Specter
1 Imperial Seal
1 Jadar, Ghoulcaller of Nephalia
1 Lightning Greaves
1 Liliana of the Veil
1 Liliana, the Last Hope
1 Mana Vault
1 Massacre Wurm
1 Mikaeus, the Unhallowed
1 Mirkwood Bats
1 Mox Diamond
1 Necropotence
1 Orcish Bowmasters
1 Pawn of Ulamog
1 Phyrexian Altar
1 Phyrexian Tower
1 Polluted Mire
1 Priest of Forgotten Gods
1 Priest of Gix
1 Rankle, Master of Pranks
1 Ravenous Chupacabra
1 Reassembling Skeleton
1 Recurring Nightmare
1 Skullclamp
1 Sol Ring
1 Sorin, Imperious Bloodlord
1 Susurian Voidborn
25 Swamp
1 Takenuma, Abandoned Mire
1 Tergrid, God of Fright // Tergrid's Lantern
1 The One Ring
1 Tombstone Stairwell
1 Urborg Syphon-Mage
1 Urborg, Tomb of Yawgmoth
1 Vampiric Tutor
1 Varragoth, Bloodsky Sire
1 Viscera Seer
1 Volrath's Stronghold
1 Yawgmoth, Thran Physician
1 Zombie Infestation
1 Zulaport Cutthroat
```
