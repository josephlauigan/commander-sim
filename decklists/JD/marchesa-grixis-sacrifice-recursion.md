# Marchesa, the Black Rose — Grixis Sacrifice and Recursion

A Grixis (blue-black-red) sacrifice and recursion deck. Sacrifice outlets and death payoffs turn every creature that
dies into drain, and two returning effects bring the creatures back: Mikaeus, the Unhallowed gives the non-Humans undying,
and Marchesa returns any creature card that dies with a +1/+1 counter. Enter-the-battlefield creatures (Grave Titan,
Grim Servant, Plaguecrafter, Gonti) pay out again each time they come back, and a few loops win on the spot: Mikaeus with
Triskelion, Yawgmoth with two undying creatures, Nim Deathmantle with Ashnod's Altar and Priest of Gix, Grave Titan or Marionette Apprentice.
Token makers (Ophiomancer, Grave Titan, Woe Strider) feed the outlets, and Priest of Forgotten Gods, Goblin Bombardment,
Mirkwood Bats and Marionette Apprentice turn that fodder into drain. The deck has no reanimation spells: the graveyard
matters for Gravecrawler, Nim Deathmantle, Sauron's attack and Syr Konrad's pings.
It is weak to graveyard hate and exile effects, to a table that kills the outlets before the engine runs, and to
decks that punish the life it pays (Grim Tutor, Imperial Seal, Grim Servant, the Talismans, the shocklands).

| | |
|---|---|
| **Commander** | Marchesa, the Black Rose ({1}{U}{B}{R}, 3/3 Human Wizard) |
| **Simulator** | Deck key `marchesa`; plan `data/plans/marchesa.toml`; model coverage from `scripts/cardgen audit --mine` |

### The commander

**Marchesa, the Black Rose** ({1}{U}{B}{R}, 3/3, Human Wizard). *Dethrone. Other creatures you control have dethrone.
Whenever a creature you control with a +1/+1 counter on it dies, return that card to the battlefield under your control at
the beginning of the next end step.*

- **Dethrone** puts a +1/+1 counter on a creature whenever it attacks the player with the most life or tied for most.
  Marchesa gives it to every creature you control, so each attack at the life leader makes counters.
- **She returns cards, not tokens.** A creature card that dies with a +1/+1 counter comes back at the next end step as a
  new object, with its enters trigger again and no counter. A token ceases to exist when it dies, so it never returns: the
  Zombies from Grave Titan, the Goat from Woe Strider, the Human Soldier from Bastion of Remembrance and the Orc Army
  are fodder only.
- **Counters and undying cover each other.** A creature with no +1/+1 counter dies and Mikaeus's undying returns it
  with one; the next time it dies it has a counter, so Marchesa returns it instead. Undying checks for "no +1/+1
  counters", so a creature that has a counter (Carrion Feeder after it eats, Triskelion and Walking Ballista while they
  hold counters) is Marchesa's to return, not Mikaeus's.
- **She is a Human.** Mikaeus gives her no undying. If she dies with a +1/+1 counter on her, leave her in the graveyard
  instead of putting her in the command zone: the trigger returns "that card", and a card in the command zone is not in the
  graveyard to return.
- **Wipes.** A creature that dies in the same wipe as Marchesa still triggers her (leaves-the-battlefield triggers look
  back), so with counters or undying on the board Blasphemous Act is a mostly one-sided sweeper.

### The packages

The list has 65 noncommander spells and 34 lands. Its recurring package cores include:

