# Noctis, Prince of Lucis — Esper Artifact Recursion (Bracket 3)

An Esper (white-blue-black) artifact deck: every artifact is cast once from hand and once from the graveyard, and every artifact that enters drains the table.

---

## At a glance

> - **Commander:** Noctis, Prince of Lucis ({1}{W}{U}{B}, 4/3 lifelink)
> - **Bracket:** 3 under Wizards' 2026-12-14 Brackets update (Bracket 3 allows up to three Game Changers, none from Permanent Fast Mana, no two-card
>   combos). Three Game Changers (Bolas's Citadel, Smothering Tithe, Entomb), no combo at all.
> - **The engine:** Noctis casts artifact spells from your graveyard for 3 life on top of their cost, and the artifact enters with a
>   finality counter, so each artifact card gets one graveyard cast. The deck wants artifacts that pay off on both casts and
>   **a drain on every artifact that enters**. Noctis is in the command zone, so the bottleneck is mana and a stocked graveyard.
> - **The drain:** Pactdoll Terror (each artifact entering: 1 loss, 1 gain), Marauding Blight-Priest (each life gain: 1 loss),
>   Imotekh the Stormlord (two Necron Warriors whenever artifact cards leave your graveyard). With all three out, one graveyard cast of
>   Chromatic Star is 6 life from each opponent (estimate, not simulated), and Gandalf the White makes each artifact entering trigger Pactdoll Terror twice.
> - **Two-cast artifacts (9):** Chromatic Star, Ichor Wellspring, Cryogen Relic, Baleful Strix, Noxious Gearhulk,
>   Phyrexian Metamorph, Solemn Simulacrum, Mycosynth Golem, The Mightstone and Weakstone.
> - **Extra routes:** Emry (an artifact from the graveyard with no life cost), Yawgmoth's Will, Karn, the Great Creator (its -2 returns an exiled artifact to hand), Emet-Selch (graveyard casts cost {2} less;
>   an instant or sorcery recast whenever an opponent loses life), Snapcaster Mage, Bösium Strip.
> - **Wins:** the recast drain, stacked life gain for Blight-Priest, a Yawgmoth's Will turn, Bolas's Citadel sacrificing ten permanents, a big Exsanguinate,
>   and Sheoldred or Noctis lifelink hits feeding the life-gain drains.
> - ⚠️ **Weak to:**
>   - graveyard hate (Rest in Peace, Farewell, Bojuka Bog, Dauthi Voidwalker): it stops every recast route;
>   - artifact hate that shuts activated abilities (Null Rod, Stony Silence, Collector Ouphe): the rocks, Thopter Foundry and Skullclamp stop;
>   - a table that kills Noctis (each command-zone cast costs {2} more) or sweeps creatures while the engine pieces are out;
>   - counterspells on Noctis and the engine creatures;
>   - life-gain stoppers (Sulfuric Vortex) and decks that punish life paid: Noctis, painlands and Night's Whisper all pay.

---

## Strategy

### The commander

**Noctis, Prince of Lucis** ({1}{W}{U}{B}, 4/3, Legendary Creature, Human Noble). *Lifelink. You may cast artifact spells from your graveyard by paying 3 life in addition to paying their other costs. If you cast a spell this way, that artifact enters with a finality counter on it.*

- **Artifacts only.** Every artifact card in the graveyard: rocks, Imotekh, Bolas's Citadel, Bösium Strip, the artifact creatures. The
  spell keeps its own timing, so a creature goes at sorcery speed.
- **A finality counter exiles the permanent instead of putting it into a graveyard**, so it does not die. A graveyard cast is the last
  cast, and no "dies" or "put into a graveyard" trigger fires for it: Solemn Simulacrum draws nothing, Chromatic Star and Ichor Wellspring draw only on entering. A sacrifice as a cost still works; the card is exiled.
  - A countered graveyard cast never enters, so it gets no counter and sits in the graveyard to be cast again. The 3 life is
    paid either way.
  - Barrin returning a finality artifact creature to hand gives it a fresh cast from hand.
- **He has to be on the battlefield.** If Noctis dies or is exiled, he returns to the command zone and each later cast costs {2} more (6, then 8). Keep Barrin
  ready, and cast a sweeper only when he can survive it (Toxic Deluge for X of 2 or less leaves him, Damnation does not).
- **Lifelink is a drain trigger.** A hit gains life for Blight-Priest, and combat damage is life lost for Emet-Selch.
- **The life is a budget.** 3 per graveyard cast, plus Mana Confluence, Spire of Industry, Underground River and Talismans. Pactdoll
  Terror gives 1 back for each artifact that enters, so with Imotekh out a graveyard cast returns 3.

### Emet-Selch of the Third Seat (a creature in the 99)

**Emet-Selch of the Third Seat** ({2}{U}{B}, 3/4, Legendary Creature, Elder Wizard). *Spells you cast from your graveyard cost {2} less to cast. Whenever one or more opponents lose life, you may cast target instant or sorcery card from your graveyard. If that spell would be put into your graveyard, exile it instead. Do this only once each turn.* Everything below applies only while he is on the battlefield.

- **The {2} discount covers every graveyard route and removes generic mana only**: Noctis's artifact casts, Emry's, Yawgmoth's Will, Snapcaster
  Mage, Forbidden Alchemy's flashback and Bösium Strip's own graveyard cast.
  - From the graveyard through Noctis, plus 3 life: Pactdoll Terror {1}{B}, Imotekh {B}{B}, Noxious Gearhulk {2}{B}{B}, The Mightstone and Weakstone {3},
    Mycosynth Golem {9} before its affinity, Phyrexian Metamorph {1}{U/P}, Solemn Simulacrum {2}, Bolas's Citadel {1}{B}{B}{B}, Cryogen Relic {U}.
  - Free (plus the 3 life): Sol Ring, Arcane Signet, the Signets and Talismans, Chromatic Star, Ichor Wellspring, Skullclamp.
  - No generic mana, no discount: Baleful Strix.
  - Bösium Strip's {3} activation is an ability and is not reduced. He reduces Strip's graveyard cast and the instants and sorceries Strip casts.
