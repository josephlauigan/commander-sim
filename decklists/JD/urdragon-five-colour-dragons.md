# The Ur-Dragon — Five-Colour Dragons (High Bracket 4)

A five-colour Dragon deck using combat, enters-the-battlefield damage and Treasure-to-Dragon replacement triggers.

| | |
|---|---|
| **Commander** | The Ur-Dragon ({4}{W}{U}{B}{R}{G}, 10/10 flier); all five colours. Eminence: other Dragon spells you cast cost {1} less while it is in the command zone or on the battlefield |
| **Bracket** | 4: 9 Game Changers and a mandatory Dragon-token loop. Played against Tier 5 (High Bracket 4) |
| **Simulator** | Deck key `urdragon`, tier T5; findings in `audit/urdragon/FINDINGS.md`, history in `decklists/CHANGELOG.md`; plan file `data/plans/urdragon.toml`. No sims yet |
| **Buys** | None: every card not owned is proxied |

### The commander

**The Ur-Dragon** ({4}{W}{U}{B}{R}{G}, 10/10). *Eminence — as long as it is in the command zone or on the
battlefield, other Dragon spells you cast cost {1} less. Flying. Whenever one or more Dragons you control attack, draw
that many cards, then you may put a permanent card from your hand onto the battlefield.*

What it does once it attacks:
- **Draws and cheats.** Each attacking Dragon is a card, and you may drop a permanent from the new hand onto the
  battlefield: a seven-drop or bigger (Old Gnawbone, Morophon, Summon: Bahamut), an engine, or Doubling Season.
  Tiamat only fetches Dragons if you cast it, so don't drop it.
- **Commander damage.** It is a 10/10 flier: two hits kill an opponent.
- **Extra combats.** **Combat Celebrant** exerts as it attacks: it untaps your other creatures and adds a combat phase
  after this one, so the Dragons and The Ur-Dragon attack twice and each attack draws again. With **Kiki-Jiki, Mirror
  Breaker** the pair repeats without limit: Kiki-Jiki copies Celebrant, the hasty copy attacks and exerts, which untaps Kiki-Jiki
  and adds another combat. Every combat is another Ur-Dragon attack trigger.
- **Protection** from the deck: **Scion of Draco** gives every creature of a colour vigilance, hexproof, lifelink, first
  strike or trample, and The Ur-Dragon is all five. **Dragonlord Ojutai** has hexproof while it is untapped.
  **Fierce Guardianship** is free while you control a commander. **Mithril Coat** makes a legendary creature
  indestructible and **Giver of Runes** gives one creature protection from a colour (both below). **Delighted Halfling** and
  **Cavern of Souls** (name Dragon) make the Dragons uncounterable, and **Rhythm of the Wild** does the same for every creature spell you cast.

- **A second cast costs {2} more per previous cast.** It is a nine-mana commander, so a recast is ten or more. Protect
  it, and do not rely on recasting.

#### Getting The Ur-Dragon out earlier

The deck's weakness is reaching its commander, so a package of cards works on speed. The Ur-Dragon has to be cast (no card in the list puts it onto the battlefield any more), and cost reducers remove only generic mana
(its {4} is the only generic part of its cost); Eminence does not discount The Ur-Dragon itself.

- **Urza's Incubator** ({3} artifact, naming Dragon): Dragon creature spells cost {2} less. The Ur-Dragon
  ({4}{W}{U}{B}{R}{G}) goes from nine to seven, and every other Dragon costs two less on top of Eminence's one. With
  Morophon as well, The Ur-Dragon costs {2}. Cast it on turn 3 or 4, before the Dragons, and name Dragon.
- **Dragonspeaker Shaman** ({1}{R}{R}, a 2/2): Dragon spells you cast cost {2} less. It does the Incubator's job from a creature body, and the two stack: The Ur-Dragon
  with both costs {W}{U}{B}{R}{G} (five mana), and a five-drop Dragon with both and Eminence costs only its two red pips. It needs {R}{R} on turn 3, and a removal spell on it
  loses the discount; it is not a Dragon, so it triggers no Dragon payoff.
- **Talisman of Hierarchy** ({2} artifact): taps for {C}, or for {W} or {B} and deals 1 damage to you. **Talisman of Curiosity** ({2} artifact): taps for {C}, or for {G} or {U} and deals 1
  damage to you. A turn-2 rock that pays for a turn-3 four-drop and makes white, black, green or blue, the thinner colours in the list.

