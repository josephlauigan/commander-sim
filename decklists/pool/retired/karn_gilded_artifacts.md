# Karn, Gilded Guardian — Artifacts, Blink and Mill

**Retired 2026-12-11 (JD).** The deck is dismantled in the four-deck reshuffle: the Karn, Gilded Guardian box became the Thraximundar deck (`decklists/JD/noctis_artifact_recursion.md`); 17 of its owned cards went into the Emiel, Scion and Tymna/Esior decks as replacements for proxies. This guide moved here from `decklists/JD/` on 2026-12-11. The `karn_gilded` key left the simulator and practice catalog the same day and stays only as a testkit seat of its card code and deck AI (`testkit::retired_decks`), seated with this guide's Import list, which is the deck's last list in `data/decks.json` order (name, identity and card order kept: the tests read it with `include_str!`, so editing or moving this file changes or breaks them). Findings: `documents/audit/retired/karn_gilded/FINDINGS.md`; plan file `data/plans/karn_gilded.toml` (`retired = true`).


A five-colour artifact deck that turns Karn's enters-the-battlefield draws into opposing library depletion.

---

## At a glance

> - **Commander:** Karn, Gilded Guardian ({2/W}{2/U}{2/B}{2/R}{2/G}, 5/5, WUBRG identity)
> - **Game Changers (11):** Consecrated Sphinx, Demonic Tutor, Enlightened Tutor, Force of Will, Imperial Seal, Mystical
>   Tutor, Orcish Bowmasters, Rhystic Study, Teferi's Protection, Underworld Breach, Vampiric Tutor
> - **The engine:** Karn draws a card per colour among your other artifacts. Blink and trigger doublers repeat it, and the
>   mill enchantments turn every draw into opposing mill.
> - **Key pieces:** 14 coloured artifacts, 5 blink effects and Phyrexian Metamorph (a copy of Karn), 2 trigger doublers,
>   4 mill engines, burst mill, and Laboratory Maniac with Jace, Wielder of Mysteries as self-deck outlets.
> - **Wins:** empty the opposing libraries and force a draw (Lines 1 and 2), win on your own empty library (Line 3, the
>   backup), or a storm turn with Brain Freeze (Line 4). Karn in combat is the last backup.
> - ⚠️ **Weak to:**
>   - counterspells on the finishing spell;
>   - removal and sweepers on Karn, the doublers, Bruvac and the outlets;
>   - artifact and enchantment removal;
>   - draw punishers (Sheoldred, Orcish Bowmasters, Smothering Tithe, Narset);
>   - stax and lock pieces (Blood Moon, Back to Basics, Rule of Law, Drannith Magistrate, Grand Abolisher);
>   - Opposition Agent and Aven Mindcensor against the tutors.

---

## Strategy

### The commander

**Karn, Gilded Guardian** ({2/W}{2/U}{2/B}{2/R}{2/G}, 5/5, Legendary Artifact Creature, Golem). *Vigilance, trample. When Karn
enters, draw a card for each color among other artifacts you control.*

- **Cost.** Each symbol is paid with its colour or {2}: five colours cost five mana, four six, three seven, two eight. Each
  cast from the command zone after the first costs {2} more.
- **The draw is the colours among your other artifacts, counted as the trigger resolves, up to five.** Karn does not count,
  and a second artifact of a counted colour adds nothing. Count before you cast him.
  - Colourless (no colour): Sol Ring, Arcane Signet, Coalition Relic, Thought Vessel, Lotus Petal, Conjurer's Closet.
  - White: Esper Sentinel, The Mind Stone, Gold-Forged Thopteryx (white and blue).
  - Blue: Iron Man, Baleful Strix (blue and black), Gold-Forged Thopteryx.
  - Black: The Soul Stone, Baleful Strix, Dread Tiller (black and green), The Reaper (black, red and green).
  - Red: The Fire Crystal, Cursed Mirror, The Reaper. Green: Birthing Pod, Dread Tiller, The Reaper.
  - Four colours alone: Breya, Etherium Shaper (white, blue, black, red); any green artifact makes five.
  - Five colours alone: Infinite Guideline Station and Reaper King. Gold-Forged Thopteryx with The Reaper is five.
  - With Leyline of the Guildpact out, every nonland permanent you control has all five colours, so any one other artifact
    (even Sol Ring) draws five.
- **Each doubler adds one trigger.** Elesh Norn, Mother of Machines doubles every enters trigger you control. Gandalf the
  White doubles those caused by a legendary permanent or an artifact entering, Karn included. Five draws become ten with
  one doubler and fifteen with both.
  - With Elesh Norn out, Baleful Strix draws two, Breya makes four Thopters, Skyclave Apparition exiles two permanents and
    Ranger-Captain of Eos searches twice.
  - Gandalf also gives legendary and artifact spells flash: Karn can land at an opponent's end step.