- **Every point of life an opponent loses is a recast of an instant or sorcery, once each turn, on any turn.** Sources: Pactdoll Terror,
  Blight-Priest, Sheoldred (2 per card an opponent draws, so their draw step is a recast), Exsanguinate, Bolas's
  Citadel, combat damage. A sweeper recast through him goes at instant speed.
  - The target is chosen when the trigger goes on the stack, so it must already be in the graveyard. Exsanguinate can target itself.
  - Cast a spell from hand when it does its job; it waits for his trigger. Best recasts: Toxic Deluge, Damnation, Yawgmoth's Will,
    Night's Whisper, Lunar Insight, Exsanguinate.
- **He is a creature, and he is not in the command zone.** Noctis cannot recast him (he is not an artifact). Damnation and Toxic Deluge for X of 4 or more
  kill him; Rewrite Regrets (mana value 4) is the way back. Sauron's attack exiles a creature card and makes a temporary copy that is gone
  at end of turn; it does not rebuy him. Find him with Diabolic Tutor or Entomb.

### The packages

65 noncommander spells (21 creatures, 14 other artifacts, 16 instants, 11 sorceries, 1 enchantment, 2 planeswalkers) and 34 lands. Seven of the 21 creatures are artifacts, so 21 artifacts in all.

- **Drain engine (5): Pactdoll Terror, Imotekh, Marauding Blight-Priest, Sheoldred, Exsanguinate.**
  - **Pactdoll Terror** ({3}{B}, 3/4 artifact creature): whenever it or another artifact you control enters, each opponent loses 1 and you gain 1. Tokens count.
  - **Imotekh the Stormlord** ({2}{B}{B}, 3/3 legendary artifact creature): whenever one or more artifact cards leave your graveyard, two 2/2 Necron Warrior artifact
    creature tokens. A graveyard cast is one trigger, and it resolves before the spell. Emry's casts, Yawgmoth's Will, Sauron exiling an artifact creature card,
    and Unearth or Rewrite Regrets returning one trigger it too. At the start of combat another artifact creature gets +2/+2 and menace.
  - **Marauding Blight-Priest** ({2}{B}, 3/2): whenever you gain life, each opponent loses 1. Each gain is one trigger.
  - **Sheoldred, the Apocalypse** ({2}{B}{B}, 4/5 deathtouch): you gain 2 per card you draw, an opponent loses 2 per card they draw.
    Her gains are Blight-Priest triggers and her losses are Emet-Selch triggers on any turn.
  - **Exsanguinate** ({X}{B}{B}): the X finisher; its gain feeds Blight-Priest.
- **Token and sacrifice support (3): Thopter Foundry, Sai, Skullclamp.**
  - **Thopter Foundry** ({W/B}{U}; {B} pays the hybrid): {1}, sacrifice a nontoken artifact: a 1/1 flying Thopter and 1 life. With Pactdoll and Blight-Priest that is 3 life
    from each opponent for {1} and a spent artifact. A finality artifact is exiled when sacrificed, so the Foundry spends the cast it has left.
  - **Sai, Master Thopterist** ({2}{U}, 1/4): a Thopter for each artifact spell you cast, graveyard casts included; {1}{U}, sacrifice two artifacts: draw.
  - **Skullclamp** ({1}, equip {1}): a 1/1 Thopter under it dies at once and draws two. A finality creature does not die, so it draws nothing.
- **Treasure and cost reduction (2): Smothering Tithe, Geist of Saint Thalia.**
  - **Smothering Tithe** ({3}{W}, Game Changer): whenever an opponent draws a card, that player may pay {2}; if they do not, you create a Treasure. A Treasure is an artifact entering: Pactdoll Terror drains 1 for each one (a gain, so Blight-Priest drains 1 more), and the tokens are fodder for Bolas's Citadel, Barrin and Fatal Push, and any-colour mana. Imotekh and Sai do not see it (it is no card leaving the graveyard and no spell cast). It makes a Treasure each draw step per opponent that does not pay, and Sheoldred makes the draws cost them life as well. It is one of the deck's four {W} cards.
  - **Geist of Saint Thalia** ({1}{U}, 1/2 flier): noncreature spells you cast cost {1} less, so the noncreature artifacts, instants and sorceries (Noctis's graveyard casts included, on top of Emet-Selch's {2}) lose one generic mana. It does nothing for creature spells, and a 1/2 dies to anything: cast it on turn 2 and do not rely on it surviving a sweeper.
- **Flash, draw, copies and hand disruption (4): Gandalf the White, The Theorist, Clone, Kitesail Freebooter.**
  - **Gandalf the White** ({3}{W}{W}, 4/5 flash, legendary): you may cast legendary spells and artifact spells as though they had flash, so Noctis's graveyard casts, the artifact creatures and the legendary creatures (Emet-Selch, Imotekh, Sheoldred, Sai) can come at instant speed. If a legendary permanent or an artifact entering or leaving the battlefield causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time: each artifact entering triggers Pactdoll Terror twice, and an artifact's own enters or leaves trigger (Noxious Gearhulk, The Mightstone and Weakstone, Baleful Strix, Cryogen Relic, Ichor Wellspring, Solemn Simulacrum) twice. It does not double Imotekh (a card leaving the graveyard is not a permanent leaving the battlefield). It needs {W}{W}.
  - **The Theorist, Jace Beleren** ({2}{U}{U}, loyalty 3, legendary): you draw a card at the beginning of each opponent's draw step; +1 makes a 1/1 Illusion (a permanent for Bolas's Citadel and for Barrin); -2 returns up to one artifact or creature of each opponent to its owner's hand; -6 draws three and puts counters on your creatures. It is a draw engine that costs no cards and stacks with Smothering Tithe and Sheoldred's draw triggers.
  - **Clone** ({3}{U}): enters as a copy of any creature on the battlefield. Copies a drain piece (a second Pactdoll Terror or Marauding Blight-Priest; a copy of an artifact creature is an artifact, so it is an artifact entering), a removal enters effect (Noxious Gearhulk) or the best creature at the table. It is a creature card and not an artifact card, so Noctis cannot cast it from the graveyard: it is a hand cast only. A copy of a legendary creature you control (Imotekh, Emet-Selch, Sheoldred) dies to the legend rule.
  - **Kitesail Freebooter** ({1}{B}, 1/2 flier): when it enters, look at an opponent's hand and exile a noncreature, nonland card from it until the Freebooter leaves the battlefield: the counterspell or sweeper you would play around. It is a creature and not an artifact, so one cast; if it dies the card returns.
