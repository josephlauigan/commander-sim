# Thraximundar — Grixis Sacrifice and Recursion

A Grixis (blue-black-red) sacrifice and recursion deck. Sacrifice outlets and death payoffs turn every creature that
dies into drain, and two returning effects bring the creatures back: Mikaeus, the Unhallowed gives the non-Humans undying,
and Marchesa returns any creature card that dies with a +1/+1 counter. The commander, Thraximundar, is the top end: a
seven-mana 6/6 with haste that makes a player sacrifice a creature every time he attacks and grows from every creature
any player sacrifices. Enter-the-battlefield creatures (Grave Titan,
Grim Servant, Plaguecrafter, Fleshbag Marauder, Gonti) pay out again each time they come back, and a few loops win on the spot, all of them with Mikaeus on the battlefield: Mikaeus with
Triskelion, Yawgmoth with two undying creatures. Eldrazi Monument gives every creature of yours flying and indestructible and, with
Tombstone Stairwell, turns the Zombies into a permanent army.
Token makers (Ophiomancer, Grave Titan, Woe Strider) feed the outlets, and Priest of Forgotten Gods, Goblin Bombardment,
Mirkwood Bats and Marionette Apprentice turn that fodder into drain. Liliana the Repentant's exhaust is the deck's one
reanimation (once for each Liliana; a Liliana that dies with her counter comes back through Marchesa and can exhaust again),
and chapter II of Braids's Frightful Return is its one regrowth to hand.
Four self-mill cards fill the graveyard: Liliana (two cards for each creature or planeswalker of yours that enters),
Stitcher's Supplier (three cards as it enters and three as it dies), Dark Matter Manipulator (three as it enters, and it grows
with the graveyard) and Unmarked Grave (any nonlegendary card). The graveyard feeds Sauron's attack, Arnim Zola's
two-creature condition, Syr Konrad's pings, Tombstone Stairwell and the Manipulator's size, and Liliana's exhaust and Braids's
chapter II return what the fillers bin.
It is weak to graveyard hate and exile effects, to a table that kills the outlets before the engine runs, to
decks that punish the life it pays (Grim Servant, Talisman of Dominance, the shocklands), and, because Liliana mills every
time a creature enters, to a long game in which she stays out (see "Liliana the Repentant and the library").

| | |
|---|---|
| **Commander** | Thraximundar ({4}{U}{B}{R}, 6/6 haste Zombie Assassin) |
| **Simulator** | Deck key `marchesa`; plan `data/plans/marchesa.toml`; model coverage from `scripts/cardgen audit --mine` |

### The commander

**Thraximundar** ({4}{U}{B}{R}, 6/6, Zombie Assassin). *Haste. Whenever Thraximundar attacks, defending player sacrifices a
creature of their choice. Whenever a player sacrifices a creature, you may put a +1/+1 counter on Thraximundar.*

- **The attack edict.** He has haste, so the turn he lands the player he attacks sacrifices a creature of their choice
  (usually the least valuable one). Their sacrifice is a death for Blood Artist and Syr Konrad (the other payoffs count only your creatures) and a counter for him.
