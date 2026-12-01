# Trostani, Selesnya's Voice — Selesnya Counters, Blink and Lifegain

A Selesnya (green-white) deck that turns every creature entering the battlefield into life, counters or both. Doubling
Season, Branching Evolution and level 3 of Innkeeper's Talent multiply the +1/+1 counters, and Emiel the Blessed adds one
to each creature that enters and blinks creatures to replay their enters triggers. Trostani gains life equal to the
toughness of every other creature entering, so the more counters a creature enters with, the more life it gives. The life
total is the win condition: Archangel of Thune turns each gain into counters on the whole team, Felidar Sovereign wins at 40
life, Aetherflux Reservoir spends 50 life as 50 damage, and Craterhoof Behemoth ends a wide
board. It is weak to a sweeper cast before the engine is out, to exile effects on Trostani and Doubling Season, to an exile, bounce or -X/-X sweeper (nothing answers one), and to a
table that races it before the life total climbs.

| | |
|---|---|
| **Commander** | Trostani, Selesnya's Voice ({G}{G}{W}{W}, 2/5 Dryad) |
| **Bracket** | 2: no Game Changers, no two-card infinite combo, no extra turns, no mass land destruction (see "Bracket and Rule 0") |
| **Simulator** | deck key `trostani` (tiers t3 and t4); plan file `data/plans/trostani.toml`; findings in `audit/trostani/FINDINGS.md`, history in `decklists/CHANGELOG.md` |

## Strategy

### The commander

**Trostani, Selesnya's Voice** ({G}{G}{W}{W}, 2/5, Dryad). *Whenever another creature you control enters, you gain life
equal to that creature's toughness. {1}{G}{W}, {T}: Populate.*

- **The life trigger reads toughness as it resolves.** A creature that enters with counters (Kalonian Hydra, Guiding
  Hydra, Wildwood Scourge) is counted with them, so doubled counters mean doubled life. Elder Gargaroth
  enters as a 6/6 and gives 6.
- **Populate copies a creature token you control,** counters excluded: a token copy is a new token with the printed
  characteristics. Doubling Season doubles the copy, and each copy is another creature entering, so
  Trostani gains life for each.
- **She does not trigger for herself:** it is "another creature", so her own entry gains nothing.
- **Rhox Faithmender doubles every gain,** and Archangel of Thune and Heliod, Sun-Crowned trigger once per gain event, not
  per point, so one big gain is worth the same counters as one small one.
- **If she dies,** recast her from the command zone; the deck keeps working without her, at a lower life total. Her five
  toughness makes her hard to damage out, so the threats are exile, bounce and "destroy" effects: Heroic Intervention
  (hexproof stops targeted exile and bounce, indestructible stops destroy), Flawless Maneuver (free while you control a commander) and
  Akroma's Will (indestructible, and protection from each colour with Trostani out) cover them.

### The packages

Each package has a job. The 64 spells split as follows (Trostani is the 100th card, 35 lands the rest).

