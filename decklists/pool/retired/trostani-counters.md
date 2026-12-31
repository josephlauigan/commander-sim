# Trostani, Selesnya's Voice — Selesnya Counters, Blink and Lifegain

**Retired 2026-12-08 (JD).** This is the Trostani, Selesnya's Voice counters, blink and lifegain list as it stood when the
deck became the Emiel the Blessed tokens deck (key `emiel`, now `captain_sisay` since 2026-12-20, `decklists/JD/captain_sisay_legends.md`). The `trostani` key left the
simulator and practice catalog the same day and stays only as a testkit seat of its card code (`testkit::retired_decks`,
key `trostani_retired`), seated with this guide's Import list, so that list is frozen: the tests read it (`include_str!`),
and editing or moving this file changes or breaks them. Findings of the deck's history: `audit/captain_sisay/FINDINGS.md`.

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
  Akroma's Will (its second mode gives indestructible and protection from each colour; with Trostani out you may choose both modes) cover them.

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
4. Aetherflux Reservoir turns the surplus into damage: pay 50 life for 50 damage to any target. The life is a cost, so you
   need more than 50 life (at exactly 50 you drop to 0 and lose before the damage resolves), and it kills any one opponent at 50 life or less.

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

### Interaction on opponents' turns

Most of it is white, so keep {W} untapped from turn 3 (Swords, Path and Ephemerate cost {W}), and {1}{G} once the doublers are out (Heroic Intervention). Cast a protection spell in response, with the removal or sweeper still on the stack: it lasts until end of turn only.

**Removal at instant speed**

- **Swords to Plowshares** ({W}, instant): exile target creature; its controller gains life equal to its power. Best on a creature with small power (Prosper is 1/4, so it gives 1 life) and on the commander that runs the table (Krenko, Korvold, Aurelia, Edgar Markov, Yuriko). On a creature with large power, use Path if you hold it.
- **Path to Exile** ({W}, instant): exile target creature; its controller may fetch a basic land onto the battlefield tapped. Use it on a creature with large power, or one that must go now; the land it gives helps most in the early turns, so Swords is better early on a small-power creature.
- **Generous Gift** ({2}{W}, instant): destroy target permanent; its controller creates a 3/3 Elephant. Use it on a permanent that Swords and Path cannot touch: an enchantment engine (Aluren, Sanguine Bond, Blood Moon, Oppression), an artifact, a planeswalker (Oko). On a creature, prefer Swords or Path.
- **Prayer of Binding** ({3}{W}, flash enchantment): when it enters, exile up to one target nonland permanent an opponent controls until it leaves, and you gain 2 (Archangel of Thune and Heliod, Sun-Crowned trigger on the gain). Cast it at the end of the opponent's turn or in response to a spell or ability that needs its target: it takes the one permanent that decides the game, and the permanent returns if the enchantment is removed. It is an enchantment you control, so it also adds one to Sphere of Safety's count.
- **Boseiju, Who Endures** (channel {1}{G} from the hand, instant speed): destroy target artifact, enchantment or nonbasic land an opponent controls; they may fetch a land with a basic land type. An ability, so a counterspell cannot stop it. Keep it in hand, not on the battlefield, against Blood Moon, Aluren, Sanguine Bond, Exquisite Blood and Intruder Alarm.

**Removal on your own turn**

- **Witch Enchanter** ({3}{W} creature): destroys an artifact or enchantment an opponent controls as it enters. Keep it in hand as a spell, not a land, against a table with an enchantment or artifact plan.
- **Darksteel Mutation** ({1}{W} Aura, sorcery speed): the enchanted creature becomes a 0/1 indestructible Insect artifact creature that loses its other abilities. A removal for a commander (Atraxa, Aurelia, Edgar Markov, Tergrid) when Swords and Path are gone; the creature stays on the battlefield, so it does not go to the command zone for the opponent to recast.
- **Ugin, the Ineffable's -3** destroys target permanent that is one or more colours; **Elspeth, Sun's Champion's -3** destroys each creature with power 4 or greater (yours too).
- **Austere Command** and **Sunblast Angel** are the two wipes (see "Game plan"): Sunblast Angel's enters trigger destroys all tapped creatures, and the opponents' creatures that attacked or tapped for mana on their turn are still tapped on yours.