| Package | Cards | Job |
|---|---|---|
| Undying, counters and combo pieces (7) | Mikaeus, Triskelion, Yawgmoth, Nim Deathmantle, Walking Ballista, Gravecrawler, Arnim Zola | Mikaeus gives undying; Triskelion and Ballista enter with counters; Nim returns creatures for {4}; Gravecrawler is endless fodder; Arnim Zola ({3}, {T}, only with two or more creature cards in the graveyard) makes a tapped 2/1 menace Villain token, more fodder for the outlets; Yawgmoth turns two undying creatures into a loop |
| Fodder engines (2) | Pawn of Ulamog, Carrier Thrall | Bodies that leave bodies. Pawn of Ulamog ({1}{B}{B}, 2/2 Vampire): whenever it or another nontoken creature of yours dies, you may make a 0/1 Eldrazi Spawn (sacrifice: {C}), a second death for every payoff and Grave Pact, a {C} when sacrificed, and a Skullclamp draw (a 0/1 with a {1} clamp dies and draws two; with Mikaeus out it is a 1/2 and survives). Carrier Thrall ({1}{B}, 2/1 Vampire): when it dies it makes a 1/1 Eldrazi Scion (sacrifice: {C}), two bodies for two mana. Both are non-Human, so Mikaeus gives them undying. The Spawn and Scion are tokens: they feed the outlets but Marchesa never returns them |
| Free outlet and drain (2) | Altar of Dementia, Syr Konrad, the Grim | Altar of Dementia ({2}): sacrifice a creature for free and target player mills cards equal to its power, another free outlet beside Ashnod's Altar, Phyrexian Altar, Viscera Seer, Carrion Feeder and Woe Strider. Syr Konrad ({3}{B}{B}, 5/4 Human Knight): deals 1 damage to each opponent whenever another creature dies, whenever a creature card is put into a graveyard from anywhere other than the battlefield (milled, discarded, an Altar of Dementia sacrifice's mill) and whenever a creature card leaves your graveyard: every undying return and every Marchesa return, Gravecrawler cast from the graveyard, Nim Deathmantle and Sauron's attack, a second ping on top of the death ping for each creature that comes back; {1}{B}: each player mills a card. He is a Human, so Mikaeus gives him no undying |
| Enters-the-battlefield creatures (7) | Accursed Marauder, Plaguecrafter, Gonti, Grim Servant, Grave Titan, Priest of Gix, Sauron | The value that returning creatures replay: edicts (Marauder, Plaguecrafter), a stolen card (Gonti), a tutor (Grim Servant: a card with mana value up to your devotion to black, and 3 life, each time it enters), two Zombies (Titan), BBB (Priest), a copied enters trigger (Sauron) |
| Outlets with a drain (2) | Priest of Forgotten Gods, Goblin Bombardment | Priest of Forgotten Gods ({1}{B}, 1/2 Human Cleric): {T}, sacrifice two other creatures: any number of target players each lose 2 life and sacrifice a creature, you add {B}{B} and draw a card; instant speed. Two sacrifices (a death for every payoff) plus the creature each opponent sacrifices, and the {B}{B} pays for a loop piece. Goblin Bombardment ({1}{R} enchantment): sacrifice a creature: 1 damage to any target, an outlet with no mana cost that is also the reach to finish a table. Priest is a Human, so Mikaeus gives it no undying |
| Token fodder and token drain (3) | Ophiomancer, Mirkwood Bats, Marionette Apprentice | Ophiomancer ({2}{B}, 2/2 Human Shaman): at the beginning of each upkeep, if you control no Snakes, make a 1/1 deathtouch Snake, so a Snake you sacrifice is back at the next upkeep, yours or an opponent's. Mirkwood Bats ({3}{B}, 2/3 flier Bat): whenever you create or sacrifice a token, each opponent loses 1: a Snake, Zombie, Spawn, Scion, Goat or Servo pays twice, once when it is made and once when it is sacrificed. Marionette Apprentice ({1}{B}, 1/2 Human Artificer): fabricate 1 (a +1/+1 counter on it or a 1/1 Servo artifact creature), and whenever another creature or artifact you control is put into a graveyard from the battlefield, each opponent loses 1; tokens count, because a token is put into the graveyard before it ceases to exist. Take the counter when Marchesa is out and you want her to return it; take the Servo for fodder. Only Mirkwood Bats (a Bat) gets Mikaeus's undying: Ophiomancer and Marionette Apprentice are Humans. Tokens never return, so the Snake, Servo, Spawn and Zombies are fodder only |

Plus 34 lands (see "Mana").

### How the deck wins

Six lines. Lines 1 to 4 are infinite loops, 5 and 6 are value that wins by itself. The tutors find the missing half.

#### Line 1: Mikaeus + Triskelion

**Mikaeus, the Unhallowed** ({3}{B}{B}{B}, 5/5): *Other non-Human creatures you control get +1/+1 and have undying.*
**Triskelion** ({6}): *Enters with three +1/+1 counters. Remove a +1/+1 counter: it deals 1 damage to any target.*

1. Mikaeus out. Cast Triskelion (no tap symbol, so you can use it at once).
2. Remove all three counters. Aim two pings at Triskelion itself (with Mikaeus it is a 2/2 once the counters are gone)
   and one at an opponent. It dies with no +1/+1 counters, so undying returns it.
3. It comes back with three counters plus the undying counter: four. Remove all four: two at itself, two at the
   opponents. It dies, undying returns it again. Each cycle is 2 damage you choose, repeated without limit.
4. Stop when every opponent is dead. Every Triskelion death also drains with each death payoff on the board.

- **Cast Triskelion second.** If they answer Triskelion in response (Swords to Plowshares, Path to Exile), remove the
  counters in response and ping with them.
- **If Mikaeus is answered mid-loop,** Triskelion has no undying and the loop ends. Pings already dealt stay dealt.
- Mikaeus has intimidate, and destroys any Human that deals damage to you.

#### Line 2: Yawgmoth + two undying creatures

**Yawgmoth, Thran Physician** ({2}{B}{B}, Human, protection from Humans): *Pay 1 life, sacrifice another creature: put a
-1/-1 counter on up to one target creature and draw a card.* With Mikaeus out and **two other nontoken non-Human
creatures** (call them A and B, neither with a +1/+1 counter), the loop runs:

1. Sacrifice A: B gets a -1/-1 counter, you draw. A died with no +1/+1 counter, so it returns with one.
2. Sacrifice B: A gets a -1/-1 counter, which cancels the +1/+1 counter that undying gave it. B died with no +1/+1
   counter, so it returns with one.
3. Repeat. Every activation is a death (each payoff drains: Blood Artist and Zulaport Cutthroat return the 1 life
   Yawgmoth costs) and a card. Stop before you draw your library.

- **Mikaeus does not give himself undying and Yawgmoth is a Human**, so the loop needs two other nontoken non-Human
  creatures. With one, the loop stalls. Tokens do not return.
