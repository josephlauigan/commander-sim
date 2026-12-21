# Emiel the Blessed — Tokens, Creature Mana and Infinite Loops

A Selesnya (green-white) Bracket 3 deck that wins by making more creatures and more mana than the table can answer.

---

## At a glance

> - **Commander:** Emiel the Blessed ({2}{W}{W}, 4/4 Unicorn).
> - **Bracket:** 3 under Wizards' 2026-12-14 Brackets update (Bracket 3, "Clash": up to three Game Changers, none from Permanent
>   Fast Mana, no two-card combos). Three Game Changers (Natural Order, Seedborn Muse, Worldly Tutor), six tutors and Birthing Pod,
>   no two-card combo, no extra turns, no mass land destruction.
> - **The engine:** Emiel's {3} exiles and returns another creature you control, so every enters trigger replays. His counter
>   trigger rewards each creature or token that enters.
> - **The loop (three cards with Emiel):** Eyeless Watcher or Kozilek's Predator makes Eldrazi tokens that sacrifice for mana, with
>   Parallel Lives, Doubling Season or Elesh Norn, Mother of Machines (the only one a tutor finds: every creature tutor but Natural Order, since she is white). Nothing else loops: the two-card lines (Emiel with Village Bell-Ringer or Dionus) left the list.
> - **Blink value:** Reclamation Sage (destroy an artifact or enchantment), Eternal Witness (a card back), Wood Elves (a Forest) and the
>   other enters triggers, one per {3}.
> - **Payoffs:** Cathars' Crusade turns each creature that enters into counters; Craterhoof Behemoth, Overwhelming Stampede,
>   Finale of Devastation and Avenger of Zendikar end a wide board. Six tutors and Birthing Pod find the pieces (all of them find creatures).
> - **Wins:** the loop plus Craterhoof Behemoth, Genesis Hydra, Finale of Devastation, or Cathars' Crusade with Overwhelming Stampede; or a wide
>   board with Craterhoof, Finale of Devastation or Stampede.
> - ⚠️ **Weak to:**
>   - a sweeper cast before the board is out;
>   - a counterspell on the key spell (the one hole);
>   - a table that stops creatures entering or Emiel being cast.

---

## Strategy

### The commander

**Emiel the Blessed** ({2}{W}{W}, 4/4, Unicorn). *{3}: Exile another target creature you control, then return it to the battlefield under its owner's control. Whenever another creature you control enters, you may pay {G/W}. If you do, put a +1/+1 counter on it. If it's a Unicorn, put two +1/+1 counters on it instead.*

- **The blink has no {T}.** The loops start the turn he lands, and any spare {3} replays an enters trigger.
- **The counter is optional and needs {G} or {W}.** Colourless mana (Eldrazi Spawn and Scion, Sol Ring) cannot pay it, so in a token loop choose each time whether to spend a coloured source. Keep {G}{G}{G} for Craterhoof Behemoth.
- ⚠️ **Emiel cannot blink himself and has no protection of his own, and every loop needs him.**
  - Protect him with Restoration Angel (he is not an Angel), Sunpearl Kirin (to hand; recast from hand with no tax),
    Heroic Intervention, Akroma's Will or Clever Concealment (phase him out in response); Privileged Position gives him hexproof against targeted removal.
  - Akroma's Will keys off him ("if you control a commander"). With him dead it chooses one mode.
- **Mirri, Weatherlight Duelist** ({1}{G}{W}, 3/2 first strike), in the 99: whenever she attacks, each opponent can't block with more than one creature, so the Craterhoof Behemoth or Overwhelming Stampede alpha strike meets one blocker per opponent. While she is tapped, no more than one creature can attack you each combat: a pillowfort against a race, not a kill.
  - **She must have been under your control since your turn began to attack,** so she is on the table a turn before the finish. Attacking taps her (no vigilance), and a 3/2 attacking alone can be blocked and killed; Elven Chorus is the other way to tap her.
  - **Seedborn Muse untaps her in each opponent's untap step,** so with Muse out the defensive half does nothing.
  - **The deck's lifegain is Black Panther, Conclave Mentor's death trigger and Dragonlord Dromoka's lifelink,** so a lost race is answered by her defence, not by life.

### The packages

The 64 spells besides Emiel; 34 lands and the Witch Enchanter land slot are the rest (see "Mana").