- **Blinking him draws again.** Ephemerate (and its rebound at the next upkeep), Restoration Angel, Teleportation Circle and
  Conjurer's Closet (at your end step), and The Mind Stone once harnessed ({5}{W}, {T}). The Fire Crystal gives your creatures
  haste, so he attacks the turn he lands.
- **Copying him draws five.** Phyrexian Metamorph ({3}{U/P}) enters as a copy of Karn while he is on the battlefield; the copy's
  enters trigger counts your other artifacts, and the original Karn is one of them, so it draws five whatever colours the rest
  of the board has. The legend rule then puts one Karn into the graveyard: keep the original, and the trigger still resolves.
  Elesh Norn and Gandalf double it (ten cards with one, fifteen with both), Gandalf gives it flash (an instant-speed draw five),
  Enlightened Tutor finds it, Birthing Pod fetches it from a three-drop, and Underworld Breach can escape it for another five.
  With Karn away it copies the best creature or artifact on the battlefield (your Consecrated Sphinx or Gold-Forged Thopteryx,
  an opposing bomb).
- **The command zone is your choice** when Karn would be exiled or put into hand, graveyard or library.
  - Blinking him yourself: say no (he has to leave and return to draw).
  - Bounced by an opponent (Cyclonic Rift): let him go to hand; a cast from hand has no tax.
  - Destroyed or exiled by an opponent: command zone; the next cast costs {2} more.
- **What protects him:** Gold-Forged Thopteryx gives each legendary permanent you control ward {2} (Karn, Bruvac, Elesh Norn,
  Gandalf, both Jaces, Teferi, Breya, Lotho, the Infinity Stones). Hexing Squelcher adds ward (pay 2 life), so a targeted
  spell must pay both. Ephemerate, Restoration Angel and Teferi's Protection save him from removal (see "Protecting the
  engine").
- **He is also a body:** a 5/5 that attacks and still blocks. Iron Man puts a +1/+1 counter on a target creature for every
  card you draw.

### The packages

66 noncommander spells and 33 lands.

- **Karn's colour supply (14 coloured artifacts).** Baleful Strix, Birthing Pod, Breya, Cursed Mirror, Dread Tiller, Esper
  Sentinel, Gold-Forged Thopteryx, Infinite Guideline Station, Iron Man, Reaper King, The Fire Crystal, The Mind Stone,
  The Reaper and The Soul Stone.
  - Leyline of the Guildpact turns any artifact into all five colours.
  - Infinite Guideline Station makes a tapped 2/2 Robot artifact creature per multicoloured permanent you control when it
    enters (Karn counts; with Leyline every nonland permanent does).
  - Reaper King gives the other Scarecrows (Dread Tiller, The Reaper) +1/+1 and destroys a target permanent whenever another
    Scarecrow enters.
- **Blink (5).** Ephemerate, Restoration Angel, Teleportation Circle, Conjurer's Closet and The Mind Stone. Phyrexian Metamorph
  adds a sixth way to enter Karn again by copying him.
- **Trigger doublers (2).** Gandalf the White and Elesh Norn, Mother of Machines (which also stops opposing enters triggers).
- **Draw-to-mill engines (4).** Psychic Corrosion (every opponent), Sphinx's Tutelage and Teferi's Tutelage (one target
  opponent each) mill two per draw; Bruvac the Grandiloquent doubles every opposing mill.
  - Sphinx's Tutelage repeats when the milled pair are nonlands sharing a colour; Teferi's Tutelage loots on entry.
- **Draw spells that feed them.** Brainstorm (three for {U}), Visions of Beyond, Stroke of Genius, Baleful Strix, Rhystic
  Study, Consecrated Sphinx (whenever an opponent draws, you may draw two), Iron Man, Jace, Wielder of Mysteries (+1 mills
  two and draws one) and Jace, the Mind Sculptor.
  - Visions of Beyond draws three when any graveyard holds twenty cards (otherwise one); the mill fills the opponents'.
- **Jace, the Mind Sculptor (1)** ({2}{U}{U}, loyalty 3). +2: look at the top card of target player's library; you may bottom
  it (aim it at yourself to set up your draw, at an opponent to deny theirs; five in a row reach the -12). 0: draw three, then
  put two cards from hand on top. -1: return target creature to its owner's hand (a bounce, not removal). -12: exile target
  player's library, then they shuffle their hand into it.
  - **The 0 is a Brainstorm every turn:** three triggers of each engine. Psychic Corrosion mills every opponent six per
    activation (twelve with Bruvac); each Tutelage mills one target six (twelve); Iron Man triggers three times. Your library
    shrinks by one net card per activation.
  - **He is not an artifact:** no colour for Karn and no enters trigger for a doubler or blink to repeat. Thopteryx gives him
    ward {2}; Gandalf lets you cast him at an end step. Two blue sources and two more mana cast him.