**Protection**

- **Heroic Intervention** ({1}{G}, instant): your permanents gain hexproof and indestructible until end of turn. It answers targeted removal on any permanent (Doubling Season, Branching Evolution, Trostani) and every destroy or damage sweeper (Damn overloaded, Ruinous Ultimatum, Blasphemous Act). It does nothing against an exile, -X/-X, bounce or sacrifice effect that does not target (Farewell, Toxic Deluge, an overloaded Cyclonic Rift, an edict).
- **Flawless Maneuver** (free while you control a commander, otherwise {2}{W}, instant): your creatures gain indestructible until end of turn. Free with Trostani on the battlefield: hold it instead of mana. Creatures only.
- **Akroma's Will** ({3}{W}, instant): choose one, or both with Trostani on the battlefield. Indestructible and protection from each colour for your creatures saves the team from a destroy or damage sweeper (Damn, Blasphemous Act) and from coloured targeted removal (a coloured source cannot target or damage a creature with protection from its colour, and a coloured creature cannot block it). The flying, vigilance and double strike mode is a finishing turn.
- **Ephemerate** ({W}, instant): exile target creature you control and return it. In response to a removal spell on that creature, the spell has no target and does nothing; it also replays the creature's enters trigger and gives Trostani another gain, and rebound casts it again free at your next upkeep. Never use it on Genesis Hydra, Guiding Hydra or Wildwood Scourge (they return with no counters and die), on Kalonian Hydra with its counters, or on a token (it does not return).
- **Restoration Angel** ({3}{W}, flash 3/4 flier): when it enters, you may exile a non-Angel creature you control and return it. Cast it in response to removal on a creature, at the end of the opponent's turn to replay an enters trigger, or as a flying blocker.
- **Sunpearl Kirin** ({1}{W}, flash 2/1 flier): when it enters, return up to one other target nonland permanent you control to its owner's hand (and draw a card if it was a token). Use it in response to targeted removal on Doubling Season, Cathars' Crusade or another enchantment, or on a creature with no counters, then recast the card (a bounced creature loses its counters).
- **Emiel the Blessed's {3}** (any time you could activate an ability): exile another target creature you control and return it. The same restrictions as Ephemerate; use it on a creature with few counters.

**Static defences (no mana on the opponents' turn)**

- **Archon of Absolution:** creatures can't attack you unless their controller pays {1} for each of them.
- **Sphere of Safety:** creatures can't attack you unless their controller pays {X} for each of them, where X is the number of enchantments you control. With Archon, each attacker costs {1} plus {X}.
- **Mirri, Weatherlight Duelist:** while she is tapped, no more than one creature can attack you each combat. Attack with her on your turn when the board is safe; she stays tapped through their turn.
- **Thalia, the Survivor:** the opponents' noncreature spells cost {1} more (Fierce Guardianship, Dovin's Veto, Swan Song, a sweeper). She also gives lifelink.
- **Wall of Omens** (0/4 defender) and **Elder Gargaroth** (blocks with a trigger: a 3/3, 3 life or a card) hold the ground.

**On their end step:** Eladamri's Call ({G}{W}, instant) fetches the creature the board needs (Restoration Angel, Emiel, Felidar Sovereign), and Something Worth Saving ({1}{G}, instant) mills four and takes a permanent. Cast them with the mana you did not need.

### Matchups (Tiers 3 and 4)

Your tiers are t3 (Atraxa, Aurelia, Korvold, Marwyn, Tergrid) and t4 (Chulane, Edgar Markov, Krenko, Prosper, Yuriko). Against all ten: you win by gaining life, so the threats are what ignores the life total (poison, a drain loop, a combo, a swing wide enough to be lethal in one turn) and what removes the engine (a sweeper, an exile or bounce effect). Lead with creature spells into blue mana (Trostani, Emiel, the Hydras): Fierce Guardianship, Dovin's Veto and Swan Song cannot counter a creature spell.