- **Artifact shutdown and wish (1): Karn, the Great Creator** ({4}, loyalty 5; since 2026-12-20).
  - **Static:** activated abilities of artifacts our opponents control can't be activated (their rocks, equipment and artifact engines; it does not stop an artifact's triggered or static abilities, and it does not touch ours).
  - **+1:** until our next turn, up to one target noncreature artifact becomes an artifact creature with power and toughness equal to its mana value (Bolas's Citadel is 6/6, Sol Ring 1/1). While it is a creature it dies to Damnation and Toxic Deluge, so do not animate before a sweeper.
  - **-2:** choose a face-up artifact card we own in exile and put it into our hand (a Commander game has no sideboard, so exile is the only source): a finality artifact exiled after its graveyard cast comes back for a third cast from hand, and so do cards exiled by Yawgmoth's Will. It is a loyalty ability: once a turn, sorcery speed, and two of its five loyalty.
  - **What it replaced:** Gold-Forged Thopteryx ({W}{U}, 1/3 flying lifelink artifact creature with ward {2} on every legendary permanent we control). The deck lost an evasive two-cast artifact body, a life gain for Blight-Priest and the ward on Noctis, Emet-Selch, Imotekh and the other legendary pieces; it gained the shutdown static and the wish.
- **Recast routes and returns (8): Emry, Emet-Selch, Bösium Strip, Yawgmoth's Will, Snapcaster Mage, Sauron, Unearth, Rewrite Regrets.** See "The recast routes".
- **Two-cast artifacts (9).** What the second cast does:
  - **Cryogen Relic** ({1}{U}): draws on entering and on leaving, and a finality exile still leaves the battlefield: both casts draw twice.
    {1}{U}, sacrifice it (the stun target is optional) to cash in.
  - **Chromatic Star** ({1}) and **Ichor Wellspring** ({2}): the first cast draws (Star when sacrificed, Wellspring on entering and when put into a graveyard); the second only
    makes an artifact enter (Wellspring still draws on entering). They need an outlet: Foundry, Sai, Deadly Dispute, Barrin.
  - **Baleful Strix** ({U}{B}, 1/1 flying deathtouch): draws on entering, so both casts draw and block.
  - **Noxious Gearhulk** ({4}{B}{B}, 5/4 menace): destroys another creature and gains life equal to its toughness, twice. The gain is a Blight-Priest trigger.
  - **The Mightstone and Weakstone** ({5}, legendary artifact; since 2026-12-20): when it enters, draw two cards or give target creature -5/-5 until end of turn, once from hand and once from the graveyard. {T}: {C}{C} that can't be spent on nonartifact spells, so it pays for every artifact we cast (Noctis's graveyard casts included, but not their 3 life) and for artifact abilities. It replaced Meteor Golem ({7}, a 3/3 artifact creature that destroyed any nonland permanent an opponent controls, twice): the deck lost its answer to a Rest in Peace, a Null Rod, a Stony Silence or a planeswalker (the -5/-5 reaches creatures only) and a creature body, and gained a cheaper removal or two cards, and artifact mana.
  - **Phyrexian Metamorph** ({3}{U/P}, pay {U} or 2 life): a copy of any artifact or creature, and it is an artifact. A copy of Pactdoll Terror or Blight-Priest doubles the drain; a copy of Gearhulk is
    removal. A legendary copy loses to the legend rule.
  - **Solemn Simulacrum** ({4}): a basic land on entering, twice; it draws only when it dies after a hand cast.
  - **Mycosynth Golem** ({11}, 4/5 artifact creature, affinity for artifacts): costs {1} less for each artifact we control, and every artifact creature spell we cast has affinity for artifacts too, graveyard casts included: Pactdoll Terror, Imotekh, Noxious Gearhulk, Phyrexian Metamorph and Solemn Simulacrum get cheaper (Baleful Strix has no generic mana to save). With six artifacts out it costs {5} and Noxious Gearhulk {B}{B}; Necron Warriors, Thopters and Treasures all count (arithmetic from the Oracle text, not simulated). It replaced Mishra's Bauble on 2026-12-20: the deck lost its cheapest two-cast artifact (the {0} drain trigger; Sol Ring and Chromatic Star at {1}, or {0} with Emet-Selch, stand in for it) and gained a discount for its artifact creatures.
- **Mana artifacts (6): Sol Ring, Arcane Signet, Dimir Signet, Talisman of Dominance, Talisman of Progress, Coalition Relic.** Each is an artifact entering
  for Pactdoll and Sai. A second cast is worth its 3 life once an engine piece is out, and with Emet-Selch most of them cost {0}; Sol Ring and Coalition Relic are the best.