- **Burst mill (3).** Maddening Cacophony (each opponent mills eight, or half their library rounded up when kicked), Overture
  from Jidoor, Aristocratic Capital ({4}{U}{U}, one opponent mills half their library rounded down) and Brain Freeze (three
  per storm copy).
- **Forcing the draw (2).** An empty library loses only when its owner must draw. Gleaming Splendor ({2}{W}: two target
  players each draw; a Treasure when an opponent draws a second card in a turn) and Stroke of Genius (the target draws X).
- **Self-deck outlets and backup (3).** Laboratory Maniac and Jace, Wielder of Mysteries win when you would draw from an
  empty library; Demonic Consultation empties your library. Keep an outlet protected before committing to draws that would
  empty your own library.
- **Graveyard and storm (3).** Underworld Breach, Brain Freeze and Lotus Petal.
- **Tutors (6) and searchers.** Demonic Tutor, Vampiric Tutor, Imperial Seal, Enlightened Tutor, Mystical Tutor and
  Ringsight; Ranger-Captain of Eos finds a creature with mana value 1 or less (Esper Sentinel or Yoshimaru); Birthing Pod
  turns a creature into one of mana value one higher.
- **Protection and counters (10).** Force of Will, Counterspell, An Offer You Can't Refuse (the three true counterspells),
  Teferi, Time Raveler, Teferi's Protection, Akroma's Will, Hexing Squelcher, Ranger-Captain of Eos, Gold-Forged Thopteryx
  (ward) and Mistrise Village (the land).
  - Hexing Squelcher ({1}{R}, 2/2) cannot be countered. While it is out, every spell you cast cannot be countered and each of
    your other creatures (Karn, Bruvac, Elesh Norn, Gandalf, Laboratory Maniac) has ward (pay 2 life).
  - ⚠️ **It is a creature,** so a sweeper or a removal spell that pays the life answers it.
- **Removal (9).** Swords to Plowshares, Path to Exile, Skyclave Apparition, Anguished Unmaking, Wrath of God, Orcish
  Bowmasters, The Reaper, Dread Tiller and Breya.
- **Disruption (3).** Rhystic Study, Esper Sentinel and Lotho, Corrupt Shirriff.
- **Artifact mana (8).** Sol Ring, Arcane Signet, Coalition Relic, Thought Vessel, Lotus Petal (one burst of mana), The Mind
  Stone, The Soul Stone and Cursed Mirror. Thought Vessel and Reliquary Tower remove your maximum hand size, which matters when
  a blink draws at the end step.

### How the deck wins

Four lines and a combat backup. Lines 1 and 2 empty the opponents' libraries; Line 3 wins on your own empty library; Line 4
is a storm turn that empties them in one burst.

#### Line 1: Karn and the mill engines