- **Ramp (16):** Sol Ring, The Mind Stone, Talisman of Unity, Llanowar Elves, Elvish Mystic, Fyndhorn Elves, Delighted Halfling, Paradise Druid, Birds of Paradise, Hardbristle Bandit, Topiary Lecturer, Bloom Tender, Faeburrow Elder, Priest of Titania, Elvish Archdruid, Badgermole Cub. Turn 2-3 mana for Emiel and the blinks, and the mana creatures pay for each {3} blink: Priest of Titania and Elvish Archdruid tap for one {G} per Elf (the deck has ten Elves: Llanowar Elves, Elvish Mystic, Fyndhorn Elves, Paradise Druid, Bloom Tender, Topiary Lecturer, Priest of Titania, Elvish Archdruid, Wood Elves and Reclamation Sage; the last two do not tap for mana), Bloom Tender and Faeburrow Elder tap for a mana of each colour among your permanents (Bloom Tender makes {W} only once a white permanent is out, Faeburrow Elder is green and white by herself). Delighted Halfling ({G}, 1/2) taps for {C}, or for one mana of any colour that can be spent only on a legendary spell, and that spell can't be countered: it pays Emiel's {W}{W} in part (Emiel is legendary, so he cannot be countered when cast with it), and Mirri, Black Panther, Dragonlord Dromoka and Elspeth, Sun's Champion are legendary too, but it makes no {W} for anything else. Paradise Druid taps for a mana of any colour (and has hexproof while untapped), so it helps Emiel's {W}{W} without that limit. The Mind Stone ({1}{W}, {T}: {W}) is indestructible, so it is the one piece of ramp that survives Ultima. Once harnessed ({5}{W}, {T}), it blinks another nonland permanent you control at each of your end steps, a second Emiel-style replay each turn. Badgermole Cub ({1}{G}, 2/2) is the amplifier and not a mana source by itself: whenever you tap a creature for mana it adds an extra {G}, and its earthbend 1 turns a land you control into a 0/0 haste creature with a +1/+1 counter, a mana creature that taps the turn it is made (it returns tapped if it dies or is exiled). Emiel's {3} blink re-triggers the earthbend. It needs mana creatures, so it is not a turn-1 or turn-2 play by itself, and it adds only {G}, so it does not fix Emiel's {W}{W}.
- **Loop pieces (2):** Eyeless Watcher, Kozilek's Predator. With Emiel and a doubler out each is the infinite line (see "How the deck wins"); that is three cards, so it is not a two-card combo.
- **Blink creatures (3):** Reclamation Sage, Eternal Witness, Wood Elves. Each is a creature with an enters trigger that Emiel's {3} replays, so a spare {3} is a repeatable effect.
  - **Reclamation Sage** ({2}{G}, 2/1 Elf): destroys an artifact or enchantment on entering (a "may"). Each blink destroys another: a Propaganda, a Ghostly Prison, a Rest in Peace or a Null Rod, one at a time, or all of them in a token loop with spare mana.
  - **Eternal Witness** ({1}{G}{G}, 2/1): returns a card from the graveyard to hand on entering. Each blink is a card back: a countered Natural Order, a sweeper's victim, a tutor or Craterhoof Behemoth.
  - **Wood Elves** ({2}{G}, 1/1 Elf): fetches a Forest card onto the battlefield, untapped (the 11 Forests and Temple Garden). Each blink is a land that taps at once, a landfall for Avenger of Zendikar and a thinner library.