- **Jeska's Will** ({2}{R}, sorcery): add {R} for each card in an opponent's hand, or exile your top three cards and play
  them this turn. With a commander on the battlefield you get both modes, a burst of mana and three extra cards on a turn
  when the commander is out.

#### Protecting and refilling

- **Giver of Runes** ({W}, a 1/2): {T}: another target creature you control gains protection from colorless or from a colour of your choice until end of turn. It needs a turn without summoning
  sickness first. It stops targeted removal and damage of one colour (and blockers of that colour) on the key Dragon, but not a wipe that does not target.
- **The Theorist, Jace Beleren** ({2}{U}{U} planeswalker, loyalty 3): at the beginning of each opponent's draw step you draw a card (about three extra cards a round at a four-player table, and each is a
  Niv-Mizzet ping). +1 makes a 1/1 Illusion to defend him; -2 returns up to one artifact or creature from each opponent to its owner's hand (a tempo play before an attack or against a combo piece); -6 draws three and grows the creatures. Opponents will attack him: keep a blocker.

#### Route 1: The Ur-Dragon in combat (main route)

Cast a hasty Dragon (Glorybringer, Thundermaw Hellkite, Goldspan Dragon, Smaug) the turn it
lands, or attack with what you have. Each attack with The Ur-Dragon or with Dragons draws a card per Dragon and puts a
permanent onto the battlefield, which triggers the damage engines below. Plan the attack for the turn you have
protection up.

#### Route 2: Dragons entering

- **Terror of the Peaks** ({3}{R}{R}): whenever another creature you control enters, it deals damage equal to that
  creature's power to any target. Spells that target it cost the opponent 3 life. Each Dragon you drop is a burst of damage.
- **Scourge of Valkas** ({2}{R}{R}{R}) and **Dragon Tempest** ({1}{R}): whenever a Dragon enters, it deals damage to
  any target equal to the number of Dragons you control.
- **Miirym, Sentinel Wyrm** ({3}{G}{U}{R}) copies every nontoken Dragon that enters, so a Terror, Scourge or Tempest
  trigger happens twice. **Lathliss, Dragon Queen** ({4}{R}{R}) makes a 5/5 flying Dragon for each nontoken Dragon,
  which feeds every one of those triggers again. **Doubling Season** doubles Lathliss's tokens.
- **Cosmic Cube** ({5}, Ward {2}): whenever you attack, look at the top six cards of your library and cast one of them free if its mana value is at most the greatest power among your attackers; the rest go to the bottom in a random order. One Dragon attacking (power 4 to 7) reaches most of the deck. It does nothing until something attacks, lands can't be cast, and the free spell still pays a cost increase (Grand Arbiter Augustin IV, Aura of Silence).

The loop was worked by hand from the Oracle text and also appears as a combo-catalogue line; it hasn't been simulated.

#### Fair wins and backups

- **Old Gnawbone** (a Treasure for each point of combat damage dealt by your
  creatures) turns a connecting attack into the mana for the next play.
- **Hellkite Tyrant** takes every artifact a player controls when it connects. Against an artifact deck that is the
  game. (Twenty or more artifacts wins on your upkeep.)
- **Summon: Bahamut** ({9}, a flying Saga Dragon) destroys up to one nonland permanent in each of its first two
  chapters, draws two cards in the third, and in its last chapter deals damage to each opponent equal to the total mana
  value of your other permanents, then it is sacrificed.
- **Tiamat** (cast it) fetches five Dragons to hand
  and refuels the Ur-Dragon trigger.

### The Dragons

| Cost | Dragons | Role |
|---|---|---|
| 4 | Smaug the Magnificent, Kyodai, Soul of Kamigawa | Early hasty flier with a Treasure every upkeep; a flash flier that protects one permanent (see Protection) |
| 5 | Terror of the Peaks, Goldspan Dragon, Glorybringer, Thundermaw Hellkite, Scourge of Valkas, Kura, Dragonlord Ojutai | The core: damage, haste, removal, Treasures, card selection |
| 6 | Ancient Copper Dragon | A flier whose combat damage to a player rolls a d20 and makes that many Treasures |
| 7 | Tiamat, Old Gnawbone, Smaug the Impenetrable, Morophon | The seven-drops The Ur-Dragon drops in free; Morophon is a Dragon (changeling) and makes the commander cost {4}; Smaug the Impenetrable is hasty and indestructible, so it survives a destroy wipe, and turns noncombat damage dealt to it into Treasures |
| 9 | Summon: Bahamut | The finisher: a slow four-chapter removal, card draw and burn |
| Varies | Scion of Draco | Costs {12} minus {2} per basic land type among your lands: about {2} with five types, {1} less than that with Eminence |