- **Count the mill before the draw.** Karn with five colours is five draws: with Psychic Corrosion, Sphinx's Tutelage and
  Bruvac out, that is 20 cards from every opponent and 20 more aimed where you choose (more when Sphinx's Tutelage repeats).
  With one doubler (ten draws) it is 40 and 40; with both (fifteen draws) 60 and 60.
- **Count each opponent's library:** 99 minus the seven in the opening hand, minus cards drawn, milled or exiled since.
- **Your own library falls with every draw** (Consecrated Sphinx's too; Karn with both doublers draws fifteen). Stop at what
  you can afford, or have an outlet in play (Line 3).

> **The order of the turn**
>
> 1. Engines first: Psychic Corrosion, a Tutelage, then Bruvac. A draw before them mills nothing.
> 2. A protection piece next: Teferi, Time Raveler, or Force of Will, Counterspell or An Offer You Can't Refuse mana up.
> 3. Then the draw: Karn with the colours counted, a blink on Karn, Brainstorm, Jace, the Mind Sculptor's 0, Visions of
>    Beyond or Stroke of Genius.

#### Line 2: Bruvac and kicked Maddening Cacophony

1. Bruvac ({2}{U}) on the battlefield, protected (Thopteryx gives it ward {2}).
2. Teferi, Time Raveler out, or counter mana up.
3. Maddening Cacophony kicked ({1}{U} plus {3}{U}: six mana including {U}{U}). Each opponent mills half their library rounded
   up, Bruvac doubles it, and that is each opponent's whole library. If Bruvac is removed in response, each library loses only
   half.
4. Make each emptied opponent draw before they can answer. Gleaming Splendor on the battlefield ({2}{W}) hits two opponents;
   Stroke of Genius ({X}{2}{U}) with X of 1 hits one. A player who draws from an empty library loses at the next
   state-based check, and any opponent you do not reach loses at their next draw step.

- **One opponent only:** Overture from Jidoor ({4}{U}{U}) with Bruvac empties an even-sized library and leaves one card in an
  odd-sized one. After Overture the land can be played from exile.
- ⚠️ **Chulane and Zur hold Thassa's Oracle** (Chulane also holds Laboratory Maniac): with an empty library it wins for them.
  Empty the library and force the draw in the same turn, with Teferi, Time Raveler out so they cannot cast at instant speed.

#### Line 3: Your own empty library (the backup)

Demonic Consultation is the only card that exiles your library, so the two-card wins are Consultation with Laboratory Maniac
and Consultation with Jace, Wielder of Mysteries. Have the outlet on the battlefield and protection ready:

1. Demonic Consultation ({B}), naming a card that is not in your deck. Never a basic land: the list has ten, and a basic name
   stops the exile at its first copy after the top six.
2. Draw one card: Brainstorm ({U}), Visions of Beyond ({U}), Stroke of Genius on yourself (X of 1, four mana), the +1 of
   Jace, Wielder of Mysteries, the 0 of Jace, the Mind Sculptor (the first of its three draws wins), or your draw step. All
   are instants except the two Jaces, so with the Maniac out the exile and the draw can both be cast at the end of an
   opponent's turn.
3. If the outlet is removed in response to Consultation, name Island, or the basic with the most copies left in your library,
   instead. It is still a gamble: the top six cards are exiled first and the named card may be among them.

- **Protect the outlet first:** hold Teferi, Time Raveler, Force of Will, Counterspell or An Offer You Can't Refuse (on the
  removal aimed at the outlet), or have Hexing Squelcher out (the exile cannot be countered, and the outlet has ward). The
  outlet must survive until the draw.
- **It is a finish.** Cast it only with the draw ready: the library is gone either way and your mill engines get no more draws.
  It works at any library size, so it is the line when Line 2 is not available.

#### Line 4: The storm turn with Underworld Breach

Underworld Breach ({1}{R}) gives each nonland card in your graveyard escape (its mana cost plus exiling three other graveyard
cards), and it is sacrificed at the beginning of the end step.

- **Build storm with cheap spells, finish with Brain Freeze.** Escape Lotus Petal ({0}), Brainstorm and Visions of Beyond
  (each draw mills with the engines out) and Vampiric Tutor, then Brain Freeze ({1}{U}): it copies for each spell cast before
  it this turn, and each copy mills three (six with Bruvac) from a target you choose.
- **Count the graveyard first.** Each escape exiles three other cards and an escaped instant or sorcery returns to the
  graveyard: eight cards pay for two escapes, fourteen for four.
- ⚠️ **Rule of Law or Eidolon of Rhetoric (one spell each turn) and Drannith Magistrate (no spells from the graveyard) shut
  the line off.**

#### Combat: the backup

Karn attacks as a 5/5 with vigilance and trample; Iron Man, The Fire Crystal (haste) and Reaper King (6/6) make the creatures
larger. Use it as pressure while the engines are set up and when counters stop the spells.

### Game plan

- **Turns 1-3:** play untapped lands and artifact mana first: Sol Ring, Arcane Signet, Thought Vessel, The Mind Stone ({1}{W}),
  The Soul Stone ({1}{B}). Esper Sentinel, Baleful Strix and Gold-Forged Thopteryx are cheap artifacts that colour Karn's draw;
  Yoshimaru is a one-drop and Hexing Squelcher ({1}{R}) a turn-2 protection piece. Turn 3 is the first engine: Psychic
  Corrosion, a Tutelage, Rhystic Study or Teferi, Time Raveler; otherwise hold Counterspell mana.
- **Turns 4-6:** Karn when you can count at least three colours. Elesh Norn and Gandalf come first when you have the mana and
  a protection piece. Bruvac before any mill. Cast the flash cards (Restoration Angel, Orcish Bowmasters) and, once the
  engines are out, Brainstorm and Visions of Beyond at an opponent's end step, or in response to removal on Karn.
- **Turn 7 and later:** pick a line. Line 2 when Bruvac is out and six mana is free, Line 1 when the colour count and the
  doublers are in place, Line 3 when an outlet is on the battlefield, protected, with a draw ready. Force the draw on the
  same turn you empty a library.
- **Hold up or go.** Go when Teferi, Time Raveler is out or the table is tapped low. Hold when open blue mana could counter the
  finishing spell and you have no Teferi or counter of your own.

> **Sequencing rules**
>
> - Engines before draws. Bruvac before any mill spell.
> - Teferi, Time Raveler or a counter before the finishing spell.
> - Count the colours before Karn and the library before a mill.
> - The outlet (Laboratory Maniac or Jace, Wielder of Mysteries) and a protection piece before Demonic Consultation.
> - No tutoring into Opposition Agent (see "What to tutor for").

### Mulligans

The first mulligan is free (nothing on the bottom); after that, London. Karn is never in the hand.

- **Seven cards, keep:** 2-5 lands (Sol Ring, Arcane Signet, Coalition Relic, The Mind Stone, The Soul Stone and Thought
  Vessel count as half a land), {U} and {W} within reach (Command Tower, City of Brass, Mana Confluence, Glacial Fortress, Sea
  of Clouds, Raffine's Tower and Spara's Headquarters make both), and one play: an engine, a cheap artifact creature, a tutor
  or a draw spell.
- **Leyline of the Guildpact in the opening hand:** it starts on the battlefield and every land taps for every colour. Keep it
  with two lands and a play.
- **Six or five cards:** 2-4 lands with a blue source and two plays costing three or less. **Four cards:** keep.
- ❌ **Ship:** 0 or 1 land, 6 or more lands, no source of {U} or {W}, only payoffs (Maddening Cacophony, Brain Freeze,
  Laboratory Maniac, Demonic Consultation, Underworld Breach), or only five- and six-drops (Consecrated Sphinx, Elesh Norn,
  Gandalf).
- **Bottom first:** Demonic Consultation (no use without the outlet), Underworld Breach, Brain Freeze, Wrath of God, then the
  six-drops.
- ⚠️ **Force of Will is free only with another blue card in hand.** Keep a blue card with it.

Sample hands:

- ✅ **Keep:** Island, Underground River, Command Tower, Sol Ring, Rhystic Study, Baleful Strix, Swords to Plowshares.
- ✅ **Keep:** Leyline of the Guildpact, Island, Plains, Esper Sentinel, Thought Vessel, Psychic Corrosion, Counterspell.
- ✅ **Keep:** Plains, Glacial Fortress, Flooded Strand, Arcane Signet, Gold-Forged Thopteryx, Brainstorm, Demonic Tutor.
- ✅ **Keep:** Island, Mana Confluence, Sol Ring, Bruvac the Grandiloquent, Orcish Bowmasters, Force of Will, Mystical Tutor
  (Sol Ring makes Bruvac a turn-2 play; Force of Will has a blue card to pitch).
- ❌ **Ship:** Command Tower, Flooded Strand, Brain Freeze, Maddening Cacophony, Laboratory Maniac, Underworld Breach, Demonic
  Consultation (two lands, only payoffs).
- ❌ **Ship:** Island, Plains, Glacial Fortress, Underground River, Consecrated Sphinx, Elesh Norn, Gandalf the White (no play
  before turn 5).

### What to tutor for

Enlightened Tutor finds an artifact or enchantment and Mystical Tutor an instant or sorcery. Vampiric Tutor and Imperial Seal
put any card on top (Karn's trigger, Brainstorm or your draw step draws it) and Demonic Tutor puts it in hand. Tutor for what
the board lacks, not to assemble a departed win line.

- **No engine on the battlefield:** Psychic Corrosion or Rhystic Study (Enlightened Tutor).
- **Karn has fewer than three colours:** Leyline of the Guildpact or Infinite Guideline Station (Enlightened Tutor), or Breya
  or Reaper King (Demonic Tutor).
- **Karn is out and must come back:** Ephemerate (Mystical Tutor), Teleportation Circle or Conjurer's Closet (Enlightened
  Tutor), Restoration Angel (Demonic Tutor, Vampiric Tutor, Imperial Seal).
- **Engines out, libraries full:** Bruvac (Demonic Tutor, Vampiric Tutor, Imperial Seal), then Maddening Cacophony (Mystical
  Tutor).
- **A library is empty or nearly:** Gleaming Splendor (Enlightened Tutor) or Stroke of Genius (Mystical Tutor).
- **The table holds counters:** Teferi, Time Raveler (Demonic Tutor, Vampiric Tutor, Imperial Seal) or Force of Will (Mystical
  Tutor).
- **A sweeper or Cyclonic Rift is coming:** Teferi's Protection (Mystical Tutor).
- **An opposing graveyard near twenty cards:** Visions of Beyond (Mystical Tutor).
- **The backup line:** Laboratory Maniac, then protection, then Demonic Consultation.
- **Ranger-Captain of Eos** finds Esper Sentinel (a white artifact for Karn's draw) or Yoshimaru, whom Birthing Pod turns into
  Hexing Squelcher.
- **Ringsight** finds any coloured card while Karn is out (any legendary creature with Leyline); otherwise a card sharing a
  colour with a legendary creature you control. It cannot find a land or a colourless artifact.
- **Birthing Pod** ({1}{G/P}, sorcery speed) sacrifices a creature for one of mana value one higher, with no cast to counter:
  Yoshimaru to Thopteryx, Bowmasters or Hexing Squelcher; a two-drop to Bruvac or Laboratory Maniac; a three-drop to
  Phyrexian Metamorph; Restoration Angel to Elesh Norn or Gandalf.
- ⚠️ **Opposition Agent on the table:** no searching and no fetchlands (Arid Mesa, Flooded Strand, Marsh Flats, Polluted Delta,
  Wooded Foothills): it exiles each card you find and its controller may play it. Kill it first (Swords, Path, Skyclave
  Apparition).
- ⚠️ **Aven Mindcensor on the table:** every search sees only the top four cards. Tutor only when the card is likely there, or
  kill it (Orcish Bowmasters's ping does).

### Protecting the engine

- **Creature removal on Karn, Elesh Norn, Gandalf, Bruvac or Laboratory Maniac.**
  - Ephemerate or Restoration Angel in response saves Karn and draws again.
  - Hexing Squelcher (ward, pay 2 life) and Thopteryx (ward {2}) tax a targeted spell or ability.
  - Teferi's Protection phases out every permanent you control.
  - Force of Will and Counterspell stop the spell; An Offer You Can't Refuse stops a noncreature one (removal, bounce,
    sweeper) at the cost of two Treasures for its controller.
- **Creature sweepers** (Damnation, Supreme Verdict, Toxic Deluge, Blasphemous Act, Damn, The Meathook Massacre). Teferi's
  Protection phases your permanents out. Akroma's Will stops destroy effects and damage, not -X/-X (Toxic Deluge, The Meathook
  Massacre). The mill engines (enchantments) and the rocks survive.
- **Your own Wrath of God** destroys Karn, Elesh Norn, Gandalf, Bruvac and your outlets: cast it only when behind. To keep
  your board, Ephemerate Karn first, or Teferi's Protection first (tap the mana for both spells before, since phased-out
  lands cannot be tapped).