- **Graveyard fill, flow and tutors (11): Entomb, Unmarked Grave, Forbidden Alchemy, Alpharael, Kitsa, Diabolic Tutor, Brainstorm, Impulse, Fact or Fiction, Night's Whisper, Lunar Insight.**
  - **Entomb** ({B} instant) and **Unmarked Grave** ({1}{B}, nonlegendary only) put an artifact in the graveyard for Noctis; Entomb alone reaches Imotekh and Bolas's Citadel.
  - **Forbidden Alchemy**: one to hand, three binned; flashback {6}{B}.
    **Fact or Fiction**: the pile you do not take is ammunition.
  - **Alpharael** ({1}{U}{B}, 2/3): draw two, then discard two unless you discard an artifact (22 in the deck). **Kitsa, Otterball Elite** ({1}{U}, 1/3 vigilance, prowess, legendary): {T}: draw then discard, which bins an artifact for Noctis; {2}, {T}: copy target instant or sorcery spell you control, only if her power is 3 or greater (she is 1/3 and prowess adds +1/+1 for each noncreature spell cast, so two noncreature spells in a turn, artifacts included, turn it on). A copied Exsanguinate, Toxic Deluge or draw spell is the use.
  - **Brainstorm**, **Impulse**, **Night's Whisper** ({1}{B}: draw two, lose 2) and **Diabolic Tutor** ({2}{B}{B}) find the pieces.
  - **Lunar Insight** ({2}{U}, sorcery): draw a card for each different mana value among your nonland permanents; a board of tokens, Signets, Sol Ring, Strix and the engine creatures spans many values (Treasure and Thopter tokens 0, Sol Ring 1, Signet 2, Sai 3, Pactdoll 4). It is a sorcery, so Emet-Selch can recast it.
- **Counters (4): Counterspell, Arcane Denial, An Offer You Can't Refuse, Mindbreak Trap.**
  Offer counters a noncreature spell and gives its controller two Treasures. Mindbreak Trap is free if an opponent cast three or more spells this turn. Snapcaster Mage rebuys one.
- **Removal and sweepers (9): Swords to Plowshares, Cut Down, Fatal Push, Bitter Triumph, Feed the Swarm, Extinguish the Light, Dismember, Damnation, Toxic Deluge.**
  - **Fatal Push** reaches mana value 4 once a permanent left under your control this turn: a sacrificed Star or Treasure turns it on.
    **Feed the Swarm** takes a creature or enchantment (Rest in Peace, Sulfuric Vortex, Rhystic Study) for life equal to its mana value. **Swords to Plowshares** is the white card.
  - **Damnation** kills every creature, yours too. **Toxic Deluge** is -X/-X: X of 2 spares Noctis, Imotekh, Pactdoll Terror, Emet-Selch, Sai, Sheoldred, Gearhulk and Mycosynth
    Golem, and kills Blight-Priest and the Necron Warriors; X of 3 kills Noctis and Imotekh but leaves Sheoldred, Pactdoll, Emet-Selch, Sai, Gearhulk and Mycosynth Golem.
  - Gearhulk's destroy and The Mightstone and Weakstone's -5/-5 are removal that comes back.
- **Protection (2): Barrin, Master Wizard and Deadly Dispute.** **Barrin** ({1}{U}{U}, {2}, sacrifice a permanent: return target creature to hand) answers exile, a tuck or a steal on Noctis
  or an engine creature; sacrifice a spent artifact or a token. **Deadly Dispute** ({1}{B}): sacrifice an artifact or creature, draw two, and a Treasure (an artifact entering) at instant speed.
- **Bolas's Citadel (1)** ({3}{B}{B}{B}, Game Changer): play from the top of the library by paying life equal to mana value; {T}, sacrifice ten nonland permanents: each opponent loses 10. Tokens
  from Imotekh, Sai and the Foundry are the fodder.
- **Plus 34 lands** (see "Mana").

### The drain, worked through

The estimate below is paper, not simulated. Noctis, Pactdoll Terror, Imotekh and Blight-Priest are out, and Chromatic Star is in the graveyard.

- Noctis casts Chromatic Star for {1} and 3 life ({0} with Emet-Selch out). The card leaves the graveyard, Imotekh triggers, and two Necron Warriors enter before the Star resolves.
- Three artifacts enter, so Pactdoll triggers three times: each opponent loses 3, you gain 3. Each gain triggers Blight-Priest: each opponent loses 3 more.
- **6 from each opponent for {1} and 3 life, and the 3 life comes back.** Emet-Selch recasts an instant or sorcery, and with Gandalf the White out each Pactdoll trigger happens twice (estimate: 12 from each opponent).
- Without Imotekh the same cast is 2 from each opponent. Each Foundry activation is 3.
- A table of three opponents takes it three times over, and every cast with Sai out also makes a Thopter, another artifact entering.

### The recast routes

- **Noctis:** artifacts, 3 life, finality, any turn the spell could be cast. No limit per turn beyond mana and life.
- **Emry, Lurker of the Loch** ({2}{U}, affinity for artifacts, 1/2): mills four when it enters (artifacts for Noctis, instants and sorceries for Emet-Selch). {T}: choose an artifact card in the graveyard;
  you may cast it this turn. No life cost, no finality counter, so that cast can be rebought later. Once each turn, and it needs to untap, so it
  is a second route, not a loop.
- **Yawgmoth's Will** ({2}{B}): lands and spells from the graveyard this turn, any type; cards going to the graveyard are exiled. Artifacts cast this way cost no life and get no
  finality counter, and with Imotekh each is three artifacts entering. Nonartifact creatures too: Emet-Selch, Sheoldred, Blight-Priest. Cast it on your own turn so the sorceries can go.
- **Emet-Selch's trigger:** once each turn, instants and sorceries, any turn.
- **Karn, the Great Creator's -2:** a face-up artifact card in exile (a finality artifact after its graveyard cast, or a card the Will exiled) goes back to hand for another hand cast; once a turn at sorcery speed, and two of Karn's five loyalty.
- **Snapcaster Mage** ({1}{U}, flash): once, when it enters. Keep it for Counterspell, Swords to Plowshares or Fatal Push at instant speed, or Toxic Deluge in main phase.
- **Bösium Strip** ({3} artifact; {3}, {T}: until end of turn cast instants and sorceries from the top of your graveyard; a spell cast this way is exiled instead of going to the graveyard).
  - A backup route when Noctis is gone or no opponent lost life. Noctis can cast Strip from the graveyard once.
  - Only the top card counts. A sacrificed artifact and milled or discarded cards land on top and can block it; Emry's mill puts four cards above it.
  - It costs {3} to cast and {3} a turn to use, which competes with Exsanguinate's X. Graveyard hate turns it off, and Null Rod or Stony Silence stops the activation.
