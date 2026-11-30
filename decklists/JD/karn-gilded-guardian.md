# Karn, Gilded Guardian — Artifacts, Blink and Mill

A five-colour artifact deck that turns Karn's enters-the-battlefield draws into opposing library depletion.
Coloured artifacts supply the draw engine, blink and trigger doublers repeat it, and mill enchantments turn those
draws into pressure on the table. Laboratory Maniac and Jace protect a win attempt that empties your own library.

| | |
|---|---|
| **Commander** | Karn, Gilded Guardian ({2/W}{2/U}{2/B}{2/R}{2/G}; WUBRG identity) |
| **Game Changers (11)** | Consecrated Sphinx, Demonic Tutor, Enlightened Tutor, Force of Will, Imperial Seal, Mystical Tutor, Orcish Bowmasters, Rhystic Study, Teferi's Protection, Underworld Breach, Vampiric Tutor |
| **Simulator** | Key `karn_gilded`, tiers t4-t5; plan `data/plans/karn_gilded.toml`; findings `audit/karn_gilded/FINDINGS.md` |

## Strategy

**Colour and blink package.** Karn has vigilance and trample. When he enters, draw a card for each colour among
other artifacts you control. Leyline of the Guildpact makes your nonland permanents all colours and your lands all
basic land types, so another artifact supplies all five colours. Gandalf the White and Elesh Norn, Mother of Machines
increase enters triggers. Ephemerate, Restoration Angel, Flickerwisp, Teleportation Circle and Conjurer's Closet
repeat the engine. Develop coloured artifacts and a payoff before using a large blink draw.

**Draw-to-mill package.** Psychic Corrosion mills each opponent for two per card you draw. Sphinx's Tutelage and
Teferi's Tutelage each target one opponent for two per draw; Sphinx's repeats when the milled pair are nonlands
sharing a colour, and Teferi's loots on entry. Bruvac the Grandiloquent doubles opposing mill. Visions of Beyond
draws three when any graveyard has at least twenty cards, otherwise one; Stroke of Genius draws X for a target player; Brainstorm draws three for {U}, three triggers of each engine.

**Burst mill.** Maddening Cacophony mills each opponent for eight, or half their library rounded up when kicked.
Bruvac doubles that rounded-up amount, enough to empty each opposing library unless another replacement intervenes.
Jidoor's Overture adventure targets one opponent for half their library rounded down; with Bruvac an odd-sized
library retains one card. An empty library alone does not cause a loss: an opponent must attempt to draw from it.

**Self-deck outlets.** Laboratory Maniac and Jace, Wielder of Mysteries replace drawing from an empty library with
a win. Jace also mills two and draws with +1. Keep an outlet protected before committing to draws that would empty
your own library. The outlets can be removed in response to an attempt, so reserve protection.

**Self-deck backup.** This is the backup win, not the main plan. With an outlet on the battlefield, Demonic Consultation
({B}, naming a card that is not in your library) or Tainted Pact ({1}{B}, declining each card: the list is singleton
with no basic lands, so no name repeats) exiles your whole library, and your next draw wins: Brainstorm, Stroke of
Genius, Visions of Beyond, Jace's +1 or the draw step. Both are instants. Hold protection first (Teferi, Time Raveler,
Force of Will, Counterspell). After the exile your mill engines get no more draws, so cast it only with an outlet in
play and a draw ready. If the outlet is removed in response, take a card with Tainted Pact and stop, or name a card that
is in your library with Consultation.

**Graveyard and storm package.** Underworld Breach gives nonland graveyard cards escape by exiling three other cards.
Brain Freeze mills three per storm copy; Lotus Petal supplies a cheap spell and mana. Count graveyard fuel and mana
before using this package: do not assume the three cards alone guarantee a loop in every game state.

**Combat and recovery.** Karn, the coloured artifact creatures and blink creatures retain a combat route. Use the tutors to find a
missing payoff, protection or outlet according to the current board, rather than to assemble a departed win line.

## Limits

The current model coverage is reported by `scripts/cardgen audit --mine`. The mill package includes cards awaiting
hand verification or implementation; the retained plan contains no new mill priorities or lines. Karn's card-code
decking guard (the blink choosers and his own cast) treats Laboratory Maniac and Jace on the battlefield as outlets. No performance claim is made for this list.

## Mana

33 lands and 66 noncommander spells. Leyline fixes lands while present; the original duals, shocks and fetches must
still cast spells without it. Lotus Petal supplies one burst of mana. Jidoor enters tapped and taps for {U}; casting
Overture first exiles it with permission to play the land later. Keep early coloured mana and an engine or tutor; avoid keeping only expensive payoffs.

## Bracket and Rule 0

Disclose the 11 Game Changers, Bruvac with kicked Maddening Cacophony, the graveyard/storm package, the empty-library
win replacements and the self-deck backup with Demonic Consultation and Tainted Pact. These are the current packages; simulations have not evaluated this final list.