- **Cyclonic Rift** (overloaded, {6}{U}, returns every nonland permanent you control). Counter it (Force of Will,
  Counterspell, An Offer You Can't Refuse) or answer with Teferi's Protection. Let Karn go to your hand, not the command zone.
- **Artifact and enchantment removal:** Vandalblast overloaded ({4}{R}), Abrade, Reclamation Sage, Aura Shards, Boseiju, Aura
  of Silence (your artifact and enchantment spells cost {2} more; it can be sacrificed to destroy one). The Mind Stone and The Soul Stone are indestructible. Keep
  two mill engines in play rather than one, with Bruvac as the multiplier.
- **Their enters triggers.** Elesh Norn, Mother of Machines turns off Craterhoof Behemoth, Peregrine Drake, Reclamation Sage,
  Aura Shards, Impact Tremors, Purphoros, Terror of the Peaks, Miirym's copy, Gray Merchant of Asphodel and their Orcish
  Bowmasters ping.
- **Draw punishers:** Sheoldred, the Apocalypse (you lose 2 life per card), Orcish Bowmasters (1 damage per extra card),
  Smothering Tithe (a Treasure unless you pay {2} per card) and Narset, Parter of Veils (you draw one card per turn). Kill
  them before Karn's trigger; Skyclave Apparition or Anguished Unmaking answers Narset, or Karn attacks her.
- **Draw taxes on your spells:** Rhystic Study (pay {1}) and Mystic Remora (noncreature spells, pay {4}). Their draws feed
  Consecrated Sphinx (you draw two for each) and your Orcish Bowmasters.
- **Grand Abolisher** (on their turn you cast no spells and activate no abilities of artifacts, creatures or enchantments) and **Drannith Magistrate** (spells only from hand: no
  Karn from the command zone, Ephemerate rebound or escape). Kill them on your turn.

### Interaction on opponents' turns

- **Counters:** Force of Will ({3}{U}{U}, or pay 1 life and exile a blue card; not with Exquisite Blood out), Counterspell
  ({U}{U}) and An Offer You Can't Refuse ({U}: a noncreature spell; its controller creates two Treasures).
  - **The Offer answers** a counterspell aimed at your finisher, Cyclonic Rift, Commandeer, a sweeper (not Supreme Verdict,
    which cannot be countered), a lock piece (Rule of Law, Blood Moon, Winter Orb, Back to Basics) or a combo piece (Basalt
    Monolith, Isochron Scepter, a tutor). Hold it for the spell that matters.
  - ⚠️ **It is wrong** against a creature spell (Craterhoof Behemoth, Hullbreaker Horror), an ability, or a player whose engine
    wants Treasures (Kinnan doubles the mana from a Treasure; Urza taps each for {U}).
  - With Hexing Squelcher out your spells, the Offer included, cannot be countered: use it on what Squelcher does not stop.
    With Teferi, Time Raveler out opponents cannot respond on your turn, so the Offer is for their turn.
- **Swords to Plowshares** ({W}) and **Path to Exile** ({W}): exile a creature (Sheoldred, Opposition Agent, Krenko, Grand
  Abolisher, a combo creature in response); the controller gains life (Swords) or fetches a land (Path). **Anguished Unmaking** ({1}{W}{B}): a nonland permanent, lose 3 life (Exquisite
  Blood, Narset, Smothering Tithe, Blood Moon, an artifact); aimed at Exquisite Blood, it is exiled before the life is lost.
- **Akroma's Will** ({3}{W}): with Karn out choose both modes (flying, vigilance and double strike; lifelink,
  indestructible and protection from each colour): a combat swing or a destroy or damage sweeper.