- **The counter comes from every sacrifice, by any player.** Your outlets (Viscera Seer, Carrion Feeder, the Altars,
  Goblin Bombardment, Yawgmoth), your costs (Priest of Forgotten Gods's two creatures, Lash of the Balrog, Diabolic Intent),
  the edicts of Accursed Marauder, Plaguecrafter and Fleshbag Marauder (every player sacrifices, you too), Grave Pact,
  Eldrazi Monument's upkeep, and the opponents' own sacrifices (their edict effects, their outlets, their costs). Each
  sacrificed creature is a separate trigger and a separate "may". A token that is a creature counts (a Snake, Spawn,
  Scion, Zombie or Goat sacrificed). A Treasure, Food, Clue or Blood token, a land and anything that is destroyed, exiled or
  milled gives none: Tombstone Stairwell's Tombspawn give a counter only when they are sacrificed, not when the end step
  destroys them. A Priest activation is two counters for its cost and one more for each opponent's forced sacrifice.
- **He comes late.** Seven mana, with {U}{B}{R} among it, and every cast from the command zone after the first costs {2}
  more (9, then 11). Count the sources before you commit to the turn. The deck's wins do not wait for him: the loops and the
  drain run without him, and he is the top end that turns a built board into a clock.
- **What protects him: Mikaeus's undying first, then Marchesa.** He is a non-Human Zombie, so Mikaeus gives him +1/+1 and
  undying. He dies with no +1/+1 counter and undying returns him with one, still a commander and with no tax. He dies with
  a counter and Marchesa, if she is out, returns him at the beginning of the next end step with no tax: leave him in the
  graveyard instead of putting him in the command zone, because her trigger returns "that card" and a commander in the
  command zone is not in the graveyard. Without Marchesa out, a death with a counter sends him to the command zone and the
  next cast costs {2} more.
- **Counters and undying cover each other.** A creature with no +1/+1 counter dies and Mikaeus's undying returns it with
  one; the next time it dies it has a counter, so Marchesa returns it instead. Undying checks for "no +1/+1 counters", so a
  creature that has a counter (Carrion Feeder after it eats, Triskelion while it holds counters) is Marchesa's to return,
  not Mikaeus's. Thraximundar's counter is a "may", so choose:
  - **Marchesa out:** take every counter; Marchesa returns him whenever he dies with one, and Mikaeus's undying covers a death before he has one.
  - **Mikaeus out and Marchesa not:** decline his counter while he has none. The counter turns undying off, and without
    her nothing returns him.
  - **Neither out:** take the counter; it is a bigger body and one step toward lethal commander damage.
- **Braids's Frightful Return can fetch him.** Left in the graveyard instead of the command zone, he is a creature card in the graveyard, so chapter II returns him to hand and he is cast from hand with no commander tax. That beats the command zone only from his second death on (the tax is then {4}), and only when Braids is already on its way.
- **Wipes.** A creature that dies in the same wipe as Marchesa still triggers her (leaves-the-battlefield triggers look
  back), so with counters or undying on the board Blasphemous Act is a mostly one-sided sweeper, and with Eldrazi Monument
  out it is fully one-sided (see its paragraph).

**Marchesa, the Black Rose** ({1}{U}{B}{R}) is a 3/3 Human Wizard in the 99, a four-mana card. *Dethrone. Other creatures you
control have dethrone. Whenever a creature you control with a +1/+1 counter on it dies, return that card to the battlefield
under your control at the beginning of the next end step.* Her jobs:

- **She returns any creature that dies with a +1/+1 counter,** Thraximundar first among them: he gains a counter from every
  sacrifice by any player, so with her out he is rarely without one. She returns herself the same way if she dies with a
  counter.
- **Dethrone for every creature.** Each attack at the player with the most life, or tied for most, puts a +1/+1 counter on
  the attacker, Thraximundar and Marchesa included, so each attack at the life leader makes counters.
- **She returns cards, not tokens.** A creature card that dies with a +1/+1 counter comes back at the next end step as a
  new object, with its enters trigger again and no counter. A token ceases to exist when it dies, so it never returns: the
  Zombies from Grave Titan, the Goat from Woe Strider, the Human Soldier from Bastion of Remembrance and the Orc Army
  are fodder only.
- **She is a Human.** Mikaeus gives her no undying, so she comes back only if she dies with a counter of her own
  (from her dethrone). She is a card in the library now: the tutors can find her, and she can be countered or discarded, so
  do not count on her being out when he dies.

### The packages

The list has 65 noncommander spells and 34 lands. Its recurring package cores include:

| Package | Cards | Job |
|---|---|---|
| Undying, counters and combo pieces (4) | Mikaeus, Triskelion, Yawgmoth, Arnim Zola | Mikaeus gives undying; Triskelion enters with counters; Arnim Zola ({3}, {T}, only with two or more creature cards in the graveyard) makes a tapped 2/1 menace Villain token, more fodder for the outlets; Yawgmoth turns two undying creatures into a loop |
| Return and dethrone (1) | Marchesa, the Black Rose | Marchesa ({1}{U}{B}{R}, 3/3 Human Wizard): returns any creature card that dies with a +1/+1 counter at the next end step (Thraximundar above all, who gains a counter from every sacrifice) and gives every creature of yours dethrone. A Human, so Mikaeus gives her no undying. She also returns a Liliana that dies with her exhaust counter. See "The commander" |
| Tutors (4) | Diabolic Intent, Beseech the Mirror, Gamble, Diabolic Tutor | Find Mikaeus and the loop piece, or the engine the hand is missing (Grim Servant is a fifth tutor, in the enters-the-battlefield row; Unmarked Grave is a search to the graveyard, in the Graveyard fillers row). Diabolic Intent ({1}{B}) needs a creature to sacrifice as an additional cost: a token or a cheap body. Beseech the Mirror ({1}{B}{B}{B}) bargained (sacrifice an artifact, enchantment or token as you cast it) casts the card it finds free if its mana value is 4 or less, otherwise the card goes to hand. See "What to tutor for" |
| Edict body (1) | Fleshbag Marauder | Fleshbag Marauder ({2}{B}, 3/1 Zombie Warrior): when it enters, each player sacrifices a creature of their choice. The third edict creature beside Accursed Marauder and Plaguecrafter. It is a non-Human, so Mikaeus gives it undying and +1/+1: undying returns it with a +1/+1 counter, and Marchesa returns it at the next end step if it died with a counter. Every return replays the edict. The edict is symmetric: you sacrifice a creature too, so keep a token or an expendable body out first and sacrifice that to it. On an empty board you give up Fleshbag itself: it trades itself for one creature of each opponent, and with Mikaeus it comes back and does it again (see Rule 0). While Tombstone Stairwell is out, the opponents' Tombspawn eat the edict, and so does your own doomed one (without Eldrazi Monument). It is a Yawgmoth body only next to Pawn of Ulamog or Carrier Thrall (see Line 2) |
| Fodder engines (2) | Pawn of Ulamog, Carrier Thrall | Bodies that leave bodies. Pawn of Ulamog ({1}{B}{B}, 2/2 Vampire): whenever it or another nontoken creature of yours dies, you may make a 0/1 Eldrazi Spawn (sacrifice: {C}), a second death for every payoff and Grave Pact, a {C} when sacrificed, and a Skullclamp draw (a 0/1 with a {1} clamp dies and draws two; with Mikaeus out or under Eldrazi Monument it is a 1/2 and survives). Carrier Thrall ({1}{B}, 2/1 Vampire): when it dies it makes a 1/1 Eldrazi Scion (sacrifice: {C}), two bodies for two mana. Both are non-Human, so Mikaeus gives them undying. The Spawn and Scion are tokens: they feed the outlets but Marchesa never returns them |
| Graveyard fillers (4) | Liliana the Repentant, Stitcher's Supplier, Dark Matter Manipulator, Unmarked Grave | Put cards in the graveyard for Sauron's attack, Arnim Zola, Syr Konrad, Tombstone Stairwell, Liliana's exhaust and the Manipulator's size. Liliana the Repentant ({1}{B}, 2/2 Human Warlock): whenever another creature or planeswalker you control enters, mill two cards (mandatory); exhaust {5}{B}, sorcery speed, once for each Liliana: return target creature or planeswalker card from your graveyard to the battlefield and put a +1/+1 counter on her. The deck's one reanimation and its one self-mill that runs for as long as she is out: see "Liliana the Repentant and the library". Stitcher's Supplier ({B}, 1/1 Zombie): mills three cards when it enters and three when it dies; a non-Human, so Mikaeus gives it undying and each return mills again. A turn-1 body and fodder for an outlet. Not a loop body (see Line 2). Dark Matter Manipulator ({B}, 1/2 Human Warlock): mills three cards when it enters and gets +2/+0 for every seven cards in your graveyard (3/2 at seven cards, 5/2 at fourteen). A Human, so no undying. Unmarked Grave ({1}{B} sorcery): search your library for a nonlegendary card, put it into your graveyard, then shuffle. It cannot take a legendary card (Mikaeus, Yawgmoth, Sauron, Marchesa, Syr Konrad, Arnim Zola, Gonti, Liliana herself); a legendary card that another filler milled (Mikaeus, Yawgmoth, Marchesa) is still a target for Braids's Frightful Return's chapter II. See "What to tutor for" |
| Value and regrowth (1) | Braids's Frightful Return | Braids's Frightful Return ({2}{B} Saga, read ahead: choose a chapter and start with that many lore counters; it is sacrificed after chapter III). I: you may sacrifice a creature, and if you do each opponent discards a card. II: return target creature card from your graveyard to your hand. III: target opponent may sacrifice a nonland, nontoken permanent of their choice; if they don't, they lose 2 life and you draw a card. Start on I with fodder out (a token, a Snake, Spawn, Scion, Zombie or Goat, or an undying body with no counter): the sacrifice is a death for every payoff and the discard hits each opponent, then II and III follow on the next two turns. Start on II when a creature card worth returning is in the graveyard (a three-mana regrowth, with III the turn after). III is a punisher: the opponent picks the cheaper branch, usually a spent rock or their worst creature. It is the deck's one way to return the creatures undying cannot (Yawgmoth, Marchesa, Syr Konrad, Priest of Forgotten Gods, Ophiomancer, Marionette Apprentice) and a milled Mikaeus or Triskelion. It is an enchantment, not a creature: Liliana does not mill for it, and undying and Marchesa never return it |
| Mill and drain payoff (1) | Syr Konrad, the Grim | Syr Konrad ({3}{B}{B}, 5/4 Human Knight): deals 1 damage to each opponent whenever another creature dies, whenever a creature card is put into a graveyard from anywhere other than the battlefield (milled, discarded: every creature card the four fillers bin is a ping) and whenever a creature card leaves your graveyard: every undying return, every Marchesa return, every Liliana exhaust and every Sauron attack, a second ping on top of the death ping for each creature that comes back; {1}{B}: each player mills a card. He is a Human, so Mikaeus gives him no undying |
| Free sacrifice outlets (8) | Viscera Seer, Carrion Feeder, Woe Strider, Ashnod's Altar, Phyrexian Altar, Goblin Bombardment, Phyrexian Tower, Yawgmoth | The sacrifices that cost no mana. Priest of Forgotten Gods, Lash of the Balrog, Diabolic Intent and Deadly Dispute sacrifice as part of their cost, but each needs mana, two other creatures or a card. Any free outlet is Liliana's off switch and a death for every payoff |
| Enters-the-battlefield creatures (8) | Accursed Marauder, Plaguecrafter, Fleshbag Marauder, Gonti, Grim Servant, Grave Titan, Priest of Gix, Sauron | The value that returning creatures replay: edicts (Accursed Marauder, Plaguecrafter, Fleshbag Marauder), a stolen card (Gonti), a tutor (Grim Servant: a card with mana value up to your devotion to black, and 3 life, each time it enters), two Zombies (Titan), BBB (Priest), a copied enters trigger (Sauron) |
| Outlets with a drain (2) | Priest of Forgotten Gods, Goblin Bombardment | Priest of Forgotten Gods ({1}{B}, 1/2 Human Cleric): {T}, sacrifice two other creatures: any number of target players each lose 2 life and sacrifice a creature, you add {B}{B} and draw a card; instant speed. Two sacrifices (a death for every payoff) plus the creature each opponent sacrifices, and the {B}{B} pays for a loop piece. Goblin Bombardment ({1}{R} enchantment): sacrifice a creature: 1 damage to any target, an outlet with no mana cost that is also the reach to finish a table. Priest is a Human, so Mikaeus gives it no undying |
| Token fodder and token drain (3) | Ophiomancer, Mirkwood Bats, Marionette Apprentice | Ophiomancer ({2}{B}, 2/2 Human Shaman): at the beginning of each upkeep, if you control no Snakes, make a 1/1 deathtouch Snake, so a Snake you sacrifice is back at the next upkeep, yours or an opponent's. Mirkwood Bats ({3}{B}, 2/3 flier Bat): whenever you create or sacrifice a token, each opponent loses 1: a Snake, Zombie, Spawn, Scion, Goat or Servo pays twice, once when it is made and once when it is sacrificed. Marionette Apprentice ({1}{B}, 1/2 Human Artificer): fabricate 1 (a +1/+1 counter on it or a 1/1 Servo artifact creature), and whenever another creature or artifact you control is put into a graveyard from the battlefield, each opponent loses 1; tokens count, because a token is put into the graveyard before it ceases to exist. Take the counter when Marchesa is out and you want her to return it; take the Servo for fodder. Only Mirkwood Bats (a Bat) gets Mikaeus's undying: Ophiomancer and Marionette Apprentice are Humans. Tokens never return, so the Snake, Servo, Spawn and Zombies are fodder only |
| Board finisher and protection (1) | Eldrazi Monument | Eldrazi Monument ({5} artifact): creatures you control get +1/+1 and have flying and indestructible; at the beginning of your upkeep, sacrifice a creature, and if you can't, sacrifice the Monument. Your creatures attack over blockers (Marchesa is a 4/4 flier), live through destroy and damage wipes, and keep the dethrone counters they earn. The upkeep sacrifice is a death every turn for the payoffs and Grave Pact. With Tombstone Stairwell it keeps your Tombspawn for good. Do not cast it with fewer than two creatures, one of them expendable. See "Eldrazi Monument" below |

Plus 34 lands (see "Mana").

### Liliana the Repentant and the library

**Liliana the Repentant** ({1}{B}, 2/2, Legendary Creature, Human Warlock): *Whenever another creature or planeswalker you control enters, mill two cards. Exhaust — {5}{B}: Return target creature or planeswalker card from your graveyard to the battlefield. Put a +1/+1 counter on Liliana. Activate only as a sorcery. (Activate each exhaust ability only once.)*

- **Her mill is mandatory and counts everything of yours that enters:** a cast creature, an undying or Marchesa return, Sauron's token copy, a planeswalker and every creature token (one trigger for each: a Snake, Spawn, Scion, Zombie, the Goat, a Servo, a Villain, a Tombspawn). A Treasure, Clue, Food or Blood token does not trigger her. Each entering creature is two cards out of the library and, at about three creature cards in ten, about 0.6 creature cards into the graveyard (an estimate): that feeds Sauron's attack, Arnim Zola, Syr Konrad's pings (one for each creature card milled), the Stairwell's count and the Manipulator's size.
- **The exhaust** costs {5}{B} (six mana) at sorcery speed, once for each Liliana, and you choose its target when you activate it. It returns Mikaeus, Grave Titan (two Zombies enter too, so Liliana mills six cards in all), Triskelion (with Mikaeus out that is Line 1; it enters without being cast, so a counterspell cannot stop it), Marchesa (a Human: no undying), Yawgmoth, Nicol Bolas or Sorin, or Thraximundar himself when he died and was left in the graveyard (a return is not a cast: no tax). Sauron's attack exiles the same card, so a creature card is Sauron's or Liliana's, not both. She gets a +1/+1 counter from it, so with Marchesa out she returns at the next end step if she dies; the returned Liliana is a new object with no counter and can exhaust again.
- **A milled loop piece has two ways back.** Liliana's exhaust returns it to the battlefield for six mana. Braids's Frightful Return's chapter II returns it to hand for the three mana of the Saga, once, and works on a legendary card that Unmarked Grave could never bin (a milled Mikaeus, Yawgmoth or Marchesa).
- **She is a body too:** a 2/2 Human for Diabolic Intent's sacrifice once her job is done.  Beseech the Mirror, bargained, casts her free (mana value 2).
- **The off switch is a play rule.** Any of the eight free outlets sacrifices her (a death for Blood Artist, Syr Konrad and every other payoff, and a counter for Thraximundar). Sacrifice her:
  - before starting Line 1 or Line 2: with her out every return mills two, and the Yawgmoth loop costs three cards for each activation (one drawn, two milled);
  - before the first Tombstone Stairwell wave, unless you are taking the kill (see the Stairwell section);
  - in a long or token-heavy game once the library falls to about 25 cards (an estimate), and in a game with the Marauder engine (about 16 cards a round at a four-player table);
  - when a graveyard-hate card is out (Dauthi Voidwalker, Rest in Peace: see "Protecting the engine");
  - not while Tergrid is out: she is a nontoken permanent, so a sacrifice lets Tergrid's controller take her (kill Tergrid first).
  After her exhaust, with Marchesa out, a sacrifice brings her back at the next end step with no counter: a second sacrifice is needed to switch her off.
- **Cast her before the creatures you want milled:** each one that enters after her is two cards. With no free outlet in play she cannot be switched off, so hold her back in a long game.

### How the deck wins

Four lines and a finisher. Lines 1 and 2 are infinite loops, and both need Mikaeus on the battlefield; Lines 3 and 4 are value that wins by itself, and Tombstone Stairwell, alone or with Eldrazi Monument, is the graveyard finisher. The tutors find the missing half.

#### Line 1: Mikaeus + Triskelion

**Mikaeus, the Unhallowed** ({3}{B}{B}{B}, 5/5): *Other non-Human creatures you control get +1/+1 and have undying.*
**Triskelion** ({6}): *Enters with three +1/+1 counters. Remove a +1/+1 counter: it deals 1 damage to any target.*

1. Mikaeus out. Cast Triskelion (no tap symbol, so you can use it at once).
2. Remove all three counters. Aim two pings at Triskelion itself (with Mikaeus it is a 2/2 once the counters are gone)
   and one at an opponent. It dies with no +1/+1 counters, so undying returns it.
3. It comes back with three counters plus the undying counter: four. Remove all four: two at itself, two at the
   opponents. It dies, undying returns it again. Each cycle is 2 damage you choose, repeated without limit.
4. Stop when every opponent is dead. Every Triskelion death also drains with each death payoff on the board.

- **Sacrifice Liliana before starting the loop.** With her out every return mills two (Triskelion enters again each cycle), and if Mikaeus is answered mid-loop the library has already paid for it.
- **Cast Triskelion second.** If they answer Triskelion in response (Swords to Plowshares, Path to Exile), remove the
  counters in response and ping with them.
- **If Mikaeus is answered mid-loop,** Triskelion has no undying and the loop ends. Pings already dealt stay dealt.
- **With Eldrazi Monument out,** damage cannot kill Triskelion (it is indestructible), so the pings alone no longer loop it: it needs a
  sacrifice outlet. Remove the counters, then sacrifice it with no counter on it and undying returns it.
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

- **Sacrifice Liliana before starting the loop:** with her out every return mills two, and the Yawgmoth loop costs three cards for each activation (one drawn, two milled).
- **Stitcher's Supplier is not a loop body:** it mills three when it dies and three when undying returns it, six cards for each cycle (eight with Liliana out), against one card drawn.

- **Yawgmoth's proliferate and Braids's Frightful Return.** His second ability ({B}{B}, discard a card: proliferate) adds a lore counter to Braids's Frightful Return if you choose it, which runs its next chapter at instant speed: chapter II at once, and the creature card you discarded to pay for the proliferate can be the card it returns. Choose the permanents you proliferate, so the loop bodies' counters are not touched.
- **Mikaeus does not give himself undying and Yawgmoth is a Human**, so the loop needs two other nontoken non-Human
  creatures. With one, the loop stalls. Tokens do not return.
- Each creature must survive the other's -1/-1 counter: with Mikaeus's +1/+1, a creature with printed toughness 1 (Blood
  Artist, Viscera Seer) does.
- **Fleshbag Marauder needs a spare creature for its edict on every return,** and Accursed Marauder a nontoken one: each return
  replays the edict and you sacrifice a creature too (Fleshbag takes tokens as well). With an ordinary partner every return
  costs you a creature and the loop runs out of bodies, so neither is one of the two bodies.
  - **Exception: Fleshbag next to Pawn of Ulamog or Carrier Thrall.** Their Spawn or Scion pays the edict on each return, so the
    loop runs. Start with the partner's death, so a token exists before Fleshbag first returns. Every Fleshbag return then also
    makes every opponent sacrifice a creature. Accursed Marauder cannot use the token and stays out.
  - Otherwise use Blood Artist, Viscera Seer, Carrion Feeder, Pawn of Ulamog, Carrier Thrall, Woe Strider or Hexing
    Squelcher.

#### Line 3: Sauron's attack replays an enters trigger

**Sauron, the Necromancer** ({3}{B}{B}, 4/4 menace): *Whenever Sauron attacks, exile target creature card from your
graveyard. Create a tapped and attacking token that's a copy of that card, except it's a 3/3 black Wraith with menace. At the
beginning of the next end step, exile that token unless Sauron is your Ring-bearer.* The copy enters, so its enters trigger
fires: Grave Titan's two Zombies, Grim Servant's tutor, Priest of Gix's {B}{B}{B}, Plaguecrafter's and Accursed
Marauder's edicts, Gonti's stolen card.
The creature has to be in the graveyard before Sauron attacks: a creature that died, a card one of the four fillers milled
or binned (Liliana's two cards, Stitcher's Supplier, Dark Matter Manipulator, Unmarked Grave: Grave Titan, Grim Servant or
Priest of Gix are the targets worth binning) or Syr Konrad's {1}{B} mill. The token is exiled at the end step, not killed, so no payoff and no Marchesa trigger.
A Mikaeus in your graveyard (milled, discarded or dead) makes the token a Mikaeus for the turn: your other non-Humans have
undying until the end step, so Sauron and a Triskelion that is out (cast it in the second main phase, after the token exists) run
the Line 1 loop that turn. With Eldrazi Monument out the pings cannot kill Triskelion, so add a free outlet.

#### Line 4: The aristocrats drain: token fodder, a free outlet and payoffs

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
  It has {T} in its cost: it needs a turn on the battlefield. While Tombstone Stairwell is out, the creature an opponent
  sacrifices is often a doomed Tombspawn, so hold the edict half for turns when it is not.
- **Bats and the Humans.** Mikaeus gives the Bats undying: it comes back with a +1/+1 counter, so Marchesa takes over the next
  time it dies. Priest, Ophiomancer and Marionette Apprentice are Humans: they get no undying and come back only if they die
  with a +1/+1 counter and Marchesa is out, so sacrifice a token before one of them when you have the choice.
- **Fodder comes from tokens first.** Grave Titan's Zombies, Woe Strider's Goat, Pawn of Ulamog's Spawn, Carrier Thrall's
  Scion, Arnim Zola's Villain, Bastion of Remembrance's Soldier and Barad-dûr's Army are all fodder; none returns, so
  sacrifice them before the nontoken creatures.

#### Tombstone Stairwell: the graveyard finisher

**Tombstone Stairwell** ({2}{B}{B}, World Enchantment): *Cumulative upkeep {1}{B}. At the beginning of each upkeep, if this
enchantment is on the battlefield, each player creates a 2/2 black Zombie creature token with haste named Tombspawn for each
creature card in their graveyard. At the beginning of each end step and when this enchantment leaves the battlefield, destroy
all tokens created with this enchantment. They can't be regenerated.* (Each player counts only their own graveyard.)

Every player gets the tokens, not only you. The upkeep costs {1}{B}, then {2}{B}{B}, then {3}{B}{B}{B}, so plan on the cast
round plus two paid upkeeps and then let it go (with Eldrazi Monument out, one round: see its paragraph). Your first payment comes after all three opponents' upkeeps, so the first round
costs nothing. With three creature cards in your graveyard and one each-opponent payoff out (Syr Konrad, Zulaport Cutthroat,
Bastion of Remembrance, Marionette Apprentice, Mirkwood Bats) the Tombspawn die at every end step and each death pays the
payoffs (Mirkwood Bats pays for each token made): it ends games. Tombspawn are tokens, so neither Mikaeus's undying nor Marchesa returns them.

- **Cast it when** you have at least three creature cards in your graveyard (two with Syr Konrad or two each-opponent
  payoffs out; Syr Konrad's own pings count each Tombspawn that dies, opponents' included), every opponent's graveyard holds clearly fewer, and you have four mana free after the engine is out. The four fillers are how you get the three cards; Liliana is sacrificed first (see below).
- **Do not cast it** into an active Purphoros or Impact Tremors (every Tombspawn pays them), a Korvold on the battlefield
  (every Tombspawn is a sacrifice and a card), an opponent whose graveyard is as full as yours, a Craterhoof seat with a full
  graveyard (hasty bodies to pump), or a table with Bojuka Bog or Dauthi Voidwalker ready to blank your count. Edgar Markov,
  Krenko and Yuriko get free hasty attackers too: keep blockers back or hold it.
- **Letting it go.** At your upkeep two triggers happen: the cumulative upkeep and the Tombspawn trigger. Order them so the
  Tombspawn trigger resolves first, then decline the cumulative upkeep: you get one last wave of tokens as it leaves. Without
  Eldrazi Monument, respond to the leaves-the-battlefield trigger by sacrificing every Tombspawn you control to your outlets
  (the Tombspawn trigger is skipped if the Stairwell is gone before it resolves). With the Monument out, do not: keep them, they are
  indestructible and the leave trigger destroys only the opponents'.
- **Pay the upkeep with the tokens.** Ashnod's Altar turns a Tombspawn into {C}{C}, Phyrexian Altar, Phyrexian Tower and
  Priest of Forgotten Gods's {B}{B} pay the {B}. With an Altar out the upkeep costs almost nothing.
- **Edicts take Tombspawn.** An opponent with a creature card in their graveyard holds a doomed token from each upkeep until
  the end step, so Plaguecrafter, Priest of Forgotten Gods's edict and Grave Pact's edicts take it. Accursed Marauder says
  "nontoken" and is unaffected. The deaths still pay Syr Konrad and Blood Artist. Hold Plaguecrafter and Grave Pact's
  sacrifices for turns when the opponents' graveyards are empty.
- **Braids's Frightful Return and the Stairwell.** Chapter II takes a creature card out of your graveyard (one fewer Tombspawn at the next upkeep). Chapter I's discards fill the opponents' graveyards, which gives them Tombspawn, so do not start Braids on chapter I while a Stairwell is live or about to be cast.
- **Mind your own count.** Sauron's attack exiles a creature card from your graveyard each time. Mikaeus's undying and
  Marchesa's returns pull the non-Humans out of it; the Humans that die without a counter (Priest of Forgotten Gods,
  Ophiomancer, Marionette Apprentice, Syr Konrad, Zulaport Cutthroat, Plaguecrafter, Priest of Gix, Yawgmoth) stay and are
  its fuel. Creature cards reach it through deaths, the four fillers (Liliana's two cards for each creature of yours that enters, Stitcher's
  Supplier's six, Dark Matter Manipulator's three, Unmarked Grave's one chosen card) and Syr Konrad's {1}{B} mill, which
  refill it.
- **Liliana makes the round finite and fast.** With Liliana out, each Tombspawn you make enters and mills two cards, which adds
  creature cards to your graveyard and makes a larger wave at the next upkeep: the waves grow about 1.6 times per upkeep, and a round that starts from five creature cards can mill your whole library (both
  estimates). Sacrifice Liliana before the
  first wave unless Syr Konrad or two each-opponent payoffs are out and your library holds at least 60 cards; with a payoff out
  the round is a kill, without one it decks you. The opponents' Tombspawn do not trigger her.
- **Tutor for it** only when you have two or more creature cards in your graveyard, Syr Konrad, Skullclamp, Yawgmoth or two
  each-opponent payoffs are out (the cast rule above still applies when it comes to hand), and no loop piece is one tutor away. Grim Servant finds it only at devotion to black 4 or
  more (Tombspawn add none).

#### Eldrazi Monument: the permanent army

**Eldrazi Monument** ({5}, artifact): *Creatures you control get +1/+1 and have flying and indestructible. At the beginning of
your upkeep, sacrifice a creature. If you can't, sacrifice this artifact.*

- **On its own** it is an anthem and evasion for the whole board. Marchesa attacks as a 4/4 flier, so dethrone counters come
  through the air, and Mikaeus's +1/+1 stacks with it. Counters on a creature that no longer dies stay on it, so the board grows
  with every swing at the life leader, tokens included.
- **Your creatures live through destroy and damage wipes.** Blasphemous Act and Nibelheim Aflame, and an opponent's destroy-all or
  damage sweep, kill the opponents' boards and miss yours: say so before you cast them. Your creatures still die to -X/-X effects,
  exile and sacrifice. The deaths those wipes would have paid for you (drain, undying and Marchesa returns) do not happen.
- **The upkeep sacrifice is mandatory, and it is a death.** Every payoff drains, Mirkwood Bats drains for a token, and Grave Pact
  makes each opponent sacrifice a creature at every one of your upkeeps (with the Stairwell out that is a fresh Tombspawn;
  without it, a real creature). With no creature to sacrifice, the Monument sacrifices itself. Ophiomancer pays for it: the
  Snake it makes at an opponent's upkeep is eaten at yours. With Mikaeus out, an undying non-Human with no counter comes back at
  once; a creature with a counter comes back through Marchesa at the next end step.
- **Do not cast it with fewer than two creatures, at least one of them expendable,** and never use it as the only protection
  for a lone Marchesa, Mikaeus or Yawgmoth: the sacrifice is mandatory and one of them is the creature it takes.
- **With Tombstone Stairwell: one round, then let it go.** Your Tombspawn are 3/3 fliers with indestructible (4/4 with Mikaeus),
  so neither the end-step destroy nor the leave trigger kills them. The round you cast the Stairwell is free (the three
  opponents' upkeeps, then your own wave); with three creature cards in your graveyard that is three Tombspawn at each of the
  four upkeeps. At your next upkeep, order the triggers: the Tombspawn trigger first, then decline the cumulative upkeep, then the Monument's
  sacrifice (a fresh Tombspawn pays it, so the Monument takes no real creature as long as you have a creature card in your
  graveyard). The leave trigger destroys the opponents' Tombspawn and not yours: every token you hold stays for good and nothing
  destroys them again. Pay a second round only when the table shows no artifact answer.
- **Hold Counterspell or Arcane Denial for that round.** While the Stairwell is out, losing the Monument loses the army: the next
  destroy takes every Tombspawn. If the Monument is answered, sacrifice the Tombspawn to your outlets in response for the drain
  and the Skullclamp draws. A single spell that destroys both (Austere Command, Ruinous Ultimatum) ends it the same way.
  Once the Stairwell is gone the tokens are ordinary 2/2s: losing the Monument then costs them the bonus, not their lives.
- **Loops need an outlet while it is out.** Damage no longer kills your creatures, so Mikaeus + Triskelion needs a sacrifice
  outlet (Line 1), and Skullclamp cannot kill a Tombspawn or any other creature of yours the Monument makes 2/2 or bigger (a Snake,
  a Spawn). Sacrifice them to an outlet instead. Line 2 runs on sacrifices and is unaffected.
- **Edicts blank against your tokens.** An opponent's edict takes a Tombspawn or another token you choose, not Marchesa,
  Mikaeus or Yawgmoth.
- **It is one artifact.** Most tables hold some artifact removal, so do not build a plan that needs it to survive a full round of upkeeps.

### Game plan

**Turns 1-3.** Stitcher's Supplier or Dark Matter Manipulator on turn 1 (each mills three before Liliana is out), Liliana the
Repentant on turn 2, then the cheap creatures: each one that enters after her mills two. Keep a free outlet for Liliana (she is
sacrificed at about 25 cards in the library at the latest).

**Turns 4-6.** Marchesa if you hold her (an outlet first), then Mikaeus (6 mana, BBB), Grave
Titan, Sauron, Mirkwood Bats, the draw. Hold Counterspell or Mindbreak Trap mana on the turn that completes a loop.

**Turn 7 and later.** Thraximundar (seven mana, {U}{B}{R} among it) once an outlet and fodder are out and, ideally, Marchesa
or Mikaeus too, so that he has a way back. He has haste: attack the turn he lands, so the defender sacrifices a creature and
he grows. When Marchesa is out, attack the player with the most life, so dethrone makes counters. Then keep feeding him: every sacrifice, yours or theirs, is a counter.

**Liliana's exhaust** ({5}{B}, six mana, sorcery speed) is a six-mana turn: once for each Liliana, it returns the best creature card in the graveyard (Mikaeus, Grave Titan, Triskelion with Mikaeus out, Marchesa, or Thraximundar when he was left there). She keeps a +1/+1 counter afterwards, so Marchesa returns her if she dies, and the returned Liliana can exhaust again.

**Hold up or go.** Go when the table is tapped low, when the loop is two pieces and you hold both, or when someone else
is about to win. Hold Mikaeus or the loop piece when the table has open counters you can't match: Mindbreak Trap exiles any
number of spells (free if an opponent cast three or more spells this turn), Counterspell stops anything, An Offer You Can't Refuse stops
any noncreature spell (the opponent gets two Treasures).

**Sequencing rules.** An outlet before Marchesa. Fodder before the loop piece. Attack the player with the most life so
dethrone makes counters. Never sacrifice Marchesa unless she carries a counter, and never Thraximundar unless he carries one and
Marchesa is out: leave him in the graveyard, not the command zone. Liliana before the creatures you want milled, and sacrifice
her before a loop, before the first Stairwell wave and when the library falls to about 25 cards.

### Mulligans

The first mulligan is free (you see two 7-card hands). After that it is a London mulligan: draw 7, put one card on the
bottom for each mulligan after the free one. Thraximundar is in the command zone, so he is never in the hand; a hand with Marchesa
and an outlet is a fine start, but a hand does not need her.

| Hand | Keep when |
|---|---|
| 7 cards | 2-5 lands (a mana rock counts as half a land) including a source of {B}, with the other two colours in reach by turn 4 (the shocklands, fetchlands and Command Tower give all three); a play on turns 1-3; and a reason to go: an outlet with fodder, a payoff, a tutor, a token maker (Ophiomancer) with an outlet. 0-1 lands, and 6+ lands, go back |
| 6 or 5 cards | 2-4 lands including a {B} source, and two plays that cost 3 or less |
| 4 cards | Keep |

- **No {B} source goes back.** Almost every engine piece needs black; Mikaeus, Bolas's Citadel, Grave Pact, Beseech the Mirror and Nicol Bolas, Dragon-God need {B}{B}{B}.
- **Bottom first:** Mikaeus, Grave Titan, Triskelion, Bolas's Citadel (six mana each) and the reactive blue cards when the hand has no engine.
- **Turn 1-2 plays:** Stitcher's Supplier and Dark Matter Manipulator ({B}), Liliana the Repentant and Unmarked Grave ({1}{B}) start the graveyard early. With Liliana in the hand, keep a free outlet too: she has to be switched off.
- **A hand of only six-drops is a ship**, whatever the lands.

| # | Hand | Call | Why |
|---|---|---|---|
| 1 | Swamp, Watery Grave, Badlands, Sol Ring, Viscera Seer, Blood Artist, Ophiomancer | Keep | Three colours in the lands, Sol Ring on turn 1, Seer and Blood Artist for the first drain, Ophiomancer for a Snake to feed the Seer every upkeep |
| 2 | Command Tower, Swamp, Talisman of Dominance, Carrion Feeder, Blood Artist, Zulaport Cutthroat, Diabolic Intent | Keep | Two lands and a Talisman, three cheap engine pieces (Feeder as the outlet, Blood Artist and Zulaport as payoffs), and a tutor to find the next; Diabolic Intent sacrifices one of the bodies, a death that drains |
| 3 | Swamp, Swamp, Badlands, Priest of Forgotten Gods, Marionette Apprentice, Ophiomancer, Fleshbag Marauder | Keep | Three lands and four plays that cost 3 or less: Ophiomancer's Snake is the fodder (and the creature Fleshbag's edict takes from you), Priest is the outlet (it needs two other creatures and a turn out of summoning sickness) and Marionette Apprentice drains on each death. Hold Fleshbag until a Snake or another spare body is out |
| 4 | Swamp, Swamp, Swamp, Mikaeus, Grave Titan, Triskelion, Grim Servant | Ship | Three lands, no rock, and every spell costs 4 to 6 |
| 5 | Underground Sea, Swamp, Swamp, Sol Ring, Viscera Seer, Triskelion, Mikaeus | Keep (slow) | Three lands on colour ({B}{B}{B} for Mikaeus) and Sol Ring make Mikaeus a turn-4 play with a fourth land and Triskelion a turn-5 play with a fifth: Line 1, 12 mana over two turns. It does nothing before turn 4 (Seer has no fodder and there is no death payoff) and needs the fourth and fifth lands, so keep it only against a table that will not punish a slow start |
| 6 | Swamp, Swamp, Watery Grave, Stitcher's Supplier, Liliana the Repentant, Viscera Seer, Blood Artist | Keep | Three lands on colour and four cheap plays: Supplier on turn 1 (three cards milled), Liliana on turn 2 so each creature after her mills two, then Blood Artist and Viscera Seer, which sacrifices the Supplier (it mills three more as it dies, a death that drains with Blood Artist) and is the free outlet that switches Liliana off later |

### What to tutor for

| Situation | Tutor for | Why, and what to watch |
|---|---|---|
| Mikaeus out, no Triskelion, 6 mana for Triskelion | Triskelion | Line 1. Cast it second |
| Triskelion out, no Mikaeus | Mikaeus | He is a creature: bring him down when the table can't answer. {3}{B}{B}{B} |
| Mikaeus and Yawgmoth out, one other nontoken non-Human creature | A second one: Blood Artist, Viscera Seer, Carrion Feeder, Pawn of Ulamog | Line 2 needs two. Pick a creature with toughness 1 or higher that survives a -1/-1 counter. Never Accursed Marauder (each return replays its edict and costs you a nontoken creature). Fleshbag Marauder only next to Pawn of Ulamog or Carrier Thrall, whose token pays its edict |
| Thraximundar out or coming down next, Marchesa not out | Marchesa | She returns him at the next end step with no tax and gives him dethrone. Diabolic Intent, Gamble and Diabolic Tutor find her (Beseech the Mirror puts her in your hand, mana value 4: bargained, it casts her free); Unmarked Grave cannot, she is legendary |
| Beseech the Mirror, with a spare rock, a Treasure, a token or a Tombstone Stairwell you are about to let go to bargain | The card of mana value 4 or less you want now: Yawgmoth, Grave Pact, Mirkwood Bats, Priest of Forgotten Gods, Skullclamp, an Altar or Grim Servant | A bargained Beseech casts it free the same turn; without a bargain the card goes to hand and you pay for it. A Treasure (Deadly Dispute makes one), a token or a spare rock is bargain fodder, and so is Tombstone Stairwell itself (mana value 4, a free cast) |
| Two or more creature cards in your graveyard, a payoff, Syr Konrad, Skullclamp or Yawgmoth out, no loop piece one tutor away | Tombstone Stairwell | Cast it on the board the Stairwell paragraph above allows |
| Mikaeus out, Liliana out and unexhausted (or her exhaust six mana away), no Triskelion out | Unmarked Grave for Triskelion | Line 1. Bin it, then the exhaust returns it with its three counters, without a cast: a Counterspell cannot stop it. Sacrifice Liliana first once it is out, so the loop does not mill two for each return. Unmarked Grave cannot bin Mikaeus (legendary) |
| Sauron out or ready to attack, no creature card worth copying in the graveyard | Unmarked Grave for Grave Titan, Grim Servant or Priest of Gix | Sauron's attack exiles it and makes a 3/3 copy that enters: Titan's two Zombies, Grim Servant's tutor, Priest of Gix's {B}{B}{B}. Unmarked Grave cannot take a legendary card: Mikaeus, Yawgmoth, Sauron, Marchesa, Syr Konrad, Arnim Zola, Gonti and Liliana stay in the library (a milled Mikaeus is still Sauron's copy or Liliana's exhaust target) |
| Two or more creatures on the board (one expendable), five mana, and the Stairwell in hand or three creature cards in your graveyard | Eldrazi Monument | Diabolic Intent, Gamble and Diabolic Tutor find it; Beseech the Mirror cannot cast it free (mana value 5, so it goes to hand and you pay for it); Grim Servant finds it only at devotion to black 5 or more (the Monument and Tombspawn add none). Cast it first and the Stairwell a turn later, with a counter held |
| An outlet and fodder are out, no payoff yet | Blood Artist, Mirkwood Bats or Marionette Apprentice | The first drain: Bats pays on every token made or sacrificed, Marionette Apprentice on every creature or artifact that goes to the graveyard |
| Ophiomancer or other tokens are out, no free outlet | Goblin Bombardment (cheapest) or Viscera Seer | The Snake is a body every upkeep; an outlet turns it into drain. Priest of Forgotten Gods needs two other creatures to sacrifice |
| The table has a wipe or counters | Mindbreak Trap or Counterspell, kept up | Protect the turn that completes a loop |
| An opponent has Opposition Agent | Nothing, kill the Agent | It takes whatever you search for, from Diabolic Intent, Beseech the Mirror, Unmarked Grave and the other tutors alike |
| Tergrid out | Terminate or Bitter Triumph for Tergrid | Tergrid takes each nontoken permanent you sacrifice or discard: remove her first, and sacrifice only tokens (Ophiomancer's Snake, Grave Titan's Zombies, the Goat, Bastion's Soldier) until she is gone. Pay Diabolic Intent and a bargained Beseech the Mirror with a token only, and cast neither while only nontoken permanents are there to pay them. Liliana is a nontoken permanent too: sacrificed while Tergrid is out, she can be taken. Braids's Frightful Return feeds Tergrid three ways (a nontoken creature you sacrifice to chapter I, the permanent cards the other opponents discard to chapter I, and a nontoken permanent another opponent sacrifices to chapter III): a token sacrificed to chapter I is safe itself, but the discards it causes still feed Tergrid, so with Tergrid out start Braids on chapter II, never on I or III |

### Protecting the engine

| Threat | Answer in the deck |
|---|---|
| A wipe | Mikaeus's undying and Marchesa's counters bring the non-Humans back; keep cards in hand that don't rely on being on the board. With Eldrazi Monument out, destroy and damage wipes miss your creatures; -X/-X, exile and sacrifice effects still take them |
| Graveyard hate (Farewell, Bojuka Bog, Dauthi Voidwalker, Rest in Peace, Skullsnatcher) | Sauron's attack, Arnim Zola's ability, Syr Konrad's graveyard pings, Liliana's exhaust and Tombstone Stairwell are off; Counterspell or An Offer You Can't Refuse the exile; the loops on the battlefield (Lines 1 and 2) and the token drain (Line 4) don't need the graveyard. Under Dauthi Voidwalker every card Liliana, the Supplier or the Manipulator mills is exiled with a void counter and its controller may play one free; under Rest in Peace every milled card is exiled. Either way, sacrifice Liliana and stop milling (no Syr Konrad {1}{B}, no more fillers) while it is out |
| Edicts | Keep tokens (Snake, Zombies, Goat, Soldier) and cheap fodder on the board, so the edict takes those; sacrifice a creature in response if it is the one that will be taken. Tombspawn, held while the Stairwell is out and kept for good under Eldrazi Monument, are tokens too |
| Counters | Cast the loop piece with Counterspell or Mindbreak Trap mana up; An Offer You Can't Refuse can't hit creatures |
| Exile effects, bounce | Recast from hand or the command zone (Thraximundar costs {2} more for each earlier cast from the command zone); creature cards in your graveyard are still there for Sauron's attack and the Stairwell count |

### Interaction on opponents' turns

| Card | Cost, speed | What to use it on |
|---|---|---|
| Counterspell | {U}{U} instant | Any spell; the key wipe or combo piece, or the answer to Eldrazi Monument during the Stairwell round |
| Arcane Denial | {1}{U} instant | Any spell, the Monument's answer included; its caster draws up to two cards at the next upkeep and you draw one |
| An Offer You Can't Refuse | {U} instant | A noncreature spell; its controller gets two Treasures |
| Mindbreak Trap | {2}{U}{U} instant (free if an opponent cast three or more spells this turn) | A combo turn: exile any number of spells, the Aluren loop included |
| Fatal Push, Bitter Triumph, Terminate | {B}, {1}{B}, {B}{R} | Cheap creature removal; Push kills a creature of mana value 2 or less (4 or less if a permanent left the battlefield under your control this turn: a sacrifice turns it on) |
| Chaos Warp | {2}{R} instant | A permanent that is not worth a creature-removal spell, or a creature that must go now: the owner shuffles it into their library and reveals the top card, which enters if it is a permanent card |
| Lash of the Balrog | {B} sorcery (extra cost: sacrifice a creature or pay {4}) | On your own turn: destroy target creature; the sacrifice can be a token, a creature with undying or one that Marchesa returns |
| Deadly Dispute | {1}{B} instant | In response to removal or an edict on a creature: sacrifice it, draw two and make a Treasure |
| Unsummon | {U} instant | Save Thraximundar, Marchesa, Mikaeus or Yawgmoth from exile, tuck, a steal, an edict or a wipe (Thraximundar may go to hand instead of the command zone and is then cast from hand with no tax; Marchesa and Yawgmoth are Humans: no undying); return a creature of yours that was stolen; bounce a token (it vanishes, with no death trigger) or an opponent's commander (+2 tax). Do not bounce your own nontoken creature to replay its enters trigger: it loses its +1/+1 counter, gives no death trigger, Skullclamp draw or Spawn, and the recast costs full price |
| Outlets: Viscera Seer, Carrion Feeder, Woe Strider, the Altars, Phyrexian Tower | Free | In response to a steal effect or removal, to get a drain from a creature that is about to die; or on Liliana, to stop her mill |

### Matchups (Tiers 3 and 4)

Your tiers are t3 (Atraxa, Aurelia, Korvold, Marwyn, Tergrid) and t4 (Chulane, Edgar Markov, Krenko, Prosper, Yuriko).
The list below is the cards and plans against each commander; it is not a simulated result.

**Against combat decks** (Aurelia, Krenko, Edgar Markov, Marwyn's Craterhoof, Atraxa's poison). **Propaganda** ({2}{U}:
creatures can't attack you unless their controller pays {2} for each attacking creature) is the first answer; **Blasphemous
Act** ({8}{R}, costs {1} less per creature on the battlefield, 13 damage to each creature) clears the board and your own
non-Humans come back (undying, or Marchesa's counters), or stay, with Eldrazi Monument out; the edicts (Accursed Marauder, Plaguecrafter, Grave Pact) take
one creature at a time, a token if the table has them, so they are weak against token decks; cheap removal (Lash of the Balrog, Push,
Terminate) takes the commander.

| Opponent | Their threat | Your plan | Cards that matter |
|---|---|---|---|
| Atraxa, Praetors' Voice (t3, WUBG infect and planeswalkers) | Poison: Blighted Agent (unblockable), Plague Stinger and Skithiryx (fliers), then a proliferate every turn. Ten poison kills at any life total. Farewell exiles creatures, enchantments, artifacts and graveyards | Kill the poison creatures on sight (Fatal Push or Lash of the Balrog), race with the loops, and counter Farewell (a sorcery: Counterspell, An Offer You Can't Refuse, Mindbreak Trap). With the loops on the battlefield, the graveyard is not needed | Fatal Push, Lash of the Balrog, Terminate, An Offer You Can't Refuse, Counterspell |
| Korvold, Fae-Cursed King (t3, Jund sacrifice) | Korvold draws and grows off every sacrifice; Blood Artist, Zulaport Cutthroat, Mayhem Devil, Goblin Bombardment, Impact Tremors; Chatterfang and Pitiless Plunderer; Terror of the Peaks; Toxic Deluge and cheap removal | A mirror: your outlets and payoffs are faster and returning. Kill Korvold (Terminate). Hold a counter for Toxic Deluge or Terror of the Peaks. Edicts are weak against their tokens | Terminate, Counterspell, An Offer You Can't Refuse, Grave Pact, Mindbreak Trap |
| Marwyn, the Nurturer (t3, mono-green elves) | A board of mana elves, then Craterhoof Behemoth once Gaea's Cradle and the elves are out (Natural Order, Green Sun's Zenith, Chord of Calling, Finale of Devastation find it). Killing Craterhoof after it enters doesn't stop its trigger | Kill the mana elves early and sweep before the swing: Blasphemous Act costs {1} less per elf. Propaganda taxes the swing. Counter Craterhoof or its tutors: An Offer You Can't Refuse stops Natural Order, Green Sun's Zenith, Chord of Calling and Finale of Devastation, but not a creature | Blasphemous Act, Propaganda, Counterspell, An Offer You Can't Refuse, Mindbreak Trap |
| Tergrid, God of Fright (t3, mono-black discard and edicts) | Tergrid takes every nontoken permanent you sacrifice or discard. Edicts (Sheoldred's Edict, Plaguecrafter, Fleshbag Marauder, Innocent Blood), Liliana of the Veil, Waste Not, Painful Quandary. Their deck has its own Sheoldred and Gray Merchant. Dauthi Voidwalker and Bojuka Bog hate the graveyard | The deck's own plan is the problem: every nontoken creature you sacrifice goes to Tergrid's controller. Kill Tergrid first (Terminate, Bitter Triumph), sacrifice tokens only while she is out (Snake, Zombies, Goat, Soldier): Priest of Forgotten Gods's cost and Goblin Bombardment can run on tokens alone. Keep cheap tokens for their edicts: Tombspawn and other tokens are what their edicts take from you, and she takes none of them. Against her start Braids's Frightful Return on chapter II: a token sacrificed to chapter I is safe itself, but the discards it causes (the other opponents' permanent cards), a nontoken creature sacrificed to chapter I and chapter III's sacrifice all go to her controller | Terminate, Bitter Triumph, Ophiomancer, Goblin Bombardment, Grave Titan, Counterspell |
| Edgar Markov (t4, Mardu Vampires) | Eminence makes a 1/1 Vampire for every Vampire spell cast, from the command zone. Wide first-strike attacks (Edgar, Drana). Their Sanguine Bond, Vito and Exquisite Blood loops. Cheap removal (Swords, Path, Bolt, Terminate, Fatal Push, Anguished Unmaking), Damn, New Blood, Teferi's Protection | Propaganda and Blasphemous Act hold the board. Their Exquisite Blood and Bloodthirsty Conqueror gain life when you lose it: Grim Servant, Bitter Triumph, Yawgmoth, Bolas's Citadel (the mana value of each card cast off the top), Talisman of Dominance and the shocklands start their loop, so don't pay life when their pieces are out | Propaganda, Blasphemous Act, Grave Pact, Terminate, An Offer You Can't Refuse, Counterspell |
| Prosper, Tome-Bound (t4, Rakdos exile and Treasure) | Exiles cards to play them and makes a Treasure each time; Opposition Agent (steals your tutors); Bolas's Citadel + Sensei's Divining Top + Aetherflux Reservoir; Underworld Breach; Toxic Deluge, Blasphemous Act, Delayed Blast Fireball | A wipe is weak against the undying and Marchesa returns. Kill Opposition Agent on sight and don't tutor under it. Counter the Citadel or Breach (An Offer You Can't Refuse stops Underworld Breach, an enchantment, but gives them two Treasures) | Terminate, Counterspell, An Offer You Can't Refuse, Mindbreak Trap, Fatal Push |
| Yuriko, the Tiger's Shadow (t4, Dimir ninjas) | Cheap evasive attackers (Ornithopter, Faerie Seer, Spectral Sailor), then ninjutsu Yuriko or another Ninja: each Ninja hit reveals a card and you lose life equal to its mana value. Counterspell, Force of Will, Fierce Guardianship, Flare of Denial, Misdirection; Cyclonic Rift; Rhystic Study | Propaganda taxes the attackers they need. Keep blockers back: Grave Titan's Zombies and the Goat are blockers. Kill the ninjas (Push, Lash of the Balrog). Cast the creature pieces into their counters, and keep life high against the reveal | Propaganda, Fatal Push, Lash of the Balrog, Terminate, Counterspell |

### Common mistakes

1. Casting Marchesa or the loop piece into open counters. Hold Counterspell or Mindbreak Trap mana.
2. Sacrificing a creature with no outlet-and-payoff plan, or while Tergrid is out.
3. Expecting Priest of Forgotten Gods, Ophiomancer or Marionette Apprentice to return: they are Humans, so Mikaeus gives them no undying.
4. Running the Yawgmoth loop with one undying creature, or with Mikaeus as one of the two.
5. Putting Thraximundar in the command zone when he died with a counter, Marchesa is out and you want him back. Or taking his counter with Mikaeus out and Marchesa not: the counter turns undying off and nothing returns him.
6. Casting Triskelion before Mikaeus is safe, or before the table is tapped.
7. Paying Priest of Forgotten Gods's cost with Mikaeus, Marchesa, Thraximundar or a creature that carries a counter when a token would do.
8. Counting on a token to come back: Marchesa returns cards only, so the Snake, Servo, Spawn, Scion and Zombies are fodder.
9. Tutoring (Unmarked Grave included) while an opponent controls Opposition Agent.
10. Overextending into a wipe when the recursion isn't online (no Mikaeus, no counters).
11. Casting Tombstone Stairwell with a graveyard no bigger than the opponents', or into Purphoros, Impact Tremors or a Korvold on the battlefield.
12. Casting Eldrazi Monument with fewer than two creatures, or as the only protection for a lone Marchesa, Mikaeus or Yawgmoth: its upkeep sacrifice is mandatory.
13. Sacrificing your Tombspawn when you let the Stairwell go with the Monument out, or paying a second Stairwell round with the table's artifact answer showing.
14. Trying a damage loop (Triskelion pinging itself, Skullclamp on a small token) with the Monument out and no sacrifice outlet.
15. Leaving Liliana out in a long game, during a loop, or under the Stairwell: every creature that enters mills two, and the library runs out.
16. Fetching a legendary card with Unmarked Grave (it cannot): Mikaeus, Yawgmoth, Sauron, Marchesa, Syr Konrad, Arnim Zola and Gonti are not targets.
17. Using Stitcher's Supplier as one of the two Yawgmoth bodies: it mills six cards for each cycle.
18. Starting Braids's Frightful Return on chapter I or III with Tergrid out, or sacrificing a nontoken creature to chapter I.

## What the simulator cannot do yet

- **Tombstone Stairwell's AI numbers are provisional.** The engine plays the card (tokens at every upkeep, the batch destroy, the upkeep payment, Altar mana for the payment, Skullclamp on a doomed token), but when to cast it and when to pay are guesses that a paired run has not tuned.
- **Eldrazi Monument's AI numbers are provisional too,** and so are the Stairwell's with it: when to cast the Monument, which creature it sacrifices and when to let the Stairwell go have not been tuned by a paired run.
- **The attack AI does not aim at the life leader for dethrone.** The counters work mechanically, but no attack logic
  picks the player with the most life to set up Marchesa's returns. In the simulator the counters come from Mikaeus's
  undying, Carrion Feeder and Triskelion rather than from combat.
- **There is no commander-specific AI beyond Thraximundar's two triggers.** The deck plays the generic policy plus `data/plans/marchesa.toml` (priorities for the
  outlets, payoffs, Marchesa and the commander). When to sacrifice a countered creature before the end step and when to cast Blasphemous Act
  are not modelled as plans.
