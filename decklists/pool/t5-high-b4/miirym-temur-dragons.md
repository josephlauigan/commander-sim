# Miirym, Sentinel Wyrm — Temur Dragons

Opponent pool deck — **Tier 5: High Bracket 4**. Axis: Dragon tribal ramp and token copies.

- **Commander:** Miirym, Sentinel Wyrm
- **Color identity:** Blue, Red, Green
- **Bracket:** 4 under Wizards' 2026-12-14 Brackets update: six Game Changers, the most Bracket 4 allows, none of them Permanent Fast Mana; it has a two-card combo (Astral Dragon with Cursed Mirror). The current Game Changers list counts 6: the line below uses the older list, without Mana Drain.
- **Game Changers (5):** Cyclonic Rift, Fierce Guardianship, Jeska's Will, Rhystic Study, Worldly Tutor
- **Combos:** Wrathful Red Dragon + Blasphemous Act (13 damage per Dragon, to players or non-Dragon creatures). Astral Dragon + Cursed Mirror: the Mirror's token copies enter as Astral Dragon and copy again, for unbounded flying Dragon tokens. The deck mostly wins with big, copied Dragons and the damage their entering and attacking deals (Terror of the Peaks, Scourge of Valkas, Twinflame Tyrant, Thrakkus the Butcher).
- **Lands:** 36 (23 nonbasic + 13 basic)

## Role in the pool

The pool's Dragon ramp deck: fair creature combat backed by Temur interaction, the Tier 5 deck that wins on the board rather than with a two-card loop. It replaced The Ur-Dragon (five colours) with a three-colour list that copies every Dragon it casts.

## At the table