- **Forbidden Alchemy's** own flashback ({6}{B}, {4}{B} with Emet-Selch).
- **Sauron, the Necromancer** ({3}{B}{B}, 4/4 menace): on attack, exile a creature card from your graveyard and make a tapped attacking 3/3 copy, exiled at the next end step. Exiling an artifact
  creature card triggers Imotekh. A copy of Pactdoll Terror or Gearhulk enters: three artifacts entering with Imotekh out, and the enter trigger fires.
- **Unearth** ({B}, cycling {2}): a creature of mana value 3 or less (Blight-Priest, Strix, Sai, Emry, Kitsa, Kitesail Freebooter, Alpharael, Snapcaster Mage, Barrin). **Rewrite Regrets** ({3}{B}):
  a creature with mana value 6 or less to the battlefield, and Jace loyalty: Emet-Selch, Sheoldred, Pactdoll Terror, Imotekh, Gearhulk. Each artifact card leaving the graveyard triggers Imotekh.

### How the deck wins

- **Line 1, the recast drain.** Noctis plus Pactdoll Terror, Imotekh and Blight-Priest: every graveyard cast is 6 from each opponent (estimate), and Emet-Selch adds a recast on top.
  Cast each artifact from hand when it does its job there, so it is ready for Noctis.
- **Line 2, stacked life gain.** Stack the gains in one turn: Pactdoll triggers, Noctis lifelink, Sheoldred's draws, the Foundry, Gearhulk's toughness, Exsanguinate. Each gain is a Blight-Priest trigger (1 from each opponent); with Gandalf the White out the Pactdoll gains double.
- **Line 3, the Yawgmoth's Will turn.** Artifacts in the graveyard, Imotekh and Emet-Selch out: every artifact cast is three entering and costs {2} less and no life. Cheap artifacts first
  (Chromatic Star, Sol Ring), then Gearhulk or The Mightstone and Weakstone to clear the way. Hold a counter if the table has open blue mana.
- **Line 4, Bolas's Citadel.** Ten nonland permanents (Necron Warriors, Thopters, Treasures, rocks), tap and sacrifice: 10 from each opponent. Pactdoll sees each token enter.
- **Line 5, a big Exsanguinate.** Dark mana from rocks and Sol Ring; Emet-Selch recasts it for X minus 2 plus {B}{B} (the loss triggers him, and it can target itself).
- **The board closes the game:** Noctis, Sheoldred and Gearhulk hit while the sweepers stay in hand. Combat damage is life lost, so every unblocked swing is a recast.

### Game plan

- **Turns 1-3:** a cheap artifact (Sol Ring, Chromatic Star, Strix, a Signet), Geist of Saint Thalia, Kitsa, Kitesail Freebooter, Emry for little with affinity, Thopter Foundry or Sai. Count the {W} source: Noctis needs
  all three colours.
- **Turns 4-6:** Noctis once the mana allows, or Pactdoll Terror and Blight-Priest first when the table is passive. Then Imotekh, Emet-Selch, Sheoldred. Hold {U}{U} for a counter
  on the turn that matters.
- **Turn 7 and later:** graveyard casts drive the turns. Gearhulk and The Mightstone and Weakstone for removal, Gandalf the White to double the artifact triggers, Yawgmoth's Will for the big turn, Citadel or Exsanguinate for the kill.
- **Hold up or go.** Go when the table is tapped low or someone else is about to win. Hold Noctis or the Will turn into open counters you cannot match.

> **Sequencing rules**
>
> - Engine pieces (Pactdoll, Blight-Priest) before the graveyard casts; Imotekh before the cheap casts.
> - Cast an artifact from hand first if it does its job there: both casts are worth having.
> - Check the life total before a chain: each graveyard cast pays 3, on top of the painlands and Talismans.
> - Sweepers last: Damnation also kills Noctis and every creature engine piece; Toxic Deluge for X of 2 or less spares most of them.

### Mulligans

The first mulligan is free, then London. A hand does not need Noctis: four mana with {W}, {U} and {B} casts him.

- **7 cards:** 2-5 lands (a rock counts half) with a {B} source and {U} in reach by turn 4, a play on turns 1-3, and a reason to go (a cheap artifact, a drain piece, a draw spell).
  0-1 or 6+ lands go back.
- **6 or 5 cards:** 2-4 lands with a {B} source, and two plays that cost 3 or less. **4 cards:** keep.
- ❌ **Ship:** no {B} source; only five- and six-drops; a hand of counters with no plays.
- **Bottom first:** Mycosynth Golem, Bolas's Citadel, Noxious Gearhulk, Damnation, Diabolic Tutor, and the reactive blue cards when the hand has no engine.
- **Early plays that start the graveyard:** Chromatic Star, Emry, Brainstorm, Alpharael, Kitsa, Entomb.

Sample hands:

- ✅ **Keep:** Arcane Sanctum, Swamp, Island, Sol Ring, Chromatic Star, Baleful Strix, Pactdoll Terror. Sanctum turn 1, Sol Ring and Star turn 2, Pactdoll turn 3, Strix turn 4.
- ✅ **Keep:** Port Town, Swamp, Plains, Dimir Signet, Sai, Thopter Foundry, Chromatic Star. Signet turn 2, Sai and Star turn 3 for a Thopter.
- ✅ **Keep:** Command Tower, Swamp, Island, Emry, Cryogen Relic, Brainstorm, Entomb. Relic, then Emry with affinity.
- ❌ **Ship:** Island, Island, Plains, Bolas's Citadel, Mycosynth Golem, Noxious Gearhulk, Damnation. Nothing before turn 4.
- ❌ **Ship:** Plains, Island, Arcane Denial, Counterspell, Fact or Fiction, Snapcaster Mage, Mindbreak Trap. No {B} source and no plays.