- Each creature must survive the other's -1/-1 counter: with Mikaeus's +1/+1, a creature with printed toughness 1 (Blood
  Artist, Viscera Seer) does.

#### Line 3: Nim Deathmantle + Ashnod's Altar + Priest of Gix or Grave Titan

**Nim Deathmantle** ({2}): *Whenever a nontoken creature is put into your graveyard from the battlefield, you may pay {4}.
If you do, return that card to the battlefield and attach this Equipment to it.* **Ashnod's Altar**: *Sacrifice a
creature: add {C}{C}.* **Priest of Gix**: *When this creature enters, add {B}{B}{B}.*

1. Nim and the Altar out (Nim does not need to be equipped). Cast Priest of Gix: {B}{B}{B}.
2. Sacrifice Priest to the Altar: {C}{C}. Nim triggers: pay {4} out of the five mana in your pool. Priest returns and adds
   {B}{B}{B} again.
3. Each cycle nets one mana and one death, so it drains with every payoff and builds mana for a sink. Walking Ballista
   ({4}: put a +1/+1 counter; remove a counter: 1 damage) turns the mana into damage.

With **Grave Titan** in place of the Priest, each cycle returns the Titan, which makes two Zombies; sacrifice the Zombies
to the Altar too ({C}{C} each) and the loop nets two mana a cycle. Needs two mana to start.

With **Marionette Apprentice** ({1}{B}; fabricate 1, and whenever another creature or artifact you control goes to the
graveyard from the battlefield each opponent loses 1) in place of the Priest: sacrifice it to the Altar ({C}{C}), pay {4}
and Nim returns it (fabricate makes a Servo), then sacrifice the Servo ({C}{C}). The loop nets no mana and each Servo
drains each opponent 1. Needs {C}{C} to start (two mana, or one more creature sacrificed to the Altar first).

#### Line 4: Gravecrawler + Phyrexian Altar + a Zombie + a payoff

**Gravecrawler** ({B}): *You may cast this card from your graveyard as long as you control a Zombie.* **Phyrexian Altar**:
*Sacrifice a creature: add one mana of any color.* With another Zombie on the battlefield (Carrion Feeder, Accursed
Marauder, Grim Servant, Mikaeus, a Grave Titan Zombie token, or a creature wearing Nim Deathmantle), sacrifice Gravecrawler
to Phyrexian Altar for {B}, cast it from the graveyard for that {B}, repeat. Every cycle is a death for each payoff
on the board. The Altar's mana can be any colour, so it pays the {B}; Ashnod's Altar's {C}{C} can't.

#### Line 5: Sauron's attack replays an enters trigger

**Sauron, the Necromancer** ({3}{B}{B}, 4/4 menace): *Whenever Sauron attacks, exile target creature card from your
graveyard. Create a tapped and attacking token that's a copy of that card, except it's a 3/3 black Wraith with menace. At the
beginning of the next end step, exile that token unless Sauron is your Ring-bearer.* The copy enters, so its enters trigger
fires: Grave Titan's two Zombies, Grim Servant's tutor, Priest of Gix's {B}{B}{B}, Plaguecrafter's and Accursed
Marauder's edicts, Gonti's stolen card.
The creature has to be in the graveyard before Sauron attacks: a creature that died, Altar of Dementia milling yourself, or
Syr Konrad's {1}{B} mill. The token is exiled at the end step, not killed, so no payoff and no Marchesa trigger.

#### Line 6: The aristocrats drain: token fodder, a free outlet and payoffs

**Ophiomancer** ({2}{B}): *At the beginning of each upkeep, if you control no Snakes, create a 1/1 black Snake creature token
with deathtouch.* **Mirkwood Bats** ({3}{B}): *Whenever you create or sacrifice a token, each opponent loses 1 life.*
**Priest of Forgotten Gods** ({1}{B}): *{T}, Sacrifice two other creatures: Any number of target players each lose 2 life and
sacrifice a creature of their choice. You add {B}{B} and draw a card. (Activate only as an instant.)*

- **The Snake is a free body at every upkeep.** With Ophiomancer out and no Snake, the next upkeep, yours or any opponent's, makes
  one. Sacrifice it to Goblin Bombardment, Viscera Seer, Carrion Feeder, an Altar or Woe Strider whenever you like and the
  next upkeep makes another. Each Snake is a death for every payoff on the board (Blood Artist, Zulaport Cutthroat, Syr Konrad,
  Grave Pact, Marionette Apprentice) and, with Mirkwood Bats out, two drains from the Bats (when it is made and when it is
  sacrificed).
- **Priest of Forgotten Gods is the instant-speed finisher.** Tap it and sacrifice two tokens (a Snake and a Zombie, Spawn,
  Scion, Goat or Servo): each opponent loses 2 and sacrifices a creature, you add {B}{B} and draw. Both of your sacrifices
  die, so every payoff drains for them, and the Bats drain for each token sacrificed. The creatures the opponents sacrifice
  die too: Blood Artist and Syr Konrad count any creature, while Zulaport Cutthroat, Grave Pact and Marionette Apprentice
  count only yours.
  It has {T} in its cost: it needs a turn on the battlefield.