## Decklist by type (100)

**Commander (1).** Karn, Gilded Guardian

**Creatures (22).** Baleful Strix, Breya, Etherium Shaper, Bruvac the Grandiloquent, Consecrated Sphinx, Dread Tiller, Elesh Norn, Mother of Machines, Esper Sentinel, Flickerwisp, Gandalf the White, Giver of Runes, Gold-Forged Thopteryx, Iron Man, Armored Avenger, Laboratory Maniac, Lotho, Corrupt Shirriff, Orcish Bowmasters, Ranger-Captain of Eos, Reaper King, Restoration Angel, Skyclave Apparition, Solitude, The Reaper, King No More, Yoshimaru, Ever Faithful

**Enchantments (8).** Gleaming Splendor, Leyline of the Guildpact, Psychic Corrosion, Rhystic Study, Sphinx's Tutelage, Teferi's Tutelage, Teleportation Circle, Underworld Breach

**Artifacts (12).** Arcane Signet, Birthing Pod, Coalition Relic, Conjurer's Closet, Cursed Mirror, Infinite Guideline Station, Lotus Petal, Sol Ring, The Fire Crystal, The Mind Stone, The Soul Stone, Thought Vessel

**Instants (17).** Akroma's Will, Anguished Unmaking, Brain Freeze, Brainstorm, Counterspell, Demonic Consultation, Enlightened Tutor, Ephemerate, Force of Will, Mystical Tutor, Path to Exile, Stroke of Genius, Swords to Plowshares, Tainted Pact, Teferi's Protection, Vampiric Tutor, Visions of Beyond

**Sorceries (5).** Demonic Tutor, Imperial Seal, Maddening Cacophony, Ringsight, Wrath of God

**Planeswalkers (2).** Jace, Wielder of Mysteries, Teferi, Time Raveler

**Lands (33).** Arid Mesa, Badlands, Battlefield Forge, Bayou, Blood Crypt, Breeding Pool, Caves of Koilos, City of Brass, Command Tower, Flooded Strand, Godless Shrine, Hallowed Fountain, Jidoor, Aristocratic Capital // Overture, Mana Confluence, Marsh Flats, Mistrise Village, Overgrown Tomb, Path of Ancestry, Plateau, Polluted Delta, Reliquary Tower, Sacred Foundry, Savannah, Scrubland, Steam Vents, Taiga, Temple Garden, Tropical Island, Tundra, Underground Sea, Volcanic Island, Watery Grave, Wooded Foothills

## Import list (100)

```
1 Akroma's Will
1 Anguished Unmaking
1 Arcane Signet
1 Arid Mesa
1 Badlands
1 Baleful Strix
1 Battlefield Forge
1 Bayou
1 Birthing Pod
1 Blood Crypt
1 Brain Freeze
1 Brainstorm
1 Breeding Pool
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
1 Flickerwisp
1 Flooded Strand
1 Force of Will
1 Gandalf the White
1 Giver of Runes
1 Gleaming Splendor
1 Godless Shrine
1 Gold-Forged Thopteryx
1 Hallowed Fountain
1 Imperial Seal
1 Infinite Guideline Station
1 Iron Man, Armored Avenger
1 Jace, Wielder of Mysteries
1 Jidoor, Aristocratic Capital // Overture
1 Karn, Gilded Guardian
1 Laboratory Maniac
1 Leyline of the Guildpact
1 Lotho, Corrupt Shirriff
1 Lotus Petal
1 Maddening Cacophony
1 Mana Confluence
1 Marsh Flats
1 Mistrise Village
1 Mystical Tutor
1 Orcish Bowmasters
1 Overgrown Tomb
1 Path of Ancestry
1 Path to Exile
1 Plateau
1 Polluted Delta
1 Psychic Corrosion
1 Ranger-Captain of Eos
1 Reaper King
1 Reliquary Tower
1 Restoration Angel
1 Rhystic Study
1 Ringsight
1 Sacred Foundry
1 Savannah
1 Scrubland
1 Skyclave Apparition
1 Sol Ring
1 Solitude
1 Sphinx's Tutelage
1 Steam Vents
1 Stroke of Genius
1 Swords to Plowshares
1 Taiga
1 Tainted Pact
1 Teferi's Protection
1 Teferi's Tutelage
1 Teferi, Time Raveler
1 Teleportation Circle
1 Temple Garden
1 The Fire Crystal
1 The Mind Stone
1 The Reaper, King No More
1 The Soul Stone
1 Thought Vessel
1 Tropical Island
1 Tundra
1 Underground Sea
1 Underworld Breach
1 Vampiric Tutor
1 Visions of Beyond
1 Volcanic Island
1 Watery Grave
1 Wooded Foothills
1 Wrath of God
1 Yoshimaru, Ever Faithful
```