- **Thraximundar's counter and the AI.** The AI declines his counter while its own Mikaeus is out and he has no counter, even with Marchesa out and even when the counter would be lethal commander damage. It has no threat rating for him when it picks what to remove, and its sacrifice choices (which creature to give up, whether to sacrifice before a wipe) do not count the counter he gains.
- **Rest in Peace and Hushbringer** blank his counter in the simulator, and every other card that triggers on a sacrifice (Mirkwood Bats too): the engine skips the sacrifice event on that death path. A sacrificed land that is a creature (an animated land) gives no counter, and if control of Thraximundar changes while a counter trigger is waiting, the new controller makes the choice.
- **Mikaeus's undying on a commander.** The simulator returns Thraximundar through Mikaeus's undying (a commander comes back as a commander, with no tax), with gaps: a destroy wipe that kills Mikaeus first takes the undying with him; the return ignores Doubling Season and Solemnity; a commander an opponent has borrowed cannot use that opponent's Mikaeus; the AI cannot undie a commander a second time after its counter is removed; and a person is not offered the command zone instead.
- **Commander return.** Marchesa's return (and Kaya's Ghostform's) takes a commander only from the graveyard, as the rules do:
  a commander put in the command zone is a new object and cannot be returned, so the simulator leaves Thraximundar in the graveyard
  while her return is pending.