- **Bats and the Humans.** Mikaeus gives the Bats undying: it comes back with a +1/+1 counter, so Marchesa takes over the next
  time it dies. Priest, Ophiomancer and Marionette Apprentice are Humans: they get no undying and come back only if they die
  with a +1/+1 counter (Marchesa), so sacrifice a token before one of them when you have the choice.
- **Fodder comes from tokens first.** Grave Titan's Zombies, Woe Strider's Goat, Pawn of Ulamog's Spawn, Carrier Thrall's
  Scion, Arnim Zola's Villain, Bastion of Remembrance's Soldier and Barad-dûr's Army are all fodder; none returns, so
  sacrifice them before the nontoken creatures.

### Game plan

**Turns 4-6.** Marchesa (an outlet first), then Mikaeus (6 mana, BBB), Grave
Titan, Sauron, Mirkwood Bats, the draw. Hold Counterspell or Mindbreak Trap mana on the turn that completes a loop.

**Hold up or go.** Go when the table is tapped low, when the loop is two pieces and you hold both, or when someone else
is about to win. Hold Mikaeus or the loop piece when the table has open counters you can't match: Mindbreak Trap exiles any
number of spells (free if an opponent cast three or more spells this turn), Counterspell stops anything, An Offer You Can't Refuse stops
any noncreature spell (the opponent gets two Treasures).

**Sequencing rules.** An outlet before Marchesa. Fodder before the loop piece. Attack the player with the most life so
dethrone makes counters. Never sacrifice Marchesa unless she carries a counter and you leave her in the graveyard.

### Mulligans

The first mulligan is free (you see two 7-card hands). After that it is a London mulligan: draw 7, put one card on the
bottom for each mulligan after the free one. Marchesa is in the command zone, so she is never in the hand.

| Hand | Keep when |
|---|---|
| 7 cards | 2-5 lands (a mana rock counts as half a land) including a source of {B}, with the other two colours in reach by turn 4 (the shocklands, fetchlands and Command Tower give all three); a play on turns 1-3; and a reason to go: an outlet with fodder, a payoff, a tutor, a token maker (Ophiomancer) with an outlet. 0-1 lands, and 6+ lands, go back |
| 6 or 5 cards | 2-4 lands including a {B} source, and two plays that cost 3 or less |
| 4 cards | Keep |

- **No {B} source goes back.** Almost every engine piece needs black; Mikaeus, Bolas's Citadel and Grave Pact need {B}{B}{B}.
- **Bottom first:** Mikaeus, Grave Titan, Triskelion, Bolas's Citadel (six mana each) and the reactive blue cards when the hand has no engine.
- **A hand of only six-drops is a ship**, whatever the lands.

| # | Hand | Call | Why |
|---|---|---|---|
| 1 | Swamp, Watery Grave, Badlands, Sol Ring, Viscera Seer, Blood Artist, Ophiomancer | Keep | Three colours in the lands, Sol Ring on turn 1, Seer and Blood Artist for the first drain, Ophiomancer for a Snake to feed the Seer every upkeep |
| 2 | Command Tower, Swamp, Talisman of Indulgence, Carrion Feeder, Gravecrawler, Zulaport Cutthroat, Demonic Tutor | Keep | Two lands and a Talisman, three cheap engine pieces (Feeder, Gravecrawler and Zulaport), and a tutor to find the next |
| 3 | Swamp, Swamp, Badlands, Priest of Forgotten Gods, Marionette Apprentice, Ophiomancer, Gravecrawler | Keep | Three lands and four plays that cost 3 or less: Ophiomancer and Gravecrawler are the fodder, Priest is the outlet (it needs two other creatures and a turn out of summoning sickness) and Marionette Apprentice drains on each death |
| 4 | Swamp, Swamp, Swamp, Mikaeus, Grave Titan, Triskelion, Grim Servant | Ship | Three lands, no rock, and every spell costs 4 to 6 |
| 6 | Underground Sea, Swamp, Swamp, Priest of Gix, Ashnod's Altar, Nim Deathmantle, Walking Ballista | Keep | Priest, Altar, Nim and a Ballista are Line 3 with a sink; the lands are on colour and the curve is 3 or less |

### What to tutor for