- **Token engines (5):** Doubling Season, Parallel Lives, Elesh Norn, Mother of Machines, Awakening Zone, Elspeth, Sun's Champion. The doublers make the Watcher and Predator loop net positive.
  - **Elesh Norn, Mother of Machines** ({4}{W}, 4/7 vigilance): a permanent entering makes your triggered abilities trigger an additional time, and the table's enters triggers do not trigger at all. The Watcher's and the Predator's enters trigger happens twice (four tokens, like a doubler), and so do Emiel's counter trigger, Cathars' Crusade, Avenger of Zendikar's Plants and landfall, Craterhoof Behemoth and each blink creature's trigger. With Parallel Lives or Doubling Season too, a blink makes eight tokens. She is the one doubler that is a creature, so six of the seven tutors find her: Worldly Tutor, Eladamri's Call, Chord of Calling (X = 5), Finale of Devastation (X = 5), Eldritch Evolution and Birthing Pod; Natural Order finds only a green creature (JD's copy, from Tymna/Esior, 2026-12-20).
  - Awakening Zone makes a 0/1 Eldrazi Spawn each upkeep: {C} when sacrificed.
- **Finishers (6):** Craterhoof Behemoth, Overwhelming Stampede, Avenger of Zendikar, Cathars' Crusade, Genesis Hydra, Wildwood Scourge. Craterhoof and Stampede end a wide board.
  - Avenger of Zendikar ({5}{G}{G}) makes a 0/1 Plant for each land you control, and each land that enters puts a +1/+1 counter on every Plant. Emiel's {3} blink makes a second set, and each Plant is a creature entering for Emiel's counter and Cathars' Crusade.
  - Cathars' Crusade: every creature that enters puts a counter on each creature.
  - Genesis Hydra, cast for a large {X}, reveals the top X cards and puts a nonland permanent of mana value X or less onto the battlefield. With infinite mana it reveals the library and Craterhoof Behemoth comes out.
  - Wildwood Scourge grows with every counter placed on a non-Hydra creature.
- **Tutors (7):** Worldly Tutor, Natural Order, Eladamri's Call, Finale of Devastation, Chord of Calling, Eldritch Evolution, Birthing Pod (see "What to tutor for"; all of them find creatures and no tutor finds an enchantment). **Birthing Pod** ({3}{G/P}, sorcery-speed): {1}{G/P}, {T}, sacrifice a creature: put a creature with mana value one higher from the library onto the battlefield. A token (value 0) fetches a one-drop and a dork steps up one value per activation; each fetched creature replays its enters trigger, and Emiel's counter trigger sees each creature that enters.
- **Value and bodies (11):** Mirri, Black Panther, Conclave Mentor, Seedborn Muse, Elven Chorus, Tireless Tracker, Satyr Wayfinder, Wall of Omens, Sylvan Library, Guardian Project, Dragonlord Dromoka. Seedborn Muse untaps your permanents in each opponent's untap step, so the blink and Gavony Township are available every turn cycle.
  - Elven Chorus ({3}{G}): every creature you control has "{T}: add one mana of any colour", and you may cast creature spells from the top of your library. It fixes Emiel's {W}{W} and Craterhoof's {G}{G}{G} from turn 4, and any creature that has been under your control since the turn began counts toward the loops.
- **Removal (5):** Path to Exile, Generous Gift, Song of the Dryads, Darksteel Mutation, Ultima. Song of the Dryads ({2}{G} Aura, sorcery speed) turns any permanent into a colourless Forest land, so it answers a creature, an artifact, an enchantment or a planeswalker; Ultima is a sweeper (see "Removal on your own turn" and "Protecting the engine"). Reclamation Sage (in "Blink creatures"), Witch Enchanter, counted with the lands, and Boseiju are the artifact and enchantment answers.
- **Protection (8):** Heroic Intervention, Akroma's Will, Clever Concealment, Restoration Angel, Sunpearl Kirin, Grand Abolisher, Sphere of Safety, Privileged Position.
  - Grand Abolisher is the card that turns off a counterspell on your own turn: opponents cannot cast spells or activate abilities of artifacts, creatures or enchantments. Dragonlord Dromoka does the same for spells once she is out: she cannot be countered herself and your opponents can't cast spells during your turn.
  - Clever Concealment and Privileged Position are the two new ones (see "Protection" below).
- **Land engine (1):** Icetill Explorer ({2}{G}{G}, 2/4): you may play an additional land each turn and play lands from your graveyard, and every land you control that enters mills a card. It replays Evolving Wilds, Fabled Passage and a sacrificed Emergence Zone from the graveyard, so each fetch is a second landfall for Avenger of Zendikar and Emergence Zone's flash is available again on a later turn. The mill is random and can bin a loop piece or a finisher.

### How the deck wins

One three-card loop with Emiel, a no-loop line with the finishers, and the fair game as the fall-back. Bracket 3 has no two-card combination, so Emiel with Village Bell-Ringer and Emiel with Dionus are out of the list and nothing below needs fewer than three cards.

#### The loop: Emiel, Eyeless Watcher or Kozilek's Predator, and a doubler (or Elesh Norn)

1. Blink the Watcher (two 1/1 Eldrazi Scions) or the Predator (two 0/1 Eldrazi Spawn) for {3}. Doubling Season or Parallel Lives makes it four tokens, and so does Elesh Norn (the enters trigger happens twice); with two of them, eight.
2. Sacrifice the tokens for {C} each (a summoning-sick token can be sacrificed). Four tokens pay for the next blink and leave {C}, so each loop nets one {C}.
3. A loop alone is infinite counters (Cathars' Crusade) or infinite enters triggers. Add a blink creature and the extra mana pays for each replay: Reclamation Sage destroys one artifact or enchantment per blink, Eternal Witness returns one card per blink, Wood Elves fetches a Forest per blink. The win needs one more piece:
   - Craterhoof Behemoth, cast with green from elsewhere: +X/+X to a huge board that is not summoning sick.
   - Genesis Hydra for a huge X.
   - Cathars' Crusade with Overwhelming Stampede.
   - Finale of Devastation for X of 10 or more: +X/+X and haste for every creature. It needs {G}{G}, which the line's colourless mana cannot pay.

- ⚠️ **The mana is colourless.** It cannot pay Emiel's {G/W}, Craterhoof's {G}{G}{G} or Gavony Township. It pays Genesis Hydra's {X}, Wildwood Scourge's {X}, Emiel's {3} and Overwhelming Stampede's generic cost.
- ⚠️ **Without a doubler the loop loses {1} each time and ends:** do not start it.
- Elven Chorus is not a loop piece in this list. Commander Spellbook's four-card line (Emiel, Elven Chorus, a creature that makes two or more tokens when it enters, and a haste source) needs haste that keeps reaching the new tokens each time, a static effect, and the deck has none: Craterhoof Behemoth has haste itself but gives the other creatures only trample and +X/+X, and Finale of Devastation's haste reaches only the creatures on the battlefield as it resolves (see "Bracket and Rule 0").

#### Without a loop

- Craterhoof Behemoth ({5}{G}{G}{G}): Natural Order puts it onto a wide board with no mana; Worldly Tutor puts it on top; Finale of Devastation with X of 8 puts it onto the battlefield from the library or the graveyard.
- Finale of Devastation ({X}{G}{G}, sorcery): X of 10 or more gives every creature +X/+X and haste the same turn; it needs a lot of mana without the loop, so it is mostly a late-game or a second-main-phase finisher.
- Cathars' Crusade and Overwhelming Stampede: Crusade puts a counter on every creature each time one enters, and Stampede gives each creature +X/+X and trample, X being the greatest power among your creatures. Any large creature (Craterhoof's pump, Emiel's or Crusade's counters) makes the board lethal.
- Go wide: Avenger of Zendikar (a Plant per land, twice that with a blink or a doubler), Elspeth, Sun's Champion (three Soldiers a turn, six with a doubler) and Awakening Zone fill the board; Dragonlord Dromoka (a 5/7 flier with lifelink) is a body that opponents cannot counter or answer at instant speed on your turn.

### Game plan

- **Turns 1-2: mana creatures.** Llanowar Elves, Elvish Mystic, Fyndhorn Elves or Delighted Halfling; then Bloom Tender, Paradise Druid, Hardbristle Bandit, Priest of Titania or Topiary Lecturer. Badgermole Cub once mana creatures are out.
- **Turn 3: Emiel** ({2}{W}{W}) off two dorks and a land, or Faeburrow Elder, Birds or a rock. Keep Heroic Intervention up, or Privileged Position out.
- **Turns 3-5: assemble the loop or the board.** The loop needs Emiel, the Watcher or the Predator ({4}) and a doubler (Parallel Lives {3}{G}, Doubling Season {4}{G}, or Elesh Norn {4}{W}, the one a tutor finds); without one, blink Reclamation Sage, Eternal Witness or Wood Elves with spare {3} and build a wide board for Cathars' Crusade and Overwhelming Stampede.
  - Cast creature spells into blue mana before enchantments: Fierce Guardianship and Force of Negation cannot counter a creature spell, and a blink or a token is not a spell.
- **Tutor with intent** (see "What to tutor for"): Worldly Tutor at instant speed puts the missing piece on top.
- **Before you win, check the stack.** Cast the key spell (Natural Order, Doubling Season, Craterhoof, Stampede) with Grand Abolisher out or after the opponents tap out; with Emergence Zone, at an opponent's end step.
- **Hold Ultima:** it hits your board too (see "Removal on your own turn"). Cast it when behind, with Heroic Intervention or Clever Concealment in response.
  - It kills your dorks and Emiel (mana value 4).

### Mulligans

- ✅ **Keep:** two or three lands (or a land and a mana creature), a way to reach Emiel by turn 3-4 (two mana creatures and a white source), and a loop piece, a tutor or protection.
- ❌ **Ship:** only finishers (Craterhoof Behemoth, Overwhelming Stampede), or only loop pieces with no mana.
- ⚠️ **{W}{W} for Emiel is the common problem.** The green dorks and Badgermole Cub make only {G}; Birds, Paradise Druid, Hardbristle Bandit, Faeburrow Elder, The Mind Stone and Talisman of Unity make {W}, and Delighted Halfling makes any colour for Emiel (a legendary spell). Keep a white source with a green dork. Elven Chorus makes every creature tap for {W}.
- ⚠️ **Sylvan Library costs 4 life per extra card;** the deck gains life only from Black Panther, Conclave Mentor's death trigger and Dragonlord Dromoka's lifelink.

### What to tutor for

- ⚠️ **Every tutor in the deck finds a creature.** No enchantment tutor is left (Enlightened Tutor left), so Doubling Season, Parallel Lives and Cathars' Crusade are drawn, not found. Elesh Norn is the loop's third doubler and a creature, so every tutor but Natural Order (green creatures only; she is white) finds her: Worldly Tutor, Eladamri's Call or Chord of Calling for Norn with Emiel and the Watcher or Predator out is the loop. Worldly Tutor, Natural Order, Eladamri's Call, Chord of Calling, Finale of Devastation, Eldritch Evolution and Birthing Pod all take creatures.
- **Worldly Tutor** (any creature, to the top of the library): Kozilek's Predator or Eyeless Watcher once a doubler is out; Craterhoof Behemoth to finish; Eternal Witness to get a doubler or Natural Order back, or Reclamation Sage against a hate artifact or enchantment; Grand Abolisher against a counterspell deck; Genesis Hydra, to cast with infinite mana.
- **Natural Order** (sacrifice a green creature; a green creature onto the battlefield): Kozilek's Predator, Elvish Archdruid, Seedborn Muse, Dragonlord Dromoka (green and white, so a green creature card) or Craterhoof Behemoth on a wide board.
  - Not Eyeless Watcher (devoid, so colourless: not fetchable, nor a green creature to sacrifice) and not a white creature (Restoration Angel, Sunpearl Kirin, Grand Abolisher).
  - Sacrifice a spare green creature: Elvish Mystic, Fyndhorn Elves, Delighted Halfling, Wood Elves or an Avenger Plant. Eldrazi tokens are colourless; Soldiers and Humans are white.
- ⚠️ **Natural Order never fetches Genesis Hydra or Wildwood Scourge:** they enter with X = 0 and die.
- **Eladamri's Call** ({G}{W}, instant, any creature to hand): at an opponent's end step, so the piece is in hand for your turn (Eyeless Watcher, Kozilek's Predator, Eternal Witness, Reclamation Sage).
- **Chord of Calling** ({X}{G}{G}{G}, instant, convoke): a creature of mana value X or less onto the battlefield, so Eternal Witness, Reclamation Sage or Wood Elves (X = 3) or Eyeless Watcher or Kozilek's Predator (X = 4). Convoke taps your creatures, so it is cheap on a board of mana creatures; it is the instant-speed way to put a blink creature or a loop piece onto the battlefield at an opponent's end step.
- **Finale of Devastation** ({X}{G}{G}, sorcery): a creature of mana value X or less from the library or the graveyard onto the battlefield, so it also reanimates. X of 10 or more with the loop's mana is the same-turn kill (see "The loop").
- **Eldritch Evolution** ({1}{G}{G}, sorcery, sacrifice a creature): a creature with mana value up to 2 more than the sacrifice onto the battlefield, with its enters trigger. Sacrifice an Eldrazi token or a dork: a Spawn (value 0) finds a value 2 creature, Priest of Titania or Bloom Tender (value 2) finds Eyeless Watcher or Kozilek's Predator (value 4). Never Genesis Hydra or Wildwood Scourge.
- No tutor finds Overwhelming Stampede or an enchantment.

### Protecting the engine

- **Enchantments** (Doubling Season, Parallel Lives, Cathars' Crusade, Awakening Zone, Elven Chorus, Privileged Position) die to Boseiju-style effects, Austere Command and Nevinyrral's Disk. Heroic Intervention and Clever Concealment cover them; Privileged Position gives the others hexproof, so a targeted Disenchant cannot pick them (it can pick Privileged Position itself); Akroma's Will covers creatures only.
- **Destroy or damage sweeper:** Heroic Intervention, Akroma's Will (both modes with Emiel out) or Clever Concealment.
- **Exile, -X/-X or bounce sweeper** (Toxic Deluge, Farewell, an overloaded Cyclonic Rift): only Clever Concealment answers it, by phasing the nonland permanents you choose out until your next turn (lands stay, and it gives you no protection of your own). The Eldrazi Scions and Spawn are creatures and go too (sacrifice them for {C} in response, but that mana does not last).
- **Targeted removal on Emiel or a loop piece:** Privileged Position already out (hexproof for the others, no response needed), Heroic Intervention, Clever Concealment (phase out in response), Restoration Angel and Sunpearl Kirin, or Emiel's own {3} blink for any creature but himself.

### Interaction on opponents' turns

Keep {W} up from turn 3 (Path to Exile) and {1}{G} once the engine is out (Heroic Intervention, Worldly Tutor); Clever Concealment ({2}{W}{W}) needs four mana or creatures to tap for convoke. Cast protection with the removal still on the stack; Heroic Intervention lasts until end of turn only, and Clever Concealment's phase-out lasts until your next turn.

- ⚠️ **The one hole: a counterspell on the stack.** Grand Abolisher on your own turn answers it, and so does Dragonlord Dromoka once she is out (she cannot be countered herself); Emiel cast with Delighted Halfling's mana cannot be countered either.
  - The loops are creature spells and activated abilities, which Fierce Guardianship, Force of Negation and Swan Song cannot hit. Natural Order, Doubling Season, Parallel Lives and Overwhelming Stampede can be countered by every counterspell in the pool: cast a creature spell first, wait for the opponent to tap out, or cast them with Grand Abolisher out.

**Removal at instant speed**

- **Path to Exile** ({W}): exiles a creature; its controller may fetch a basic land onto the battlefield tapped. Best on the commander that runs the table or a creature worth more than their land.
- **Generous Gift** ({2}{W}): destroys any target permanent (its controller gets a 3/3 Elephant); for an enchantment or artifact engine or a planeswalker; on a creature prefer Path to Exile or Song of the Dryads.
- **Boseiju, Who Endures** (channel {1}{G}, an ability, so a counterspell cannot stop it): destroys an opponent's artifact, enchantment or nonbasic land; keep it in hand against Blood Moon, Aluren, Sanguine Bond, Exquisite Blood and Intruder Alarm.

**Removal on your own turn**

- **Song of the Dryads** ({2}{G}, Aura, sorcery speed): the permanent becomes a colourless Forest land and loses its other types and abilities. An opponent's creature still taps for {G}; if Song leaves, it comes back.
  - A counterspell stops it: cast it with Grand Abolisher out. Use it on a commander, a combo piece or an artifact engine.
- **Reclamation Sage** ({2}{G}, 2/1): destroys an artifact or enchantment as it enters, and every Emiel blink ({3}) is another: with spare mana it clears an opposing Propaganda, Ghostly Prison, Winter Orb, Static Orb or Aluren one blink at a time, and in the Watcher or Predator loop it clears them all. You choose the target (it is a "may"), so your own permanents stay.
- **Witch Enchanter** ({3}{W} creature): destroys an artifact or enchantment an opponent controls as it enters. Keep it in hand as a spell against a table with such a plan.
- **Darksteel Mutation** ({1}{W} Aura, sorcery speed): the creature becomes a 0/1 indestructible Insect artifact creature with no other abilities.
- **Ultima** ({3}{W}{W}, sorcery): destroy all artifacts and creatures, then end the turn. It is symmetric: Emiel, your mana creatures, Icetill Explorer, tokens, your rocks (Sol Ring, Talisman of Unity) and Birthing Pod die; The Mind Stone is indestructible and stays.
  - Enchantments, planeswalkers and ordinary lands stay (Doubling Season, Parallel Lives, Cathars' Crusade, Elven Chorus, Privileged Position, Elspeth, Castle Ardenvale, Gavony Township), so you rebuild first.
  - No combat, second main phase or end step follows, and it exiles everything else on the stack: attack first, cast it last in main phase 2.
  - It needs {W}{W}: the deck has 21 white sources and the green dorks make only {G}.
  - One-sided with Heroic Intervention ({1}{G}, 7 mana in all): everything you control survives. Clever Concealment ({2}{W}{W}, 9 mana in all before convoke) phases the artifacts and creatures you choose out, so they miss the wipe and return at your next turn. With Akroma's Will ({3}{W}) your creatures survive but your artifacts die.

**Protection**

- **Heroic Intervention** ({1}{G}): your permanents gain hexproof and indestructible. Answers targeted removal and every destroy or damage sweeper (Damn overloaded, Ruinous Ultimatum, Blasphemous Act); nothing against exile, -X/-X, bounce or sacrifice that does not target.
- **Akroma's Will** ({3}{W}): indestructible and protection from each colour beats a destroy or damage sweeper and coloured targeted removal. Its flying, vigilance and double strike mode is a finishing turn.
- **Clever Concealment** ({2}{W}{W}, instant, convoke): any number of target nonland permanents you control phase out until your next turn. Answers Cyclonic Rift overloaded, Toxic Deluge, Farewell and a destroy or damage sweeper, because phased-out permanents are treated as though they don't exist. Convoke lets your creatures tap to pay ({1} each, or one mana of their colour), so tap the ones that have already done their job. Phasing in is not entering, so no enters trigger replays when they return; lands are not targets, and it gives you no protection from anything.
- **Privileged Position** ({2}{G/W}{G/W}{G/W}, enchantment): other permanents you control have hexproof, so targeted removal cannot pick Emiel, a loop piece or Doubling Season, with no mana held up. It does nothing against a sweeper or an effect that does not target, and it can be removed itself.
- **Dragonlord Dromoka** ({4}{G}{W}, 5/7 flying, lifelink): can't be countered, and your opponents can't cast spells during your turn, so once she is out the combo turn cannot be answered with a spell. She is legendary, so Delighted Halfling's coloured mana pays for her.
- **Restoration Angel** ({3}{W}, flash) blinks a non-Angel, Emiel included: in response to removal or at an opponent's end step to replay an enters trigger.
- **Sunpearl Kirin** ({1}{W}, flash) returns a permanent you control to hand in response to removal on Emiel, Doubling Season or a loop piece; recast it (Emiel costs no tax from hand).
- **Grand Abolisher** ({W}{W}): on your turn it turns off every counterspell and instant-speed removal, mid-loop included. Cast it before the combo turn.
- **Sphere of Safety:** creatures can't attack you unless their controller pays {X} each, X being the enchantments you control. It does nothing against a combo. **Wall of Omens** (0/4 defender) holds the ground.

### Common mistakes

1. Casting the key noncreature spell (Natural Order, Doubling Season, Parallel Lives, Overwhelming Stampede) into open blue mana without Grand Abolisher. Make them cast a spell first, or play the creature piece.
2. Blinking Genesis Hydra or Wildwood Scourge (they return with no counters and die) or a token (gone for good). Blink Eternal Witness, Reclamation Sage, Wood Elves, Eyeless Watcher, Kozilek's Predator, Satyr Wayfinder, Wall of Omens or Tireless Tracker.
3. Starting the Watcher or Predator loop without Doubling Season or Parallel Lives: each loop loses {1} and ends.
4. Fetching Genesis Hydra, Wildwood Scourge or Eyeless Watcher with Natural Order (see "What to tutor for").
5. Paying Emiel's {G/W} for every Scion and Spawn when you need {G}{G}{G} for Craterhoof Behemoth.
6. Tapping creatures for mana the turn they enter. Eldrazi tokens can be sacrificed at once, but a creature that just entered, a blinked mana creature included, has summoning sickness and cannot use {T}.
7. Casting Ultima when ahead or without checking your board: it kills your dorks (Genesis Hydra and Wildwood Scourge are mana value 2 and 1 on the battlefield), Emiel and Mirri.
8. Starting a loop without protection for Emiel: keep Heroic Intervention or Clever Concealment up, or Privileged Position out.
9. Playing Boseiju or Witch Enchanter as a land against Blood Moon, Aluren, Sanguine Bond, Exquisite Blood, Propaganda or Winter Orb.
10. Searching into open black mana against Opposition Agent, or into Aven Mindcensor.
11. Keeping a hand of only Craterhoof Behemoth, Overwhelming Stampede and Cathars' Crusade: they finish a game the creatures have already started.
12. Looping with Guardian Project out and a small library: every blink of a nontoken creature with a new name draws a card.
13. Casting Eldritch Evolution with no creature you can spare: it needs a sacrifice, and the creature it finds is worth at most 2 more than the one you give up.

---

## Mana

35 land slots (34 lands and one modal double-faced card): Command Tower, Path of Ancestry, Exotic Orchard, Temple Garden, Sunpetal Grove, Fabled Passage, Evolving Wilds, Gavony Township, Boseiju Who Endures, Castle Ardenvale, Witch Enchanter // Witch-Blessed Meadow, Emergence Zone, 11 Forest and 12 Plains.

- **Sources:** 19 lands make {G} (11 Forests, Command Tower, Path of Ancestry, Exotic Orchard, Temple Garden, Sunpetal Grove, Fabled Passage, Evolving Wilds, Boseiju). 21 make {W} (12 Plains, Castle Ardenvale, Witch-Blessed Meadow and the same seven fixing lands).
- **Ramp on top (15):** twelve mana creatures (Elvish Mystic, Llanowar Elves, Fyndhorn Elves, Delighted Halfling, Paradise Druid, Birds of Paradise, Hardbristle Bandit, Topiary Lecturer, Bloom Tender, Faeburrow Elder, Priest of Titania, Elvish Archdruid) and three rocks.
  - Rocks: Sol Ring, The Mind Stone ({W} only) and Talisman of Unity ({G} or {W} for 1 damage to you).
- **Count both colours.** Emiel needs {W}{W}, Mirri {G}{W}, Ultima {3}{W}{W}, Craterhoof {5}{G}{G}{G}.
  - The green dorks make {G} only. White comes from lands, Birds, Paradise Druid, Hardbristle Bandit, Faeburrow Elder, The Mind Stone and Talisman of Unity, and from every creature once Elven Chorus is out.
  - Bloom Tender makes {W} only once a white permanent is out.
- **Tapped lands:** Path of Ancestry always; Sunpetal Grove and Castle Ardenvale unless you control the right land; Fabled Passage and Evolving Wilds (the fetched land is tapped); Temple Garden for 2 life or tapped.
- **Exotic Orchard** makes only colours an opponent's land could make, possibly none.
- **Emergence Zone** taps for {C}. {1}, {T}, sacrifice it: this turn you may cast spells as though they had flash, so Natural Order, Doubling Season or Overwhelming Stampede can be cast at an opponent's end step. It is the only card that gives other spells flash; Icetill Explorer replays it from the graveyard on a later turn.
- **Late-game lands:** Castle Ardenvale ({2}{W}{W}, {T}: a 1/1 Human) and Gavony Township ({2}{G}{W}, {T}: a +1/+1 counter on each creature).
- **Witch Enchanter // Witch-Blessed Meadow** is the 35th land slot: a land that taps for {W} and enters tapped unless you pay 3 life, or a creature ({3}{W}, 2/2) that destroys an opponent's artifact or enchantment as it enters and counts for Emiel's counter and Cathars' Crusade.

---

## Bracket and Rule 0

Bracket 3 under Wizards' 2026-12-14 Brackets update (Bracket 3, "Clash": up to three Game Changers, none from Permanent Fast Mana, no two-card combos). Tell the table before the game:

- **Game Changers:** three, Natural Order, Seedborn Muse and Worldly Tutor; none is Permanent Fast Mana. (Aura Shards, Enlightened Tutor and Teferi's Protection left the list for the cap.)
- **No two-card combo.** Commander Spellbook (refetched for this list, the file `code/data/spellbook/emiel.json` is stamped 2026-12-20, UTC) lists four included combos, each of three cards with the commander: Emiel plus Eyeless Watcher or Kozilek's Predator plus Parallel Lives or Doubling Season, making infinite colourless mana and creature tokens. The two-card combos of the earlier list (Emiel with Village Bell-Ringer, Emiel with Dionus) left with those cards.
- **Elven Chorus: a four-card combination this list cannot assemble.** Commander Spellbook lists Emiel, Elven Chorus, a creature that makes two or more tokens when it enters (Eyeless Watcher, Kozilek's Predator, Avenger of Zendikar) and a haste source as infinite mana of any colour. The haste must reach each new token, which needs a static haste effect; the deck has none (Craterhoof Behemoth gives the others trample and +X/+X, not haste; Finale of Devastation's haste reaches only the creatures there as it resolves). It is not a two-card combination in any case.
- **How it wins:** with Craterhoof Behemoth, Finale of Devastation or Overwhelming Stampede, after the loop or on a wide board.
- **Sweepers:** Ultima is the only one, cast only when behind or with protection.
- **Not in the deck:** extra turns and mass land destruction. Six tutors and Birthing Pod, all of them finding creatures (see "At a glance").

---

## Decklist by type (100)
**Commander (1).** Emiel the Blessed

**Lands (34).** Boseiju Who Endures, Castle Ardenvale, Command Tower, Emergence Zone, Evolving Wilds, Exotic Orchard, Fabled Passage, Gavony Township, Path of Ancestry, Sunpetal Grove, Temple Garden, 11 Forest, 12 Plains

**Creatures (36).** Avenger of Zendikar, Badgermole Cub, Birds of Paradise, Black Panther Wakandan King, Bloom Tender, Conclave Mentor, Craterhoof Behemoth, Delighted Halfling, Dragonlord Dromoka, Elesh Norn Mother of Machines, Elvish Archdruid, Elvish Mystic, Eternal Witness, Eyeless Watcher, Faeburrow Elder, Fyndhorn Elves, Genesis Hydra, Grand Abolisher, Hardbristle Bandit, Icetill Explorer, Kozilek's Predator, Llanowar Elves, Mirri Weatherlight Duelist, Paradise Druid, Priest of Titania, Reclamation Sage, Restoration Angel, Satyr Wayfinder, Seedborn Muse, Sunpearl Kirin, Tireless Tracker, Topiary Lecturer, Wall of Omens, Wildwood Scourge, Witch Enchanter // Witch-Blessed Meadow, Wood Elves

**Planeswalkers (1).** Elspeth Sun's Champion

**Enchantments (11).** Awakening Zone, Cathars' Crusade, Darksteel Mutation, Doubling Season, Elven Chorus, Guardian Project, Parallel Lives, Privileged Position, Song of the Dryads, Sphere of Safety, Sylvan Library

**Artifacts (4).** Birthing Pod, Sol Ring, Talisman of Unity, The Mind Stone

**Sorceries (5).** Eldritch Evolution, Finale of Devastation, Natural Order, Overwhelming Stampede, Ultima

**Instants (8).** Akroma's Will, Chord of Calling, Clever Concealment, Eladamri's Call, Generous Gift, Heroic Intervention, Path to Exile, Worldly Tutor

## Import list (100)

```
1 Akroma's Will
1 Avenger of Zendikar
1 Awakening Zone
1 Badgermole Cub
1 Birds of Paradise
1 Birthing Pod
1 Black Panther, Wakandan King
1 Bloom Tender
1 Boseiju, Who Endures
1 Castle Ardenvale
1 Cathars' Crusade
1 Chord of Calling
1 Clever Concealment
1 Command Tower
1 Conclave Mentor
1 Craterhoof Behemoth
1 Darksteel Mutation
1 Delighted Halfling
1 Doubling Season
1 Dragonlord Dromoka
1 Eladamri's Call
1 Eldritch Evolution
1 Elesh Norn, Mother of Machines
1 Elspeth, Sun's Champion
1 Elven Chorus
1 Elvish Archdruid
1 Elvish Mystic
1 Emergence Zone
1 Emiel the Blessed
1 Eternal Witness
1 Evolving Wilds
1 Exotic Orchard
1 Eyeless Watcher
1 Fabled Passage
1 Faeburrow Elder
1 Finale of Devastation
1 Fyndhorn Elves
1 Gavony Township
1 Generous Gift
1 Genesis Hydra
1 Grand Abolisher
1 Guardian Project
1 Hardbristle Bandit
1 Heroic Intervention
1 Icetill Explorer
1 Kozilek's Predator
1 Llanowar Elves
1 Mirri, Weatherlight Duelist
1 Natural Order
1 Overwhelming Stampede
1 Paradise Druid
1 Parallel Lives
1 Path of Ancestry
1 Path to Exile
1 Priest of Titania
1 Privileged Position
1 Reclamation Sage
1 Restoration Angel
1 Satyr Wayfinder
1 Seedborn Muse
1 Sol Ring
1 Song of the Dryads
1 Sphere of Safety
1 Sunpearl Kirin
1 Sunpetal Grove
1 Sylvan Library
1 Talisman of Unity
1 Temple Garden
1 The Mind Stone
1 Tireless Tracker
1 Topiary Lecturer
1 Ultima
1 Wall of Omens
1 Wildwood Scourge
1 Witch Enchanter // Witch-Blessed Meadow
1 Wood Elves
1 Worldly Tutor
11 Forest
12 Plains
```