| Package | Cards | Job |
|---|---|---|
| Ramp (11) | Sol Ring, Arcane Signet, Moss Diamond, Talisman of Unity, Elvish Mystic, Llanowar Elves, Birds of Paradise, Topiary Lecturer, Hardbristle Bandit, Cultivate, Cartographer's Survey | Turn 2-3 mana for the four-to-five-mana engine pieces. Five mana creatures (Topiary Lecturer grows with the counter doublers; Hardbristle Bandit and Birds make any colour), four rocks, Cultivate for basics and Cartographer's Survey for two lands of any type (two landfall triggers with Felidar Retreat) |
| Counter engine (6) | Doubling Season, Branching Evolution, Innkeeper's Talent, Conclave Mentor, Cathars' Crusade, Black Panther | Multiply counters and tokens (Season doubles both, Branching doubles +1/+1 counters on your creatures, Innkeeper's Talent doubles every counter at level 3) or add them (Conclave Mentor adds one, Cathars' Crusade puts one on each creature for each creature entering, Black Panther puts one on a land for each creature entering and moves the pile onto a creature for {3} with a card and the life) |
| Emiel and blink (5) | Emiel the Blessed, Restoration Angel, Ennis Debate Moderator, Ephemerate, Sunpearl Kirin | Replay enters triggers and give each creature a new Trostani life gain; Emiel adds a counter to each entering creature for {G/W} |
| Bodies (12) | Kalonian Hydra, Wildwood Scourge, Genesis Hydra, Guiding Hydra, Mirri Weatherlight Duelist, Vinelasher Adept, Elder Gargaroth, Satyr Wayfinder, Serra Angel, The Doctor EMH, Tireless Tracker, Wall of Omens | Creatures that enter with counters, grow from them or pay out when they enter; Genesis Hydra, Guiding Hydra and Wildwood Scourge, which enter with X counters, are the mana sinks that scale with the doublers; Mirri is a 3/2 first striker that limits attackers while she is tapped |
| Lifegain and wins (6) | Archangel of Thune, Felidar Sovereign, Aetherflux Reservoir, Rhox Faithmender, Heliod Sun-Crowned, Craterhoof Behemoth | Make the life total the clock; Craterhoof finishes a wide board |
| Pillowfort (3) | Thalia the Survivor, Archon of Absolution, Sphere of Safety | Archon of Absolution and Sphere of Safety make attacking you cost mana while the life total climbs; Thalia is a lifelink body that taxes the opponents' noncreature spells |
| Reset (2) | Sunblast Angel, Austere Command | Two sweepers the deck can cast when it is behind; Austere Command picks two modes, so it can leave the enchantments or your creatures |
| Tokens and populate (4) | Call of the Conclave, Felidar Retreat, Elspeth Sun's Champion, Ugin the Ineffable | Tokens for Trostani to copy and for Doubling Season to double: Call of the Conclave makes a 3/3 Centaur for {G}{W} (the biggest copy for populate), Felidar Retreat a 2/2 Cat Beast on each land drop (or a +1/+1 counter on each creature), Elspeth three Soldiers a turn, Ugin a 2/2 Spirit a turn that draws the exiled card when it leaves |
| Draw and selection (5) | Guardian Project, Sylvan Library, Follow the Lumarets, Malevolent Rumble, Something Worth Saving | Refill; the creature-heavy list triggers Guardian Project constantly. The three cheap selection spells find a creature, land or permanent (Follow the Lumarets takes two with a life gain that turn); Malevolent Rumble and Something Worth Saving put the other cards into the graveyard, and the deck cannot get them back |
| Tutors (2) | Green Sun's Zenith, Eladamri's Call | Find a creature (Zenith: a green one, X or less) or any creature (Eladamri's Call) |
| Interaction and protection (8) | Swords to Plowshares, Path to Exile, Generous Gift, Darksteel Mutation, Heroic Intervention, Prayer of Binding, Akroma's Will, Flawless Maneuver | Spot removal (Prayer of Binding is a flash enchantment that exiles any opposing nonland permanent until it leaves, and gains 2), and the three cards that protect the engine from a destroy sweeper or targeted removal (Witch Enchanter, counted with the lands, is the artifact and enchantment answer) |

Plus 35 lands (see "Mana").

### How the deck wins

Three lines. Lines 1 and 2 are the plan; line 3 finishes when the board is ready.

#### Line 1: the life total

1. Land Trostani and one or two doublers. Each creature that enters gives life equal to its toughness.
2. Archangel of Thune puts a +1/+1 counter on each creature you control for every gain event, and Heliod, Sun-Crowned puts
   one on a creature or enchantment. The counters raise toughness, so the next entry gains more.
3. At 40 life Felidar Sovereign wins at your upkeep. It checks at the beginning of your upkeep, so you must survive to it with
   the card on the battlefield, and Rhox Faithmender's doubling gets you there a turn earlier.
4. Aetherflux Reservoir turns the surplus into damage: pay 50 life for 50 damage to one target. You pay it at 50 life or
   more (and lose the game at exactly 50 unless the damage wins), and it kills any one opponent at 50 life or less.

#### Line 2: the counter engine

**Doubling Season** ({4}{G}), **Branching Evolution** ({2}{G}) and **Innkeeper's Talent** at level 3 ({1}{G}, then {G} for level 2 and {3}{G} for level 3) stack
as multipliers: a single +1/+1 counter becomes 2 with Season, 4 with Branching, and 8 with the level 3 Talent; Conclave
Mentor adds one before each doubling is applied, in the order you choose.

- **Entering with counters:** Kalonian Hydra enters with four counters, Guiding Hydra or Wildwood Scourge with X. With Doubling Season Kalonian enters with eight; with Season and Branching, sixteen.
- **Kalonian Hydra's attack trigger doubles the counters on each creature you control;** the doubling is put as counters, so
  Doubling Season doubles it again (a creature with three counters ends at nine, not six). A creature with no counters stays
  at none.
- **Vinelasher Adept** ({4}{G}{G}, 2/4 reach) puts three +1/+1 counters on target creature when it enters: six with Doubling
  Season, twelve with Branching Evolution as well, and Wildwood Scourge grows once. Restoration Angel, Ennis and Emiel's
  {3} blink replay it. Its basic landcycling {2} turns it into a land early, so it is rarely a dead card.
- **Guiding Hydra** ({X}{W}, enters as a 1/0 with X counters) spreads them: at the beginning of combat on your turn it may
  remove one of its own counters to put a +1/+1 counter on each other creature you control. Doubling Season, Branching
  Evolution and Conclave Mentor apply to each creature that gets one, and Wildwood Scourge grows once for each other non-Hydra
  creature that gets one. Cast it with X of at least 2 (at X=0 it dies, and one counter would leave it a 1/0 after the first trigger);
  a blink returns it with no counters, so it dies.
- **Gavony Township** ({2}{G}{W}, {T}) puts a counter on each creature you control, every turn, with no card in hand.
- **Black Panther, Wakandan King** ({G}{W}, 2/2 first strike) puts a +1/+1 counter on a land you control whenever it or another
  creature you control enters, so every creature leaves a counter that a sweeper or a blink cannot take. Keep them on one land:
  {3} moves all of that land's counters onto a creature, and you gain that much life (Heliod, Archangel of Thune and Rhox
  Faithmender all read it) and draw a card. Doubling Season and Innkeeper's Talent level 3 double the counters put on the land,
  and again the counters that land on the creature (the move removes and puts them), where Branching Evolution and Hardened Scales
  apply too; the life is the number taken off the land. Do not put them on Fabled Passage or Evolving Wilds.