### The ramp and engines

- **Relic of Sauron** ({4}): taps for two mana in any mix of blue, black and red, which pays for a seven-drop and fixes
  the blue and black the elves don't make. Later, {3} and a tap draws two cards and discards one. Its own mana can't pay
  for the loot.

- **Rivaz of the Claw** ({1}{B}{R}): taps for two mana for Dragon spells, and lets you cast one Dragon from the
  graveyard each turn.

- **Lightning Bolt, Fact or Fiction:** the spells package. Bolt is cheap removal or reach; Fact or Fiction is the four-mana instant for a pile of cards.
- **Dragonspeaker Shaman, Mithril Coat, Giver of Runes, Rhythm of the Wild:** the bodies and tools of the speed and protection packages (see Getting The Ur-Dragon out earlier and Protecting and refilling).

### Game plan

**Turns 3-4.** Dragonspeaker Shaman or Urza's Incubator (naming Dragon) first, before the big Dragons and The Ur-Dragon, then the cheap Dragons (Smaug the Magnificent, Kyodai) and Combat Celebrant
and an engine (Rhystic Study, The One Ring, The Theorist). Keep
mana for Fierce Guardianship or a free spell on the opponent's turn when you hold protection.

**Hold up or go?** Go when the table has no sweeper in sight and you hold protection, or when an opponent is about to win.
Hold the Dragons in hand when an opponent has shown a board wipe, and rely on Fierce Guardianship (it counters a
noncreature wipe), Smaug the Impenetrable (indestructible, so it survives a destroy wipe), Mithril Coat flashed onto a legendary creature and the cheap haste
Dragons.

### Mulligans

The first mulligan is free; after that it's a London mulligan (draw 7, bottom one card per mulligan after the free one).

| Hand | Keep when |
|---|---|
| 6 or 5 cards | 1-5 lands, 2+ mana cards, and any Dragon or tutor |
| 4 cards | Keep |

- **Bottom first:** lands past the fourth, the seven-drops, then situational answers.
- **A hand of only seven-drops goes back,** even with mana. The deck needs the early game.
- **A hand with a tutor and two mana sources is a keep:** Demonic Tutor, Vampiric Tutor and Worldly Tutor each find the
  piece you need.

| # | Hand | Call | Why |
|---|---|---|---|

### What to tutor for

| Situation | Find | With |
|---|---|---|
| Seven mana and no Dragon | Terror of the Peaks or Goldspan Dragon | Demonic Tutor or Vampiric Tutor (to the top) |
| Opponent about to wipe | Fierce Guardianship | Vampiric Tutor, hold the mana (it is free only with a commander out) and the card |
| The Ur-Dragon is about to attack | A seven-drop to put in free | Tutor for Old Gnawbone and leave it in hand |
| A creature with the table's best card | Swords, Path or Chaos Warp | Any tutor |

### Protecting the key turn

- **Free spells:** Fierce Guardianship (counter a noncreature spell) costs nothing while you control a commander, which
  is any turn after The Ur-Dragon lands.
- **Mithril Coat** (flash) makes a legendary creature indestructible: in response to a destroy effect or a destroy wipe, or at an opponent's end step. It does not stop exile, bounce, -X/-X or
  a sacrifice. Answer a wipe that does not destroy with Fierce Guardianship, or do not commit the Dragons.
- **Giver of Runes** ({T}) gives another creature protection from a colour until end of turn: held up on an opponent's turn it answers a targeted removal spell or a block. A wipe that does not target goes through it.
- **Dragonlord Ojutai** has hexproof while it is untapped (itself only). **Scion of Draco** gives your blue creatures
  hexproof, and The Ur-Dragon is all five colours.

- **Dromoka** stops every spell on your turn: cast it before the combo or the attack.

### Interaction

- **Removal:** Swords to Plowshares, Path to Exile, Lightning Bolt (3 damage to any target), Chaos Warp (any permanent, random replacement).

### Matchups (Tier 5)