- **The Yawgmoth loop check.** The simulator requires two nontoken undying creatures for the Yawgmoth, Mikaeus and fodder
  loop, as the rules do.
- **Syr Konrad's "a creature card leaves your graveyard" trigger is not modelled.** The simulator pings for a creature dying and for a creature card milled or discarded, and it plays {1}{B}: each player mills a card, but undying and Marchesa returns, Liliana's exhaust and Sauron's attack ping nothing, so Konrad is worth less in a simulated game than at the table.
- **Liliana's mill is not applied for each iteration of a catalogued loop.** The loops Mikaeus + Triskelion and Yawgmoth with undying creatures resolve in the simulator as one result, so the simulator cannot deck the pilot inside a loop and never tests the "sacrifice her before a loop" rule.
- **The AI switches Liliana off only through a free sacrifice outlet.** With none she stays below 25 cards in the library and every creature that enters keeps milling two (the AI then also holds the Stairwell).
- **Other self-mill and draws ignore the library size.** Apart from Liliana's own rule, the AI's Stitcher's Supplier death mill, the fillers' enter mills once cast, Skullclamp, Priest of Forgotten Gods and single Yawgmoth activations do not read it: only casting Liliana, the Supplier, the Manipulator and Unmarked Grave stops at 30 cards in the library (Syr Konrad's own mill keeps an 8-card floor).
- **A new Orc Army fires no enters event for any other card.** Barad-dûr's amass wires only Liliana's trigger to it (Mirkwood Bats has its own call).
- **Tishana's Tidebinder silences other permanents' enters triggers.** When its trigger counters the entering creature's own ability, the simulator also skips every other permanent's enters trigger, Liliana's mill among them (no deck plays Tidebinder).
- **Mill ignores Rest in Peace.** The simulator's mill (Liliana's, Stitcher's Supplier's, Syr Konrad's, the turn-based mills) puts cards into the graveyard under it; Dark Matter Manipulator's enter mill exiles them. The AI sacrifices Liliana under Rest in Peace, so only the triggers before that are affected.
- **A creature token that dies at once to 0 toughness gives no Liliana trigger** (no token this deck makes has toughness 0).
- **A person's Unmarked Grave ignores an opponent's Opposition Agent** in practice games; the AI's search honours it.
- **Unsummon is played only as removal.** The AI casts it on the opponent's most valuable creature, as if it were a destroy spell; it never casts it to protect Marchesa, Mikaeus, Yawgmoth or Thraximundar and never bounces its own enters-the-battlefield creatures. An engine commander bounced by its owner always goes to the command zone (a person may leave Thraximundar in hand, rule 903.9b).
- **Braids's Frightful Return gets its lore counters at your upkeep, not after your draw step.** The chapter you start on happens when it enters, and each later chapter comes one step earlier in the same turn than at the table. It matters only with a Tombstone Stairwell or an Eldrazi Monument out at that upkeep: a creature card that chapter II returns is already in your hand when the Stairwell counts your graveyard, so it can make no Tombspawn that upkeep (whether it does depends on the order of the two upkeep triggers; at the table it would), and a creature the Monument sacrifices cannot be chapter II's target (at the table it could).
- **The AI's proliferate never adds a lore counter to Braids's Frightful Return; a person's does.** The simulated Yawgmoth never pays {B}{B} and a discard to bring chapter II early, so the simulator slightly undervalues Braids with Yawgmoth out.
- **At chapter III the AI opponent gives up only a permanent of mana value 0 or 1.** Any other opponent loses 2 life and you draw a card; at the table an opponent usually sacrifices a spent permanent of any cost instead. The simulator therefore gives chapter III more cards and fewer creature sacrifices (fewer counters on Thraximundar) than the table would. In a practice game a person who is the target is made to sacrifice whenever any eligible permanent exists: the "lose 2 life and you draw" choice is not offered.
- **In a practice game a person answers only yes or no for each of Braids's Frightful Return's chapters.** The simulator picks everything else: the chapter it starts on (read ahead), the chapter I creature (only a creature worth under 1.8 that is not the commander: with no such creature chapter I offers nothing, although the card allows any creature), the chapter II card (the creature card it ranks highest) and the chapter III target opponent (the one with the most nontoken permanents). The opponents' chapter I discards are the simulator's picks too.

## Mana

34 lands: Badlands, Barad-dûr, Blood Crypt, Bloodstained Mire, Command Tower, Crumbling Necropolis, Drowned
Catacomb, Luxury Suite, Morphic Pool, Path of Ancestry, Phyrexian Tower, Polluted Delta, Scalding Tarn, Shivan Reef,
Steam Vents, Sulfur Falls, Underground River, Underground Sea, Volcanic Island, Watery Grave, 3 Island, 2 Mountain and
9 Swamp. Twenty-three lands make {B} (24 counting Phyrexian Tower's {B}{B} when you sacrifice a creature), 17 make {U} and 14 make {R}. Four mana rocks, three of which add colour (Sol Ring makes {C}{C}): three can make {B} (Arcane Signet, Rakdos
Signet, Talisman of Dominance), two {U} (Arcane Signet, Talisman of Dominance), two {R} (Arcane Signet, Rakdos Signet); the Signets cost {1} to use and Talisman of
Dominance deals 1 damage to you for coloured mana, and so do Shivan Reef ({U} or {R}) and Underground River ({U} or {B}).

- **Heavy black:** Mikaeus ({3}{B}{B}{B}), Bolas's Citadel ({3}{B}{B}{B}), Grave Pact ({1}{B}{B}{B}), Beseech the Mirror
  ({1}{B}{B}{B}) and Nicol Bolas, Dragon-God ({U}{B}{B}{B}{R}) are the hardest costs; the rest of the black cards need one or two {B}.

- **Marchesa and Thraximundar need all three colours** ({1}{U}{B}{R}, and {4}{U}{B}{R} for him): count the sources before you cast either.

## Bracket and Rule 0

Bracket 3, with a Rule 0 note. Two Game Changers: Bolas's Citadel and Gamble. The deck's main wins are the aristocrats
drain (Line 4), Bolas's Citadel and Tombstone Stairwell, but it keeps infinite combos, and every one needs Mikaeus, the
Unhallowed ({3}{B}{B}{B}), either on the battlefield or as Sauron's one-turn token copy of a Mikaeus in your graveyard:

- Mikaeus + Triskelion (two cards, 12 mana);
- Mikaeus + Yawgmoth + two other non-Human creatures and a death payoff (13 mana with Blood Artist as the payoff and one body, and Viscera Seer as the other);
- Mikaeus + Yawgmoth + Fleshbag Marauder + Pawn of Ulamog or Carrier Thrall (16 mana with Pawn, 15 with Thrall, plus a death payoff to finish; the token pays Fleshbag's edict on every return, which also makes every opponent sacrifice a creature);
- Sauron + a Mikaeus in your graveyard + Triskelion (11 mana over two turns: Sauron one turn, then Triskelion cast in the second main phase of the turn Sauron attacks, after the Mikaeus token exists; add a free outlet if Eldrazi Monument is out).

There are no cheap loops: no infinite works without a Mikaeus, and none costs less than 11 mana in all. Four tutors (Diabolic
Intent, Beseech the Mirror, Gamble, Diabolic Tutor) and Grim Servant (at devotion to black 6) can find Mikaeus, so
these combos come up in some games, usually from turn six or later. Braids's Frightful Return's chapter II, once for each cast, is one more way to reach Mikaeus (or Yawgmoth or Triskelion) after a mill or a discard; it returns a card to hand, repeats nothing and adds no combo. Commander Spellbook also tags
Tombstone Stairwell + Blood Artist as a two-card "Ruthless" (Bracket 4 and up) combo, so an online bracket checker may rate
the list higher than this section does; in play it is one drain per Tombspawn at each end step, sized by the graveyards, and
it ends when you decline the upkeep, not a loop. Tell the table before the game; if the group plays Bracket 3 without infinite combos, agree to win
through the drain instead. Thraximundar is not a Game Changer and adds no combo of his own; under a loop that already wins he only grows larger.

Four engines to name at Rule 0:

- **Tombstone Stairwell + Eldrazi Monument** can make a permanent army of 10 or more fliers in one round (three creature cards in
  your graveyard is enough): the Stairwell's tokens are indestructible and stay when it leaves. It is built in the open over a round of
  upkeeps and any artifact answer ends it, but say so before the game.
- **Eldrazi Monument + Grave Pact** is an edict on every opponent at each of your upkeeps, a grinding engine that is fair but slow
  and visible.
- **Liliana the Repentant + Tombstone Stairwell** is a finite, self-feeding round, not an infinite: each Tombspawn you make mills two
  cards, which puts creature cards in your graveyard and makes a larger wave at the next upkeep (about 1.6 times larger, an
  estimate). With Syr Konrad or two each-opponent payoffs out it can end the table in that round; without them it empties your
  library. You sacrifice Liliana before the first wave unless you are taking the kill. Her exhaust is once for each Liliana, at
  sorcery speed, for {5}{B}: with Marchesa out and a sacrifice in between, a six-mana reanimation each turn, value and not a loop.
- **Marchesa + Mikaeus + Accursed Marauder (12 mana) or Fleshbag Marauder (13 mana)** (Marchesa is a card in the 99: it needs her drawn or tutored first) is two edicts on each opponent at every end
  step, every player's turn: about eight a round at a four-player table, sixteen with Grave Pact doubling them.
  - The Marauder enters and you sacrifice it; undying returns it with a counter, it enters again and you sacrifice it again; it dies
    with a counter and Marchesa returns it at the beginning of the next end step, whoever's turn that is. On the turn you cast it
    there are two more edicts in the main phase.
  - Accursed Marauder's edict takes nontoken creatures, so tokens cannot pay it; Fleshbag's takes any creature.
  - It is not infinite and needs no outlet. It stops when Marchesa or Mikaeus leaves the battlefield or the Marauder is exiled
    (Bojuka Bog, Dauthi Voidwalker, Rest in Peace).
  - With Liliana out, every Marauder enter also mills two cards (about eight enters a round at a four-player table, about 16 cards):
    sacrifice her first.

For a table that wants no infinites and no lock-style engines, take out Mikaeus, the Unhallowed: every loop and the Marauder engine
need him.

**Check before adding a card.** Reassembling Skeleton, Gravecrawler and Nim Deathmantle each reopen a cheap loop with the
Altars and Pawn of Ulamog (Skeleton with Phyrexian Altar and Pawn; Gravecrawler with Phyrexian Altar, a Zombie and Pawn; Nim
Deathmantle with Ashnod's Altar and Priest of Gix, Grave Titan or Marionette Apprentice). Test any self-recursive creature
against Phyrexian Altar + Pawn of Ulamog before it goes in.

### Protection, recursion and planeswalkers

Hexing Squelcher stops your spells being countered and gives your other creatures ward—pay 2 life. Sorin, Imperious Bloodlord gives a
creature deathtouch and lifelink, puts a counter on a Vampire, can sacrifice a Vampire for damage and life, or puts a
Vampire from hand onto the battlefield. Nicol Bolas, Dragon-God supplies draw and opposing exile, creature or
planeswalker destruction, and other planeswalkers' loyalty abilities. Diabolic Intent, Beseech the Mirror, Gamble and Diabolic Tutor are
the tutors: Diabolic Intent sacrifices a creature, Gamble discards at random, and Beseech the
Mirror casts a card of mana value 4 or less for free when you bargain. Unmarked Grave searches for a nonlegendary card and
puts it into the graveyard, for Liliana's exhaust and Sauron's attack. Liliana the Repentant's exhaust ({5}{B}) is the one
reanimation: it returns a creature or planeswalker card from your graveyard, once for each Liliana. Nibelheim Aflame uses one of your
creatures' power to damage every other creature (with Eldrazi Monument out yours survive it); its flashback discards your hand and draws four instead. Chaos Warp
({2}{R} instant) has the owner shuffle any target permanent into their library and reveal the top card, which enters if it is a
permanent card: removal for a noncreature permanent, with a chance the owner puts a permanent in. Braids's Frightful Return
({2}{B} Saga, read ahead) runs chapter I (sacrifice a creature: each opponent discards a card), chapter II (a creature card from
your graveyard to your hand) and chapter III (a punisher: an opponent sacrifices a nonland, nontoken permanent or loses 2 life and
you draw), starting on the chapter that is worth most; chapter II is the deck's one regrowth to hand.

## Decklist by type (100)
**Commander (1).** Thraximundar

**Creatures (29).** Accursed Marauder, Arnim Zola Bio-Fanatic, Blood Artist, Carrier Thrall, Carrion Feeder, Dark Matter Manipulator, Fleshbag Marauder, Gonti Lord of Luxury, Grave Titan, Grim Servant, Hexing Squelcher, Liliana the Repentant, Marchesa the Black Rose, Marionette Apprentice, Mikaeus the Unhallowed, Mirkwood Bats, Ophiomancer, Pawn of Ulamog, Plaguecrafter, Priest of Forgotten Gods, Priest of Gix, Sauron the Necromancer, Stitcher's Supplier, Syr Konrad the Grim, Triskelion, Viscera Seer, Woe Strider, Yawgmoth Thran Physician, Zulaport Cutthroat

**Enchantments (6).** Bastion of Remembrance, Braids's Frightful Return, Goblin Bombardment, Grave Pact, Propaganda, Tombstone Stairwell

**Artifacts (9, non-creature; Triskelion and Arnim Zola are under Creatures).** Arcane Signet, Ashnod's Altar, Bolas's Citadel, Eldrazi Monument, Phyrexian Altar, Rakdos Signet, Skullclamp, Sol Ring, Talisman of Dominance

**Sorceries (8).** Beseech the Mirror, Blasphemous Act, Diabolic Intent, Diabolic Tutor, Gamble, Lash of the Balrog, Nibelheim Aflame, Unmarked Grave

**Instants (11).** An Offer You Can't Refuse, Arcane Denial, Bedevil, Bitter Triumph, Chaos Warp, Counterspell, Deadly Dispute, Fatal Push, Mindbreak Trap, Terminate, Unsummon

**Lands (34).** Badlands, Barad-dûr, Blood Crypt, Bloodstained Mire, Command Tower, Crumbling Necropolis, Drowned Catacomb, Luxury Suite, Morphic Pool, Path of Ancestry, Phyrexian Tower, Polluted Delta, Scalding Tarn, Shivan Reef, Steam Vents, Sulfur Falls, Underground River, Underground Sea, Volcanic Island, Watery Grave, 3 Island, 2 Mountain, 9 Swamp

**Planeswalkers (2).** Nicol Bolas Dragon-God, Sorin Imperious Bloodlord

## Import list (100)

```
1 Accursed Marauder
1 An Offer You Can't Refuse
1 Arcane Denial
1 Arcane Signet
1 Arnim Zola, Bio-Fanatic
1 Ashnod's Altar
1 Badlands
1 Barad-dûr
1 Bastion of Remembrance
1 Bedevil
1 Beseech the Mirror
1 Bitter Triumph
1 Blasphemous Act
1 Blood Artist
1 Blood Crypt
1 Bloodstained Mire
1 Bolas's Citadel
1 Braids's Frightful Return
1 Carrier Thrall
1 Carrion Feeder
1 Chaos Warp
1 Command Tower
1 Counterspell
1 Crumbling Necropolis
1 Dark Matter Manipulator
1 Deadly Dispute
1 Diabolic Intent
1 Diabolic Tutor
1 Drowned Catacomb
1 Eldrazi Monument
1 Fatal Push
1 Fleshbag Marauder
1 Gamble
1 Goblin Bombardment
1 Gonti, Lord of Luxury
1 Grave Pact
1 Grave Titan
1 Grim Servant
1 Hexing Squelcher
1 Lash of the Balrog
1 Liliana the Repentant
1 Luxury Suite
1 Marchesa, the Black Rose
1 Marionette Apprentice
1 Mikaeus, the Unhallowed
1 Mindbreak Trap
1 Mirkwood Bats
1 Morphic Pool
1 Nibelheim Aflame
1 Nicol Bolas, Dragon-God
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
1 Stitcher's Supplier
1 Sulfur Falls
1 Syr Konrad, the Grim
1 Talisman of Dominance
1 Terminate
1 Thraximundar
1 Tombstone Stairwell
1 Triskelion
1 Underground River
1 Underground Sea
1 Unmarked Grave
1 Unsummon
1 Viscera Seer
1 Volcanic Island
1 Watery Grave
1 Woe Strider
1 Yawgmoth, Thran Physician
1 Zulaport Cutthroat
3 Island
2 Mountain
9 Swamp
```