- **Call of the Conclave** ({G}{W} sorcery) makes a 3/3 Centaur: Trostani gains 3 life when it enters (6 with Doubling Season, which
  makes two), populate copies it, and each token is a trigger for Cathars' Crusade and Black Panther. A token that is blinked is
  gone for good, so do not blink it.
- **Ugin, the Ineffable** ({6}, loyalty 4) +1 exiles the top card of your library face down and makes a 2/2 Spirit (Trostani gains
  2 life, populate can copy it, and it is a trigger for Cathars' Crusade and Black Panther); when that Spirit leaves the
  battlefield, you put the exiled card into your hand, so a blink or a removal spell on the Spirit puts the card into your hand. -3 destroys a
  coloured permanent: your own engine enchantments and creatures are coloured too, so choose the target with care. Colourless
  spells cost {2} less (Sol Ring, Arcane Signet, Moss Diamond, Talisman of Unity and Aetherflux Reservoir).
- **Ennis, Debate Moderator** ({1}{W}, 1/1) exiles up to one other creature you control when it enters (a token is gone for good, so
  choose a creature card; an Ugin Spirit is the exception, since its leaving puts the exiled card into your hand), and that creature returns under your control at the beginning of the next end step: Trostani gains life for
  it again, and its enters trigger replays. At your end step Ennis gets a +1/+1 counter if any card was put into exile this turn, two
  with Doubling Season. It only exiles your own creatures: choose none rather than blink Genesis Hydra, Guiding Hydra or a creature
  loaded with counters.
- **Mirri, Weatherlight Duelist** ({1}{G}{W}, 3/2 first strike) makes each opponent block with at most one creature when she
  attacks, and while she is tapped no more than one creature can attack you each combat: attack with her when the board is
  safe, and she then guards your life total through the opponents' turns. She does not enter with counters, so Trostani gains 2.
- **Felidar Retreat** ({3}{W}) turns every land into a trigger: choose a 2/2 Cat Beast token (Trostani gains 2 life, and
  Doubling Season doubles it) or a +1/+1 counter on each creature you control (the doublers apply, and
  Wildwood Scourge grows once for each other creature that gets one).
- **Cathars' Crusade** puts a counter on each creature you control whenever a creature enters; the counters are put as the
  trigger resolves, and with Wildwood Scourge on the table each is another counter on the Scourge.
- **Counters are lost when a creature is blinked or bounced:** blink the creature with an enters trigger and few counters,
  not Kalonian Hydra.

#### Line 3: Craterhoof Behemoth

**Craterhoof Behemoth** ({5}{G}{G}{G}): *Haste. When it enters, creatures you control gain trample and get +X/+X until end
of turn, where X is the number of creatures you control.* Elspeth, Sun's Champion's three Soldiers (six with Doubling Season), Trostani's populate and Ugin's Spirits fill the board.
Eladamri's Call and Green Sun's Zenith (X=8) find it.

### Game plan

1. **Turns 1-3: mana.** Play a dork or rock on turn 1-2 and add Topiary Lecturer, Hardbristle Bandit, Black Panther or
   Cultivate on turn 2-3. Keep Heroic Intervention, Flawless Maneuver or a Swords up from turn 3.
2. **Turns 3-5: the engine.** The best order is Trostani or Emiel first (so every later creature gives life or a counter),
   then Branching Evolution and Doubling Season, then the creatures that enter with counters.
3. **Emiel's {3} blink** replays a creature's enters trigger and gives another Trostani gain. Good targets: Satyr Wayfinder (a land
   from the top four), The Doctor (a counter on each countered creature), Wall of Omens (a card), Restoration Angel, Sunpearl Kirin and
   Ennis (its enters trigger exiles another creature of yours). Do not blink Genesis Hydra or Guiding Hydra (they return with no counters and die; Genesis Hydra's reveal is a cast trigger, so a blink never repeats it) or a creature loaded with counters.
4. **Turn 5+: the life total.** Sit above 40, play Felidar Sovereign and, if the table can't punish a stall, finish with
   Aetherflux Reservoir or a Craterhoof turn.
5. **Hold the wipes.** Cast Austere Command or Sunblast Angel only when the board is lost. Sunblast Angel destroys all
   tapped creatures, including your own mana creatures, so tap your lands first and keep dorks for after it resolves.
   Elspeth's -3 destroys every creature with power 4 or more: yours with counters too.

### Mulligans

Keep a hand with two or three lands, a mana source and one of: an engine card, a creature with an enters trigger, a
protection spell. A hand of only engine cards and expensive creatures with no mana is a mulligan. Do not keep Craterhoof
or Felidar Sovereign for the first draw; they win a game the engine has already started. Sylvan Library
costs 4 life for each extra card, which this deck's lifegain pays back.

### What to tutor for

- **Green Sun's Zenith:** the green creature the board is missing: Elder Gargaroth (X=5) for a body that gains life or
  draws, Kalonian Hydra (X=5) with Doubling Season, Craterhoof (X=8) as the finisher. Do not fetch Wildwood Scourge: it
  enters with X counters and X would be zero.
- **Eladamri's Call:** any creature: Felidar Sovereign for a win, Emiel when the engine needs the counters.

### Protecting the engine

- **Doubling Season, Branching Evolution, Cathars' Crusade** and the other enchantments are
  vulnerable to Boseiju-style effects, Austere Command and Nevinyrral's Disk (Heliod is indestructible, so only exile or bounce removes
  it), and nothing in the deck gives them shroud: protect them with Heroic Intervention (Flawless Maneuver and
  Akroma's Will give indestructible to creatures only).
- **Against a sweeper:** Heroic Intervention (hexproof and indestructible) and Flawless Maneuver (indestructible) save the board from a
  destroy sweeper; Akroma's Will gives indestructible and protection from each colour. Nothing answers an exile, bounce or -X/-X
  sweeper (Farewell, an overloaded Cyclonic Rift, Toxic Deluge), and nothing shields the deck from lethal damage or a drain or combo win.
- **Boseiju, Who Endures** answers a problem artifact, enchantment or nonbasic land from the hand for {1}{G} (one less for each legendary creature you control).

## What the simulator cannot do yet

- **The AI plays the deck from card code and a small plan, not a full strategy.** `data/plans/trostani.toml` holds the
  priorities for the engine cards and Trostani. Card code decides when to use Gavony Township and Castle
  Ardenvale (an opponent's end step with the spare mana), when to populate, which Elder Gargaroth mode to take, when
  Aetherflux Reservoir shoots (only a kill, never while Felidar Sovereign would win at the next upkeep)
  and when Sunblast Angel is cast (whenever none of its own creatures would die, so also as a plain 4/5 flier). Emiel pays his
  {G/W} whenever it can, and which creature to blink is the generic rule: there is no mana reserve for Heroic Intervention, and Austere Command's mode choice is not tuned for the deck. Black Panther's {3} move is used only at an opponent's end step with the mana to spare.
- **Guiding Hydra's AI:** the AI moves a counter at the beginning of combat when the other creatures get at least two counters in all and the
  Hydra keeps its life; it weighs counter totals only (not who attacks), never uses a Hydra kept at one counter, and a protective blink
  (Ephemerate, Restoration Angel) of a Hydra or a Wildwood Scourge is not checked: it returns with no counters and dies.
- **Mirri, Ugin and Ennis:** the AI does not weigh Mirri's block cap or her staying tapped when it chooses attackers, and opponents' blocks do not account for her;
  her restriction ends if she leaves before blockers and covers only the opponent she attacks in a split attack. Ugin's exiled card is tied to the first of two
  Spirits under Doubling Season. Ennis's counter counts only exiles from the battlefield and Ugin's +1, and the AI never exiles a token with it.
- **Prayer of Binding's AI:** the AI casts it in its own main phase when an opposing nonland permanent is worth exiling, and holds it otherwise; it is not cast at an opponent's end step
  or against a lethal attacker, and cast in response to an opposing combo it may exile a different permanent from the combo piece. It does not weigh the card it holds when choosing
  what to protect or what to destroy, and the opposing AI rarely aims removal at it to free that card (unmeasured).

## Mana

35 land slots (34 lands and one modal double-faced card): Command Tower, Path of Ancestry, Exotic Orchard, Temple Garden, Sunpetal Grove, Fabled Passage, Evolving Wilds,
Gavony Township, Boseiju Who Endures, Castle Ardenvale, Witch Enchanter // Witch-Blessed Meadow, 12 Forest and 12 Plains. Twenty-one lands make {W} and twenty make
{G} (counting Command Tower, Path of Ancestry, Exotic Orchard, Temple Garden, Sunpetal Grove, Fabled Passage and Evolving
Wilds for both). Eleven ramp cards on top: five mana creatures (Elvish Mystic, Llanowar Elves, Birds of Paradise, which
also makes {W}, Topiary Lecturer and Hardbristle Bandit), four rocks (Sol Ring, Arcane Signet, Moss Diamond, which enters
tapped and makes {G} only, and Talisman of Unity, {G} or {W} for 1 damage to you), Cultivate and Cartographer's Survey.

- **Trostani needs {G}{G}{W}{W}** and Craterhoof {5}{G}{G}{G}: count both colours before you cast either.
- **Tapped lands:** Path of Ancestry always, Sunpetal Grove and Castle Ardenvale unless you control the right land, Fabled
  Passage and Evolving Wilds (they fetch a tapped land), Temple Garden for 2 life or tapped.
- **Exotic Orchard** makes only colours an opponent's land could make; with one-colour opposition it may make none.
- **Castle Ardenvale** ({2}{W}{W}, {T}: a 1/1 Human) and **Gavony Township** ({2}{G}{W}, {T}) are the deck's lands that
  work late; Gavony makes {C} for itself.
- **Witch Enchanter // Witch-Blessed Meadow** is the 35th land slot. Played as a land it taps for {W} and enters tapped unless you
  pay 3 life; cast as a creature ({3}{W}, 2/2 Human Warlock) it destroys an artifact or enchantment an opponent controls as it
  enters, and Trostani and Emiel reward it like any creature. Either way it triggers Felidar Retreat if you play it as a land.
- **Fixing:** Cultivate finds either basic and Cartographer's Survey any two lands from the top seven (Gavony Township, Boseiju and the duals included); Hardbristle Bandit and Birds of Paradise make any colour.

## Bracket and Rule 0

Bracket 2: no Game Changers and no two-card infinite combo. There are no extra turns and no mass
land destruction, and the only tutors are Green Sun's Zenith and Eladamri's Call (both creature-only). Tell the table before the game about Aetherflux Reservoir (50 damage for 50 life, as often as the
life total allows), that the deck has two sweepers (Austere Command and Sunblast Angel) it only casts when behind, and that Archon of
Absolution and Sphere of Safety make attacking you cost mana.

## Decklist by type (100)
**Commander (1).** Trostani, Selesnya's Voice

**Lands (34).** Boseiju Who Endures, Castle Ardenvale, Command Tower, Evolving Wilds, Exotic Orchard, Fabled Passage, Gavony Township, Path of Ancestry, Sunpetal Grove, Temple Garden, 12 Forest, 12 Plains

**Creatures (32).** Archangel of Thune, Archon of Absolution, Birds of Paradise, Black Panther Wakandan King, Conclave Mentor, Craterhoof Behemoth, Elder Gargaroth, Elvish Mystic, Emiel the Blessed, Ennis Debate Moderator, Felidar Sovereign, Genesis Hydra, Guiding Hydra, Hardbristle Bandit, Heliod Sun-Crowned, Kalonian Hydra, Llanowar Elves, Mirri Weatherlight Duelist, Restoration Angel, Rhox Faithmender, Satyr Wayfinder, Serra Angel, Sunblast Angel, Sunpearl Kirin, Thalia the Survivor, The Doctor EMH, Tireless Tracker, Topiary Lecturer, Vinelasher Adept, Wall of Omens, Wildwood Scourge, Witch Enchanter // Witch-Blessed Meadow

**Planeswalkers (2).** Elspeth Sun's Champion, Ugin the Ineffable

**Enchantments (10).** Branching Evolution, Cathars' Crusade, Darksteel Mutation, Doubling Season, Felidar Retreat, Guardian Project, Innkeeper's Talent, Prayer of Binding, Sphere of Safety, Sylvan Library

**Artifacts (5).** Aetherflux Reservoir, Arcane Signet, Moss Diamond, Sol Ring, Talisman of Unity

**Sorceries (7).** Austere Command, Call of the Conclave, Cartographer's Survey, Cultivate, Follow the Lumarets, Green Sun's Zenith, Malevolent Rumble

**Instants (9).** Akroma's Will, Eladamri's Call, Ephemerate, Flawless Maneuver, Generous Gift, Heroic Intervention, Path to Exile, Something Worth Saving, Swords to Plowshares

## Import list (100)

```
1 Aetherflux Reservoir
1 Akroma's Will
1 Arcane Signet
1 Archangel of Thune
1 Archon of Absolution
1 Austere Command
1 Birds of Paradise
1 Black Panther, Wakandan King
1 Boseiju, Who Endures
1 Branching Evolution
1 Call of the Conclave
1 Cartographer's Survey
1 Castle Ardenvale
1 Cathars' Crusade
1 Command Tower
1 Conclave Mentor
1 Craterhoof Behemoth
1 Cultivate
1 Darksteel Mutation
1 Doubling Season
1 Eladamri's Call
1 Elder Gargaroth
1 Elspeth, Sun's Champion
1 Elvish Mystic
1 Emiel the Blessed
1 Ennis, Debate Moderator
1 Ephemerate
1 Evolving Wilds
1 Exotic Orchard
1 Fabled Passage
1 Felidar Retreat
1 Felidar Sovereign
1 Flawless Maneuver
1 Follow the Lumarets
1 Gavony Township
1 Generous Gift
1 Genesis Hydra
1 Green Sun's Zenith
1 Guardian Project
1 Guiding Hydra
1 Hardbristle Bandit
1 Heliod, Sun-Crowned
1 Heroic Intervention
1 Innkeeper's Talent
1 Kalonian Hydra
1 Llanowar Elves
1 Malevolent Rumble
1 Mirri, Weatherlight Duelist
1 Moss Diamond
1 Path of Ancestry
1 Path to Exile
1 Prayer of Binding
1 Restoration Angel
1 Rhox Faithmender
1 Satyr Wayfinder
1 Serra Angel
1 Sol Ring
1 Something Worth Saving
1 Sphere of Safety
1 Sunblast Angel
1 Sunpearl Kirin
1 Sunpetal Grove
1 Swords to Plowshares
1 Sylvan Library
1 Talisman of Unity
1 Temple Garden
1 Thalia, the Survivor
1 The Doctor, EMH
1 Tireless Tracker
1 Topiary Lecturer
1 Trostani, Selesnya's Voice
1 Ugin, the Ineffable
1 Vinelasher Adept
1 Wall of Omens
1 Wildwood Scourge
1 Witch Enchanter // Witch-Blessed Meadow
12 Forest
12 Plains
```