The matchup notes are expectations, not measured.

| Opponent type | What to do |
|---|---|
| Fast combo (Kinnan, Yawgmoth, Zur) | Hold Fierce Guardianship; kill the commander with Swords or Path; go over the top with a hasty Dragon on turn 5 |
| Board wipes | Keep Dragons in hand and hold Fierce Guardianship; Smaug the Impenetrable survives a destroy wipe, and Kyodai, flashed in, saves one other permanent from it; Rivaz and Tiamat rebuild; Mithril Coat, flashed in on a legendary creature, saves that one from a destroy wipe |
| Creature-heavy midrange | Glorybringer, Thundermaw and the Dragon-enters damage clear blockers; Crux of Fate (non-Dragon mode) clears their board but not yours |
| Artifact decks (Thanos, Urza, Kinnan) | Hellkite Tyrant takes their artifacts; Chaos Warp answers the key one |
| Stax / Blood Moon | Under Blood Moon every land here makes only {R} (there is no basic), so lean on the rocks and dorks for the other colours; cast Dromoka to dodge counterspells; Cavern of Souls names Dragon |

### Common mistakes

- Dropping Tiamat with The Ur-Dragon (it must be cast to fetch Dragons).

- Paying for The Ur-Dragon (nine) when Morophon and Rivaz would let you cast it and the Dragons you hold in the
  same turn for less.
- Fetching a land that adds a colour you already have: a fetch finds any land with one of its two basic types, so pick
  the dual (or shock) that adds the colour you lack.
- Going to combat into a Settle the Wreckage or Aetherize pattern with no Fierce Guardianship up.

## Bracket and Rule 0

Nine Game Changers: Ancient Tomb, Demonic Tutor, Field of the Dead, Fierce Guardianship, Jeska's Will, Rhystic Study,
The One Ring, Vampiric Tutor and Worldly Tutor. Disclose the Dockside ban waiver and the mandatory Dragon-token loop.
33 lands, all nonbasic; the list below gives the current mana sources.

### Deployment, copies and token engines

Sneak Attack puts a creature from hand onto the battlefield for {R}, gives it haste, then sacrifices it at the next
end step. Kiki-Jiki, Mirror Breaker makes a hasty temporary copy of a nonlegendary creature you control. Elven Chorus
lets you cast creatures from the library top and gives your creatures a tap-for-any-colour ability. Dockside
Extortionist supplies Treasures according to opposing artifacts and enchantments; its Commander ban is waived for
this deck only. Ragavan supplies a Treasure and an exiled opposing card after connecting with a player.

Ganax, Astral Hunter makes a Treasure when it or another Dragon enters. Draconic Visitor replaces artifact-token
creation with 5/5 flying Dragons. Together they create a mandatory repeating token sequence; Terror of the Peaks,
Scourge of Valkas or Dragon Tempest supplies the damage outlet. Do not deploy both loop pieces without understanding
the mandatory loop and the table's ability to interrupt it. Cosmic Cube remains an artifact engine. Arzakon supplies
damage, a Black Lotus token or a wheel. Sarkhan, Dragonsoul supplies damage and a -9 that puts Dragon creatures from
the library onto the battlefield. Heroic Intervention gives your permanents hexproof and indestructible for the turn.

## Decklist by type (100)

**Commander (1).** The Ur-Dragon

**Creatures (34).** Ancient Copper Dragon, Avacyn's Pilgrim, Combat Celebrant, Delighted Halfling, Dockside Extortionist, Draconic Visitor, Dragonlord Dromoka, Dragonlord Ojutai, Dragonspeaker Shaman, Ganax, Astral Hunter, Giver of Runes, Glorybringer, Goldspan Dragon, Hellkite Tyrant, Kiki-Jiki, Mirror Breaker, Kura, the Boundless Sky, Kyodai, Soul of Kamigawa, Lathliss, Dragon Queen, Llanowar Elves, Miirym, Sentinel Wyrm, Morophon, the Boundless, Niv-Mizzet, the Firemind, Old Gnawbone, Ragavan, Nimble Pilferer, Rivaz of the Claw, Scion of Draco, Scourge of Valkas, Smaug the Impenetrable, Smaug the Magnificent, Spark Double, Summon: Bahamut, Terror of the Peaks, Thundermaw Hellkite, Tiamat