- **Teferi's Protection** ({2}{W}): your life total cannot change, you gain protection from everything, your permanents phase
  out until your next turn, and it is exiled: a sweeper, Cyclonic Rift or a lethal swing.
- **Flash:** Restoration Angel ({3}{W}), Ephemerate ({W}), Gandalf the White ({3}{W}{W}) and Orcish Bowmasters ({1}{B}: 1
  damage to any target, amass Orcs 1, and a ping when an opponent draws outside their draw step).
- **End-step plays:** Brainstorm, Visions of Beyond, Stroke of Genius, and the tutors Vampiric Tutor ({B}, lose 2 life),
  Mystical Tutor ({U}) and Enlightened Tutor ({W}), so a tutored card is on top for your draw.
- **Ranger-Captain of Eos** (sacrifice): opponents cannot cast noncreature spells this turn (not creature spells or
  abilities). **Mistrise Village** ({U}, {T}): your next spell this turn cannot be countered.
- **Teferi, Time Raveler:** opponents can cast spells only at sorcery timing, so they can never respond to your spell. He
  answers what Hexing Squelcher does not stop (Commandeer, which takes a spell without countering it; Cyclonic Rift; a flash
  creature). His -3 returns an artifact, creature or enchantment (Blood Moon, Aluren) to hand and draws a card; it cannot take
  a planeswalker such as Narset.

