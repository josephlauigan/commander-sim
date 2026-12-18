# Noctis — Artifact Recursion and Edict Control (Bracket 3)

An Esper (white-blue-black) Bracket 3 deck that makes the table sacrifice its creatures, counters the one spell that matters, and recasts its own artifacts from the graveyard with Noctis while Lurrus recasts the cheap permanents. Lifelink and lifegain pay for it, and five drain creatures turn that life, artifacts entering and permanents leaving into damage that ignores blockers.

---

## At a glance

> - **Commander:** Noctis, Prince of Lucis ({1}{W}{U}{B}, 4/3 lifelink). Lurrus of the Dream-Den is in the 99 (not a companion).
> - **Bracket:** 3. Three Game Changers (Demonic Tutor, Orcish Bowmasters, Tergrid, God of Fright), no extra turns, no mass land destruction, no two-card infinite combo known (see "Bracket and Rule 0").
> - **Two recursion engines:**
>   - **Lurrus** casts one permanent of mana value 2 or less from the graveyard each turn, for no life and with no finality counter. It can die again, so it feeds the death triggers (Grave Pact, Dictate of Erebos, Elas il-Kor, Marionette Apprentice, Syr Konrad).
>   - **Noctis** casts any artifact from the graveyard for 3 life more. It comes back with a finality counter, so it is exiled when it would die: it gives enter-the-battlefield value and sacrifice-cost abilities, never a death trigger. **Imotekh the Stormlord** turns each recast into two fresh 2/2 Necron Warriors (no finality counter) and **Thopter Foundry** turns a recast artifact into a flying Thopter: those are the bodies that do die for the lock.
> - **Edicts (9):** Chainer's Edict, Diabolic Edict, Sheoldred's Edict, Liliana's Triumph, Innocent Blood, Fleshbag Marauder, Plaguecrafter, Liliana of the Veil and Tithing Blade (an artifact whose enter trigger is an edict: each Noctis or Lurrus recast is another edict).
> - **Punishers and drains:** Grave Pact, Dictate of Erebos, Butcher of Malakir, Tergrid, Priest of Forgotten Gods, Massacre Wurm, Elas il-Kor, Syr Konrad.
> - **Repeating drains (5):** Pactdoll Terror, Marauding Blight-Priest, Indulging Patrician, Vrock, Defiling Daemogoth: each one costs every opponent life every turn once the deck gains life, puts an artifact onto the battlefield or loses a permanent, and none needs combat to connect (Daemogoth and Patrician need life gained that turn; Noctis's lifelink is the usual source).
> - **Wins:** the Grave Pact or Dictate of Erebos sacrifice lock, the drains, Grave Titan and Butcher of Malakir, and lifelink attacks (Noctis, Indulging Patrician, Whip of Erebos).
> - ⚠️ **Weak to:**
>   - graveyard hate (Bojuka Bog, Rest in Peace and the like: both engines stop);
>   - artifact removal on the rocks and on Whip of Erebos;
>   - go-wide boards and fast aggro, which an edict barely dents and which punish the life Noctis and the shocks pay;
>   - fast combos, which only the three counterspells and the tutors answer.

---

## Strategy

### The commander

**Noctis, Prince of Lucis** ({1}{W}{U}{B}, 4/3, legendary Human Noble). *Lifelink. You may cast artifact spells from your graveyard by paying 3 life in addition to their other costs. If you cast a spell this way, that artifact enters with a finality counter on it.*

- **He costs four and needs all three colours:** 12 lands make {W} (Command Tower, Mana Confluence, Path of Ancestry, five white duals, four Plains), Talisman of Progress, Coalition Relic and Orzhov Signet add more. Recasts cost six and eight (the {2} tax each time).
- **What a recast is good for:** an enter-the-battlefield effect again (Noxious Gearhulk's kill and life, Baleful Strix's card, Phyrexian Metamorph's copy, Tithing Blade's edict, Cryogen Relic's card, Pactdoll Terror's drain on its own entry and for every artifact that enters after it) or an ability that sacrifices as its cost (Mind Stone: the sacrifice is paid even when the finality counter exiles it, rules memory, unchecked).
- **What a recast is not good for:** anything that needs the artifact to die. A finality counter exiles any permanent that would die (rules memory, unchecked), so Grave Pact, Dictate of Erebos, Elas il-Kor, Marionette Apprentice and Syr Konrad see no death; a Noctis-cast Hangarback Walker is exiled when it dies and leaves no Thopters. Use Lurrus for those, or let Imotekh and Thopter Foundry turn the recast into bodies that do die (see "Artifact fodder" below). (Elas il-Kor still gains life when an artifact creature enters, and Syr Konrad still deals 1 damage when a creature card leaves our graveyard to be cast.)
- **Life:** each recast is 3 life, Phyrexian Delver loses life equal to the mana value of the creature it returns, Lotho 1 for every second spell any player casts, and the shock lands, Mana Confluence, Underground River, Caves of Koilos, Snuff Out and Toxic Deluge also cost life. Noctis, Lurrus, Indulging Patrician, Gold-Forged Thopteryx and Whip of Erebos (every creature lifelinks) pay it back, and Pactdoll Terror (1 for each artifact that enters), Thopter Foundry (1 for each Thopter) and Defiling Daemogoth (1 for each creature that deals combat damage to a player) add to it; recast an artifact when you are not being raced, or when a lifelinker is attacking.
- **If he is removed:** he returns for {2} more each time; the edict package and Lurrus work without him.
- **Tergrid's Lantern** (the back face of Tergrid) may be castable from the graveyard by Noctis; do not plan on it.

### Lurrus of the Dream-Den

**Lurrus** ({1}{W/B}{W/B}, 3/2 lifelink, castable with black alone). *Once during each of your turns, you may cast a permanent spell with mana value 2 or less from your graveyard.*

- **Targets (20):** Animate Dead, Skullclamp, Orcish Bowmasters, Priest of Forgotten Gods, Elas il-Kor, Lotho, Corrupt Shirriff, Marionette Apprentice, Baleful Strix, Gold-Forged Thopteryx, Hangarback Walker (its mana value on the stack is twice X, so only X of 0 or 1: X of 1 is a 1/1 that leaves a Thopter, X of 0 dies at once for a lock trigger; rules memory, unchecked), Thopter Foundry, Tithing Blade, Cryogen Relic, Myr Retriever, Orzhov Signet, Mind Stone, Sol Ring, Arcane Signet, Talisman of Dominance and Talisman of Progress.
- **The loop, bounded by once a turn:** recast a cheap creature, sacrifice it to Warren Soultrader, Ashnod's Altar, Priest of Forgotten Gods or Thopter Foundry (a nontoken artifact creature), and with Grave Pact or Dictate of Erebos out every opponent sacrifices a creature each turn. Elas il-Kor gains 1 life each time another creature of ours enters (each recast) and drains each opponent for 1 each time another creature of ours dies.
- **Mind Stone** recast each turn for {2}, cracked for {1}, draws a card, and Marionette Apprentice drains when it goes to the graveyard.
- **Lurrus is a creature:** he dies to the deck's own Toxic Deluge and is exiled by its Martyr's Cry (he is white); Gold-Forged Thopteryx gives him ward {2}, which does not stop either sweeper.
- **Animate Dead is a Lurrus target:** when the creature it returned is sacrificed or dies, the Aura goes to the graveyard and Lurrus recasts it next turn on any creature card in any graveyard, once a turn; each of those deaths feeds the death payoffs.

### The packages

- **Edicts and each-player sacrifice (9):** see "At a glance".
  - **Aimed at one or each opponent:** Chainer's Edict (target player; flashback {5}{B}{B}), Diabolic Edict (instant), Sheoldred's Edict (each opponent: a nontoken creature, a token or a planeswalker), Liliana's Triumph (instant, each opponent), Liliana of the Veil's -2 (target player sacrifices a creature; we do not), Tithing Blade (an artifact: each opponent sacrifices a creature when it enters, and again with each Noctis or Lurrus recast).
  - **Each player sacrifices:** Innocent Blood, Fleshbag Marauder, Plaguecrafter (a planeswalker or creature). We sacrifice too, so keep a token or a spare body.
  - An edict is best when the table has one creature: cast it after a removal spell on the others, or before they play a second.
- **Punishers and drains (8):** Grave Pact, Dictate of Erebos (flash), Butcher of Malakir (flying, triggers on its own death too), Tergrid (menace; puts any nontoken permanent an opponent sacrifices or discards onto our side), Priest of Forgotten Gods ({T}, sacrifice two other creatures, instant speed: target players each lose 2 life and sacrifice a creature, we add {B}{B} and draw), Massacre Wurm (-2/-2 sweep, 2 life for each creature that dies), Elas il-Kor, Syr Konrad (1 damage to each opponent when another creature dies, when a creature card is put into a graveyard from anywhere but the battlefield, or when a creature card leaves our graveyard, so every Lurrus or Noctis recast of a creature and every Reanimate counts; {1}{B}: each player mills a card).
- **Repeating drains (5):** damage every opponent takes every turn without combat; at a four-player table each point of drain is three points of damage.
  - **Pactdoll Terror** ({3}{B}, 3/4 artifact creature): whenever it or another artifact we control enters, each opponent loses 1 and we gain 1. It fires on every Noctis or Lurrus recast of an artifact, each Thopter, Servo, Necron Warrior and Treasure, and a Conjurer's Closet blink of itself; a recast Pactdoll triggers itself.
  - **Marauding Blight-Priest** ({2}{B}, 3/2): whenever we gain life, each opponent loses 1. Noctis's lifelink, Lurrus, Indulging Patrician, Whip of Erebos, Thopter Foundry, Pactdoll Terror and Defiling Daemogoth all feed it.
  - **Indulging Patrician** ({1}{W}{B}, 1/4 flying lifelink): at our end step, if we gained 3 or more life this turn, each opponent loses 3. Noctis connecting is enough.
  - **Vrock** ({3}{B}{B}, 3/3 flying): at our end step, if a permanent we controlled left the battlefield this turn, each opponent loses 3. A Treasure sacrificed for mana, a Thopter or Servo that dies, a sacrifice to an outlet, a finality exile and a blinked creature all count, so it fires nearly every turn the lock or Lurrus's loop runs.
  - **Defiling Daemogoth** ({3}{B}{B}, 5/4 menace): whenever a creature we control deals combat damage to a player we gain 1 life, and at our end step each opponent loses life equal to the life we gained this turn. Noctis's lifelink is the main source; with no attacker connecting, only the noncombat gains count.
  - All five are creatures and die to Toxic Deluge; keep a second drain in hand or in the graveyard for Lurrus and Noctis (Pactdoll Terror) after a sweeper.
- **Sacrifice fodder and outlets (6):** Warren Soultrader ({2}{B}, 3/3 Zombie Goblin: pay 1 life and sacrifice another creature, never itself, to make a Treasure), Ashnod's Altar, Marionette Apprentice (fabricate 1: a Servo to sacrifice), Baleful Strix, Orcish Bowmasters (amasses an Orc Army), Grave Titan (two Zombies at entry and each attack).
- **Recast targets for Noctis (11):** Noxious Gearhulk (menace; destroy another creature on entering and gain life equal to its toughness), Hangarback Walker (with a new X, but exiled when it dies), Phyrexian Metamorph, Baleful Strix, Whip of Erebos, Gold-Forged Thopteryx, Skullclamp, Mind Stone, Tithing Blade (another edict), Cryogen Relic (draws when it enters and when it leaves) and Pactdoll Terror (a drain for the recast and for every artifact that enters after it); every rock except Mox Tantalite is also a target.
- **Artifact fodder and body-makers (4):** the coloured-artifact package, which only Noctis can reach in this build.
  - **Imotekh the Stormlord** ({2}{B}{B}, legendary): whenever one or more artifact cards leave your graveyard, create two 2/2 black Necron Warrior artifact creature tokens (no finality counter, so they die normally). A Noctis or Lurrus recast, Myr Retriever's return, and Phyrexian Delver, Reanimate or Animate Dead returning an artifact creature all trigger it, and each Necron Warrior that enters is an artifact for Pactdoll Terror. At the start of combat it gives another artifact creature +2/+2 and menace.
  - **Thopter Foundry** ({W/B}{U}): {1}, sacrifice a nontoken artifact: a 1/1 flying Thopter and 1 life. It is the only outlet for a nontoken non-creature artifact, and an outlet for a nontoken artifact creature (Myr Retriever, Pactdoll Terror, Hangarback Walker), which is a sacrifice for Grave Pact or Dictate of Erebos (Ashnod's Altar, Warren Soultrader and Priest of Forgotten Gods take creatures), and it cannot eat tokens. Sacrifice an artifact that has just done its enter effect (a Noctis recast, Tithing Blade, Cryogen Relic, a rock); the Thopter is a creature that dies for the lock.
  - **Myr Retriever** ({2}): when it dies, return another artifact card from your graveyard to your hand. A Lurrus body that dies normally, any creature outlet takes it, and a Retriever return of an artifact triggers Imotekh.
  - **Hangarback Walker** ({X}{X}): a body for our own each-player edicts and a sacrifice for the lock; it leaves a Thopter per counter when it dies (not when Noctis cast it).
- **Lifegain and lifelink (7):** Noctis, Lurrus, Indulging Patrician (flying), Gold-Forged Thopteryx (flying), Whip of Erebos (creatures you control have lifelink; {2}{B}{B}, {T}: return a creature card from the graveyard to the battlefield with haste, exile it at the next end step, sorcery speed), Noxious Gearhulk and Elas il-Kor.
- **Counterspells (3):** Counterspell, Mana Drain (returns the spell's mana value as {C} on our next main phase), An Offer You Can't Refuse (counters a noncreature spell; they get two Treasures).
- **Removal (6):** spot removal (3) Snuff Out (free for 4 life with a Swamp), Infernal Grasp and Bitter Triumph; sweepers (3) Toxic Deluge, Massacre Wurm and Martyr's Cry ({W}{W} sorcery: exile all white creatures, and each controller draws a card for each of their creatures exiled). Toxic Deluge also hits our own creatures, and Martyr's Cry exiles our white ones (Noctis, Lurrus, Elas il-Kor, Lotho, Indulging Patrician, Gold-Forged Thopteryx); Massacre Wurm is the one-sided sweeper. The list has no removal for a noncreature permanent other than a planeswalker (Bitter Triumph).
- **Reanimation (4 and Whip):** Reanimate, Animate Dead ({1}{B} Aura: any creature card from any graveyard, -1/-0; it dies to enchantment removal, and if it leaves, the creature goes back to the graveyard), Entomb, Phyrexian Delver ({3}{B}{B}, 3/2: when it enters, return a creature card from our graveyard to the battlefield and lose life equal to its mana value; a second reanimation effect that is also a body, and a Delver blinked by Conjurer's Closet returns another). The targets are Grave Titan, Massacre Wurm, Butcher of Malakir, Noxious Gearhulk and Tergrid; Entomb puts one in the graveyard at instant speed, and it also fills the graveyard for Noctis.
- **Card flow and tutors (8):** Impulse, Fact or Fiction, Stroke of Genius, Cryogen Relic, Skullclamp, Demonic Tutor, Baleful Strix and Mind Stone. Skullclamp ({1}, equip {1}, +1/-1): put it on a creature you are about to sacrifice or on an X/1 (Marionette Apprentice's Servo, Lotho, the Orc Army, Baleful Strix, Fleshbag Marauder, a Hangarback Walker with one counter, a Thopter token) and draw two when it dies; a creature Noctis cast is exiled instead of dying and draws nothing (rules memory, unchecked), so use Lurrus recasts or hand-cast bodies.
- **Repeatable tutor (1):** Varragoth, Bloodsky Sire ({2}{B}, 2/3 deathtouch). Boast ({1}{B}, only if it attacked this turn, once each turn): target player searches their library for a card and puts it on top, so we draw it next. Activate it in the declare-attackers step: the search is paid even if a blocker then kills it, and deathtouch takes the blocker with it. Cast Toxic Deluge after boasting, not before.
- **Mana (9 artifacts and Cabal Coffers):** Sol Ring, Arcane Signet, Coalition Relic, Talisman of Dominance, Talisman of Progress, Mind Stone, Orzhov Signet ({1}, {T}: {W}{B}), Mox Tantalite and Ashnod's Altar (sacrifice a creature: {C}{C}). Cabal Coffers with Urborg makes {B} for every land. **Mox Tantalite** has no mana cost: its only way in is suspend 3 for {0} (exile it with three time counters, then cast it free when the last comes off at the beginning of our upkeep), so suspend it on turn 1 and it is on the battlefield, tapping for any colour, in the turn-4 upkeep. Lurrus and Noctis cannot cast it from the graveyard (a spell with no mana cost has no payable cost, rules memory, unchecked).
- **Lotho, Corrupt Shirriff** ({W}{B}, 2/1, legendary): whenever any player casts their second spell in a turn, you lose 1 life and create a Treasure (any colour of mana). It fires on opponents' second spells too, so it costs life every round; sacrifice it (Warren Soultrader, Ashnod's Altar, Priest of Forgotten Gods) or clamp it when life matters, and Lurrus recasts it. Skullclamp on it draws two cards at once and triggers Grave Pact, Dictate of Erebos, Elas il-Kor and Syr Konrad.
- **Value artifacts (1):** Conjurer's Closet (blink an enters-the-battlefield body at the end step: Fleshbag, Plaguecrafter, Noxious Gearhulk, Baleful Strix, Phyrexian Metamorph, Phyrexian Delver, Pactdoll Terror; a blinked artifact comes back without its finality counter and can die normally, rules memory, unchecked).

### How the deck wins

- **The sacrifice lock** (see "Bracket and Rule 0"): Grave Pact or Dictate of Erebos with Warren Soultrader, Priest of Forgotten Gods or Ashnod's Altar (or Thopter Foundry, for a nontoken artifact creature) makes each sacrifice we choose an edict for every opponent. Tergrid takes the creatures they sacrifice. Lurrus recasts a cheap body every turn to keep it fed.
- **The drains:** Syr Konrad makes every creature death, theirs and ours, a point of damage, and Elas il-Kor makes each death of one of our creatures a point of life loss; Toxic Deluge or Massacre Wurm with either out is a lot of damage at once.
- **The repeating drains:** Pactdoll Terror, Marauding Blight-Priest, Indulging Patrician, Vrock and Defiling Daemogoth cost every opponent life each turn that we gain life, put an artifact onto the battlefield or lose a permanent. They multiply what the deck already does (Noctis's lifelink, a recast, a sacrifice), they ignore blockers and edicts, and the first one that lands makes every later recast a drain.
- **The finishers:** Grave Titan, Butcher of Malakir and Massacre Wurm, reanimated on turn 3-4 with Entomb and Reanimate or Animate Dead, or cast; Noxious Gearhulk is both a removal spell and a body.
- **Lifelink attacks:** Noctis, Indulging Patrician and Whip of Erebos (every creature lifelinks) win a race and refill the life that Noctis spends.
- **The fall-back is a fair game:** counter their best spell, kill the first creature, and draw with Impulse, Cryogen Relic and Fact or Fiction.

### Game plan

- **Turns 1-2:** a rock (Sol Ring, Mind Stone, Talisman), Mox Tantalite suspended on turn 1 (it arrives in the turn-4 upkeep) or Orzhov Signet for a white source, a cheap edict or removal spell, or a body for Lurrus (Orcish Bowmasters, Priest of Forgotten Gods, Elas il-Kor); a land that enters untapped.
- **Turns 3-4:** Lurrus, then Noctis. From then on recast one cheap permanent with Lurrus each turn; recast an artifact with Noctis when its enter effect is worth the mana and 3 life. Grave Pact on a board with an outlet, and keep {U}{U} for Counterspell or Mana Drain.
- **Turn 5+:** the lock, or Grave Titan and Noxious Gearhulk from the graveyard with Reanimate, Animate Dead or Phyrexian Delver. Land a drain as early as turn 3 (Marauding Blight-Priest, Indulging Patrician, Pactdoll Terror) so that each later recast and each Noctis attack costs the table life. Cast a sweeper when behind and keep a creature or a way to make one in hand.
- **Keep one edict for the creature that matters:** edicts hit the worst creature the target controls, so first clear the small ones (Infernal Grasp, Bitter Triumph, a Baleful Strix block, Fleshbag) and then edict.
- **Wait for one big spell:** counter the table's engine (Mana Drain, Counterspell) and spend the mana on the next turn's edict.

### Mulligans

- ✅ **Keep:** two or three lands that make {B} and one other colour, a rock or a one- or two-mana edict or removal spell, and a draw or counter spell.
- ❌ **Ship:** no black source; only Reanimate-style spells with no target and no discard; only five-drops and up.
- ⚠️ **Martyr's Cry needs {W}{W}:** it is the deck's only {W}{W} card, so it is a dead card in a hand with fewer than two white sources; do not keep a hand for it.
- ⚠️ **Noctis needs {W}{U}{B}:** a hand with only Islands and Swamps can still win without him, but he is the commander; keep a white source (a Plains, a dual, a Talisman of Progress) when you can. Grave Pact needs {B}{B}{B}, Dictate of Erebos {3}{B}{B}, Butcher of Malakir {5}{B}{B}.

### What to tutor for

- **Demonic Tutor** ({1}{B}): Grave Pact or Dictate of Erebos when an outlet is out; Lurrus when the table has many cheap permanents to return; Noxious Gearhulk when behind; Toxic Deluge when behind; Martyr's Cry when white creatures are the table's board and none of ours is out.
- **Varragoth's boast:** the same targets, one card a turn.
- **Entomb** Grave Titan or Noxious Gearhulk at instant speed, then Reanimate or Animate Dead; or Entomb an artifact and cast it with Noctis.

### Protecting the engine

- **Counterspells:** Counterspell, Mana Drain and An Offer You Can't Refuse; Gold-Forged Thopteryx gives each legendary permanent we control (Noctis, Lurrus, Elas il-Kor, Syr Konrad, Whip of Erebos, Tergrid, Varragoth, Liliana of the Veil, Urborg) ward {2}.
- **Grave Pact, Dictate of Erebos, Whip of Erebos and Animate Dead die to enchantment removal;** the list has no removal for an enchantment, so counter the stax piece; hold the second pact for a sweeper.
- **Graveyard hate** stops Lurrus, Noctis, Entomb, Reanimate and Animate Dead: counter it, or use the graveyard before it lands.
- **Sweepers (3):** Toxic Deluge also kills our creatures, Lurrus and the five drain creatures among them: cast it when behind, and when Grave Pact or Butcher of Malakir is out each of our dying creatures is an edict; with Elas il-Kor or Syr Konrad out each one is also a point of drain. The lock pieces outlive the sweeper (none is a creature), and the lock restarts with the next body. Massacre Wurm leaves our creatures alone and drains 2 for each creature of theirs that dies.
  - **Martyr's Cry exiles, and exile is not death:** Grave Pact, Dictate of Erebos, Butcher of Malakir, Elas il-Kor, Marionette Apprentice and Syr Konrad see nothing, and Lurrus, Noctis, Reanimate and Animate Dead cannot return what it exiled. Only white creatures go: our black, blue and colourless creatures and every token (Thopter, Servo, Necron Warrior, Zombie, Orc Army) stay, and the lock is untouched.
  - **Play rule:** cast it before Noctis or Lurrus land, or when none of our white creatures is out (Noctis, Lurrus, Elas il-Kor, Lotho, Indulging Patrician, Gold-Forged Thopteryx). With Noctis or Lurrus on the battlefield, use Toxic Deluge or Massacre Wurm instead, or accept losing the engine.
  - **When it is the right sweeper:** the table's board is white creatures, especially indestructible, recursive or hard-to-target ones that Toxic Deluge (-X/-X, needs a big X) or Massacre Wurm (-2/-2) do not handle, and our own board is black, blue or tokens. Each victim draws a card per creature exiled, so it is poor against a wide white board unless that board is the threat; it does nothing against a table with no white creatures.
  - **Our commander:** Noctis is exiled and his controller draws a card for him; as a commander he may then move to the command zone (rule 903.9a, a state-based action, rules memory, unchecked) and returns for {2} more.
  - **Vrock** still triggers at our end step if one of our creatures was exiled (a permanent left the battlefield; Vrock is black and stays).

### Interaction on opponents' turns

- **At instant speed:** Counterspell, Mana Drain, An Offer You Can't Refuse, Diabolic Edict, Liliana's Triumph, Sheoldred's Edict, Infernal Grasp, Bitter Triumph, Snuff Out, Dictate of Erebos, Fact or Fiction, Stroke of Genius, Impulse, Entomb.
- **Edict on their turn:** Diabolic Edict in response to their second creature entering, when it is the only one.
- **Free spells:** Snuff Out (4 life, needs a Swamp, nonblack target). When you tap out for a sorcery-speed edict, the table can answer on its own turn: keep {U}{U} up only when the next turn matters.

### Common mistakes

1. Casting an edict into a board of three creatures: it takes the worst one. Remove the others first.
2. Recasting an artifact with Noctis and expecting Grave Pact, Dictate of Erebos or Syr Konrad to trigger when it dies: it is exiled instead. Recast creatures with Lurrus for those.
3. Spending 3 life on a Noctis recast of a rock when the table is racing you: the rocks are worth it mostly for Mind Stone's card.
4. Spending the one Counterspell on a non-engine spell: save the counters for the spell that wins or locks the game.
5. Starting the Grave Pact or Dictate of Erebos lock with a hand of no outlet and the table holding sacrifice fodder: their own edicts then hit us.
6. Casting Indulging Patrician or Defiling Daemogoth with nothing to gain life that turn: they drain only on life gained (3 or more for the Patrician), so hold them for a turn when Noctis, Whip of Erebos or a recast will connect.
7. Casting Martyr's Cry with Noctis, Lurrus, Elas il-Kor, Lotho, Indulging Patrician or Gold-Forged Thopteryx out and expecting the death payoffs: they are exiled, nothing dies, and none of them comes back. Cast it first, or use Toxic Deluge.

---

## Mana

33 land slots: Urborg, Tomb of Yawgmoth, Cabal Coffers, Caves of Koilos, Command Tower, Drowned Catacomb, Godless Shrine, Hallowed Fountain, Isolated Chapel, Jidoor, Aristocratic Capital, Mana Confluence, Path of Ancestry, Prairie Stream, Spire of Industry, Underground River, Watery Grave, 8 Swamp, 6 Island and 4 Plains.

- **Sources by colour:** 19 lands make {B} (8 Swamp and eleven nonbasics, Urborg and Cabal Coffers among them), 15 make {U} (6 Island and nine nonbasics), 12 make {W} (4 Plains and eight nonbasics); Spire of Industry adds one more of each while you control an artifact. Arcane Signet, Coalition Relic, Talisman of Dominance, Talisman of Progress, Orzhov Signet and Mox Tantalite add to it, and Urborg makes every land a Swamp.
- **Enter tapped:** Path of Ancestry and Jidoor, Aristocratic Capital always; Godless Shrine, Hallowed Fountain and Watery Grave unless you pay 2 life; Isolated Chapel unless you control a Plains or a Swamp, Prairie Stream unless you control two or more basic lands, Drowned Catacomb unless you control an Island or a Swamp.
- **Pain:** Caves of Koilos and Underground River ({C} free, a coloured mana for 1 damage), Mana Confluence 1 life per tap, Talismans 1 damage per coloured mana.
- **Black-heavy:** Grave Pact {B}{B}{B}, Butcher of Malakir {5}{B}{B}, Massacre Wurm {3}{B}{B}{B}, Vrock, Defiling Daemogoth and Phyrexian Delver {3}{B}{B}, Imotekh {2}{B}{B}; Indulging Patrician needs {1}{W}{B}; Martyr's Cry is the only {W}{W} card: it needs two of the 12 white lands or white rocks (Talisman of Progress, Coalition Relic, Orzhov Signet, Arcane Signet, Mox Tantalite), and Caves of Koilos and Mana Confluence cost life or damage for each white mana. Urborg makes every land a Swamp (also the opponents'), so Cabal Coffers makes {B} for each land you control and each nonbasic land can pay {B}.
- **Jidoor, Aristocratic Capital** enters tapped and taps for {U}; its other half, Overture ({4}{U}{U} sorcery, an Adventure), makes target opponent mill half their library, rounded down, and you may play the land from exile afterwards. It is a late-game use for a spare land, it feeds Syr Konrad (1 damage to each opponent for each creature card put into a graveyard from anywhere but the battlefield) and it gives Reanimate and Animate Dead more creatures to take.
- **Colourless sources:** Spire of Industry ({C}, or any colour for 1 life with an artifact), Underground River and Caves of Koilos ({C}, or a colour for 1 damage).

---

## Bracket and Rule 0

Bracket 3. Tell the table before the game:

- **Three Game Changers:** Demonic Tutor, Orcish Bowmasters, Tergrid, God of Fright. One tutor spell (Demonic Tutor) and Varragoth, Bloodsky Sire, whose boast is a repeatable tutor each turn it attacks: tell the table it makes the sacrifice lock more consistent in a long game.
- **No two-card infinite combo is known, no extra turns, no mass land destruction.** Lurrus is once per turn and every Noctis cast costs 3 life and mana and ends with a finality counter, so neither engine loops by itself; it wins with the lock, the drains and the finishers. Commander Spellbook finds no combo in this list (checked 2026-12-13: 0 included, 61 near-misses). Near-misses that need one more card, which is why these are not in the deck: Nim Deathmantle with Ashnod's Altar and Marionette Apprentice, Grave Titan or Orcish Bowmasters; Gravecrawler, Enduring Renewal or Stridehangar Automaton with Warren Soultrader and Elas il-Kor, or with Warren Soultrader and Pactdoll Terror; Hangarback Walker with Enduring Renewal, or Lurrus with Hangarback Walker and Flickering Hound; Exquisite Blood or Bloodthirsty Conqueror with Marauding Blight-Priest (infinite lifegain triggers and life loss: never add either, or Sanguine Bond); Revival // Revenge, Beacon of Immortality, Aettir and Priwen, Celestial Mantle, Serra Avatar, Enduring Angel or Soul of Eternity with Defiling Daemogoth (near-infinite lifegain and life loss); Overseer of the Damned with Dictate of Erebos and Ashnod's Altar; Scuttletide with Ashnod's Altar and Skullclamp; Abdel Adrian, Gorion's Ward with Animate Dead; Bruvac the Grandiloquent, Riverchurn Monument or Fraying Sanity with Jidoor's Overture (infinite mill for an opponent); Leonin Relic-Warder with Animate Dead (a repeatable death loop: exile the Aura, the creature is sacrificed, the Aura returns and reanimates it, and every death feeds the drains); Archon of Falling Stars with Animate Dead and Ashnod's Altar; Thopter Foundry with Sword of the Meek and Ashnod's Altar (infinite mana and life: never add Sword of the Meek); Imotekh the Stormlord with Ashnod's Altar and Nim Deathmantle, or with Myr Retriever, Ashnod's Altar and one of Scrap Trawler, Junk Diver, Workshop Assistant or Enduring Renewal (infinite mana and Necron tokens); Triskaidekaphile with Stroke of Genius (wins the game at the beginning of our next upkeep with 13 or fewer cards in hand: never add Triskaidekaphile); Each of these is one card away: Lurrus is once a turn and every Noctis cast costs 3 life, so none of Imotekh's recasts loops by itself.
- **The sacrifice lock:** Grave Pact or Dictate of Erebos with a sacrifice outlet (Warren Soultrader, Priest of Forgotten Gods, Ashnod's Altar, or Thopter Foundry for a nontoken artifact creature) and Tergrid makes every sacrifice an edict for each opponent and steals what they sacrifice. It needs three pieces on the board plus creatures to sacrifice, and ends a game over a few turns; tell the table it is the deck's plan. Warren Soultrader turns each sacrifice into a Treasure for 1 life.
- **Lifegain and drains:** Marauding Blight-Priest, Indulging Patrician, Defiling Daemogoth, Pactdoll Terror and Vrock cost every opponent life each turn that we gain life, put an artifact onto the battlefield or lose a permanent, and Elas il-Kor and Syr Konrad drain when creatures die, enter or leave graveyards. There is no lifegain doubler and no loop in the list; never add Exquisite Blood, Bloodthirsty Conqueror or Sanguine Bond. Tell the table the deck drains every turn once a payoff lands.
- **Edicts and forced discard** are the removal of the deck: it runs three spot-removal spells and three sweepers (Toxic Deluge, Massacre Wurm, Martyr's Cry, which gives each victim a card per creature exiled).

---

## Decklist by type (100)

**Commander (1).** Noctis, Prince of Lucis

**Lands (33).** Cabal Coffers, Caves of Koilos, Command Tower, Drowned Catacomb, Godless Shrine, Hallowed Fountain, Isolated Chapel, Jidoor Aristocratic Capital // Overture, Mana Confluence, Path of Ancestry, Prairie Stream, Spire of Industry, Underground River, Urborg Tomb of Yawgmoth, Watery Grave, 6 Island, 4 Plains, 8 Swamp

**Creatures (28).** Baleful Strix, Butcher of Malakir, Defiling Daemogoth, Elas il-Kor Sadistic Pilgrim, Fleshbag Marauder, Gold-Forged Thopteryx, Grave Titan, Hangarback Walker, Imotekh the Stormlord, Indulging Patrician, Lotho Corrupt Shirriff, Lurrus of the Dream-Den, Marauding Blight-Priest, Marionette Apprentice, Massacre Wurm, Myr Retriever, Noxious Gearhulk, Orcish Bowmasters, Pactdoll Terror, Phyrexian Delver, Phyrexian Metamorph, Plaguecrafter, Priest of Forgotten Gods, Syr Konrad the Grim, Tergrid God of Fright // Tergrid's Lantern, Varragoth Bloodsky Sire, Vrock, Warren Soultrader

**Planeswalkers (1).** Liliana of the Veil

**Enchantments (4).** Animate Dead, Dictate of Erebos, Grave Pact, Whip of Erebos

**Artifacts (14).** Arcane Signet, Ashnod's Altar, Coalition Relic, Conjurer's Closet, Cryogen Relic, Mind Stone, Mox Tantalite, Orzhov Signet, Skullclamp, Sol Ring, Talisman of Dominance, Talisman of Progress, Thopter Foundry, Tithing Blade // Consuming Sepulcher

**Sorceries (6).** Chainer's Edict, Demonic Tutor, Innocent Blood, Martyr's Cry, Reanimate, Toxic Deluge

**Instants (13).** An Offer You Can't Refuse, Bitter Triumph, Counterspell, Diabolic Edict, Entomb, Fact or Fiction, Impulse, Infernal Grasp, Liliana's Triumph, Mana Drain, Sheoldred's Edict, Snuff Out, Stroke of Genius

## Import list (100)

```
1 An Offer You Can't Refuse
1 Animate Dead
1 Arcane Signet
1 Ashnod's Altar
1 Baleful Strix
1 Bitter Triumph
1 Butcher of Malakir
1 Cabal Coffers
1 Caves of Koilos
1 Chainer's Edict
1 Coalition Relic
1 Command Tower
1 Conjurer's Closet
1 Counterspell
1 Cryogen Relic
1 Defiling Daemogoth
1 Demonic Tutor
1 Diabolic Edict
1 Dictate of Erebos
1 Drowned Catacomb
1 Elas il-Kor, Sadistic Pilgrim
1 Entomb
1 Fact or Fiction
1 Fleshbag Marauder
1 Godless Shrine
1 Gold-Forged Thopteryx
1 Grave Pact
1 Grave Titan
1 Hallowed Fountain
1 Hangarback Walker
1 Imotekh the Stormlord
1 Impulse
1 Indulging Patrician
1 Infernal Grasp
1 Innocent Blood
1 Isolated Chapel
1 Jidoor, Aristocratic Capital // Overture
1 Liliana of the Veil
1 Liliana's Triumph
1 Lotho, Corrupt Shirriff
1 Lurrus of the Dream-Den
1 Mana Confluence
1 Mana Drain
1 Marauding Blight-Priest
1 Marionette Apprentice
1 Martyr's Cry
1 Massacre Wurm
1 Mind Stone
1 Mox Tantalite
1 Myr Retriever
1 Noctis, Prince of Lucis
1 Noxious Gearhulk
1 Orcish Bowmasters
1 Orzhov Signet
1 Pactdoll Terror
1 Path of Ancestry
1 Phyrexian Delver
1 Phyrexian Metamorph
1 Plaguecrafter
1 Prairie Stream
1 Priest of Forgotten Gods
1 Reanimate
1 Sheoldred's Edict
1 Skullclamp
1 Snuff Out
1 Sol Ring
1 Spire of Industry
1 Stroke of Genius
1 Syr Konrad, the Grim
1 Talisman of Dominance
1 Talisman of Progress
1 Tergrid, God of Fright // Tergrid's Lantern
1 Thopter Foundry
1 Tithing Blade // Consuming Sepulcher
1 Toxic Deluge
1 Underground River
1 Urborg, Tomb of Yawgmoth
1 Varragoth, Bloodsky Sire
1 Vrock
1 Warren Soultrader
1 Watery Grave
1 Whip of Erebos
6 Island
4 Plains
8 Swamp
```