**Artifacts (10).** Arcane Signet, Cosmic Cube, Mithril Coat, Mox Jasper, Relic of Sauron, Sol Ring, Talisman of Curiosity, Talisman of Hierarchy, The One Ring, Urza's Incubator

**Enchantments (6).** Doubling Season, Dragon Tempest, Elven Chorus, Rhystic Study, Rhythm of the Wild, Sneak Attack

**Instants (9).** Chaos Warp, Fact or Fiction, Fierce Guardianship, Heroic Intervention, Lightning Bolt, Path to Exile, Swords to Plowshares, Vampiric Tutor, Worldly Tutor

**Sorceries (4).** Crux of Fate, Demonic Tutor, Jeska's Will, Nature's Lore

**Lands (33).** Ancient Tomb, Arid Mesa, Badlands, Bayou, Blood Crypt, Cavern of Souls, City of Brass, Command Tower, Exotic Orchard, Field of the Dead, Flooded Strand, Maelstrom of the Spirit Dragon, Marsh Flats, Minas Tirith, Overgrown Tomb, Path of Ancestry, Plateau, Polluted Delta, Sacred Foundry, Savannah, Scalding Tarn, Scrubland, Sokenzan, Crucible of Defiance, Steam Vents, Stomping Ground, Sulfurous Springs, Taiga, Tropical Island, Tundra, Underground Sea, Volcanic Island, Windswept Heath, Wooded Foothills

**Planeswalkers (3).** Arzakon, Sarkhan, Dragonsoul, The Theorist, Jace Beleren

## Import list (100)

```
1 Ancient Copper Dragon
1 Ancient Tomb
1 Arcane Signet
1 Arid Mesa
1 Arzakon
1 Avacyn's Pilgrim
1 Badlands
1 Bayou
1 Blood Crypt
1 Cavern of Souls
1 Chaos Warp
1 City of Brass
1 Combat Celebrant
1 Command Tower
1 Cosmic Cube
1 Crux of Fate
1 Delighted Halfling
1 Demonic Tutor
1 Dockside Extortionist
1 Doubling Season
1 Draconic Visitor
1 Dragon Tempest
1 Dragonlord Dromoka
1 Dragonlord Ojutai
1 Dragonspeaker Shaman
1 Elven Chorus
1 Exotic Orchard
1 Fact or Fiction
1 Field of the Dead
1 Fierce Guardianship
1 Flooded Strand
1 Ganax, Astral Hunter
1 Giver of Runes
1 Glorybringer
1 Goldspan Dragon
1 Hellkite Tyrant
1 Heroic Intervention
1 Jeska's Will
1 Kiki-Jiki, Mirror Breaker
1 Kura, the Boundless Sky
1 Kyodai, Soul of Kamigawa
1 Lathliss, Dragon Queen
1 Lightning Bolt
1 Llanowar Elves
1 Maelstrom of the Spirit Dragon
1 Marsh Flats
1 Miirym, Sentinel Wyrm
1 Minas Tirith
1 Mithril Coat
1 Morophon, the Boundless
1 Mox Jasper
1 Nature's Lore
1 Niv-Mizzet, the Firemind
1 Old Gnawbone
1 Overgrown Tomb
1 Path of Ancestry
1 Path to Exile
1 Plateau
1 Polluted Delta
1 Ragavan, Nimble Pilferer
1 Relic of Sauron
1 Rhystic Study
1 Rhythm of the Wild
1 Rivaz of the Claw
1 Sacred Foundry
1 Sarkhan, Dragonsoul
1 Savannah
1 Scalding Tarn
1 Scion of Draco
1 Scourge of Valkas
1 Scrubland
1 Smaug the Impenetrable
1 Smaug the Magnificent
1 Sneak Attack
1 Sokenzan, Crucible of Defiance
1 Sol Ring
1 Spark Double
1 Steam Vents
1 Stomping Ground
1 Sulfurous Springs
1 Summon: Bahamut
1 Swords to Plowshares
1 Taiga
1 Talisman of Curiosity
1 Talisman of Hierarchy
1 Terror of the Peaks
1 The One Ring
1 The Theorist, Jace Beleren
1 The Ur-Dragon
1 Thundermaw Hellkite
1 Tiamat
1 Tropical Island
1 Tundra
1 Underground Sea
1 Urza's Incubator
1 Vampiric Tutor
1 Volcanic Island
1 Windswept Heath
1 Wooded Foothills
1 Worldly Tutor
```