### Common mistakes

1. Casting Karn with fewer than three colours among your other artifacts. Count first.
2. Drawing before the mill engines or Bruvac are on the battlefield.
3. Casting the finishing spell into open counters with no Teferi, Time Raveler or counter of your own.
4. Emptying a library and not forcing the draw the same turn, especially against Chulane and Zur (Thassa's Oracle).
5. Casting Demonic Consultation with no Laboratory Maniac or Jace, Wielder of Mysteries in play, or with no draw ready.
6. Drawing until your own library is a few cards.
7. Putting Karn into the command zone when you blink him yourself.
8. Tutoring or fetching under Opposition Agent.
9. Casting Wrath of God and losing your own engine pieces.
10. Paying life with Exquisite Blood on the table (Edgar Markov).
11. Drawing into Sheoldred, Narset, Smothering Tithe or an opposing Bowmasters without removing it first.
12. Playing Jidoor, Aristocratic Capital as a land when you want its Overture.
13. Casting Maddening Cacophony before Bruvac is on the battlefield: it mills only half.
14. Starting Underworld Breach with a small graveyard.
15. Putting every artifact into Vandalblast, or 23 nonbasic lands into Blood Moon, with no plan for coloured mana (Krenko,
    Prosper).
16. Milling a Yawgmoth player over several turns with Reanimate and Animate Dead on their side.

---

## Mana

33 lands. Leyline gives every land every basic land type, so each taps for every colour while it is out, but the five-colour lands, fetchlands and basics must cast spells without it.

- **Coloured sources** (every land that taps for the colour; a fetchland counts for each colour it can find): white 20, blue
  22, black 18, red 14, green 12 of 33. Red and green are the splash colours; blue and white carry the early plays.
- **Ten basics** (4 Island, 3 Plains, 2 Swamp, 1 Mountain) are fetchland targets and the lands that survive Blood Moon.
  Raffine's Tower, Savai Triome, Spara's Headquarters and Zagoth Triome have basic land types, so fetchlands find them: Arid
  Mesa 7 targets, Flooded Strand 11, Marsh Flats 9, Polluted Delta 10, Wooded Foothills 4.
- **Tapped lands.** Always: Raffine's Tower, Savai Triome, Spara's Headquarters, Zagoth Triome, Path of Ancestry and Jidoor.
  - Glacial Fortress is untapped with a Plains or an Island; Mistrise Village with a Mountain or a Forest (the Mountain, Savai
    Triome, Spara's Headquarters, Zagoth Triome, or any land under Leyline).
  - Luxury Suite and Sea of Clouds are untapped only with two or more opponents: tapped in 1v1.
- **Life.** The painlands (Battlefield Forge, Caves of Koilos, Underground River) tap for {C} free and for a colour at 1
  damage. Mana Confluence costs 1 life and City of Brass 1 damage per tap. Spire of Industry taps for {C} free and for any colour at
  1 life only while you control an artifact.
- **Jidoor** enters tapped and taps for {U}; casting Overture first exiles it with permission to play the land later.

---

## Bracket and Rule 0

Disclose the 11 Game Changers, Bruvac with kicked Maddening Cacophony, the graveyard/storm package, the empty-library win
replacements and the self-deck backup with Demonic Consultation.

---

## Decklist by type (100)

**Commander (1).** Karn, Gilded Guardian

**Creatures (21).** Baleful Strix, Breya, Etherium Shaper, Bruvac the Grandiloquent, Consecrated Sphinx, Dread Tiller, Elesh Norn, Mother of Machines, Esper Sentinel, Gandalf the White, Gold-Forged Thopteryx, Hexing Squelcher, Iron Man, Armored Avenger, Laboratory Maniac, Lotho, Corrupt Shirriff, Orcish Bowmasters, Phyrexian Metamorph, Ranger-Captain of Eos, Reaper King, Restoration Angel, Skyclave Apparition, The Reaper, King No More, Yoshimaru, Ever Faithful

**Enchantments (8).** Gleaming Splendor, Leyline of the Guildpact, Psychic Corrosion, Rhystic Study, Sphinx's Tutelage, Teferi's Tutelage, Teleportation Circle, Underworld Breach

**Artifacts (12).** Arcane Signet, Birthing Pod, Coalition Relic, Conjurer's Closet, Cursed Mirror, Infinite Guideline Station, Lotus Petal, Sol Ring, The Fire Crystal, The Mind Stone, The Soul Stone, Thought Vessel

**Instants (17).** Akroma's Will, An Offer You Can't Refuse, Anguished Unmaking, Brain Freeze, Brainstorm, Counterspell, Demonic Consultation, Enlightened Tutor, Ephemerate, Force of Will, Mystical Tutor, Path to Exile, Stroke of Genius, Swords to Plowshares, Teferi's Protection, Vampiric Tutor, Visions of Beyond

**Sorceries (5).** Demonic Tutor, Imperial Seal, Maddening Cacophony, Ringsight, Wrath of God

**Planeswalkers (3).** Jace, Wielder of Mysteries, Jace, the Mind Sculptor, Teferi, Time Raveler

**Lands (33).** Arid Mesa, Battlefield Forge, Caves of Koilos, City of Brass, Command Tower, Flooded Strand, Glacial Fortress, Jidoor, Aristocratic Capital // Overture, Luxury Suite, Mana Confluence, Marsh Flats, Mistrise Village, Path of Ancestry, Polluted Delta, Raffine's Tower, Reliquary Tower, Savai Triome, Sea of Clouds, Spara's Headquarters, Spire of Industry, Underground River, Wooded Foothills, Zagoth Triome, 4 Island, 1 Mountain, 3 Plains, 2 Swamp

## Import list (100)

```
1 Akroma's Will
1 An Offer You Can't Refuse
1 Anguished Unmaking
1 Arcane Signet
1 Arid Mesa
1 Baleful Strix
1 Battlefield Forge
1 Birthing Pod
1 Brain Freeze
1 Brainstorm
1 Breya, Etherium Shaper
1 Bruvac the Grandiloquent
1 Caves of Koilos
1 City of Brass
1 Coalition Relic
1 Command Tower
1 Conjurer's Closet
1 Consecrated Sphinx
1 Counterspell
1 Cursed Mirror
1 Demonic Consultation
1 Demonic Tutor
1 Dread Tiller
1 Elesh Norn, Mother of Machines
1 Enlightened Tutor
1 Ephemerate
1 Esper Sentinel
1 Flooded Strand
1 Force of Will
1 Gandalf the White
1 Glacial Fortress
1 Gleaming Splendor
1 Gold-Forged Thopteryx
1 Hexing Squelcher
1 Imperial Seal
1 Infinite Guideline Station
1 Iron Man, Armored Avenger
4 Island
1 Jace, Wielder of Mysteries
1 Jace, the Mind Sculptor
1 Jidoor, Aristocratic Capital // Overture
1 Karn, Gilded Guardian
1 Laboratory Maniac
1 Leyline of the Guildpact
1 Lotho, Corrupt Shirriff
1 Lotus Petal
1 Luxury Suite
1 Maddening Cacophony
1 Mana Confluence
1 Marsh Flats
1 Mistrise Village
1 Mountain
1 Mystical Tutor
1 Orcish Bowmasters
1 Path of Ancestry
1 Path to Exile
1 Phyrexian Metamorph
3 Plains
1 Polluted Delta
1 Psychic Corrosion
1 Raffine's Tower
1 Ranger-Captain of Eos
1 Reaper King
1 Reliquary Tower
1 Restoration Angel
1 Rhystic Study
1 Ringsight
1 Savai Triome
1 Sea of Clouds
1 Skyclave Apparition
1 Sol Ring
1 Spara's Headquarters
1 Sphinx's Tutelage
1 Spire of Industry
1 Stroke of Genius
2 Swamp
1 Swords to Plowshares
1 Teferi's Protection
1 Teferi's Tutelage
1 Teferi, Time Raveler
1 Teleportation Circle
1 The Fire Crystal
1 The Mind Stone
1 The Reaper, King No More
1 The Soul Stone
1 Thought Vessel
1 Underground River
1 Underworld Breach
1 Vampiric Tutor
1 Visions of Beyond
1 Wooded Foothills
1 Wrath of God
1 Yoshimaru, Ever Faithful
1 Zagoth Triome
```
