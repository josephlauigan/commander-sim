> **Retired 2026-12-30:** the deck is broken up; its real cards went to the Korvold and Vren decks (`decklists/CHANGELOG.md`). This list is kept as the test seat `arzakon_retired`; it is not simulated.

# Arzakon — Doomsday piles (five colours, Bracket 5)

A five-colour Bracket 5 deck that tutors for Doomsday and builds the five-card pile that suits the board: Near-Death Experience at its own upkeep, Zirda with Basalt Monolith and Walking Ballista, Sneak Attack with Kiki-Jiki and Zealous Conscripts, or Aggravated Assault with Sword of Feast and Famine. Tinker into Blightsteel Colossus and Basalt Monolith with Rings of Brighthearth are routes that need no pile. Arzakon is the commander: his −3 makes a Black Lotus token the turn he lands.

---

## At a glance

> - **Commander:** Arzakon ({W}{U}{B}{R}{G}, planeswalker, loyalty 4). *+2: Arzakon deals 3 damage to any other target. −3: Create a Black Lotus token. −7: Each player shuffles their hand and graveyard into their library, then draws seven.* Arzakon can be your commander.
> - **Bracket:** 5 (Unlimited) under Wizards' 2026-12-14 Brackets update: Bracket 4 stops at six Game Changers and this deck has twelve. It also plays four Commander-banned cards allowed by JD's house rule (Dockside Extortionist, Mana Crypt, Tinker, Yawgmoth's Bargain). Many tutors, no extra turns, no mass land destruction.
> - **The engine:** Doomsday (five chosen cards become the library, half your life lost), plus Necropotence (pays life for cards and sets life to exactly 1 at instant speed) or Brainstorm to draw them. Yawgmoth's Bargain and Necrodominance are the other life-for-cards engines.
> - **Four piles:** (1) Near-Death Experience: *At the beginning of your upkeep, if you have exactly 1 life, you win the game.* (2) Zirda, Basalt Monolith, Walking Ballista. (3) Sneak Attack, Kiki-Jiki, Zealous Conscripts. (4) Aggravated Assault and Sword of Feast and Famine. See "Which pile when".
> - **The lock:** Silence, Grand Abolisher and Teferi, Time Raveler stop opponents' responses; **Conqueror's Flail** on a creature is a lock piece that is not a creature. Teferi's Protection holds your life total for pile 1.
> - **Without Doomsday:** the piles' pieces can simply be tutored. Tinker or Sneak Attack puts Blightsteel Colossus into play; Rings of Brighthearth or Zirda makes Basalt Monolith infinite.
> - ⚠️ **Weak to:**
>   - removal on Necropotence: pile 1 then needs Yawgmoth's Bargain, Necrodominance or a draw spell (piles 2 to 4 never needed it);
>   - a counterspell on Doomsday, or on Teferi's Protection once you are at 1 life (pay down only behind Silence or a static lock; the cover is five counterspells and Hexing Squelcher);
>   - a library of five or fewer cards: once it is empty, the next draw loses the game;
>   - in pile 1, life gain, damage or a second effect in your upkeep after Teferi's Protection has ended (Flare of Fortitude and a creature lock answer it), and a symmetrical draw on an opponent's turn after the pay-down;
>   - in piles 2 to 4, hate for the piece: artifact abilities shut off, enter triggers shut off, a fog, instant removal (see "Which pile when");
>   - Mana Crypt's coin flip: a lost flip is 3 damage at your upkeep;
>   - Arzakon himself: at 1 loyalty after the Lotus he is easy to attack or burn out (the token stays);
>   - a go-wide creature table that attacks before the combo turn (Planar Collapse, tutored for; it destroys your own creatures too).

---

## Strategy

### The commander

**Arzakon** ({W}{U}{B}{R}{G}, legendary planeswalker, loyalty 4). A planeswalker has no summoning sickness, so he works the turn he is cast, at sorcery speed on your own turn.

- **−3, Black Lotus token:** an artifact with "{T}, Sacrifice this token: Add three mana of any one color". It is created by an ability, not cast, so a spell-counter cannot stop it. Make it as soon as he lands (the token sits exposed to artifact removal), or hold the −3 for your combo-turn main phase (Arzakon sits exposed to attacks). Using it leaves him at 1 loyalty.
- **+2, 3 damage:** to any other target. Kill a small hate creature, or build loyalty back (a second −3 from 3 loyalty loses him).
- **−7, never:** it shuffles hand and graveyard into the library and would destroy a pile.
- **He is an accelerator, not a dependency:** without the token, add about 3 mana to any pile. He costs {2} more each time he is recast.
- **Garth One-Eye** is a slow backup in the 99: {W}{U}{B}{R}{G}, then a full turn before his first tap. Each tap copies one of Disenchant, Braingeyser, Terror, Shivan Dragon, Regrowth or Black Lotus (each name once), and you still pay its costs. The Regrowth copy is a second recovery beside Yawgmoth's Will. He is a white creature, so he is Flare of Fortitude fodder.

### The packages

- **Pile 1 and engine (7):** Near-Death Experience, Teferi's Protection, Doomsday, Necropotence, Yawgmoth's Bargain, Necrodominance, Snuff Out.
  - **Necropotence** is the main engine: the only card that sets life to exactly 1 at instant speed for any amount, and it draws cards for life, not mana.
  - **Yawgmoth's Bargain** ({4}{B}{B}: skip your draw step; pay 1 life: draw a card) draws at once, so it needs no flash source, but it cannot pay more life than the library has cards.
  - **Snuff Out** ({3}{B}, or 4 life with a Swamp) is removal and a life dial.
  - **Necrodominance** ({B}{B}{B}, legendary: skip your draw step; at the beginning of your end step, pay any amount of life and draw that many cards; maximum hand size five) is the engine for a big refill or a whole pile at once. One payment each turn, at your end step only, so it does not replace Necropotence.
    - ⚠️ It draws: never pay more life than your library has cards, and an opposing Orcish Bowmasters punishes it. Without a flash source you discard down to five that same turn.
    - ⚠️ While it is out, your cards and tokens are exiled instead of going to your graveyard. Yawgmoth's Will gets nothing new to cast, and Academy Rector does not die, so it finds nothing.
- **Other pile pieces (8):** Zirda, Walking Ballista, Rings of Brighthearth, Sneak Attack, Kiki-Jiki, Zealous Conscripts, Aggravated Assault, Sword of Feast and Famine, with Basalt Monolith from the mana package.
  - **Zirda, the Dawnwaker** ({1}{R/W}{R/W}): your non-mana activated abilities cost {2} less, to a minimum of one mana. Besides the Monolith, this makes the Flail's and the Sword's equip {1}, Aggravated Assault {1}{R}{R}, Walking Ballista's counter {2} and Relic of Sauron's draw {1}. Zirda is white, so fodder for Flare of Fortitude when it is not needed.
- **Protection spells (4):** Silence, Orim's Chant, Flare of Fortitude, Borne Upon a Wind, beside Teferi's Protection above.
  - **Flare of Fortitude** ({2}{W}{W}, or sacrifice a nontoken white creature): your life total can't change this turn. Never sacrifice Grand Abolisher or the Flail carrier, whose lock is what keeps opponents from responding.
- **Counterspells (5):** Force of Will, Mana Drain, Pact of Negation, Force of Negation, Swan Song.
  - Cast them from spare mana: no pile's mana count includes one. Force of Will's alternative cost needs 1 life and a blue card, so it cannot be used at 1 life or under a life lock (the {3}{U}{U} cost still can). Pact of Negation only on the combo turn.
- **Tutors (11):**
  - **Any card:** Demonic Tutor, Diabolic Intent, Diabolic Tutor, Tainted Pact, Beseech the Mirror; to the top: Vampiric Tutor, Imperial Seal, Lim-Dûl's Vault. Tainted Pact is the unreliable one: it stops at the second copy of a basic land, so with 3 Plains, 2 Swamp and 2 Island still in the library it reaches one named card only about 39% of the time (a paper count), and everything it passes is exiled, where Doomsday cannot find it.
  - **Instant or sorcery:** Mystical Tutor. **Artifact or enchantment:** Enlightened Tutor. **Artifact onto the battlefield:** Tinker.
  - **Doomsday finders: 9** (the eight any-card tutors and Mystical Tutor). With Doomsday itself that is 10 cards, about a 74% chance of holding one after 12 cards seen.
- **Draw (4):** Brainstorm, Ponder, Preordain, Night's Whisper. Brainstorm draws three pile cards at once.
- **Mana (11):** Sol Ring, Mana Crypt, Basalt Monolith, Chrome Mox, Mox Diamond, Lotus Petal, Dark Ritual, Arcane Signet, Fellwar Stone, Chromatic Lantern, Relic of Sauron.
  - **Mana Crypt** averages 1.5 life per upkeep, so count a lost flip against pile 1's life floor.
  - **Basalt Monolith** ({3}: {T} for {C}{C}{C}; it does not untap in the untap step, {3} untaps it): a burst, Tinker fodder, and the infinite mana piece.
  - **Relic of Sauron** ({4}: two mana of {U}, {B}, {R}; {3}, {T}: draw two, discard one). Never use the draw once a pile is in the library unless you mean to take those cards.
  - **Dockside Extortionist** ({1}{R}) makes a Treasure per opposing artifact and enchantment. Without Leyline of the Guildpact it is red and cannot pay Flare's white-creature cost; with Leyline it can.
- **Flash sources (2):** Emergence Zone, Borne Upon a Wind. Teferi, Time Raveler's +1 gives flash to sorceries only: Doomsday, not Near-Death Experience.
- **Fixing (1):** **Leyline of the Guildpact** ({G/W}{G/U}{B/G}{R/G}; free from the opening hand). Lands you control are every basic land type, so each taps for any colour, and each nonland permanent you control is all colours (Blightsteel Colossus is no longer colourless). Pay each hybrid symbol separately: green or white, green or blue, black or green, red or green. Four green pays it; not every mix of four colours does.
- **Creatures that are not pile pieces (6):** Hexing Squelcher, Grand Abolisher, Academy Rector, Platinum Angel, Kyodai, Geist of Saint Thalia.
  - **Grand Abolisher** is the best lock: on your turn, opponents can't cast spells or activate abilities of artifacts, creatures or enchantments. Triggered and land abilities still work.
  - **Hexing Squelcher** makes your spells uncounterable. It is never a pile card.
  - **Academy Rector:** when it dies, exile it and put an enchantment onto the battlefield (Near-Death Experience, Necropotence, Bargain, Necrodominance, Sneak Attack, Aggravated Assault). With Necrodominance out it is exiled instead of dying, so it does nothing.
  - **Platinum Angel** ({7}): you can't lose and opponents can't win while it is on the battlefield. Teferi's Protection phases it out. It does not fix your life at 1.
  - **Kyodai** ({3}{W}, flash, flying): another permanent gains indestructible while Kyodai stays. Exile, bounce and sacrifice still work.
  - **Geist of Saint Thalia** ({1}{U}): your noncreature spells cost {1} less (Near-Death Experience, Teferi's Protection, the Monolith, Sneak Attack, the Sword, Assault).
- **Locks outside the creatures (3):** **Pithing Needle** ({1}): name one card as it enters; its activated abilities stop, mana abilities excepted. Silence, the Flail and Teferi stop spells only, and Grand Abolisher misses lands and planeswalkers, so name the one ability on the table that breaks up your turn. It stops your own copies too: never name Walking Ballista, Basalt Monolith or another card you need. Enlightened Tutor finds it and Tinker can sacrifice it. **Teferi, Time Raveler** (opponents cast only as sorceries) and **Conqueror's Flail** ({2} Equipment, equip {2}): while it is attached to a creature, opponents can't cast spells during your turn. It phases out with Teferi's Protection and phases back in still attached (rules 702.26g and 702.26h). If the carrier leaves, re-equip.
- **Tinker (2):** Tinker, Blightsteel Colossus. **Tinker** ({2}{U}, sacrifice an artifact: put an artifact from your library onto the battlefield, then shuffle) for the Colossus ({12}, 11/11 trample, infect, indestructible): ten poison loses, so one hit that gets ten damage through kills an opponent; three hits for three opponents. It is exposed until it attacks. Tinker searches only the library, so a drawn Colossus is stuck unless Brainstorm puts it back, Sneak Attack drops it for {R}, or you pay {12}. Other targets: Basalt Monolith, Rings, the Sword, the Flail, Platinum Angel. Never Walking Ballista (X is 0, so it dies).
- **Interaction (4):** Swords to Plowshares, Path to Exile, Disenchant (Rule of Law, Torpor Orb, Null Rod and the like, at instant speed), Snap.
  - **Snap** ({1}{U}, instant): return a creature to its owner's hand and untap up to two lands, so two lands spent on it can be used again. It removes a hate creature or a blocker for a turn; it is not a lock.
- **Board insurance (1):** **Planar Collapse** ({1}{W}): at the beginning of each of your upkeeps, if there are four or more creatures on the battlefield, sacrifice it and destroy all creatures. It takes your creatures too (Zirda, Kiki-Jiki, the locks and the Flail carrier included; Blightsteel survives), so tutor for it only against a creature table and deploy your own creatures after it has fired.
- **Disruption (1):** Duress. Look before you go.
- **Recovery (1):** Yawgmoth's Will.

### How the deck wins

**Doomsday** searches your library and graveyard for five cards, exiles the rest, puts the five on top in your order, and takes half your life, rounded up (from 31 you lose 16 and keep 15). What follows from that:

- Your library is exactly the five cards. Each draw takes the top one; when none is left, the next card you would draw loses you the game. Cards already in your hand or on the battlefield cannot go in the pile.
- **Brainstorm** draws the top three at once, then puts two cards from your hand back on top, so it needs two spare cards.
- **Necropotence** takes one card per 1 life (it arrives at your next end step) and skips your draw step.
- **Necrodominance** draws as many pile cards as you pay life for, all at your end step, and skips your draw step. Pay for five at most.
- With none of these, you draw one pile card in each draw step.

### Which pile when

| The board and the table | Build | Mana from lands and rocks (Black Lotus token in brackets) |
|---|---|---|
| Necropotence out, a flash source or a draw, a lock, 12 or more life | 1: Near-Death Experience | 8 with Silence (with the token) |
| Life under 12, no flash, or you cannot get damage through in combat | 2: Zirda | 9 with Brainstorm (6) |
| Opponents have creature removal | 1 (only an enchantment must stick) | 8 (with the token) |
| Enchantment removal, life gain or pingers | 2 (no upkeep wait, no life total) | 9 (6) |
| Activated abilities of artifacts shut off (Null Rod) | 3, or 1 (the token is dead too) | 10 (no token); pile 1 needs 11 |
| Enter triggers shut off (Torpor Orb) | 1 or 2 | |
| Fogs or attack taxes | 1 or 2 (no combat) | |
| Sneak Attack already on the battlefield | 3 with two pieces | 6 with Brainstorm (3) |
| Counterspells up and no lock | 3 with Sneak Attack already out (the creatures are not cast) | 6 (3) |
| A creature already connecting, many lands, nothing else available | 4: Assault and Sword | usually two turns |

Add 1 for Silence where the table does not already count it. Against an unknown table, pile 2 asks the least of life and timing, pile 1 the least of creatures.

### The combo turn

This is pile 1, **Near-Death Experience**: be at exactly 1 life when your next upkeep begins. Necropotence pays you down at instant speed; Teferi's Protection then fixes your life at 1 and phases your permanents out.

**Setup:**
- Necropotence on the battlefield.
- The Black Lotus token, or another {W}{W}{W}.
- At least 12 life: Doomsday halves it, four Necropotence payments cost 4 more, and you must still be above 1 until Teferi's Protection is on the stack. With Teferi's Protection already in hand, 10 is enough (three payments). Count the 12 after Mana Crypt's flip.
- A lock: Grand Abolisher or the Flail, or Silence in hand.
- A flash source in your end step: Emergence Zone, or Borne Upon a Wind (cast any time this turn). Necropotence's cards arrive only then, and Near-Death Experience is an enchantment.

**Pile, top to bottom:** Near-Death Experience, Teferi's Protection, Dark Ritual, Flare of Fortitude, a fifth card. The fifth is not needed; if you are one white short, make it Lotus Petal and pay for all five (from 14 life or more).

**Steps** (the stack resolves last in, first out; life costs are paid as you activate):
1. Arzakon's −3, if not done (your turn, empty stack). Keep the token.
2. **Main phase:** cast Silence if you have no static lock and let it resolve. Then cast Doomsday ({B}{B}{B}).
3. Still in your main phase, activate Necropotence four times. The activations resolve and exile the top four face down. One card is left.
4. **End step:** the four delayed triggers go on the stack and put the cards into your hand. Cast Dark Ritual ({B} from a land). Activate Emergence Zone, paying {1} from the Ritual mana, and let it resolve.
5. Cast Near-Death Experience: the token pays {W}{W}{W}, the last two Ritual mana pay {2}. Let it resolve.
6. Cast Teferi's Protection from three lands. **Hold priority** and activate Necropotence once for each life above 1 (15 times from 16). You need no card to exile: the first activation takes the last card and the rest only cost life. All of it must happen before Teferi's Protection resolves, because then you cannot pay life (rule 119.8). Pass priority: your life is fixed at 1 and your permanents phase out.
7. **Opponents' turns:** your permanents are treated as though they do not exist. You can still lose to a symmetrical draw (your library is empty), and a symmetrical discard can take Flare of Fortitude.
8. **Your next turn:** permanents phase in before you untap. Near-Death Experience triggers at upkeep because you have exactly 1 life. With Mana Crypt (or Planar Collapse) triggering too, put that trigger on the stack first and Near-Death Experience's on top, so you win first.
9. With the trigger on the stack, cast Flare of Fortitude by sacrificing a nontoken white creature (Garth, Academy Rector, Kyodai or an idle Zirda), or hold it until someone responds. The trigger resolves and you win. A planeswalker, land or player ability or a trigger can still respond; a creature lock or the Flail stops spells.

**Rules that keep it safe:** cast Near-Death Experience before Teferi's Protection resolves, so it phases out and cannot be removed; never pay to 1 without Teferi's Protection on the stack and a lock.

**Mana.** It empties between your main phase and your end step, so each half is paid from its own sources. Main phase 4 (Silence {W}, Doomsday {B}{B}{B}; 3 with a static lock). End step 4 from lands (the Ritual's {B}, Teferi's Protection {2}{W}), plus Emergence Zone as its own untapped land. **Total 8 with Silence, 7 with a static lock, with the token; 11 and 10 without.** Sol Ring counts as 2. Geist on the battlefield takes 2 off. Colours: 4 black, 2 white, 2 of any.

**Without a flash source**, Near-Death Experience has to reach your hand in your main phase:
- **Brainstorm** after Doomsday draws it with Teferi's Protection and Dark Ritual; put two spare cards back, cast everything in your main phase and pay down. About 8 mana with Silence.
- **Any one draw** after Doomsday also works with it on top (Night's Whisper, Preordain, Borne Upon a Wind, Ponder without its shuffle): cast it at once, then pay 3 for the other cards, which are instants. 9 or 10 mana with Silence.
- **Borne Upon a Wind in the pile:** Near-Death Experience, Teferi's Protection, Dark Ritual, Borne Upon a Wind, Flare of Fortitude; pay for four. In your end step cast Dark Ritual, then Borne: it gives flash and draws the Flare. 9 mana with Silence.
- **Academy Rector** sacrificed to Diabolic Intent puts Near-Death Experience onto the battlefield and finds Teferi's Protection (do this before Doomsday, both searches shuffle). Sneak Attack can also put the Rector in during your main phase: it is sacrificed at your end step and fetches the enchantment.

**Yawgmoth's Bargain** draws the pile in your main phase, so no flash is needed. With Necropotence out too, draw what you need with Bargain, then pay the rest with Necropotence while Teferi's Protection is on the stack. Bargain alone can pay only as much as the library has cards: cast Doomsday from 10 to 13 life (first pay Bargain down to 13 or less from the full library), draw Near-Death Experience, Teferi's Protection and Dark Ritual, cast them, hold priority on Teferi's Protection and pay the last 1 or 2. 7 mana from lands with Silence, plus the token. Bargain cannot pay life under Teferi's Protection or Flare.

**Necrodominance** draws the pile at your end step, in one payment that also sets your life to 1. Cast Doomsday from 8 to 12 life, which leaves 4 to 6. In your end step pay all but 1: that draws three to five cards, Near-Death Experience, Teferi's Protection and Dark Ritual first. Then cast Near-Death Experience and Teferi's Protection with a flash source already active and a lock on. From more than 12 life it cannot reach 1, because the library has only five cards. You sit at 1 life until Teferi's Protection resolves.

### Pile 2: Zirda, Basalt Monolith, Walking Ballista

**The loop:** Basalt Monolith taps for {C}{C}{C}; with Zirda out its untap costs {1}. Each round nets {C}{C}, so the mana is unlimited. Cast Walking Ballista ({X}{X}) with X larger than your opponents' combined life, then remove counters: each is 1 damage to any target. No combat, no upkeep, and any life total that survives Doomsday (2 or more).

**Pile, top to bottom:** Basalt Monolith, Zirda, Walking Ballista, Rings of Brighthearth, Yawgmoth's Will. The last two are insurance for a later turn: Rings replaces a lost Zirda, and Will recasts a piece that was destroyed or countered after Doomsday.

**The fast way (all in one turn, Brainstorm and two spare cards in hand):**
1. Cast Silence if you have no lock. Cast Doomsday ({B}{B}{B}, or the token). You lose half your life.
2. Cast Brainstorm: draw the Monolith, Zirda and the Ballista; put the two spares on top. The library is now those two, then Rings and Will.
3. Cast the Monolith ({3}) and tap it for {C}{C}{C}.
4. Cast Zirda: {R/W}{R/W} from your lands, {1} from the Monolith's mana.
5. Pay {1} from the {C}{C} left to untap the Monolith, tap it, repeat. Cast the Ballista and kill.

**9 mana from lands and rocks:** Doomsday 3, Brainstorm 1, Monolith 3, Zirda 2. **6 with the token** on Doomsday. A piece already in your hand stays out of the pile and needs one spare fewer.

**Turn by turn without Brainstorm:**
- *Turn 1:* Doomsday.
- *Turns 2, 3, 4:* draw the Monolith, Zirda, then the Ballista. Hold the first two; on turn 4 cast all three and loop (5 mana). Night's Whisper takes two of them at once, so the kill comes on turn 2.
- *With Necropotence* (8 or more life when you cast Doomsday): pay 3 in your main phase; the three arrive at your end step. With Emergence Zone or Borne Upon a Wind cast them right there (9 mana with the Zone, 10 with Borne, Doomsday included). Otherwise cast them next turn for 5.

**Stops it:** Null Rod effects (the Monolith's mana and untap and the Ballista's counters are activated abilities of artifacts), a counterspell on a piece, removal on Zirda in response to an untap. On your turn Grand Abolisher stops their spells and activated abilities, but not a Null Rod already there.

### Pile 3: Sneak Attack, Kiki-Jiki, Zealous Conscripts

**The loop:** Kiki-Jiki taps to make a hasty copy of Zealous Conscripts. The copy's enter trigger targets Kiki-Jiki and untaps it. Repeat, then attack with any number of 3/3 hasty Conscripts. The original Conscripts' trigger, and the last copy's, are free to take a blocker or any other permanent until end of turn.

**Pile, top to bottom:** Sneak Attack, Kiki-Jiki, Zealous Conscripts, then two cards for later (Teferi's Protection, Yawgmoth's Will).

**The fast way:** Doomsday, Brainstorm for all three, cast Sneak Attack ({3}{R}), then pay {R} for Kiki-Jiki and {R} for Conscripts, all in your **first main phase**. Tap Kiki-Jiki with Conscripts as the target, then go to combat. **10 mana; 7 with the token** (its {R}{R}{R} can pay every red pip if you cast Sneak Attack and activate in the same phase). With Sneak Attack already out: 6, and only two pieces to draw.

**Turn by turn without Brainstorm:** draw Sneak Attack first and cast it when you can; hold the creatures until both are in hand, then put them in together (they are sacrificed at the next end step). With Necropotence, pay 3 and do it on your next turn: there is no combat in your own end step. Sneak Attack is instant speed, so you can also put them in during the end step before your turn; the sacrifice then waits for your own end step.

**Stops it:** a fog, instant removal on Kiki-Jiki early in the loop, enter-trigger hate. Artifact hate does nothing to it. Hard-casting both creatures from hand also works (5 mana each, {R}{R}{R} for Kiki-Jiki).

**Sneak Attack outside the pile** drops Blightsteel Colossus for {R}: it has haste, so one hit through kills a player at once. It is sacrificed at your end step and shuffled back into the library, so never do this over a pile.

### Pile 4: Aggravated Assault and Sword of Feast and Famine

The weakest pile. It needs a creature **already on the battlefield** that can attack and gets damage through (a flier such as Platinum Angel or Kyodai). Sword: +2/+2, protection from black and from green, and on combat damage to a player they discard a card and you untap all your lands. Assault ({2}{R}; {3}{R}{R}, sorcery speed): untap your creatures and get another combat and main phase. When the lands alone can make {3}{R}{R} ({1}{R}{R} with Zirda), every hit pays for the next combat.

**Pile:** the Sword, Assault, then whatever you need (a lock). **Plan on two turns:** Doomsday, Brainstorm, cast and equip the Sword (9 mana), attack; on the next turn cast Assault and activate it after the hit (8 mana, 6 with Zirda). One turn takes about 9 mana before combat and 8 again from the untapped lands. A chump blocker, a fog or removal ends the loop.

### Infinite mana without Doomsday

Basalt Monolith with **Zirda** (above) or with **Rings of Brighthearth** ({3}; when you activate a non-mana ability, pay {2} to copy it). With Rings: tap the Monolith, activate its {3} untap, pay {2} for the copy; the copy untaps, tap again, and the original untaps once more. Each round costs {5} and makes six. Start with {2} beyond the Monolith's own mana. Walking Ballista is the only sink that wins. Enlightened Tutor finds the Monolith, Rings or the Ballista, Tinker puts the Monolith or Rings into play, and only the any-card tutors find Zirda. Rings also copies Arzakon's −3 for two tokens.

### Game plan

- **Turns 1-2:** a rock or ritual and a cantrip or tutor. Mana Crypt tapped and then sacrificed to Tinker is a turn-1 or turn-2 Blightsteel.
- **Turns 3-4:** Necropotence or Sneak Attack, or tutor for it. Cast a static lock a turn early.
- **Turns 4-5:** Arzakon, and −3 for the token; keep a counterspell up.
- **Then:** read the table and choose the pile before casting the tutor for Doomsday. Skip Doomsday when the pieces are already in hand.

### Mulligans

- ✅ **Keep:** a tutor or two and a land base with {B}, a rock or ritual, and no more than one expensive spell. Also keep a fast two- or three-card kill you can pay for: Zirda with Basalt Monolith and Walking Ballista, or a Tinker hand with a blue source and an artifact to sacrifice.
- ❌ **Ship:** no black source and no line that works without it; Near-Death Experience and Teferi's Protection with no Doomsday or tutor; two of Kiki-Jiki, Conscripts, Assault and the Sword as the only plan, with no engine or tutor; Tinker with no artifact to sacrifice.

### What to tutor for

- **Necropotence first**, then **Doomsday**, then a **static lock**; a **flash source** for pile 1 (Mystical Tutor finds Borne Upon a Wind; only the any-card tutors find Emergence Zone) or **Brainstorm** for the other piles.
- **A piece already out or in hand** changes the answer: with Zirda or Rings, the Monolith; with the Monolith, Zirda or Rings; with Sneak Attack, Blightsteel Colossus or the missing creature.
- **Beseech the Mirror**, bargaining the token, Lotus Petal or a Treasure, casts Doomsday, Necropotence, Necrodominance or Sneak Attack free.
- After Doomsday, never cast Vampiric Tutor, Imperial Seal, Mystical Tutor, Enlightened Tutor or Tinker: each shuffles the pile. Lim-Dûl's Vault is safe (it sees the whole library and reorders it).

### Life rules

- **At exactly 1 life, never cast:** Night's Whisper, Vampiric Tutor, Imperial Seal, Snuff Out for 4 life. Never crack a fetch, pay for a shock, or pay Force of Will's life.
- **From an empty library** every draw kills: the cantrips, Bargain, Necrodominance, Borne Upon a Wind, Relic's draw and Teferi's −3. An active Platinum Angel prevents the loss; a phased-out one does not.
- **Never pay life to Bargain or Necrodominance at 1 life**; you cannot pay while Teferi's Protection or Flare holds your life.
- **Pay down only with Teferi's Protection on the stack** and only behind Silence or a static lock.
- **Swords to Plowshares on your creature** gives you life and breaks pile 1.

### Protecting the combo

- **Best cover:** Grand Abolisher a turn early (it also stops opponents' activated abilities of artifacts, creatures and enchantments), Silence in hand, and for pile 1 Flare for the upkeep and the Flail on a creature that is not the Flare fodder. Silence and the Flail stop spells only.
- **A counterspell:** Hexing Squelcher makes your spells uncounterable; otherwise Force of Will, Force of Negation, Pact of Negation, Swan Song or Mana Drain. Six pieces in all, about a 55% chance of holding one after 12 cards.
- **Spells a counter can hit:** pile 1: Silence, Doomsday, Dark Ritual, Near-Death Experience, Teferi's Protection. Pile 2: Doomsday, Brainstorm, the Monolith, Zirda, the Ballista. Pile 3 with Sneak Attack out: only Doomsday and Brainstorm.

### Common mistakes

1. Paying life down before a lock has resolved.
2. Casting Teferi's Protection before Near-Death Experience.
3. Drawing more cards from a pile than it holds, or using Brainstorm without two spare cards.
4. Using Arzakon's −7, or spending his loyalty before the −3.
5. Casting a shuffling tutor or Tinker over a pile, or sacrificing the token you are saving.
6. Putting Kiki-Jiki and Conscripts in after combat or in an end step.
7. Activating Aggravated Assault at instant speed (it is sorcery speed only).
8. Leaving Planar Collapse out with four or more creatures at your upkeep, your pieces among them.

---

## Mana

29 land slots: Emergence Zone, Command Tower, Urborg, Tomb of Yawgmoth, four fetchlands, eight shocklands, five tri-lands and nine basics (3 Plains, 2 Swamp, 2 Island, 1 Mountain, 1 Forest). Eleven mana rocks, Moxen and rituals, Dockside's Treasures and the Black Lotus token back them; Geist and Zirda cut costs.

- **Colours:** black for Doomsday ({B}{B}{B}), white for Near-Death Experience ({W}{W}{W}), red for Kiki-Jiki ({R}{R}{R}), Aggravated Assault and Sneak Attack. Red has few lands: six make it (Blood Crypt, Sacred Foundry, Savai Triome, Raugrin Triome, Command Tower, Mountain), and the four fetchlands can each find one.
- **Fixing:** Command Tower, Leyline of the Guildpact, the fetchlands (Marsh Flats, Flooded Strand, Misty Rainforest, Scalding Tarn), the eight shocklands and the five tri-lands (which enter tapped).
- **Life:** fetchlands and shocklands cost life by choice; use them before Doomsday, never at exactly 1.
- **Urborg** makes every land a Swamp, which fixes {B}{B}{B}.
- **Left out because they cost or gain life without a choice:** Mana Vault, the Talisman cycle, painlands, Mana Confluence, City of Brass, Phyrexian Arena, Bitterblossom, Dark Confidant, Infernal Contract, Sylvan Library (it never triggers under Necropotence) and any lifelink commander. Banned in Commander and not played: Jeweled Lotus, Tolarian Academy.

---

## Bracket and Rule 0

Bracket 5 (Unlimited) under Wizards' 2026-12-14 Brackets update: Bracket 4 stops at six Game Changers, three of them Permanent Fast Mana. Bracket 5 has no limits and is not only cEDH; this is a combo deck, not a cEDH list. Tell the table before the game:

- **Four Commander-banned cards, allowed by JD's house rule:** Dockside Extortionist, Mana Crypt, Tinker and Yawgmoth's Bargain. Banned cards sit outside the bracket system, so ask whether the table accepts them.
- **Twelve Game Changers:** Teferi's Protection, Necropotence, Force of Will, Demonic Tutor, Vampiric Tutor, Imperial Seal, Mystical Tutor, Enlightened Tutor, Tainted Pact, Mana Drain, Chrome Mox, Mox Diamond.
- **It is a combo deck** with eleven tutors, infinite combos, an infinite-combat loop and a one-hit infect creature. No extra turns, no mass land destruction.
- **Commander Spellbook lists five included combos:**
  - Near-Death Experience with Necropotence: win at your next upkeep.
  - Basalt Monolith with Zirda, and Basalt Monolith with Rings of Brighthearth: infinite colorless mana.
  - Kiki-Jiki with Zealous Conscripts: infinite hasty creature tokens.
  - Sword of Feast and Famine with Aggravated Assault: infinite combat phases.

---

## Rules reference

Rule numbers are from the Magic Comprehensive Rules; card text is from the card catalog.

**Card text not quoted above**
- **Teferi's Protection:** "Until your next turn, your life total can't change and you gain protection from everything. All permanents you control phase out." Ruling: "You can't pay a cost that includes the payment of any amount of life other than 0 life."
- **Near-Death Experience** (ruling): it triggers only if you have exactly 1 life as your upkeep begins, and does nothing if your life is not 1 when it resolves.
- **Necropotence:** "Skip your draw step." "Pay 1 life: Exile the top card of your library face down. Put that card into your hand at the beginning of your next end step."
- **Necrodominance:** "Skip your draw step." "At the beginning of your end step, you may pay any amount of life. If you do, draw that many cards." "Your maximum hand size is five." "If a card or token would be put into your graveyard from anywhere, exile it instead."
- **Emergence Zone:** "{1}, {T}, Sacrifice this land: You may cast spells this turn as though they had flash."
- **Zirda:** "Abilities you activate that aren't mana abilities cost {2} less to activate. This effect can't reduce the mana in that cost to less than one mana."
- **Kiki-Jiki:** "{T}: Create a token that's a copy of target nonlegendary creature you control, except it has haste. Sacrifice it at the beginning of the next end step."
- **Zealous Conscripts:** "When this creature enters, gain control of target permanent until end of turn. Untap that permanent. It gains haste until end of turn."
- **Sneak Attack:** "{R}: You may put a creature card from your hand onto the battlefield. That creature gains haste. Sacrifice the creature at the beginning of the next end step."

**Rules**
- **101.3 and 609.3:** an impossible instruction is ignored, so Necropotence's exile does nothing on an empty library.
- **119.4 and 119.8 (excerpts):** you can pay life only up to your life total, and not at all while your life total can't change.
- **117.3c, 405.5:** you keep priority after casting or activating; the top of the stack resolves first.
- **500.4:** unused mana empties when a step or phase ends.
- **601.2h, 602.2, 605.3b:** costs are paid as you cast or activate; mana abilities do not use the stack.
- **603.3, 603.3b, 603.4:** you order your own simultaneous triggers; an "if" condition is checked on triggering and on resolution.
- **614.10:** skipping the draw step is a replacement effect.
- **702.26:** phased-out permanents are treated as though they do not exist and phase in during your untap step, before you untap; attached Equipment phases with its creature.
- **704.5a, 704.5b, 104.3c:** 0 life loses; so does drawing from an empty library.

---

## Decklist by type (100)

**Commander (1).** Arzakon

**Lands (29).** Blood Crypt, Breeding Pool, Command Tower, Emergence Zone, Flooded Strand, Godless Shrine, Hallowed Fountain, Indatha Triome, Marsh Flats, Misty Rainforest, Overgrown Tomb, Raffine's Tower, Raugrin Triome, Sacred Foundry, Savai Triome, Scalding Tarn, Temple Garden, Urborg, Tomb of Yawgmoth, Watery Grave, Zagoth Triome, 2 Island, 3 Plains, 2 Swamp, 1 Forest, 1 Mountain

**Creatures (13).** Academy Rector, Blightsteel Colossus, Dockside Extortionist, Garth One-Eye, Geist of Saint Thalia, Grand Abolisher, Hexing Squelcher, Kiki-Jiki, Mirror Breaker, Kyodai, Soul of Kamigawa, Platinum Angel, Walking Ballista, Zealous Conscripts, Zirda, the Dawnwaker

**Planeswalkers (1).** Teferi, Time Raveler

**Artifacts (14).** Arcane Signet, Basalt Monolith, Chromatic Lantern, Chrome Mox, Conqueror's Flail, Fellwar Stone, Lotus Petal, Mana Crypt, Mox Diamond, Pithing Needle, Relic of Sauron, Rings of Brighthearth, Sol Ring, Sword of Feast and Famine

**Enchantments (8).** Aggravated Assault, Leyline of the Guildpact, Near-Death Experience, Necrodominance, Necropotence, Planar Collapse, Sneak Attack, Yawgmoth's Bargain

**Instants (22).** Borne Upon a Wind, Brainstorm, Dark Ritual, Disenchant, Enlightened Tutor, Flare of Fortitude, Force of Negation, Force of Will, Lim-Dûl's Vault, Mana Drain, Mystical Tutor, Orim's Chant, Pact of Negation, Path to Exile, Silence, Snap, Snuff Out, Swan Song, Swords to Plowshares, Tainted Pact, Teferi's Protection, Vampiric Tutor

**Sorceries (12).** Beseech the Mirror, Demonic Tutor, Diabolic Intent, Diabolic Tutor, Doomsday, Duress, Imperial Seal, Night's Whisper, Ponder, Preordain, Tinker, Yawgmoth's Will

---

## Import list (100)

```
1 Academy Rector
1 Aggravated Assault
1 Arcane Signet
1 Arzakon
1 Basalt Monolith
1 Beseech the Mirror
1 Blightsteel Colossus
1 Blood Crypt
1 Borne Upon a Wind
1 Brainstorm
1 Breeding Pool
1 Chromatic Lantern
1 Chrome Mox
1 Command Tower
1 Conqueror's Flail
1 Dark Ritual
1 Demonic Tutor
1 Diabolic Intent
1 Diabolic Tutor
1 Disenchant
1 Dockside Extortionist
1 Doomsday
1 Duress
1 Emergence Zone
1 Enlightened Tutor
1 Fellwar Stone
1 Flare of Fortitude
1 Flooded Strand
1 Force of Negation
1 Force of Will
1 Garth One-Eye
1 Geist of Saint Thalia
1 Godless Shrine
1 Grand Abolisher
1 Hallowed Fountain
1 Hexing Squelcher
1 Imperial Seal
1 Indatha Triome
1 Kiki-Jiki, Mirror Breaker
1 Kyodai, Soul of Kamigawa
1 Leyline of the Guildpact
1 Lim-Dûl's Vault
1 Lotus Petal
1 Mana Crypt
1 Mana Drain
1 Marsh Flats
1 Misty Rainforest
1 Mox Diamond
1 Mystical Tutor
1 Near-Death Experience
1 Necrodominance
1 Necropotence
1 Night's Whisper
1 Orim's Chant
1 Overgrown Tomb
1 Pact of Negation
1 Path to Exile
1 Pithing Needle
1 Planar Collapse
1 Platinum Angel
1 Ponder
1 Preordain
1 Raffine's Tower
1 Raugrin Triome
1 Relic of Sauron
1 Rings of Brighthearth
1 Sacred Foundry
1 Savai Triome
1 Scalding Tarn
1 Silence
1 Snap
1 Sneak Attack
1 Snuff Out
1 Sol Ring
1 Swan Song
1 Sword of Feast and Famine
1 Swords to Plowshares
1 Tainted Pact
1 Teferi's Protection
1 Teferi, Time Raveler
1 Temple Garden
1 Tinker
1 Urborg, Tomb of Yawgmoth
1 Vampiric Tutor
1 Walking Ballista
1 Watery Grave
1 Yawgmoth's Bargain
1 Yawgmoth's Will
1 Zagoth Triome
1 Zealous Conscripts
1 Zirda, the Dawnwaker
1 Mountain
1 Forest
2 Island
3 Plains
2 Swamp
```