### What to tutor for

- **Noctis out, no artifact in the graveyard:** Entomb ({B}, instant) for Noxious Gearhulk or Pactdoll Terror, then cast it for 3 life; or Unmarked Grave (nonlegendary).
- **No drain piece:** Pactdoll Terror or Marauding Blight-Priest. **Pactdoll and Blight-Priest but no Imotekh:** Entomb (legendary), or Diabolic Tutor.
- **Emet-Selch dead or missing:** Diabolic Tutor, or Rewrite Regrets from the graveyard.
- **A big X or a big turn:** Exsanguinate, Bolas's Citadel with ten permanents, Yawgmoth's Will with artifacts in the graveyard.
- **A wipe is the plan:** Toxic Deluge (X of 2 spares Noctis) before Damnation.
- **The table has counters or wipes:** Mindbreak Trap, Counterspell, Arcane Denial; Kitesail Freebooter to take the counter or the wipe from a hand.
- **A threat on their side:** Swords to Plowshares, Cut Down, Extinguish the Light; Gearhulk or The Mightstone and Weakstone for a creature.
- **Graveyard hate or artifact hate out:** Feed the Swarm for Rest in Peace or Stony Silence; Null Rod has no answer in the list (Meteor Golem left on 2026-12-20).
- **Opposition Agent out:** no search at all (Entomb, Unmarked Grave, Diabolic Tutor, Solemn); kill the Agent first.

### Protecting the engine

- **Noctis dies, is exiled or is stolen:** recast him from the command zone ({2} more each time), or return him to hand with Barrin in response. Without him the artifacts are cast from hand once.
- **A creature sweeper:** the artifact creature engine dies (Pactdoll, Imotekh, Blight-Priest), but the cards sit in the graveyard for Noctis, who has to survive: recast him first. Keep
  Bolas's Citadel, Thopter Foundry, the Strip and the rocks out of its way (they are not creatures). Finality artifacts are exiled and do not come back.
- **Graveyard hate** (Rest in Peace, Farewell, Bojuka Bog, Dauthi Voidwalker): it stops Noctis, Emry, the Will, Strip and Emet-Selch.
  - Counter it (Arcane Denial, Mindbreak Trap), or answer it (Feed the Swarm, Swords for a creature).
  - Under Dauthi Voidwalker our dying cards are exiled with void counters for its controller: keep the sacrifices to tokens.
  - In response to a graveyard exile, make an opponent lose life (a Pactdoll or Blight-Priest trigger, an instant-speed drain) so Emet-Selch recasts the best instant or sorcery first.
- **Artifact hate** (Null Rod, Stony Silence, Collector Ouphe): the rocks, Foundry, Skullclamp, Strip and Chromatic Star stop. Pactdoll, Imotekh and the creatures still work. Collector Ouphe is a creature (Swords, Cut Down, Gearhulk, the Mightstone's -5/-5); Stony Silence falls to Feed the Swarm; Null Rod has no answer in the list. Karn, the Great Creator shuts off opponents' artifact activations but does not answer a Null Rod, which stops ours.
- **Counters:** cast Noctis and the engine creatures with a counter's mana up; Snapcaster Mage rebuys one, and Arcane Denial protects Yawgmoth's Will.
- **Tergrid** (a God whose controller takes any permanent card you sacrifice or discard): discard instants and sorceries, never an artifact to Alpharael or Kitsa; sacrifice tokens
  or finality artifacts (exiled, so nothing to take).
- **Life-gain stoppers:** Sulfuric Vortex stops the gain, so Blight-Priest goes quiet while Pactdoll still drains. Feed the Swarm answers it.

### Interaction on opponents' turns

- **Counters:** Counterspell, Arcane Denial, An Offer You Can't Refuse, Mindbreak Trap.
- **Instant removal:** Swords to Plowshares, Cut Down, Fatal Push, Bitter Triumph, Extinguish the Light, Dismember.
- **Deadly Dispute** in response to removal or an edict. **Barrin** in response to exile, a tuck or a steal.
- **Snapcaster Mage** in response or at an end step, flashing back a counter or removal spell. **Emet-Selch's trigger** on an opponent's draw step with Sheoldred out.
- **Card flow at their end step:** Forbidden Alchemy, Brainstorm, Impulse, Fact or Fiction, Entomb.

### Common mistakes

1. Casting Noctis or a key engine creature into open counters.
2. Paying 3 life with no drain behind it: a graveyard cast with nothing out is a body and 3 life lost.
3. Expecting a third cast: a finality artifact is exiled, and Barrin, a counter or Karn, the Great Creator's -2 (once a turn, from its five loyalty) is the only way to cast it again.
4. Counting a draw or Thopter from a finality cast: Solemn, Chromatic Star and Skullclamp's draw all need the card to die or go to the graveyard.
5. Casting Damnation, or Toxic Deluge for X of 3 or more, with Noctis out and no way back.
6. Spending Emet-Selch's one trigger a turn on a small spell when something better is in the graveyard; a second life-loss event in the turn adds nothing.
7. Using Bösium Strip's {3} expecting Emet-Selch to cut it (it does not), or expecting Strip to cast artifacts (it casts instants and sorceries).
8. Letting life run down: Noctis, Mana Confluence, Spire, painlands, Talismans, Night's Whisper, Toxic Deluge's X, Dismember and each Bolas's Citadel cast all pay.
9. Binning with Unmarked Grave and expecting a legendary card (Imotekh, Citadel): Entomb.
10. Tutoring (Entomb and Unmarked Grave included) while an opponent controls Opposition Agent.
11. Discarding an artifact to Alpharael or Kitsa under Tergrid.
12. Casting Phyrexian Metamorph as a copy of a legendary permanent you already control.

---

## Mana

34 lands: Arcane Sanctum, Choked Estuary, Command Tower, Drowned Catacomb, Fetid Pools, Glacial Fortress, Jidoor Aristocratic Capital // Overture,
Mana Confluence, Mystic Sanctuary, Path of Ancestry, Port Town, Prairie Stream, Spire of Industry, Sunken Hollow, Treno Dark City, Underground River, 3 Island, 8 Swamp, 7 Plains.
On 2026-12-21 the fetchlands, shocklands, Morphic Pool and Raffine's Tower (all proxies) gave way to basics and budget duals: Polluted Delta => Swamp, Scalding Tarn => Plains,
Hallowed Fountain => Adarkar Wastes, Watery Grave => Choked Estuary, Morphic Pool => Fetid Pools, Raffine's Tower => Arcane Sanctum; then Adarkar Wastes => Port Town (JD's own copy).

