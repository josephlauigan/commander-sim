# Emet-Selch — Dimir Spells Engine

A Dimir (blue-black) engine that casts its 38 instants and sorceries a second time from the graveyard.

---

## At a glance

> - **Commander:** Emet-Selch of the Third Seat ({2}{U}{B}, 3/4 Elder Wizard)
> - **Bracket:** 3. Two Game Changers (Bolas's Citadel, Intuition), no infinite combo.
> - **The engine:** spells cast from your graveyard cost {2} less, and whenever an opponent loses life Emet-Selch lets you cast
>   an instant or sorcery from the graveyard (once each turn, exiled afterwards). He is in the command zone, so the bottleneck
>   is never finding him. It is **ammunition in the graveyard** and **a life-loss event on every turn**.
> - **Life loss:** Underworld Dreams, Ob Nixilis, Sheoldred, Fate Unraveler, Rona, Professor Onyx, Vohar, Leechridden Swamp,
>   cheap drain spells, Exsanguinate, Gray Merchant of Asphodel, Torment of Hailfire.
> - **Ammunition:** Brainstorm, Fact or Fiction, Intuition, Forbidden Alchemy, Unmarked Grave, Alpharael, and the millers
>   (Liliana the Repentant, Stitcher's Supplier, Dark Matter Manipulator).
> - **Extra casts:** Snapcaster Mage, Dralnu, Bösium Strip, Vohar's sacrifice, Yawgmoth's Will. Every route exiles the card, so each
>   instant or sorcery gets one graveyard cast.
> - **Wins:** the drain itself (Rona, Underworld Dreams, Sheoldred; a big Exsanguinate, Gray Merchant of Asphodel or Torment of Hailfire), a Yawgmoth's Will turn,
>   and repeated sweepers that clear the way for Sauron, Sephiroth and Emet-Selch.
> - **Not a sacrifice deck.** The fodder (Ophiomancer, Woe Strider, Skullclamp) pays for
>   sacrifice cards, switches off Liliana's mill and feeds Skullclamp. Nothing pays out on a death.
> - ⚠️ **Weak to:**
>   - graveyard hate and exile effects;
>   - counterspells on the enablers before the engine runs;
>   - a table that kills Emet-Selch and the creature enablers faster than they are replaced;
>   - decks that punish life paid (Night's Whisper, Sign in Blood, Read the Bones, Toxic Deluge, Bolas's Citadel, fetchlands);
>   - a long game with Liliana out, because she mills on every entry.

---

## Strategy

### The commander

**Emet-Selch of the Third Seat** ({2}{U}{B}, 3/4, Legendary Creature, Elder Wizard). *Spells you cast from your graveyard cost {2} less to cast. Whenever one or more opponents lose life, you may cast target instant or sorcery card from your graveyard. If that spell would be put into your graveyard, exile it instead. Do this only once each turn.*

- **Any life an opponent loses is a recast**, on any player's turn: damage, drain or payment.
  - Sources: Underworld Dreams, Ob Nixilis, Sheoldred and Fate Unraveler (each card they draw is 1 or 2 damage or life lost,
    their draw step included), Rona, Professor Onyx, Vohar's loot, Leechridden Swamp, Gray Merchant of Asphodel, Dissection Practice, Ebony Charm, Misery Charm, Hazel's Nocturne, Exsanguinate, Sign in Blood
    aimed at an opponent, Braids's Frightful Return III, Torment of Hailfire when they take the loss, and combat damage
    from Emet-Selch, Rona, Sauron and Sephiroth.
  - The spell is cast as the trigger resolves, so a sorcery goes at instant speed (Damnation or Toxic Deluge on an
    opponent's turn).
  - The target is chosen when the trigger goes on the stack, so it must already be in the graveyard. A spell that caused the
    life loss by resolving is there by then and can target itself (Exsanguinate recasts itself).
  - All costs still apply: Ritual of the Machine needs a creature to sacrifice and a nonartifact, nonblack target, Bitter
    Triumph a discard or 3 life, a counterspell a spell to target.
- **Once each turn, so spread the life loss.** A second drain in the same turn adds life loss and nothing else. A full round
  at a four-player table is four recasts. Reliable on an opponent's turn: Underworld Dreams, Ob Nixilis, Sheoldred or Fate Unraveler at their draw step,
  Leechridden Swamp at their end step, an instant drain with {B} open. Keep one ready before you pass.
- **The {2} discount removes generic mana only**, on every graveyard route (his trigger, Snapcaster Mage, Dralnu, Bösium Strip,
  Vohar, Yawgmoth's Will, flashback, escape), and on creatures too. Costs from the graveyard:
  - {B}: Toxic Deluge, Go for the Throat, Feed the Swarm, Night's Whisper, Read the Bones, Bitter Triumph, Unmarked Grave,
    Victimize, Yawgmoth's Will, Bloodchief's Thirst
  - {B}{B}: Damnation, Extinguish the Light
  - {U}: Intuition, Forbidden Alchemy, Arcane Denial, Vision Skeins. {1}{U}: Fact or Fiction. {U}{U}: Mindbreak Trap, Counterspell.
  - {1}{B}: Rewrite Regrets, Hazel's Nocturne. {B/P}{B/P}: Dismember.
  - X counts as generic: Exsanguinate and Torment of Hailfire cost X-2 plus {B}{B}, never less than {B}{B}.
  - No generic mana, no discount: Dark Ritual, Cut Down, Fatal Push, Unearth, the one-mana drains and Sign in Blood cost
    what they did.
  - Rona from the graveyard (discard two cards) costs {U}{B}{B}; Woe Strider's escape {1}{B}{B} plus four graveyard cards.
- **He scales with instants and sorceries:** 20 instants and 18 sorceries, every one ammunition. Cast a spell from hand when it
  does its job there; it waits in the graveyard for his recast. Intuition, Fact or Fiction, Forbidden Alchemy and Unmarked
  Grave bin ammunition without casting it, so his recast is a free extra copy. Best recasts are cheap ones that do a job
  again: Toxic Deluge, Damnation, Yawgmoth's Will, Night's Whisper, Intuition, a big Exsanguinate.
- **He is a creature, and the deck's sweepers kill him.** Damnation destroys him; Toxic Deluge for X of 3 or less leaves him.
  A death sends him to the command zone with {2} more on each later cast (4, 6, 8).
  - Leave him in the graveyard when a return is ready: Rewrite Regrets (he is mana value 4), Victimize, Liliana's exhaust,
    or Hazel's Nocturne, Takenuma's channel and Braids's chapter II (these put him in hand, so no tax).
  - Cast a sweeper before he is out, or when he can come back.
- **He is a body too:** a 3/4 that blocks, and an unblocked attack is a recast.

### The packages

65 noncommander spells (16 creatures, 2 enchantments, 18 sorceries, 20 instants, 2 planeswalkers, 7 artifacts) and 34 lands.

- **Life-loss enablers (8): Underworld Dreams, Ob Nixilis, Sheoldred, Fate Unraveler, Rona, Professor Onyx, Vohar, Leechridden
  Swamp.** They drain without a graveyard spell, on any turn.
  - **Underworld Dreams** ({B}{B}{B}): 1 damage whenever an opponent draws. Their draw step is a recast before they act, and
    every extra card (Arcane Denial, Vision Skeins, Ob Nixilis's -2, Rhystic Study) is another point.
  - **Ob Nixilis, the Hate-Twisted** ({3}{B}{B}, loyalty 5): the same trigger; -2: destroy a creature, its controller draws
    two. On an opponent's creature it is removal plus 2 damage; on your Snake or Goat it is two cards.
  - **Sheoldred, the Apocalypse** ({2}{B}{B}, 4/5 deathtouch): an opponent loses 2 life for each card they draw, and you gain 2
    for each card you draw. Their draw step is a recast, and each extra draw (Vision Skeins, Ob Nixilis's -2, Rhystic Study) is
    another 2.
  - **Fate Unraveler** ({3}{B}, 3/4 enchantment creature): 1 damage to an opponent for each card they draw, the same trigger
    as Underworld Dreams on a body.
  - **Rona, Sheoldred's Faithful** ({1}{U}{B}{B}, 3/4): each instant or sorcery you cast, from hand or graveyard, makes each
    opponent lose 1. Castable from the graveyard by discarding two cards (the discards can be ammunition). Her trigger
    resolves first, so to recast Exsanguinate with Emet-Selch, decline the cast Rona's trigger offers: only a cast uses up
    the once.
  - **Professor Onyx** ({4}{B}{B}, loyalty 5): magecraft, each instant or sorcery you cast or copy, from hand or graveyard,
    makes each opponent lose 2 and you gain 2. +1: lose 1 life, look at the top three, one to hand and two to the graveyard
    (ammunition). -3: each opponent sacrifices the creature with the greatest power.
  - **Vohar, Vodalian Desecrator** ({U}{B}, 1/2): {T}: draw, then discard; if it was an instant or sorcery, each opponent
    loses 1 and you gain 1, at instant speed. A recast every turn, and it bins ammunition. {2}, sacrifice: cast one instant
    or sorcery from the graveyard this turn (sorcery speed).
  - **Leechridden Swamp** (enters tapped): {B}, {T}: each opponent loses 1, with two or more black permanents (Emet-Selch is
    one). A recast on any turn for no card; it survives a wipe, and in response to graveyard exile it casts the best spell
    before the cards are gone.
- **Cheap drains (4): Dissection Practice, Ebony Charm, Misery Charm, Hazel's Nocturne.** Instants that also wait as ammunition.
  - **Dissection Practice** ({B}): lose 1/gain 1; up to one creature gets +1/+1 and up to one gets -1/-1 until end of turn
    (both optional, so it drains on an empty board).
  - **Ebony Charm** ({B}): lose 1/gain 1, or exile up to three cards from a graveyard.
  - **Misery Charm** ({B}): kill a Cleric, return a Cleric card (Alpharael is the deck's Cleric), or a player loses 2.
  - **Hazel's Nocturne** ({3}{B}): up to two creature cards to hand, each opponent loses 2 and you gain 2.
- **Big drains (3): Exsanguinate, Gray Merchant of Asphodel, Torment of Hailfire.**
  - **Exsanguinate** ({X}{B}{B}): each opponent loses X, you gain that much. Always a trigger for X of 1 or more, and its own
    trigger can target it: X = 4 for six mana, then {2}{B}{B} for the second cast is 8 from each opponent for ten mana, and
    you gain 24 at a three-opponent table. The kill, not a starter.
  - **Gray Merchant of Asphodel** ({3}{B}{B}, 2/4): when it enters, each opponent loses X life, where X is your devotion to black
    (each {B} in the mana costs of permanents you control), and you gain that much. It is a drain on a body, so it is a
    recast and a second drain when it returns: Victimize, Rewrite Regrets, Liliana's exhaust, Sauron's copy, or
    Yawgmoth's Will from the graveyard.
  - **Torment of Hailfire** ({X}{B}{B}): X times, each opponent loses 3 unless they sacrifice a nonland permanent or discard.
    A punisher: it strips hand and board when it does not take life, and finishes a table with empty hands.
- **Card flow and the graveyard (13): Brainstorm, Night's Whisper, Sign in Blood, Read the Bones, Vision Skeins, Fact or
  Fiction, Intuition, Forbidden Alchemy, Liliana the Repentant, Stitcher's Supplier, Dark Matter Manipulator, Unmarked
  Grave, Alpharael.**
  - **Brainstorm** ({U}): draw three, put two back; the cheapest way to find the engine. Vohar's or Alpharael's discards put
    those two into the graveyard instead of on top.
  - **Night's Whisper** ({1}{B}): draw two, lose 2. **Sign in Blood** ({B}{B}): draw two, lose 2; aimed at an opponent it is a
    recast plus 2 damage under Underworld Dreams or Ob Nixilis. **Read the Bones** ({2}{B}): scry 2, draw two, lose 2.
  - **Vision Skeins** ({1}{U} instant): each player draws two cards. It gives every opponent two cards, so cast it with a
    punisher out (Underworld Dreams 2, Fate Unraveler 2 or Sheoldred 4 from each opponent, and Sheoldred gains you 4), or
    when the table needs the cards less than you do.
  - **Fact or Fiction** ({3}{U}): reveal five, an opponent splits them; every instant or sorcery in the pile you do not take
    is ammunition.
  - **Intuition** ({2}{U}, Game Changer): find three, they pick one for your hand, two go to the graveyard. Name three
    ammunition cards or pieces (Yawgmoth's Will, Toxic Deluge, Exsanguinate).
  - **Forbidden Alchemy** ({2}{U}): four cards, one to hand, three to the graveyard; flashback {6}{B}. Cast it at an
    opponent's end step. From the graveyard: {U} through a recast route, {4}{B} through its own flashback.
  - **Liliana the Repentant** ({1}{B}), **Stitcher's Supplier** ({B}: mills three on entering or dying), **Dark Matter
    Manipulator** ({B}: mills three on entering, +2/+0 for every seven cards in your graveyard) and **Unmarked Grave** ({1}{B}: search for a nonlegendary card into the
    graveyard) are the bulk fillers. Every instant and sorcery is nonlegendary, and Emet-Selch can cast Unmarked Grave from
    the graveyard for {B} to bin the next.
  - **Alpharael, Dreaming Acolyte** ({1}{U}{B}, 2/3 Cleric): draw two, then discard two unless you discard an artifact (the
    deck has 7); deathtouch on your turn. Discard the instants and sorceries you want recast. Misery Charm returns it.
- **Removal and answers (14): Cut Down, Bloodchief's Thirst, Go for the Throat, Dismember, Feed the Swarm, Fatal Push, Extinguish
  the Light, Bitter Triumph, Lash of the Balrog, Ritual of the Machine, Arcane Denial, Counterspell, Mindbreak Trap,
  Deadly Dispute.** All are ammunition; cheap removal costs {B} or less from the graveyard.
  - **Bloodchief's Thirst** ({B} sorcery, kicker {2}{B}): creature or planeswalker with mana value 2 or less, or any one if kicked.
  - **Cut Down** ({B}): total power and toughness 5 or less. **Go for the Throat** ({1}{B}): nonartifact creature.
    **Dismember** ({1}{B/P}{B/P}): -5/-5, pay life when short. **Feed the Swarm** ({1}{B}): a creature or enchantment, you lose life equal to its mana
    value (answers Rhystic Study).
  - **Fatal Push** ({B}); **Extinguish the Light** ({2}{B}{B}): creature or planeswalker, gain 3 if its mana value was 3 or
    less; **Bitter Triumph** ({1}{B}): discard or pay 3 life, creature or planeswalker; **Lash of the Balrog** ({B}):
    sacrifice a creature or pay {4}.
  - **Ritual of the Machine** ({2}{B}{B}): sacrifice a creature, steal a nonartifact, nonblack creature. Six of the ten
    commanders at the deck's tiers are black, so it takes Aurelia, Marwyn, Chulane, Krenko, or a nonblack, nonartifact
    creature on their boards.
  - **Counterspell** ({U}{U}): counter target spell. **Arcane Denial** ({1}{U}) and **Mindbreak Trap** ({2}{U}{U}, free if an opponent cast three or more spells this turn;
    exiles any number of spells) protect the turn that matters. **Deadly Dispute** ({1}{B}): sacrifice an artifact or creature,
    draw two, make a Treasure, at instant speed in response to removal.
- **Sweepers (3): Damnation, Toxic Deluge, Sephiroth, Planet's Heir.**
  - **Damnation** ({2}{B}{B}): destroys all creatures, yours too.
  - **Toxic Deluge** ({2}{B}, pay X life): -X/-X to all; choose X below 4 to keep Emet-Selch.
  - **Sephiroth** ({4}{U}{B}, 4/4 vigilance): opponents' creatures get -2/-2 until end of turn when it enters, and it grows
    when one dies. A one-sided mini-wipe and a body; Sauron can copy it.
- **Recast and return (8): Snapcaster Mage, Dralnu, Bösium Strip, Yawgmoth's Will, Rewrite Regrets, Victimize, Unearth,
  Braids's Frightful Return.** See "The recast package".
- **Mana (5): Dark Ritual, Sol Ring, Arcane Signet, Dimir Signet, Talisman of Dominance.** Dark Ritual is net two mana and a
  one-mana ammunition card ({B} from the graveyard).
- **The fodder kit (3): Ophiomancer, Woe Strider, Skullclamp.** Their sacrifices pay for
  Victimize, Diabolic Intent, Lash of the Balrog, Ritual of the Machine and Deadly Dispute, and Woe Strider is Liliana's free
  off switch. Sacrifice tokens first (Snake, Goat).
  - **Ophiomancer** ({2}{B}): a 1/1 deathtouch Snake at each upkeep if you control none, so a sacrificed Snake is back at the
    next upkeep, yours or an opponent's.
  - **Woe Strider** ({2}{B}): enters with a Goat; sacrifice another creature: scry 1 (a free outlet). Escape {3}{B}{B}, exile
    four other graveyard cards: it spends ammunition, so it is a late-game choice.
  - **Skullclamp** ({1}, equip {1}): +1/-1, and the creature draws two when it dies. A Snake or Goat under it dies at
    once and draws two.
- **Tutors (3): Diabolic Intent, Diabolic Tutor, Intuition.** Diabolic Intent ({1}{B}) needs a creature to sacrifice;
  Diabolic Tutor ({2}{B}{B}) does not. Through Emet-Selch they cost {B} and {B}{B}.
- **Board (3): Sauron, Barrin, Bolas's Citadel.**
  - **Sauron, the Necromancer** ({3}{B}{B}, 4/4 menace): on attack, exile a creature card from your graveyard and make a tapped,
    attacking 3/3 copy, exiled at the next end step. The copy enters, so its enter trigger fires (Alpharael's draw two,
    Snapcaster Mage's flashback, Sephiroth's -2/-2 before blockers). A Rona copy makes every instant or sorcery after combat drain; a Vohar
    copy can be sacrificed in main phase 2. His own combat damage is a recast.
  - **Barrin, Master Wizard** ({1}{U}{U}): {2}, sacrifice a permanent: return a creature to hand. In response to exile, a tuck
    or a steal on Emet-Selch, it saves him. Sacrifice a token, a spent Signet or a land.
  - **Bolas's Citadel** ({3}{B}{B}{B}, Game Changer): play from the top by paying life equal to mana value. An instant or
    sorcery cast off the top lands in the graveyard as ammunition. Watch the life total.
- **Plus 34 lands** (see "Mana").

### The recast package

Snapcaster Mage, Dralnu, Bösium Strip, Vohar and Yawgmoth's Will add ways to cast the graveyard; Victimize, Rewrite Regrets, Unearth and
Braids's Frightful Return bring back the creatures that drive the engine.

- **Routes:**
  - Emet-Selch's trigger: once each turn, any player's turn; the only route that casts a sorcery at instant speed.
  - Snapcaster Mage: once, when it enters (flash).
  - Dralnu: {T}, once each turn, from the turn after he arrives; instant speed, but a sorcery only in your main phase.
  - Bösium Strip: {3}, {T}, then casts from the top of the graveyard this turn; timing as for any spell, so a
    sorcery only in your main phase.
  - Vohar's sacrifice: {2}, sorcery speed, once.
  - Yawgmoth's Will: the whole graveyard this turn.
  - Forbidden Alchemy's own flashback: {4}{B} with Emet-Selch out.
- **Every route exiles the card**, so routes spend ammunition faster but never add casts for a card. The limit is what the
  graveyard holds: keep it stocked and spend each card on the route that suits its timing.
  - A sorcery goes through his trigger at instant speed, or Snapcaster Mage, Dralnu, Bösium Strip or Vohar in your main phase.
  - An instant goes through whichever is free: Dralnu or Bösium Strip at an opponent's end step, Snapcaster Mage in response,
    the trigger on a drain.
  - A targeted route (his trigger, Snapcaster Mage, Dralnu, Vohar) needs the card in the graveyard when it starts, so a card milled by the same effect is too late. Bösium Strip does not target: its permission lasts the turn, so a spell that reaches the top of the graveyard after the activation can still be cast.
- **Snapcaster Mage** ({1}{U}, flash): keep it for instant speed with Arcane Denial ({U}), Extinguish the Light, Cut Down or
  Fatal Push in the graveyard. In main phase it rebuys a sorcery (Toxic Deluge {B}, Damnation {B}{B}, Exsanguinate).
- **Bösium Strip** ({3} artifact; {3}, {T}: until end of turn you may cast instant and sorcery spells from the top of your
  graveyard, and a spell cast this way is exiled instead of going to the graveyard).
  - A second graveyard recast beyond his once-each-turn trigger, and a backup when no opponent loses life that turn. It works
    without Emet-Selch at full price; with him out each cast costs {2} less. Nothing here is a loop: every cast exiles.
  - It does not change timing: a sorcery goes only in your own main phase, and on an opponent's turn it recasts instants only.
  - Only the top card counts, and more than one cast is possible if the next card down is an instant or sorcery too.
    Cracked fetchlands, nontoken creatures that die, a sacrificed Signet or land, and cards milled or discarded (Liliana the Repentant, Stitcher's Supplier, Dark Matter Manipulator, Vohar's loot, Alpharael, Takenuma's channel) end up on top and can block it; cards that enter the graveyard together are ordered by their owner, so a mill that hits an instant or sorcery can put it on top. Crack
    fetchlands before the turn's spells. A binner (Intuition, Unmarked Grave, Forbidden Alchemy) sits above the cards it
    binned: recast it first (cheap with the discount), or let his trigger reach the cards below.
  - With Yawgmoth's Will it adds nothing that turn, since the Will already allows the whole graveyard; the Strip can cast the
    Will itself off the top.
  - It costs {3} to cast and {3} each turn to use, which competes with Exsanguinate's X and holding up counters. Graveyard
    hate turns it off, and it is one more target for artifact removal.
- **Dralnu, Lich Lord** ({3}{U}{B}, 3/3). *If damage would be dealt to Dralnu, sacrifice that many permanents instead. {T}: Target instant or sorcery card in your graveyard gains flashback until end of turn; the flashback cost is its mana cost.*
  - A graveyard cast every turn on top of the trigger: an instant at an opponent's end step, a sorcery in your main phase.
  - ⚠️ **The damage clause is the risk:** each point is a permanent sacrificed (tokens first, then lands). Against a damage sweeper
    or a big attacker, sacrifice him to a free outlet in response. -X/-X (Toxic Deluge) is not damage.
- **Vohar:** cast it on turn 2, loot every turn, and keep the sacrifice for the turn the graveyard holds a card nothing else
  will cast.
- **Yawgmoth's Will** ({2}{B}): lands and spells from the graveyard this turn; cards going to the graveyard are exiled. With
  Emet-Selch out the whole graveyard (creatures included) is castable in one main phase at {2} less each. Cast it on your own
  turn so the sorceries can go; through his trigger on an opponent's turn it opens only instants.
  - **A Will turn:** with Emet-Selch and Rona out, Will from hand, then Dark Ritual, Dissection Practice, Ebony Charm and Misery
    Charm from the graveyard ({B} each; the Ritual's {B}{B}{B} pays for the other three). Five casts: 5 life from every
    opponent from Rona, 4 more from the three one-target drains on one of them (9), before his own recast.
- **Victimize** ({2}{B}): two creature cards from your graveyard return tapped if you sacrifice a creature (not one of the
  two). No mana value limit.
  - Brings back Rona, Dralnu, Sauron, Sephiroth, Alpharael, Vohar or Emet-Selch (no tax), both enter triggers firing. They are
    tapped, so no blocking, and Dralnu cannot tap that turn. Liliana mills four.
  - Cast it from the graveyard through his trigger for {B}; the trigger cannot cast it from hand.
- **Rewrite Regrets** ({3}{B}): a creature or planeswalker with mana value 6 or less to the battlefield, then two loyalty
  counters on your Jace token (creating a blue Jace token with "-1: Surveil 1" and "-3: Draw a card" if you have none). It
  returns what nothing else does: Rona or Vohar after a wipe, a milled Dralnu, Sauron, Ob Nixilis, or Emet-Selch. Liliana mills
  two for the creature and two for the Jace token. {1}{B} from the graveyard.
- **Unearth** ({B}, cycling {2}): a creature with mana value 3 or less: Vohar, Liliana (a fresh exhaust), Alpharael, Snapcaster
  Mage, Ophiomancer, Woe Strider. It reaches no big creature. Cycling it puts it in the graveyard as ammunition.
- **Braids's Frightful Return** ({2}{B} Saga, read ahead: start on any chapter):
  - I: you may sacrifice a creature; if you do, each opponent discards.
  - II: a creature card from your graveyard to your hand.
  - III: an opponent sacrifices a nonland, nontoken permanent or loses 2 and you draw. A punisher: they pick the cheaper branch.
  - Start on II when a creature worth returning is in the graveyard (a three-mana regrowth of Emet-Selch, Rona, Sauron or
    Dralnu); start on I with a token to sacrifice. It is an enchantment, so Liliana does not mill for it.
- **Takenuma, Abandoned Mire** (land): channel ({3}{B}, less {1} per legendary creature you control) mills three, then returns a
  creature or planeswalker card to hand: Emet-Selch or Rona.

### Liliana the Repentant and the library

**Liliana the Repentant** ({1}{B}, 2/2, Legendary Creature, Human Warlock): *Whenever another creature or planeswalker you control enters, mill two cards. Exhaust — {5}{B}: Return target creature or planeswalker card from your graveyard to the battlefield. Put a +1/+1 counter on Liliana. Activate only as a sorcery. (Activate each exhaust ability only once.)*

- **Her mill is mandatory** and counts everything of yours that enters: cast creatures, returns (Victimize is four cards),
  Sauron's copy, Ob Nixilis, the Jace token, and every creature token. Each entering creature is two cards and about 0.8
  ammunition (38 of 99, an estimate).
- **The exhaust** ({5}{B}, sorcery speed, once per Liliana) returns Rona, Sauron, Sephiroth, Dralnu, Ob Nixilis, or Emet-Selch.
  A return is not a cast, so no tax. Sauron's attack exiles the same card, so a creature card is Sauron's or Liliana's, not
  both. If she dies, Rewrite Regrets returns her with a fresh exhaust.
- **A milled creature has four ways back:** the exhaust (battlefield, six mana), Rewrite Regrets (battlefield, four), Victimize
  (battlefield, three plus a creature to sacrifice), and Hazel's Nocturne, Takenuma or Braids II (hand).

> **The off switch is a play rule.** Woe Strider sacrifices her free; Barrin ({2}), Deadly Dispute,
> Victimize and Diabolic Intent can too. Sacrifice her:
>
> - before a Will turn or a big spell turn, when the library is short;
> - once the library falls to about 25 cards (an estimate);
> - when graveyard hate is out (see "Protecting the engine");
> - not while Tergrid is out: a sacrifice lets Tergrid's controller take her. Kill Tergrid first.

- **Count what else takes cards:** Forbidden Alchemy four, Fact or Fiction five, Night's Whisper, Sign in Blood, Read the Bones
  and Alpharael two each, Vision Skeins two, Vohar one a turn, Bolas's Citadel from the top. Stop casting draw spells into a short library.
- **Cast her before the creatures you want milled.** With no free outlet in play she cannot be switched off, so hold her back
  in a long game.

### How the deck wins

Three lines and a finisher.

- **Line 1, a life-loss event every turn.** Get Emet-Selch out with a drain behind him and a stocked graveyard.
  - Your turn: cast the cheapest drain or activate Leechridden Swamp or Vohar, and recast the best spell for the board (a
    sweeper when the table is wide, removal on a threat, a draw spell on an empty hand).
  - Each opponent's turn: Underworld Dreams or Ob Nixilis at their draw step, and Emet-Selch recasts at instant speed. If the
    trigger is unused, Leechridden Swamp or a cheap drain at their end step.
  - In between: cast each spell from hand when it does its job, so it is in the graveyard for the next trigger.
- **Line 2, the big drain.** Exsanguinate for the X the mana allows (Dark Ritual, Sol Ring and Cabal Coffers help); his trigger
  recasts it for X-2 plus {B}{B}. Torment of Hailfire when the table has nothing to spare.
- **Line 3, the Yawgmoth's Will turn.** Five or more instants and sorceries in the graveyard, Emet-Selch and the mana: cheap
  drains, Dark Ritual and draw spells first, then the sweeper or a big Exsanguinate with the mana the Ritual saved. With Rona
  out every cast drains the table. Hold a counter if the table has open blue mana.
- **The finisher is the board:** Sauron's attack (a copy of Rona, Alpharael or Sephiroth enters attacking), Sephiroth's -2/-2,
  and Emet-Selch and Rona as 3/4s, with repeated sweepers clearing the way. Combat damage is
  life lost, so every unblocked swing is also a recast.

### Game plan

- **Turns 1-3:** Stitcher's Supplier or Dark Matter Manipulator on turn 1 (each mills three before Liliana is out). Turn 2:
  Brainstorm, Vohar or Liliana, then cheap creatures and drains. Turn 3: Alpharael, or Underworld Dreams with {B}{B}{B}. Keep a
  free outlet for Liliana.
- **Turns 4-6:** Emet-Selch once a life-loss source is out or a {B} drain is in hand, so the first drain after he lands is a
  recast. Then Rona, Ob Nixilis, the draw spells, Dralnu, Sauron, Sephiroth. Hold Arcane Denial or Mindbreak Trap mana for the
  turn that matters.
- **Turn 7 and later:** every drain is a recast of the best spell in the graveyard: Toxic Deluge when the table is wide,
  Extinguish the Light on a threat, Cut Down on a small one, Night's Whisper on an empty hand. Yawgmoth's Will is the big turn,
  Exsanguinate the finisher. Liliana's exhaust is a six-mana turn for the best creature in the graveyard.
- **Hold up or go.** Go when the table is tapped low or someone else is about to win. Hold the Will turn or Emet-Selch into open
  counters you cannot match: Mindbreak Trap, Counterspell, Arcane Denial, or Snapcaster Mage rebuying one ({U} or {U}{U}).

> **Sequencing rules**
>
> - Ammunition in the graveyard before the drain; a life-loss source with Emet-Selch.
> - No Damnation while Emet-Selch is out unless he can come back; Toxic Deluge below X = 4 spares him.
> - Leave an instant or sorcery in the graveyard: what you cast this turn is his recast on the next drain.
> - Liliana before the creatures you want milled; sacrifice her before a Will turn and at about 25 cards.

### Mulligans

The first mulligan is free, then London. A hand does not need Emet-Selch: four mana by turn 4 casts him.

- **7 cards:** 2-5 lands (a rock counts half) with a {B} source and {U} in reach by turn 4, a play on turns 1-3, and a reason to go
  (a life-loss enabler, a cheap drain, a draw spell or a filler). 0-1 or 6+ lands go back.
- **6 or 5 cards:** 2-4 lands with a {B} source, and two plays that cost 3 or less. **4 cards:** keep.
- ❌ **Ship:** no {B} source; a hand of only five- and six-drops.
- **Bottom first:** Bolas's Citadel, Professor Onyx, Sephiroth, Ob Nixilis, Sauron, Dralnu, and the reactive blue cards when the hand has no
  engine.
- **Early plays that start the graveyard:** Stitcher's Supplier, Dark Matter Manipulator, Brainstorm, Vohar, Liliana, Unmarked
  Grave, the one-mana drains. With Liliana, keep a free outlet too.

Sample hands:

- ✅ **Keep:** Swamp, Island, Sol Ring, Vohar, Brainstorm, Dissection Practice, Night's Whisper. Sol Ring, then Vohar on turn 2.
- ✅ **Keep:** Command Tower, Swamp, Swamp, Underworld Dreams, Cut Down, Brainstorm, Stitcher's Supplier. Dreams on turn 3.
- ✅ **Keep:** Swamp, Island, Dimir Signet, Rona, Misery Charm, Fatal Push, Liliana the Repentant. Liliana on turn 2, Rona on the first
  extra land.
- ✅ **Keep:** Swamp, Swamp, Underground River, Stitcher's Supplier, Liliana the Repentant, Woe Strider, Dissection Practice.
  Supplier turn 1, Liliana turn 2, Woe Strider as body and outlet.
- ❌ **Ship:** Swamp, Swamp, Bolas's Citadel, Ob Nixilis, Sephiroth, Exsanguinate, Damnation. Nothing before turn 4.
- ❌ **Ship:** Island, Island, Island, Brainstorm, Forbidden Alchemy, Fact or Fiction, Snapcaster Mage. No {B} source.

### What to tutor for

- **No drain ready with Emet-Selch out:** Underworld Dreams, Sheoldred, Rona or Vohar, or a one-mana drain.
- **Nothing worth recasting in the graveyard:** Unmarked Grave for Toxic Deluge, Damnation, Cut Down or Yawgmoth's Will, or
  Intuition for three of them. Diabolic Intent and Diabolic Tutor find a spell to cast, which then waits for the next drain.
- **Five or more spells in the graveyard, Emet-Selch and the mana:** Yawgmoth's Will, with a counter held up.
- **A big X to spend:** Exsanguinate or Torment of Hailfire; a board with a lot of black devotion: Gray Merchant of Asphodel.
- **A wipe is the plan:** Damnation or Toxic Deluge, with Emet-Selch not out or able to come back.
- **The table has wipes or counters:** Mindbreak Trap, Counterspell or Arcane Denial.
- **A threat on their side:** Cut Down, Go for the Throat or Extinguish the Light.
- **Rona, Dralnu or Emet-Selch dead after a wipe:** Rewrite Regrets, Victimize, Hazel's Nocturne, or Rona's own graveyard cast.
- **Opposition Agent out:** nothing; kill the Agent, since it takes what you search for.
- **Tergrid out:** Extinguish the Light, Go for the Throat or Bitter Triumph (not Ritual of the Machine: she is black).

### Protecting the engine

- **A wipe:** the noncreature engine survives (Underworld Dreams, Ob Nixilis, Leechridden Swamp, Bolas's Citadel, the
  graveyard). Rona, Vohar and Emet-Selch are creatures: keep a return available (Rewrite Regrets, Victimize, Liliana's exhaust,
  Hazel's Nocturne, Braids II), or Rona's own graveyard cast.
- **Graveyard hate** (Farewell, Bojuka Bog, Dauthi Voidwalker, Rest in Peace, Skullsnatcher) turns off every recast route,
  Liliana's exhaust, Victimize and the returns.
  - Counter the exile (Arcane Denial, Mindbreak Trap).
  - In response, drain (Leechridden Swamp, an instant, Vohar's loot) so his trigger casts the best spell first.
  - Ebony Charm exiles up to three cards from an opponent's graveyard.
  - Under Dauthi Voidwalker or Rest in Peace, cards Liliana, the Supplier or the Manipulator mill are exiled (Voidwalker lets
    their controller play one free): sacrifice Liliana and stop milling.
- **Counters:** cast Emet-Selch and the enablers with a counter's mana up when you can; Snapcaster Mage rebuys one, and Arcane
  Denial protects Yawgmoth's Will.
- **Edicts:** keep tokens and cheap fodder on the board; sacrifice in response if the creature that would be taken matters.
- **Exile, bounce, removal on Emet-Selch:** recast from hand or the command zone (each earlier command-zone cast adds {2}), or
  return him to hand with Barrin in response. Without him the spells are cast from hand once, so keep a second life-loss source.

### Interaction on opponents' turns

- **Counters:** Arcane Denial, Counterspell, Mindbreak Trap.
- **Instant removal:** Cut Down, Go for the Throat, Fatal Push (mana value 2 or less, or 4 or less if a permanent left under your
  control this turn), Bitter Triumph, Extinguish the Light, Dismember, Dissection Practice.
- **Deadly Dispute** in response to removal or an edict. **Barrin** in response to exile, a tuck or a steal.
- **Snapcaster Mage** in response or at an end step, flashing back an instant.
- **Card flow at their end step:** Forbidden Alchemy, Brainstorm, Fact or Fiction, Intuition.
- **Free recasts:** Dralnu (an instant at their end step), Vohar's loot, Leechridden Swamp, and Emet-Selch's trigger itself, a
  sorcery included (Damnation or Toxic Deluge on a wide board, Extinguish the Light on a threat).

### Common mistakes

1. Casting Emet-Selch or a key enabler into open counters.
2. Passing with no life loss ready: the trigger is once each turn, on every player's turn.
3. Spending the one trigger on a small spell with nothing worth recasting. A second drain in the turn adds nothing.
4. Expecting a spell to be recast twice: every route exiles it.
5. Casting Damnation, or Toxic Deluge for X of 4 or more, with Emet-Selch out and no way back; or sending him to the command
   zone when a return is ready ({2} more each cast).
6. Expecting a recast to skip costs: Ritual of the Machine and Victimize still need a sacrifice, a counterspell a target, and a
   card not in the graveyard when the trigger goes on the stack cannot be chosen.
7. Casting Exsanguinate for a small X when a cheaper drain could start the trigger, or holding it when a big X is the kill; or
   taking the recast Rona's trigger offers when Exsanguinate is the card you want.
8. Using Yawgmoth's Will on a thin graveyard, or on an opponent's turn when you want the sorceries.
9. Tutoring (Unmarked Grave and Intuition included) while an opponent controls Opposition Agent.
10. Leaving Liliana out in a long game or during a Will turn, and drawing into an empty library: count the draw spells and
    Bolas's Citadel against it.
11. Giving Tergrid's table a permanent: discard instants and sorceries, sacrifice tokens.
12. Paying life carelessly against Exquisite Blood and Sanguine Bond or at low life: the deck pays 2 for Night's Whisper, Sign in
    Blood and Read the Bones, X for Toxic Deluge, and mana value for each Bolas's Citadel cast.
13. Aiming Ritual of the Machine at a black or artifact creature (it cannot).
14. Using Dralnu in combat or in front of damage: every point is a permanent sacrificed.

---

## Mana

34 lands: Barad-dûr, Bojuka Bog, Cabal Coffers, Command Tower, Drowned Catacomb, Leechridden Swamp, Marsh
Flats, Morphic Pool, Mystic Sanctuary, Path of Ancestry, Polluted Delta, Scalding Tarn, Sunken Hollow, Takenuma, Abandoned Mire,
Treno, Dark City, Underground River, 7 Island and 11 Swamp. No red source, no red card.

- **Sources:** 26 lands make {B} (25 without Cabal Coffers) and 18 make {U}, counting fetchlands by what they can find. Four
  rocks: Arcane Signet and Talisman of Dominance make {U} or {B}, Dimir Signet {U}{B} for {1}, Sol Ring {C}{C}. Talisman and
  Underground River ping you for coloured mana. Dark Ritual is a one-shot {B}{B}{B}.
- **Black is heavy.** Underworld Dreams ({B}{B}{B}) and Bolas's Citadel ({3}{B}{B}{B}) are the hardest costs; Rona, Ob Nixilis,
  Sheoldred, Gray Merchant, Professor Onyx, Damnation, Sign in Blood, Torment of Hailfire and Exsanguinate need {B}{B}. Cabal Coffers and Dark Ritual can supply several.
- **Blue is thin.** One {U}: Emet-Selch, Vohar, Rona, Alpharael, Dralnu, Sephiroth, Snapcaster Mage,
  Brainstorm, Intuition, Forbidden Alchemy, Vision Skeins, Fact or Fiction, Arcane Denial. Two {U}: Mindbreak Trap, Counterspell, Barrin.
  Count sources before you cast Emet-Selch.
- **Fetchlands:** Marsh Flats finds 13 (11 Swamp, Sunken Hollow, Leechridden Swamp: no Plains in the deck),
  Polluted Delta 21 (those plus 7 Island and Mystic Sanctuary), Scalding Tarn 9 (7 Island, Mystic Sanctuary, Sunken Hollow).
  None finds Takenuma. A fetched basic counts toward Sunken Hollow's two; a fetched Mystic Sanctuary does not.
- **Mystic Sanctuary:** enters tapped unless you control three or more other Islands; entering untapped, it may put an instant
  or sorcery from your graveyard on top of your library. The deck has only eight other Islands (7 basic and Sunken Hollow), so
  treat it as a blue source, and hold it until three Islands are out when that return matters.
- **Leechridden Swamp:** the condition (two black permanents) is met by the middle game. It is a Swamp (Cabal Coffers counts
  it) and the deck's only drain that needs no card.
- **Takenuma, Abandoned Mire** (legendary land): channel ({3}{B}, discard) costs {1} less per legendary creature (the deck has 10,
  so {1}{B} or {B} with two or three out). Mills three, then returns a creature or planeswalker card to hand. Barad-dûr and
  Takenuma have different names, so both can be out.
- **Cabal Coffers** ({2}, {T}: {B} for each Swamp you control) counts the eleven basic Swamps, Sunken Hollow, Leechridden Swamp and any fetched basic Swamp. It nets one mana
  with three Swamps and one more per further Swamp, and pays for X spells and the {B}{B}{B} costs.
- **Bojuka Bog** exiles target player's graveyard: aim it at an opponent's, never yours.
- **Lands that enter tapped:** Bojuka Bog, Leechridden Swamp, Treno, Dark City and Path of Ancestry always. Barad-dûr unless you
  control a legendary creature. Mystic Sanctuary unless three other Islands. Drowned Catacomb unless an Island or Swamp. Sunken
  Hollow unless two basics (play it third). Morphic Pool unless two or more opponents. Plan the turn-4 Emet-Selch around them.

---

## Bracket and Rule 0

Bracket 3, with a Rule 0 note. Two Game Changers: Bolas's Citadel and Intuition. There is no infinite combo: every route exiles
what it casts, so each instant or sorcery gets one graveyard cast and every chain of recasts is finite. The deck wins by drain
and by board. Say before the game that it is a spells engine that drains on every turn.

Engines to name at Rule 0:

- **Emet-Selch's recasts:** a graveyard instant or sorcery for {2} less on every life-loss event, once each turn, any player's
  turn. Snapcaster Mage, Dralnu, Bösium Strip and Vohar add casts, and Exsanguinate can be cast twice in a turn. A grinding engine, not a loop;
  graveyard hate stops it.
- **Yawgmoth's Will turn:** one explosive, finite turn that needs a stocked graveyard and Emet-Selch, with Rona draining on each
  cast.
- **Repeated sweepers:** Damnation and Toxic Deluge each cast from hand and again from the graveyard. For a table that wants no
  repeated sweepers, take out Damnation: Toxic Deluge's X is yours to choose.
- **Underworld Dreams and Ob Nixilis** punish every card an opponent draws: slow, visible pressure on a draw-heavy table.

> **Check before adding a card.** A spell that returns itself to hand from the graveyard, or copies a spell, would turn Emet-Selch's
> exile clause into a loop. Test it against his trigger and Yawgmoth's Will first.

---

## Decklist by type (100)
**Commander (1).** Emet-Selch of the Third Seat

**Lands (34).** Barad-dûr, Bojuka Bog, Cabal Coffers, Command Tower, Drowned Catacomb, Leechridden Swamp, Marsh Flats, Morphic Pool, Mystic Sanctuary, Path of Ancestry, Polluted Delta, Scalding Tarn, Sunken Hollow, Takenuma Abandoned Mire, Treno Dark City, Underground River, 7 Island, 11 Swamp

**Creatures (16).** Alpharael Dreaming Acolyte, Barrin Master Wizard, Dark Matter Manipulator, Dralnu Lich Lord, Fate Unraveler, Gray Merchant of Asphodel, Liliana the Repentant, Ophiomancer, Rona Sheoldred's Faithful, Sauron the Necromancer, Sephiroth Planet's Heir, Sheoldred the Apocalypse, Snapcaster Mage, Stitcher's Supplier, Vohar Vodalian Desecrator, Woe Strider

**Planeswalkers (2).** Ob Nixilis the Hate-Twisted, Professor Onyx

**Enchantments (2).** Braids's Frightful Return, Underworld Dreams

**Artifacts (7).** Arcane Signet, Bolas's Citadel, Bösium Strip, Dimir Signet, Skullclamp, Sol Ring, Talisman of Dominance

**Sorceries (18).** Bloodchief's Thirst, Damnation, Diabolic Intent, Diabolic Tutor, Exsanguinate, Feed the Swarm, Lash of the Balrog, Night's Whisper, Read the Bones, Rewrite Regrets, Ritual of the Machine, Sign in Blood, Torment of Hailfire, Toxic Deluge, Unearth, Unmarked Grave, Victimize, Yawgmoth's Will

**Instants (20).** Arcane Denial, Bitter Triumph, Brainstorm, Counterspell, Cut Down, Dark Ritual, Deadly Dispute, Dismember, Dissection Practice, Ebony Charm, Extinguish the Light, Fact or Fiction, Fatal Push, Forbidden Alchemy, Go for the Throat, Hazel's Nocturne, Intuition, Mindbreak Trap, Misery Charm, Vision Skeins

## Import list (100)

```
1 Alpharael, Dreaming Acolyte
1 Arcane Denial
1 Arcane Signet
1 Barad-dûr
1 Barrin, Master Wizard
1 Bitter Triumph
1 Bloodchief's Thirst
1 Bojuka Bog
1 Bolas's Citadel
1 Braids's Frightful Return
1 Brainstorm
1 Bösium Strip
1 Cabal Coffers
1 Command Tower
1 Counterspell
1 Cut Down
1 Damnation
1 Dark Matter Manipulator
1 Dark Ritual
1 Deadly Dispute
1 Diabolic Intent
1 Diabolic Tutor
1 Dimir Signet
1 Dismember
1 Dissection Practice
1 Dralnu, Lich Lord
1 Drowned Catacomb
1 Ebony Charm
1 Emet-Selch of the Third Seat
1 Exsanguinate
1 Extinguish the Light
1 Fact or Fiction
1 Fatal Push
1 Fate Unraveler
1 Feed the Swarm
1 Forbidden Alchemy
1 Go for the Throat
1 Gray Merchant of Asphodel
1 Hazel's Nocturne
1 Intuition
1 Lash of the Balrog
1 Leechridden Swamp
1 Liliana the Repentant
1 Marsh Flats
1 Mindbreak Trap
1 Misery Charm
1 Morphic Pool
1 Mystic Sanctuary
1 Night's Whisper
1 Ob Nixilis, the Hate-Twisted
1 Ophiomancer
1 Path of Ancestry
1 Polluted Delta
1 Professor Onyx
1 Read the Bones
1 Rewrite Regrets
1 Ritual of the Machine
1 Rona, Sheoldred's Faithful
1 Sauron, the Necromancer
1 Scalding Tarn
1 Sephiroth, Planet's Heir
1 Sheoldred, the Apocalypse
1 Sign in Blood
1 Skullclamp
1 Snapcaster Mage
1 Sol Ring
1 Stitcher's Supplier
1 Sunken Hollow
1 Takenuma, Abandoned Mire
1 Talisman of Dominance
1 Torment of Hailfire
1 Toxic Deluge
1 Treno, Dark City
1 Underground River
1 Underworld Dreams
1 Unearth
1 Unmarked Grave
1 Victimize
1 Vision Skeins
1 Vohar, Vodalian Desecrator
1 Woe Strider
1 Yawgmoth's Will
7 Island
11 Swamp
```