| Situation | Tutor for | Why, and what to watch |
|---|---|---|
| Mikaeus out, no Triskelion, 6 mana for Triskelion | Triskelion | Line 1. Cast it second |
| Triskelion out, no Mikaeus | Mikaeus | He is a creature: bring him down when the table can't answer. {3}{B}{B}{B} |
| Mikaeus and Yawgmoth out, one other nontoken non-Human creature | A second one: Blood Artist, Viscera Seer, Carrion Feeder, Gravecrawler | Line 2 needs two. Pick a creature with toughness 1 or higher that survives a -1/-1 counter |
| Nim and an Altar on the board | Priest of Gix (3 mana) | Line 3 needs no outside mana. Grave Titan needs 2 spare mana to start |
| An outlet and fodder are out, no payoff yet | Blood Artist, Mirkwood Bats or Marionette Apprentice | The first drain: Bats pays on every token made or sacrificed, Marionette Apprentice on every creature or artifact that goes to the graveyard |
| Ophiomancer or other tokens are out, no free outlet | Goblin Bombardment (cheapest) or Viscera Seer | The Snake is a body every upkeep; an outlet turns it into drain. Priest of Forgotten Gods needs two other creatures to sacrifice |
| The table has a wipe or counters | Mindbreak Trap or Counterspell, kept up | Protect the turn that completes a loop |
| An opponent has Opposition Agent | Nothing, kill the Agent | It takes whatever you search for |
| Tergrid out | Terminate or Bitter Triumph for Tergrid | Tergrid takes each nontoken permanent you sacrifice or discard: remove her first, and sacrifice only tokens (Ophiomancer's Snake, Grave Titan's Zombies, the Goat, Bastion's Soldier) until she is gone |

### Protecting the engine

| Threat | Answer in the deck |
|---|---|
| A wipe | Mikaeus's undying and Marchesa's counters bring the non-Humans back; keep cards in hand that don't rely on being on the board |
| Graveyard hate (Farewell, Bojuka Bog, Dauthi Voidwalker, Skullsnatcher) | Gravecrawler, Sauron's attack, Arnim Zola's ability and Syr Konrad's graveyard pings are off; Counterspell or An Offer You Can't Refuse the exile; the loops on the battlefield (Lines 1 to 3) and the token drain (Line 6) don't need the graveyard |
| Edicts | Keep tokens (Snake, Zombies, Goat, Soldier) and cheap fodder on the board, so the edict takes those; sacrifice a creature in response if it is the one that will be taken |
| Counters | Cast the loop piece with Counterspell or Mindbreak Trap mana up; An Offer You Can't Refuse can't hit creatures |
| Exile effects, bounce | Recast from hand or the command zone (Marchesa costs {2} more for each earlier cast); creature cards in your graveyard are still there for Gravecrawler and Sauron's attack |

### Interaction on opponents' turns

| Card | Cost, speed | What to use it on |
|---|---|---|
| Counterspell | {U}{U} instant | Any spell; the key wipe or combo piece |
| Arcane Denial | {1}{U} instant | Any spell; its caster draws up to two cards at the next upkeep and you draw one |
| An Offer You Can't Refuse | {U} instant | A noncreature spell; its controller gets two Treasures |
| Mindbreak Trap | {2}{U}{U} instant (free if an opponent cast three or more spells this turn) | A combo turn: exile any number of spells, the Aluren loop included |
| Fatal Push, Bitter Triumph, Terminate | {B}, {1}{B}, {B}{R} | Cheap creature removal; Push kills a creature of mana value 2 or less (4 or less if a permanent left the battlefield under your control this turn: a sacrifice turns it on) |
| Chaos Warp | {2}{R} instant | A permanent that is not worth a creature-removal spell, or a creature that must go now: the owner shuffles it into their library and reveals the top card, which enters if it is a permanent card |
| Lash of the Balrog | {B} sorcery (extra cost: sacrifice a creature or pay {4}) | On your own turn: destroy target creature; the sacrifice can be a token, a creature with undying or one that Marchesa returns |
| Deadly Dispute | {1}{B} instant | In response to removal or an edict on a creature: sacrifice it, draw two and make a Treasure |
| Unsummon | {U} instant | Save Marchesa, Mikaeus or Yawgmoth (Humans: no undying) from exile, tuck, a steal, an edict or a wipe (Marchesa returns to hand with no tax if you choose); return a creature of yours that was stolen; bounce a token (it vanishes, with no death trigger) or an opponent's commander (+2 tax). Do not bounce your own nontoken creature to replay its enters trigger: it loses its +1/+1 counter, gives no death trigger, Skullclamp draw or Spawn, and the recast costs full price |
| Outlets: Viscera Seer, Carrion Feeder, Woe Strider, the Altars, Phyrexian Tower | Free | In response to a steal effect or removal, to get a drain from a creature that is about to die |

### Matchups (Tiers 3 and 4)

Your tiers are t3 (Atraxa, Aurelia, Korvold, Marwyn, Tergrid) and t4 (Chulane, Edgar Markov, Krenko, Prosper, Yuriko).
The list below is the cards and plans against each commander; it is not a simulated result.

**Against combat decks** (Aurelia, Krenko, Edgar Markov, Marwyn's Craterhoof, Atraxa's poison). **Propaganda** ({2}{U}:
creatures can't attack you unless their controller pays {2} for each attacking creature) is the first answer; **Blasphemous
Act** ({8}{R}, costs {1} less per creature on the battlefield, 13 damage to each creature) clears the board and your own
non-Humans come back (undying, or Marchesa's counters); the edicts (Accursed Marauder, Plaguecrafter, Grave Pact) take
one creature at a time, a token if the table has them, so they are weak against token decks; cheap removal (Lash of the Balrog, Push,
Terminate) takes the commander.

| Opponent | Their threat | Your plan | Cards that matter |
|---|---|---|---|
| Atraxa, Praetors' Voice (t3, WUBG infect and planeswalkers) | Poison: Blighted Agent (unblockable), Plague Stinger and Skithiryx (fliers), then a proliferate every turn. Ten poison kills at any life total. Farewell exiles creatures, enchantments, artifacts and graveyards | Kill the poison creatures on sight (Fatal Push or Lash of the Balrog), race with the loops, and counter Farewell (a sorcery: Counterspell, An Offer You Can't Refuse, Mindbreak Trap). With the loops on the battlefield, the graveyard is not needed | Fatal Push, Lash of the Balrog, Terminate, An Offer You Can't Refuse, Counterspell |
| Korvold, Fae-Cursed King (t3, Jund sacrifice) | Korvold draws and grows off every sacrifice; Blood Artist, Zulaport Cutthroat, Mayhem Devil, Goblin Bombardment, Impact Tremors; Chatterfang and Pitiless Plunderer; Terror of the Peaks; Toxic Deluge and cheap removal | A mirror: your outlets and payoffs are faster and returning. Kill Korvold (Terminate). Hold a counter for Toxic Deluge or Terror of the Peaks. Edicts are weak against their tokens | Terminate, Counterspell, An Offer You Can't Refuse, Grave Pact, Mindbreak Trap |
| Marwyn, the Nurturer (t3, mono-green elves) | A board of mana elves, then Craterhoof Behemoth once Gaea's Cradle and the elves are out (Natural Order, Green Sun's Zenith, Chord of Calling, Finale of Devastation find it). Killing Craterhoof after it enters doesn't stop its trigger | Kill the mana elves early and sweep before the swing: Blasphemous Act costs {1} less per elf. Propaganda taxes the swing. Counter Craterhoof or its tutors: An Offer You Can't Refuse stops Natural Order, Green Sun's Zenith, Chord of Calling and Finale of Devastation, but not a creature | Blasphemous Act, Propaganda, Counterspell, An Offer You Can't Refuse, Mindbreak Trap |
| Tergrid, God of Fright (t3, mono-black discard and edicts) | Tergrid takes every nontoken permanent you sacrifice or discard. Edicts (Sheoldred's Edict, Plaguecrafter, Fleshbag Marauder, Innocent Blood), Liliana of the Veil, Waste Not, Painful Quandary. Their deck has its own Sheoldred and Gray Merchant. Dauthi Voidwalker and Bojuka Bog hate the graveyard | The deck's own plan is the problem: every nontoken creature you sacrifice goes to Tergrid's controller. Kill Tergrid first (Terminate, Bitter Triumph), sacrifice tokens only while she is out (Snake, Zombies, Goat, Soldier): Priest of Forgotten Gods's cost and Goblin Bombardment can run on tokens alone. Keep cheap tokens for their edicts | Terminate, Bitter Triumph, Ophiomancer, Goblin Bombardment, Grave Titan, Counterspell |
| Edgar Markov (t4, Mardu Vampires) | Eminence makes a 1/1 Vampire for every Vampire spell cast, from the command zone. Wide first-strike attacks (Edgar, Drana). Their Sanguine Bond, Vito and Exquisite Blood loops. Cheap removal (Swords, Path, Bolt, Terminate, Fatal Push, Anguished Unmaking), Damn, New Blood, Teferi's Protection | Propaganda and Blasphemous Act hold the board. Their Exquisite Blood and Bloodthirsty Conqueror gain life when you lose it: Grim Tutor, Bitter Triumph, Yawgmoth, Bolas's Citadel (the mana value of each card cast off the top), the Talismans and the shocklands start their loop, so don't pay life when their pieces are out | Propaganda, Blasphemous Act, Grave Pact, Terminate, An Offer You Can't Refuse, Counterspell |
| Prosper, Tome-Bound (t4, Rakdos exile and Treasure) | Exiles cards to play them and makes a Treasure each time; Opposition Agent (steals your tutors); Bolas's Citadel + Sensei's Divining Top + Aetherflux Reservoir; Underworld Breach; Toxic Deluge, Blasphemous Act, Delayed Blast Fireball | A wipe is weak against the undying and Marchesa returns. Kill Opposition Agent on sight and don't tutor under it. Counter the Citadel or Breach (An Offer You Can't Refuse stops Underworld Breach, an enchantment, but gives them two Treasures) | Terminate, Counterspell, An Offer You Can't Refuse, Mindbreak Trap, Fatal Push |
| Yuriko, the Tiger's Shadow (t4, Dimir ninjas) | Cheap evasive attackers (Ornithopter, Faerie Seer, Spectral Sailor), then ninjutsu Yuriko or another Ninja: each Ninja hit reveals a card and you lose life equal to its mana value. Counterspell, Force of Will, Fierce Guardianship, Flare of Denial, Misdirection; Cyclonic Rift; Rhystic Study | Propaganda taxes the attackers they need. Keep blockers back: Grave Titan's Zombies and the Goat are blockers. Kill the ninjas (Push, Lash of the Balrog). Cast the creature pieces into their counters, and keep life high against the reveal | Propaganda, Fatal Push, Lash of the Balrog, Terminate, Counterspell |

### Common mistakes

1. Casting Marchesa or the loop piece into open counters. Hold Counterspell or Mindbreak Trap mana.
2. Sacrificing a creature with no outlet-and-payoff plan, or while Tergrid is out.
3. Expecting Priest of Forgotten Gods, Ophiomancer or Marionette Apprentice to return: they are Humans, so Mikaeus gives them no undying.
4. Running the Yawgmoth loop with one undying creature, or with Mikaeus as one of the two.
5. Putting Marchesa in the command zone when she died with a counter and you want her back.
6. Casting Triskelion before Mikaeus is safe, or before the table is tapped.
7. Paying Priest of Forgotten Gods's cost with Mikaeus, Marchesa or a creature that carries a counter when a token would do.
8. Counting on a token to come back: Marchesa returns cards only, so the Snake, Servo, Spawn, Scion and Zombies are fodder.
9. Tutoring while an opponent controls Opposition Agent.
10. Overextending into a wipe when the recursion isn't online (no Mikaeus, no counters).

## What the simulator cannot do yet

- **The attack AI does not aim at the life leader for dethrone.** The counters work mechanically, but no attack logic
  picks the player with the most life to set up Marchesa's returns. In the simulator the counters come from Mikaeus's
  undying, Carrion Feeder, Triskelion and Walking Ballista rather than from combat.
- **There is no Marchesa-specific AI.** The deck plays the generic policy plus `data/plans/marchesa.toml` (priorities for the
  outlets, payoffs and Marchesa). When to sacrifice a countered creature before the end step, when to cast Blasphemous Act and
  how to pay for Nim Deathmantle are not modelled as plans.
- **Commander return.** Marchesa's return (and Kaya's Ghostform's) takes a commander only from the graveyard, as the rules do:
  a commander put in the command zone is a new object and cannot be returned, so the simulator leaves her in the graveyard
  while her own return is pending.
- **The Yawgmoth loop check.** The simulator requires two nontoken undying creatures for the Yawgmoth, Mikaeus and fodder
  loop, as the rules do.
- **Syr Konrad's "a creature card leaves your graveyard" trigger is not modelled.** The simulator pings for a creature dying and for a creature card milled or discarded, and it plays {1}{B}: each player mills a card, but undying and Marchesa returns, Gravecrawler, Nim Deathmantle and Sauron's attack ping nothing, so Konrad is worth less in a simulated game than at the table.
- **Unsummon is played only as removal.** The AI casts it on the opponent's most valuable creature, as if it were a destroy spell; it never casts it to protect Marchesa, Mikaeus or Yawgmoth and never bounces its own enters-the-battlefield creatures. An engine commander bounced by its owner always goes to the command zone (a person may leave Marchesa in hand, rule 903.9b).
- **Pawn of Ulamog + Gravecrawler + Phyrexian Altar + a Zombie is not played as a line.** Each Spawn goes to the Altar for any colour, so the deaths and the mana are infinite and Walking Ballista is a sink, but the simulator has no entry for it: Pawn counts as card value (Spawns, Skullclamp draws, Grave Pact and payoff triggers).

## Mana

34 lands: Badlands, Barad-dûr, Blood Crypt, Bloodstained Mire, Command Tower, Crumbling Necropolis, Drowned
Catacomb, Luxury Suite, Morphic Pool, Path of Ancestry, Phyrexian Tower, Polluted Delta, Scalding Tarn, Shivan Reef,
Steam Vents, Sulfur Falls, Underground River, Underground Sea, Volcanic Island, Watery Grave, 3 Island, 2 Mountain and
9 Swamp. Twenty-three lands make {B} (24 counting Phyrexian Tower's {B}{B} when you sacrifice a creature), 17 make {U} and 14 make {R}. Six mana rocks, five of which add colour (Sol Ring makes {C}{C}): four can make {B} (Arcane Signet, Rakdos
Signet, Talisman of Dominance, Talisman of Indulgence), three {U} (Arcane Signet, Talisman of Dominance, Talisman of Creativity), four {R} (Arcane Signet, Rakdos Signet, Talisman of Indulgence, Talisman of Creativity); the Signets cost {1} to use and the Talismans
deal 1 damage to you for coloured mana, and so do Shivan Reef ({U} or {R}) and Underground River ({U} or {B}).

- **Heavy black:** Mikaeus ({3}{B}{B}{B}), Bolas's Citadel ({3}{B}{B}{B}) and Grave Pact ({1}{B}{B}{B}) are the hardest
  costs; the rest of the black cards need one or two {B}.

- **Marchesa needs all three** ({1}{U}{B}{R}): count the sources before you cast her.

## Bracket and Rule 0

Four Game Changers: Bolas's Citadel, Demonic Tutor, Gamble and Imperial Seal. Disclose the sacrifice and recursion loops described above.

### Protection, recursion and planeswalkers

Hexing Squelcher stops your spells being countered and gives your other creatures ward—pay 2 life. Sorin, Imperious Bloodlord gives a
creature deathtouch and lifelink, puts a counter on a Vampire, can sacrifice a Vampire for damage and life, or puts a
Vampire from hand onto the battlefield. Nicol Bolas, Dragon-God supplies draw and opposing exile, creature or
planeswalker destruction, and other planeswalkers' loyalty abilities. Gamble and Imperial Seal provide tutors;
Gamble discards at random, while Seal puts its card on top and costs 2 life. Nibelheim Aflame uses one of your
creatures' power to damage every other creature; its flashback discards your hand and draws four instead. Chaos Warp
({2}{R} instant) has the owner shuffle any target permanent into their library and reveal the top card, which enters if it is a
permanent card: removal for a noncreature permanent, with a chance the owner puts a permanent in. Cabal Ritual ({1}{B}
instant) adds {B}{B}{B}, or {B}{B}{B}{B}{B} with seven or more cards in your graveyard: one extra {B} (three with threshold)
toward Mikaeus's {B}{B}{B} or Grave Titan the turn it is needed. Talisman of Creativity ({2}) taps for {C}, or for {U} or {R} and 1 damage to you.

## Decklist by type (100)
**Commander (1).** Marchesa, the Black Rose

**Creatures (26).** Accursed Marauder, Arnim Zola Bio-Fanatic, Blood Artist, Carrier Thrall, Carrion Feeder, Gonti Lord of Luxury, Grave Titan, Gravecrawler, Grim Servant, Hexing Squelcher, Marionette Apprentice, Mikaeus the Unhallowed, Mirkwood Bats, Ophiomancer, Pawn of Ulamog, Plaguecrafter, Priest of Forgotten Gods, Priest of Gix, Sauron the Necromancer, Syr Konrad the Grim, Triskelion, Viscera Seer, Walking Ballista, Woe Strider, Yawgmoth Thran Physician, Zulaport Cutthroat

**Enchantments (5).** Bastion of Remembrance, Black Market Connections, Goblin Bombardment, Grave Pact, Propaganda

**Artifacts (12).** Altar of Dementia, Arcane Signet, Ashnod's Altar, Bolas's Citadel, Nim Deathmantle, Phyrexian Altar, Rakdos Signet, Skullclamp, Sol Ring, Talisman of Creativity, Talisman of Dominance, Talisman of Indulgence

**Sorceries (8).** Blasphemous Act, Demonic Tutor, Diabolic Tutor, Gamble, Grim Tutor, Imperial Seal, Lash of the Balrog, Nibelheim Aflame

**Instants (12).** An Offer You Can't Refuse, Arcane Denial, Bedevil, Bitter Triumph, Cabal Ritual, Chaos Warp, Counterspell, Deadly Dispute, Fatal Push, Mindbreak Trap, Terminate, Unsummon

**Lands (34).** Badlands, Barad-dûr, Blood Crypt, Bloodstained Mire, Command Tower, Crumbling Necropolis, Drowned Catacomb, Luxury Suite, Morphic Pool, Path of Ancestry, Phyrexian Tower, Polluted Delta, Scalding Tarn, Shivan Reef, Steam Vents, Sulfur Falls, Underground River, Underground Sea, Volcanic Island, Watery Grave, 3 Island, 2 Mountain, 9 Swamp

**Planeswalkers (2).** Nicol Bolas Dragon-God, Sorin Imperious Bloodlord

## Import list (100)

```
1 Accursed Marauder
1 Altar of Dementia
1 An Offer You Can't Refuse
1 Arcane Denial
1 Arcane Signet
1 Arnim Zola, Bio-Fanatic
1 Ashnod's Altar
1 Badlands
1 Barad-dûr
1 Bastion of Remembrance
1 Bedevil
1 Bitter Triumph
1 Black Market Connections
1 Blasphemous Act
1 Blood Artist
1 Blood Crypt
1 Bloodstained Mire
1 Bolas's Citadel
1 Cabal Ritual
1 Carrier Thrall
1 Carrion Feeder
1 Chaos Warp
1 Command Tower
1 Counterspell
1 Crumbling Necropolis
1 Deadly Dispute
1 Demonic Tutor
1 Diabolic Tutor
1 Drowned Catacomb
1 Fatal Push
1 Gamble
1 Goblin Bombardment
1 Gonti, Lord of Luxury
1 Grave Pact
1 Grave Titan
1 Gravecrawler
1 Grim Servant
1 Grim Tutor
1 Hexing Squelcher
1 Imperial Seal
1 Lash of the Balrog
1 Luxury Suite
1 Marchesa, the Black Rose
1 Marionette Apprentice
1 Mikaeus, the Unhallowed
1 Mindbreak Trap
1 Mirkwood Bats
1 Morphic Pool
1 Nibelheim Aflame
1 Nicol Bolas, Dragon-God
1 Nim Deathmantle
1 Ophiomancer
1 Path of Ancestry
1 Pawn of Ulamog
1 Phyrexian Altar
1 Phyrexian Tower
1 Plaguecrafter
1 Polluted Delta
1 Priest of Forgotten Gods
1 Priest of Gix
1 Propaganda
1 Rakdos Signet
1 Sauron, the Necromancer
1 Scalding Tarn
1 Shivan Reef
1 Skullclamp
1 Sol Ring
1 Sorin, Imperious Bloodlord
1 Steam Vents
1 Sulfur Falls
1 Syr Konrad, the Grim
1 Talisman of Creativity
1 Talisman of Dominance
1 Talisman of Indulgence
1 Terminate
1 Triskelion
1 Underground River
1 Underground Sea
1 Unsummon
1 Viscera Seer
1 Volcanic Island
1 Walking Ballista
1 Watery Grave
1 Woe Strider
1 Yawgmoth, Thran Physician
1 Zulaport Cutthroat
3 Island
2 Mountain
9 Swamp
```