- **Atraxa, Praetors' Voice (t3, WUBG infect and planeswalkers)**
  - Their plan: Atraxa (4/4 flying, vigilance, deathtouch, lifelink; proliferate at their end step) and poison: Blighted Agent (1/1, can't be blocked), Skithiryx, the Blight Dragon (flying infect), Infectious Bite, Phyresis Outbreak (a poison counter, then -1/-1 to each of your creatures for each poison counter you have), Contagion Engine. Ten poison counters kill at any life total. Oko, Thief of Crowns turns Trostani or Archangel of Thune into a 3/3 Elk with no abilities. Farewell exiles creatures, artifacts and enchantments. Rhystic Study draws them a card for each spell you cast unless you pay {1}.
  - Your plan: your life total does not protect you from poison. Exile the infect creatures when they land (Swords, Path), exile Skithiryx (exile ignores regeneration), and tax the unblockable Agent (Archon of Absolution, Sphere of Safety, Mirri tapped). Answer Oko with Prayer of Binding or Generous Gift. Pay the {1} for Rhystic Study while the mana is spare. Keep a creature or two in hand for Farewell and for the -1/-1 sweepers: your mana creatures are 1/1 or 0/1 and die to Phyresis Outbreak.
  - Cards that matter: Swords to Plowshares, Path to Exile, Generous Gift, Prayer of Binding, Archon of Absolution, Sphere of Safety.
- **Aurelia, the Warleader (t3, Boros extra combats)**
  - Their plan: Aurelia (3/4 flying, vigilance, haste; the first attack each turn untaps their creatures and adds a combat phase). Sword of Feast and Famine (protection from black and green: your green creatures cannot block it; its hit makes you discard and untaps their lands). Lyra Dawnbringer (gives other Angels, Aurelia too, +1/+1 and lifelink). Grand Abolisher (on their turn you cannot cast spells or activate abilities of artifacts, creatures or enchantments). Vandalblast overloaded ({4}{R}) destroys every artifact you control, your rocks and Aetherflux Reservoir. Blasphemous Act, Smothering Tithe (you pay {2} for each card you draw or they get a Treasure).
  - Your plan: exile Aurelia with Swords or Path at their beginning of combat (she has haste, so she attacks the turn she lands) if you hold {W}: her untap and extra combat are the whole threat. Kill Grand Abolisher on your own turn, before you pass with interaction up: Boseiju's channel is a land ability and still works, but every spell of yours is stopped on their turn. The extra combat is another declaration of attackers, so Archon of Absolution and Sphere of Safety are paid again. Aurelia flies: block her with Serra Angel, Archangel of Thune or Restoration Angel (flashed in before blockers); if the Sword is on the attacker, green creatures cannot block it, and these three are white. Keep Flawless Maneuver or Heroic Intervention for Blasphemous Act.
  - Cards that matter: Swords to Plowshares, Path to Exile, Restoration Angel, Archon of Absolution, Sphere of Safety, Heroic Intervention, Flawless Maneuver.
- **Korvold, Fae-Cursed King (t3, Jund sacrifice)**
  - Their plan: Korvold (4/4 flying) sacrifices another permanent whenever he enters or attacks and draws and grows for each sacrifice; the sacrifices drain: Blood Artist, Zulaport Cutthroat, Impact Tremors, Goblin Bombardment, Mayhem Devil. Terror of the Peaks (damage equal to the power of each creature that enters; a spell that targets it costs its caster 3 life more, your Swords included), Toxic Deluge, Assassin's Trophy and Beast Within at instant speed.
  - Your plan: the drain is your life total against their sacrifices, so keep the lifegain engine (Archangel of Thune, Rhox Faithmender) alive and answer the drain pieces: Boseiju takes Impact Tremors and Goblin Bombardment, and Swords or Path take Blood Artist, Zulaport Cutthroat or Mayhem Devil if one is the engine. Exile Korvold (Swords, Path). Keep Heroic Intervention for Assassin's Trophy or Beast Within on Doubling Season (Beast Within gives you a 3/3 Beast, which Trostani turns into 3 life). Toxic Deluge costs them life equal to X and kills creatures with toughness X or less: creatures with counters survive a small X, and mana creatures do not.
  - Cards that matter: Swords to Plowshares, Path to Exile, Heroic Intervention, Boseiju, Archangel of Thune, Rhox Faithmender.
- **Marwyn, the Nurturer (t3, mono-green elves)**
  - Their plan: Marwyn (grows for each Elf that enters, taps for {G} equal to its power), Elvish Warmaster (a 1/1 Elf each turn), Gaea's Cradle, then one swing: Craterhoof Behemoth (also in your deck), Overwhelming Stampede, Elvish Warmaster's {5}{G}{G}. Natural Order and Genesis Wave find or flood the board, and Beast Within and Kenrith's Transformation answer your engine or Trostani.
  - Your plan: stop the swing, not the board. Mirri tapped lets one creature attack you, and Archon of Absolution and Sphere of Safety charge for each creature in the swing, which a wide board of small creatures cannot pay. Cast Sunblast Angel on your turn after they tap elves for mana or attack: the elves that tapped stay tapped and die. Austere Command with the mana value 3 or less mode and the artifacts mode kills the elves and your rocks, and leaves your enchantments and your mana value 4 or greater creatures (Trostani, Emiel); it also kills your own mana creatures, Black Panther and Ennis. Elspeth's -3 takes only their big creatures. Craterhoof gives each creature +X/+X and trample, X the number of creatures they control: count their creatures before you pass.
  - Cards that matter: Mirri, Archon of Absolution, Sphere of Safety, Sunblast Angel, Austere Command, Heroic Intervention.
- **Tergrid, God of Fright (t3, mono-black discard and edicts)**
  - Their plan: Tergrid (4/5 menace) takes every nontoken permanent you sacrifice and every permanent card you discard. Oppression (a player who casts a spell discards a card), Painful Quandary (lose 5 life unless you discard when you cast a spell), Liliana of the Veil, Sheoldred's Edict (instant), Waste Not, Gray Merchant of Asphodel. Phyrexian Obliterator (5/5 trample): whenever a source deals damage to it, that source's controller sacrifices that many permanents.
  - Your plan: keep tokens on the board (Soldiers, Cats, Spirits, Centaur, Beast): the edict takes a token, and a sacrificed token gives Tergrid nothing. Against Painful Quandary pay the 5 life (your life total is the resource you have most of) rather than discard a permanent card, especially with Tergrid out. Take Oppression out with Boseiju, Prayer of Binding or Witch Enchanter: it makes you discard a card for every spell. Never block Phyrexian Obliterator with a creature that has power, or attack into it; exile it (Swords, Path, Prayer of Binding), or chump it with Wall of Omens (power 0 deals no damage). Liliana of the Veil's -2 makes you sacrifice a creature: keep a token on the board.
  - Cards that matter: Prayer of Binding, Boseiju, Witch Enchanter, Swords to Plowshares, Path to Exile, Call of the Conclave, Elspeth, Sun's Champion.
- **Chulane, Teller of Tales (t4, Bant value combo)**
  - Their plan: Chulane (2/4 vigilance: draws and drops a land with each creature spell; {3}, {T}: return a creature to hand). Aluren (any player may cast creature spells of mana value 3 or less for free, with flash), Intruder Alarm, Peregrine Drake (untaps five lands), Laboratory Maniac and Thassa's Oracle (win the game from an empty library), Craterhoof Behemoth. Counters: Counterspell, Swan Song, Fierce Guardianship, Dovin's Veto; Mystic Remora, Rhystic Study; Cyclonic Rift (overloaded for {6}{U}: bounces every nonland permanent you control); Aven Mindcensor (flash; your searches look at the top four cards only).
  - Your plan: lead with creatures (see the paragraph above), play Thalia early (their noncreature spells cost {1} more), and remove Aluren and Intruder Alarm on sight with Boseiju (an ability, so no counterspell), Witch Enchanter or Prayer of Binding. When they have seven mana open with blue showing, keep an engine enchantment and a creature in hand: nothing answers an overloaded Rift (it does not target, so Heroic Intervention is blank), and its tokens do not come back. Do not pay {4} for Mystic Remora; pay {1} for Rhystic Study while the mana is spare.
  - Cards that matter: Boseiju, Witch Enchanter, Prayer of Binding, Thalia, Trostani and the creature pieces.
- **Edgar Markov (t4, Mardu Vampires)**
  - Their plan: Edgar (4/4 first strike, haste; each Vampire spell makes a 1/1 Vampire from the command zone, and each attack puts a +1/+1 counter on each Vampire). Sanguine Bond (whenever they gain life, target opponent loses that much) and Exquisite Blood (whenever an opponent loses life, they gain that much) trigger each other without end once both are out; Blood Artist and Cruel Celebrant can start it. Bolas's Citadel (sacrifice ten nonland permanents: you lose 10). Damn (overloaded {2}{W}{W}: destroy each creature), Ruinous Ultimatum (destroy all nonland permanents you control), Anguished Unmaking, Disenchant, Teferi's Protection.
  - Your plan: remove Sanguine Bond or Exquisite Blood the turn the first of them lands (Boseiju, Prayer of Binding, Generous Gift, Witch Enchanter): the second one ends the game at any life total. Hold {1}{G} for Heroic Intervention whenever they have seven mana: it saves every permanent from Ruinous Ultimatum (Flawless Maneuver and Akroma's Will cover only your creatures) and your creatures from Damn. Exile Edgar (Swords, Path) when the Vampires multiply; his attack grows each Vampire.
  - Cards that matter: Boseiju, Prayer of Binding, Generous Gift, Heroic Intervention, Swords to Plowshares, Path to Exile.
- **Krenko, Mob Boss (t4, mono-red goblins)**
  - Their plan: Krenko (3/3; {T}: create X 1/1 Goblins, X is the Goblins they control) doubles his Goblins each turn from the turn after he lands. Kiki-Jiki copies a creature. Goblin Bombardment, Impact Tremors and Purphoros (2 damage to you for each creature that enters) drain. Blood Moon (nonbasic lands are Mountains). Blasphemous Act and Vandalblast (overloaded, artifacts).
  - Your plan: exile Krenko before his first activation: at the end of the turn he lands or on your own turn (Swords, Path, or Prayer of Binding). In their upkeep he can activate in response, and if they equip Lightning Greaves or Swiftfoot Boots answer him in response to the equip. After that, the board swings at you: Archon of Absolution and Sphere of Safety charge for every Goblin, Mirri tapped lets one attack, and Sunblast Angel on your turn kills every attacker still tapped. Blood Moon turns your ten nonbasic lands and the land side of Witch Enchanter into Mountains: keep Boseiju in hand to destroy it ({1}{G}, from the hand, at instant speed), or cast Witch Enchanter or Prayer of Binding on it, and keep basics for {G} and {W}. Heroic Intervention or Flawless Maneuver beats Blasphemous Act (13 damage does not destroy an indestructible creature).
  - Cards that matter: Swords to Plowshares, Path to Exile, Prayer of Binding, Boseiju, Sunblast Angel, Archon of Absolution, Sphere of Safety.
- **Prosper, Tome-Bound (t4, Rakdos exile and Treasure)**
  - Their plan: Prosper (1/4 deathtouch) exiles a card at their end step to play, and each card played from exile makes a Treasure. Torment of Hailfire (X times: you lose 3 life unless you sacrifice a nonland permanent or discard a card), Delayed Blast Fireball (2 damage to you and each of your creatures, 5 if cast from exile), Blasphemous Act, Toxic Deluge, Bedevil. Dauthi Voidwalker (shadow, so only a shadow creature can block it; your cards that would go to your graveyard are exiled, and they can play one of them free). Opposition Agent (flash: they control you while you search, exile what you find and play it). Aetherflux Reservoir, Bolas's Citadel.
  - Your plan: pay Torment of Hailfire with life while your life is high, and sacrifice a token when it is not; do not discard a card you need. Kill Dauthi Voidwalker on sight (Swords, Path) and do not mill (Malevolent Rumble, Something Worth Saving, Satyr Wayfinder) while it is out. Against open black mana ({2}{B} for Opposition Agent) hold Eladamri's Call, Green Sun's Zenith, Cultivate and the fetch lands until they tap out; Cartographer's Survey looks and does not search, so it is safe. The sweepers (Fireball, Act, Deluge): Heroic Intervention beats the damage ones; Deluge is -X/-X and beats nothing, so keep creatures in hand.
  - Cards that matter: Swords to Plowshares, Path to Exile, Heroic Intervention, Flawless Maneuver, Archon of Absolution.
- **Yuriko, the Tiger's Shadow (t4, Dimir ninjas)**
  - Their plan: cheap evasive attackers (Dauthi Voidwalker, Spectral Sailor), then Yuriko by commander ninjutsu ({U}{B}, return an unblocked attacker: she enters tapped and attacking) or another Ninja; each Ninja that hits you reveals their top card, puts it in their hand and you lose life equal to its mana value. Counterspell, Force of Will, Fierce Guardianship, Misdirection, Commandeer (steals a noncreature spell of yours); Cyclonic Rift; Rhystic Study and Mystic Remora; Temporal Trespass (an extra turn).
  - Your plan: ninjutsu needs an unblocked attacker, so keep an untapped blocker for each attacker you can (Wall of Omens, Serra Angel, or Restoration Angel flashed in before blockers), and make the attack cost mana (Archon of Absolution, Sphere of Safety, Mirri tapped). If Yuriko arrives, exile her before combat damage with Swords or Path ({W} each). Lead with creatures into their counters, tax their noncreature spells with Thalia, and do not pay {4} for Mystic Remora. Each Ninja hit also draws them a card, so stop the first one.
  - Cards that matter: Swords to Plowshares, Path to Exile, Restoration Angel, Wall of Omens, Archon of Absolution, Thalia, Mirri.

### Common mistakes

1. Casting creatures before Trostani or Emiel and the doublers: the earlier creatures gave no life and no counters. Play the engine first (see "Game plan").
2. Blinking the wrong creature: Genesis Hydra, Guiding Hydra and Wildwood Scourge return with no counters and die, Kalonian Hydra loses its counters, and a token (Call of the Conclave's Centaur) is gone for good. Blink Satyr Wayfinder, The Doctor, Wall of Omens, Vinelasher Adept and Sunpearl Kirin (Ennis, Emiel, Ephemerate or Restoration Angel). Restoration Angel can't blink an Angel, including itself: use Emiel or Ephemerate on it.
3. Casting Guiding Hydra with X of 0 (a 1/0 that dies), or fetching Wildwood Scourge or Genesis Hydra with Green Sun's Zenith (X is 0, so it enters with no counters).
4. Casting Doubling Season, Branching Evolution or Cathars' Crusade into open blue mana as the first spell of the turn. Make them cast a creature first; keep Heroic Intervention or Flawless Maneuver for the removal that follows.
5. Tapping out on turns 3 to 5 with Doubling Season on the battlefield and no protection in hand or mana for it.
6. Casting Austere Command or Sunblast Angel when you are ahead, or without checking your own board: Austere Command's mana value 3 or less mode kills your mana creatures and Black Panther and its mana value 4 or greater mode kills Trostani, Sunblast Angel kills your tapped creatures, Elspeth's -3 kills your power 4 or greater creatures, and Ugin's -3 can destroy your own coloured engine.
7. Paying for Aetherflux Reservoir without counting: you need more than 50 life, and the target must be at 50 life or less. Felidar Sovereign at 40 life at your upkeep is the cheaper win.
8. Treating a high life total as safety against poison (Atraxa's infect) or a drain loop (Edgar Markov's Sanguine Bond with Exquisite Blood). Remove the creature or the enchantment.
9. Playing Boseiju or Witch Enchanter as a land against a table with Blood Moon, Aluren, Sanguine Bond, Exquisite Blood, Oppression or Intruder Alarm. Hold them as the answer.
10. Attacking with every creature and leaving no untapped blocker or Mirri home against a ninja deck (Yuriko) or an extra-combat deck (Aurelia).
11. Blocking Phyrexian Obliterator or dealing it damage: the damage makes you sacrifice that many permanents. Exile it.
12. Searching (Eladamri's Call, Green Sun's Zenith, Cultivate, fetch lands, Vinelasher Adept's landcycling) into open black mana against Opposition Agent, or into Aven Mindcensor, which cuts the search to the top four cards.
13. Putting Black Panther's counters on Fabled Passage or Evolving Wilds (both are sacrificed). Keep them on one land you will not sacrifice.
14. Casting Generous Gift on a creature when Swords or Path is in hand: the owner gets a 3/3 Elephant for it.
15. Keeping a hand of only Craterhoof, Felidar Sovereign and Reservoir: they finish a game the engine has already started (see "Mulligans").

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