- **Sources:** {W} 14, {U} 18, {B} 18; Spire of Industry adds any colour once you control an artifact (15, 19, 19).
  Rocks: Arcane Signet and Coalition Relic make any of the three, Dimir Signet {U}{B} for {1}, Talisman of Dominance {U} or {B}, Talisman of Progress {W} or {U}, Sol Ring {C}{C};
  Chromatic Star is one mana of any colour; Deadly Dispute and Treasures make any.
- **Black is heaviest.** Bolas's Citadel ({3}{B}{B}{B}) is the hardest cost; Imotekh, Sheoldred, Noxious Gearhulk, Sauron, Damnation, Extinguish the Light,
  Diabolic Tutor and Exsanguinate need {B}{B}.
- **Blue next.** Counterspell, Mindbreak Trap, The Theorist and Barrin need {U}{U}; Emet-Selch, Sai, Emry, Kitsa, Clone, Alpharael, Strix, Snapcaster Mage, Geist of Saint Thalia, Lunar Insight and the card-flow spells one {U}.
- **White is four cards:** Noctis, Swords to Plowshares, Smothering Tithe and Gandalf the White, who needs {W}{W} (Thopter Foundry's {W/B} takes {B}). Count the {W} source before you plan Noctis: Port Town, Prairie Stream,
  Glacial Fortress, Arcane Sanctum, Command Tower, Path of Ancestry, Mana Confluence, the seven Plains, Arcane Signet, Coalition Relic, Talisman of Progress.
- **Painland:** Underground River ({U} or {B}) taps for {C} free, or a colour for 1 damage.
- **Port Town:** enters untapped if you reveal a Plains or Island card from your hand (the 7 Plains, 3 Island, Prairie Stream or Mystic Sanctuary).
- **Choked Estuary:** enters untapped if you reveal an Island or Swamp card from your hand (the 3 Island, 8 Swamp, Sunken Hollow, Fetid Pools or Mystic Sanctuary).
- **Mystic Sanctuary:** enters tapped unless you control three other Islands; entering untapped, it may put an instant or sorcery from the graveyard on top of the library (a spell to
  recast or to draw). Five other cards are Islands (the 3 basics, Prairie Stream, Sunken Hollow, Fetid Pools), so hold it
  until three are out when the return matters.
- **Jidoor, Aristocratic Capital // Overture:** a land that enters tapped for {U}. Late in a game, Overture ({4}{U}{U} sorcery) makes an opponent mill half their library, and the land can still be played from exile.
- **Spire of Industry:** {C}, or any colour for 1 life with an artifact in play. Mana Confluence: any colour for 1 life.
- **Lands that enter tapped:** Jidoor, Treno, Path of Ancestry, Arcane Sanctum and Fetid Pools (cycling {2}) always. Choked Estuary unless you reveal an Island or Swamp; Port Town unless you reveal a Plains or Island. Mystic Sanctuary unless three other Islands. Drowned Catacomb unless an Island or Swamp.
  Glacial Fortress unless a Plains or Island. Prairie Stream and Sunken Hollow unless two basic lands.
  Plan the turn-4 Noctis around them.
- **Underground River, Talisman of Dominance and Talisman of Progress** ping you for coloured mana.

---

## Bracket and Rule 0

Bracket 3 under Wizards' 2026-12-14 Brackets update (Bracket 3 allows up to three Game Changers, none from Permanent Fast Mana, no two-card combos), with a Rule 0 note. Three Game Changers: Bolas's Citadel, Smothering Tithe and Entomb (Entomb became one on 2026-12-14; Mana Drain also did, and left the list in this change; the repo's card data still flags only Citadel and Tithe until its Game Changer refresh). There is no combo: Commander Spellbook, refetched for this list (the file `code/data/spellbook/noctis.json` is stamped 2026-12-20, UTC), found 0 included combos and 40 near-misses, each needing one card the deck does not play. None names Gandalf the White, The Theorist or Kitesail Freebooter. Kitsa appears in eight near-misses (with Dramatic Reversal, To Arms!, Rustler Rampage, Energy Arc, Rally of Wings, Roar of the Kha, Thoughtweft Gambit or Call to Glory) and Clone in four (with Felidar Guardian, Sharuum the Hegemon, Wispweaver Angel or Mirror-Mad Phantasm); never add those. The other near-misses stand: never add Exquisite Blood or Bloodthirsty Conqueror, which loop Marauding Blight-Priest into infinite drain, Hullbreaker Horror or Tidespout Tyrant, which loop Sol Ring, or Sensei's Divining Top, which loops with Sheoldred and Bolas's Citadel. Noctis's casts exile on the second use and pay 3 life, Emry casts one artifact a turn, Emet-Selch's recast is once each turn, and every chain is finite. The deck wins by drain and by board. Say before the game that it is an artifact deck that casts every artifact twice and
drains on each one.

Engines to name at Rule 0:

- **Noctis's graveyard casts:** each artifact twice, with Imotekh making two tokens every time an artifact card leaves the graveyard. A grinding drain engine, not a loop; graveyard hate stops it.
- **Life-gain drain:** Pactdoll Terror and Blight-Priest turn every artifact entering and every life gain into life loss for each opponent. At a four-player table it is three players losing life together.
- **Yawgmoth's Will turn:** one explosive, finite turn that needs a stocked graveyard.
- **Repeated removal:** Noxious Gearhulk destroys a creature twice and The Mightstone and Weakstone gives a creature -5/-5 twice; Toxic Deluge and Damnation are sweepers cast from hand and again through Emet-Selch. For a table that
  wants no repeated sweepers, take out Damnation.
- **Counters:** four, with An Offer You Can't Refuse; the deck can protect the turn that matters.

> **Check before adding a card.** A card that returns an artifact to hand, untaps Emry, or lets an artifact skip the finality counter can open a loop with Pactdoll Terror, Imotekh and Blight-Priest.
> Test it against all three first.
>
> **Karn, the Great Creator's -2 (checked on paper, not simulated):** it returns an exiled artifact to hand, but it is a loyalty ability: once a turn, two of five loyalty, sorcery speed, so a chain with Pactdoll Terror, Imotekh and Blight-Priest stays finite. Commander Spellbook's file for this deck (`code/data/spellbook/noctis.json`, fetched 2026-12-20 before Mycosynth Golem, Karn and The Mightstone and Weakstone joined) lists none of the three in its near-misses and was not refetched.

---

## Decklist by type (100)
**Commander (1).** Noctis Prince of Lucis

**Lands (34).** Arcane Sanctum, Choked Estuary, Command Tower, Drowned Catacomb, Fetid Pools, Glacial Fortress, Jidoor Aristocratic Capital // Overture, Mana Confluence, Mystic Sanctuary, Path of Ancestry, Port Town, Prairie Stream, Spire of Industry, Sunken Hollow, Treno Dark City, Underground River, 3 Island, 8 Swamp, 7 Plains

**Creatures (21).** Alpharael Dreaming Acolyte, Baleful Strix, Barrin Master Wizard, Clone, Emet-Selch of the Third Seat, Emry Lurker of the Loch, Gandalf the White, Geist of Saint Thalia, Imotekh the Stormlord, Kitesail Freebooter, Kitsa Otterball Elite, Marauding Blight-Priest, Mycosynth Golem, Noxious Gearhulk, Pactdoll Terror, Phyrexian Metamorph, Sai Master Thopterist, Sauron the Necromancer, Sheoldred the Apocalypse, Snapcaster Mage, Solemn Simulacrum

**Artifacts (14).** Arcane Signet, Bolas's Citadel, Bösium Strip, Chromatic Star, Coalition Relic, Cryogen Relic, Dimir Signet, Ichor Wellspring, Skullclamp, Sol Ring, Talisman of Dominance, Talisman of Progress, The Mightstone and Weakstone, Thopter Foundry

**Sorceries (11).** Damnation, Diabolic Tutor, Exsanguinate, Feed the Swarm, Lunar Insight, Night's Whisper, Rewrite Regrets, Toxic Deluge, Unearth, Unmarked Grave, Yawgmoth's Will

**Enchantments (1).** Smothering Tithe

**Instants (16).** An Offer You Can't Refuse, Arcane Denial, Bitter Triumph, Brainstorm, Counterspell, Cut Down, Deadly Dispute, Dismember, Entomb, Extinguish the Light, Fact or Fiction, Fatal Push, Forbidden Alchemy, Impulse, Mindbreak Trap, Swords to Plowshares

**Planeswalkers (2).** Karn the Great Creator, The Theorist Jace Beleren

## Import list (100)

```
1 Alpharael, Dreaming Acolyte
1 An Offer You Can't Refuse
1 Arcane Denial
1 Arcane Sanctum
1 Arcane Signet
1 Baleful Strix
1 Barrin, Master Wizard
1 Bitter Triumph
1 Bolas's Citadel
1 Brainstorm
1 Bösium Strip
1 Choked Estuary
1 Chromatic Star
1 Clone
1 Coalition Relic
1 Command Tower
1 Counterspell
1 Cryogen Relic
1 Cut Down
1 Damnation
1 Deadly Dispute
1 Diabolic Tutor
1 Dimir Signet
1 Dismember
1 Drowned Catacomb
1 Emet-Selch of the Third Seat
1 Emry, Lurker of the Loch
1 Entomb
1 Exsanguinate
1 Extinguish the Light
1 Fact or Fiction
1 Fatal Push
1 Feed the Swarm
1 Fetid Pools
1 Forbidden Alchemy
1 Gandalf the White
1 Geist of Saint Thalia
1 Glacial Fortress
1 Ichor Wellspring
1 Imotekh the Stormlord
1 Impulse
1 Jidoor, Aristocratic Capital // Overture
1 Karn, the Great Creator
1 Kitesail Freebooter
1 Kitsa, Otterball Elite
1 Lunar Insight
1 Mana Confluence
1 Marauding Blight-Priest
1 Mindbreak Trap
1 Mycosynth Golem
1 Mystic Sanctuary
1 Night's Whisper
1 Noctis, Prince of Lucis
1 Noxious Gearhulk
1 Pactdoll Terror
1 Path of Ancestry
1 Phyrexian Metamorph
1 Port Town
1 Prairie Stream
1 Rewrite Regrets
1 Sai, Master Thopterist
1 Sauron, the Necromancer
1 Sheoldred, the Apocalypse
1 Skullclamp
1 Smothering Tithe
1 Snapcaster Mage
1 Sol Ring
1 Solemn Simulacrum
1 Spire of Industry
1 Sunken Hollow
1 Swords to Plowshares
1 Talisman of Dominance
1 Talisman of Progress
1 The Mightstone and Weakstone
1 The Theorist, Jace Beleren
1 Thopter Foundry
1 Toxic Deluge
1 Treno, Dark City
1 Underground River
1 Unearth
1 Unmarked Grave
1 Yawgmoth's Will
3 Island
7 Plains
8 Swamp
```