- **Plan:** Ramp early (Birds of Paradise, Scaled Nurturer, Sol Ring, Arcane Signet, Mox Jasper, Carnelian Orb, Farseek, Nature's Lore, Three Visits, Cultivate, Kodama's Reach) with Dragon cost cutters (Dragonlord's Servant, Dragonspeaker Shaman, Sarkhan, Urza's Incubator, Dracogenesis, Earthquake Dragon's discount). Miirym gives a nonlegendary token copy of each nontoken Dragon that enters; Spark Double, Cursed Mirror, Parallel Lives and Panharmonicon multiply them further. Korlessa casts Dragons from the top of the library, Ureni puts them in from the top eight.
- **Wins by:** Combat with copied fliers: Terror of the Peaks and Scourge of Valkas turn each entering Dragon (and its Miirym copy) into damage, Twinflame Tyrant doubles it, Thrakkus doubles the Dragons' power on attack, Klauth and Savage Ventmaw pay for more Dragons mid-combat, Utvara Hellkite makes 6/6s. Wrathful Red Dragon redirects damage dealt to its Dragons; with Blasphemous Act every Dragon throws 13.
- **Watch out for:** A big turn from Miirym plus Terror of the Peaks (two triggers per Dragon). Ancient Copper and Silver Dragons snowball on a connect. Old Gnawbone, Temur Ascendancy, Elemental Bond, Kindred Discovery, Dragonborn Champion and Rhystic Study draw a lot. Lightning Greaves, Heroic Intervention and Deflecting Swat protect the board.
- **Interaction:** Counterspell, Mana Drain, Fierce Guardianship, An Offer You Can't Refuse, Deflecting Swat, Beast Within, Chaos Warp, Cyclonic Rift, Blasphemous Act, Boseiju. Cavern of Souls makes its Dragons uncounterable.

## Strategy

Miirym is a six-mana flier that turns every later Dragon into two. The deck ramps to five or six mana by turn four, then casts a Dragon a turn, each copied; Terror of the Peaks or Scourge of Valkas makes each arrival burn, and Twinflame Tyrant doubles every point. Thrakkus, Klauth and Savage Ventmaw make attacks lethal and pay for post-combat Dragons, while Old Gnawbone, Temur Ascendancy and Kindred Discovery refill the hand. When the board is answered, Blasphemous Act with Wrathful Red Dragon turns its own Dragons' deaths into 13 damage each, and Earthquake Dragon comes back from the graveyard for {2}{G} and a land.

## Sim modeling notes

Model these first; if any is Partial or unmodeled, this deck plays below its real strength and its results should be flagged.

Miirym's token copies and the Dragon cost cutters (impls/t45_urdragon.rs, shared with the retired Ur-Dragon list); Terror of the Peaks and Scourge of Valkas's enter damage; Twinflame Tyrant's doubling; Thrakkus's power doubling, Klauth's and Savage Ventmaw's attack mana, Korlessa's casting from the top, Earthquake Dragon's discount and return, Astral Dragon's copies, Dragonborn Champion's draws, and Wrathful Red Dragon's redirect, including the Blasphemous Act combo (impls/t45_miirym.rs). All of these are modeled. Approximate: Astral Dragon (no land or legendary copies), Korlessa (looking at the top card isn't used), Savage Ventmaw (its six mana is any colour), Wrathful Red Dragon (other damage sweepers and survived noncombat damage aren't seen), Sarkhan (no copy mode), Cursed Mirror, Klauth, Roaming Throne (data/audit.toml says what is left out).

## Decklist by type (100)

**Commander (1).** Miirym, Sentinel Wyrm

**Creatures (28).** Ancient Copper Dragon, Ancient Silver Dragon, Astral Dragon, Atarka, World Render, Balefire Dragon, Birds of Paradise, Dragonborn Champion, Dragonlord's Servant, Dragonspeaker Shaman, Earthquake Dragon, Ganax, Astral Hunter, Goldspan Dragon, Klauth, Unrivaled Ancient, Korlessa, Scale Singer, Lathliss, Dragon Queen, Old Gnawbone, Roaming Throne, Sarkhan, Soul Aflame, Savage Ventmaw, Scaled Nurturer, Scourge of Valkas, Spark Double, Terror of the Peaks, Thrakkus the Butcher, Twinflame Tyrant, Ureni of the Unwritten, Utvara Hellkite, Wrathful Red Dragon

**Enchantments (9).** Dracogenesis, Dragon Tempest, Elemental Bond, Garruk's Uprising, Kindred Discovery, Parallel Lives, Rhystic Study, Rhythm of the Wild, Temur Ascendancy

**Artifacts (9).** Arcane Signet, Carnelian Orb of Dragonkind, Cursed Mirror, Dragon's Hoard, Lightning Greaves, Mox Jasper, Panharmonicon, Sol Ring, Urza's Incubator

**Sorceries (7).** Blasphemous Act, Cultivate, Farseek, Jeska's Will, Kodama's Reach, Nature's Lore, Three Visits

**Instants (10).** An Offer You Can't Refuse, Beast Within, Chaos Warp, Counterspell, Cyclonic Rift, Deflecting Swat, Fierce Guardianship, Heroic Intervention, Mana Drain, Worldly Tutor

**Lands (36).** Boseiju, Who Endures, Breeding Pool, Cavern of Souls, Cinder Glade, Command Tower, Exotic Orchard, Frontier Bivouac, Haven of the Spirit Dragon, Hinterland Harbor, Ketria Triome, Maelstrom of the Spirit Dragon, Misty Rainforest, Path of Ancestry, Rejuvenating Springs, Rockfall Vale, Rootbound Crag, Scalding Tarn, Spire Garden, Steam Vents, Stomping Ground, Sulfur Falls, Training Center, Wooded Foothills, 5 Mountain, 4 Forest, 4 Island

## Import list (100)

```
1 An Offer You Can't Refuse
1 Ancient Copper Dragon
1 Ancient Silver Dragon
1 Arcane Signet
1 Astral Dragon
1 Atarka, World Render
1 Balefire Dragon
1 Beast Within
1 Birds of Paradise
1 Blasphemous Act
1 Boseiju, Who Endures
1 Breeding Pool
1 Carnelian Orb of Dragonkind
1 Cavern of Souls
1 Chaos Warp
1 Cinder Glade
1 Command Tower
1 Counterspell
1 Cultivate
1 Cursed Mirror
1 Cyclonic Rift
1 Deflecting Swat
1 Dracogenesis
1 Dragon Tempest
1 Dragon's Hoard
1 Dragonborn Champion
1 Dragonlord's Servant
1 Dragonspeaker Shaman
1 Earthquake Dragon
1 Elemental Bond
1 Exotic Orchard
1 Farseek
1 Fierce Guardianship
1 Frontier Bivouac
1 Ganax, Astral Hunter
1 Garruk's Uprising
1 Goldspan Dragon
1 Haven of the Spirit Dragon
1 Heroic Intervention
1 Hinterland Harbor
1 Jeska's Will
1 Ketria Triome
1 Kindred Discovery
1 Klauth, Unrivaled Ancient
1 Kodama's Reach
1 Korlessa, Scale Singer
1 Lathliss, Dragon Queen
1 Lightning Greaves
1 Maelstrom of the Spirit Dragon
1 Mana Drain
1 Miirym, Sentinel Wyrm
1 Misty Rainforest
1 Mox Jasper
1 Nature's Lore
1 Old Gnawbone
1 Panharmonicon
1 Parallel Lives
1 Path of Ancestry
1 Rejuvenating Springs
1 Rhystic Study
1 Rhythm of the Wild
1 Roaming Throne
1 Rockfall Vale
1 Rootbound Crag
1 Sarkhan, Soul Aflame
1 Savage Ventmaw
1 Scalding Tarn
1 Scaled Nurturer
1 Scourge of Valkas
1 Sol Ring
1 Spark Double
1 Spire Garden
1 Steam Vents
1 Stomping Ground
1 Sulfur Falls
1 Temur Ascendancy
1 Terror of the Peaks
1 Thrakkus the Butcher
1 Three Visits
1 Training Center
1 Twinflame Tyrant
1 Ureni of the Unwritten
1 Urza's Incubator
1 Utvara Hellkite
1 Wooded Foothills
1 Worldly Tutor
1 Wrathful Red Dragon
5 Mountain
4 Forest
4 Island
```
