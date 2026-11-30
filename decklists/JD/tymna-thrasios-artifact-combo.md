# Tymna the Weaver and Thrasios, Triton Hero — Artifact Combo

A WUBG partner deck for four-player Commander at 40 life. Tymna supplies postcombat cards and Thrasios turns spare
mana into selection, lands and cards. The deck combines fast artifact mana, tutors, protection and compact win lines.

| | |
|---|---|
| **Commanders** | Tymna the Weaver and Thrasios, Triton Hero (Partner; WUBG together) |
| **Format** | Commander, four seats, 40 life; JD ignores the ban list for this deck only |
| **Game Changers (18)** | Ancient Tomb, Chrome Mox, Cyclonic Rift, Demonic Tutor, Enlightened Tutor, Farewell, Fierce Guardianship, Force of Will, Gifts Ungiven, Imperial Seal, Mana Vault, Mystical Tutor, Necropotence, Teferi's Protection, Thassa's Oracle, The One Ring, Vampiric Tutor, Worldly Tutor |
| **Simulator** | Key `tymna_thrasios`; plan `data/plans/tymna_thrasios.toml`; tiers t5-t6 are placeholders pending JD's choice |

## Strategy

**Commanders.** Tymna costs {1}{W}{B}, has lifelink, and in each postcombat main phase lets you pay life equal to
the number of opponents dealt combat damage that turn to draw that many cards. Thrasios costs {G}{U}; his {4}
activation scries 1, then reveals the top card, putting a land onto the battlefield tapped or drawing a nonland.
The plan retains a provisional turn-3 commander target; it has not been tuned for this partner list.

**Mana and outlets.** Basalt Monolith with Rings of Brighthearth makes unbounded colourless mana when the loop can
be started. Power Artifact on the Monolith is a second partner for it: the untap costs {1} instead of {3}, so each
cycle nets two colourless mana. Thrasios and Staff of Domination provide mana sinks; Walking Ballista provides damage.
Faeburrow Elder and Staff of Domination do not loop on their own: the two untaps cost {4} and the Elder makes at most
four mana with this list's four colours. With Power Artifact on the Staff they do, because the untap of the Elder costs
{1} and the Staff's own untap costs {1}: the Elder makes three colours or more (white and green, plus blue from Power
Artifact itself, and black with any black permanent), so each cycle nets one or two mana, in those colours. The
Staff's draw ability is the outlet. Power Artifact enchants one artifact, so it serves one of the two lines at a time,
and it is an Aura: removing the Monolith or the Staff takes it too. Cast it at sorcery speed with {U}{U} spare.

**Library wins.** Thassa's Oracle with Demonic Consultation or Tainted Pact is the compact library-exile package.
Doomsday assembles five cards from library and graveyard, exiles the rest, and costs half your life rounded up;
a pile must leave a payable route to the win. Gitaxian Probe supplies a cheap draw, while Necropotence trades life
for cards arriving at the next end step and skips the draw step. Its cards entering hand are not draws.

**Artifact threats and tutors.** Tinker sacrifices an artifact to put an artifact from the library onto the
battlefield; Blightsteel Colossus is a threat it can find. Primeval Titan finds two lands on entry or attack.
Cabal Coffers with Urborg, Tomb of Yawgmoth supplies black mana. Expedition Map and World Map find lands; this list
has no basic land, so World Map's cheaper basic-only activation has no target. Karn Liberated supplies permanent
exile, and the other artifact engines offer a route through a stopped combo attempt.

**Protection and interaction.** Teferi, Time Raveler restricts opposing spell timing and can bounce an artifact,
creature or enchantment while drawing a card. Fierce Guardianship counters a noncreature spell and can be free
while either commander is controlled. Farewell ({4}{W}{W}, a sorcery) exiles any mix of all artifacts, all creatures,
all enchantments and all graveyards: choose only the modes that leave your own board standing, since the deck's
artifacts and creatures are exposed to the first two. It answers a board that has already been built, not a combo
that wins the turn it is set up, and white has the fewest land sources (17, against 18 to 20 for the other colours), so check for two white sources first.

## Mana

The list below is authoritative for land and spell counts. Fetchlands find the WUBG duals and shocks; the mana rocks
and creatures support early engines. Urborg makes every land a Swamp, including opposing lands, and Coffers then
counts all your lands. Keep hands with early coloured mana and a tutor, engine or interaction, rather than a hand
of expensive artifacts with no way to deploy them.

## Format and Rule 0

JD's deck-wide ban waiver admits Mana Crypt, Primeval Titan and Tinker here. They remain banned under normal
Commander rules. Necropotence is Commander-legal in the local catalog. Colour identity, singleton, size and partner
eligibility still apply. Tell the table about the waiver and the library-exile and infinite-mana packages.
The former Cali format remains available to pool decks in `data/formats.toml`; it is not this deck's format.

## Decklist by type (100)

**Commanders (2).** Tymna the Weaver, Thrasios, Triton Hero

**Creatures (12).** Birds of Paradise, Blightsteel Colossus, Faeburrow Elder, Grand Abolisher, Hangarback Walker, Meteor Golem, Paradise Druid, Primeval Titan, Snapcaster Mage, Thassa's Oracle, Urza, Lord High Artificer, Walking Ballista

**Artifacts (21).** Arcane Signet, Basalt Monolith, Chromatic Lantern, Chrome Mox, Crucible of Worlds, Expedition Map, Fellwar Stone, Lightning Greaves, Lotus Petal, Mana Crypt, Mana Vault, Mox Opal, Rings of Brighthearth, Sculpting Steel, Sol Ring, Staff of Domination, Talisman of Dominance, Talisman of Progress, The One Ring, Voltaic Key, World Map

**Enchantments (3).** Mystic Remora, Necropotence, Power Artifact

**Planeswalkers (4).** Karn Liberated, Karn, the Great Creator, Teferi, Time Raveler, Tezzeret, Cruel Captain

**Instants (20).** Counterspell, Cyclonic Rift, Dark Ritual, Demonic Consultation, Dovin's Veto, Enlightened Tutor, Ephemerate, Fierce Guardianship, Force of Negation, Force of Will, Gifts Ungiven, Mystic Confluence, Mystical Tutor, Reality Shift, Silence, Swords to Plowshares, Tainted Pact, Teferi's Protection, Vampiric Tutor, Worldly Tutor

**Sorceries (8).** Demonic Tutor, Diabolic Intent, Doomsday, Farewell, Gitaxian Probe, Grim Tutor, Imperial Seal, Tinker

**Lands (30).** Ancient Tomb, Bayou, Bloodstained Mire, Boseiju, Who Endures, Breeding Pool, Cabal Coffers, City of Brass, Command Tower, Flooded Strand, Godless Shrine, Hallowed Fountain, Mana Confluence, Marsh Flats, Misty Rainforest, Otawara, Soaring City, Overgrown Tomb, Polluted Delta, Savannah, Scalding Tarn, Scrubland, Temple Garden, Tropical Island, Tundra, Underground River, Underground Sea, Urborg, Tomb of Yawgmoth, Urza's Saga, Verdant Catacombs, Watery Grave, Windswept Heath

## Import list (100)

```
1 Ancient Tomb
1 Arcane Signet
1 Basalt Monolith
1 Bayou
1 Birds of Paradise
1 Blightsteel Colossus
1 Bloodstained Mire
1 Boseiju, Who Endures
1 Breeding Pool
1 Cabal Coffers
1 Chromatic Lantern
1 Chrome Mox
1 City of Brass
1 Command Tower
1 Counterspell
1 Crucible of Worlds
1 Cyclonic Rift
1 Dark Ritual
1 Demonic Consultation
1 Demonic Tutor
1 Diabolic Intent
1 Doomsday
1 Dovin's Veto
1 Enlightened Tutor
1 Ephemerate
1 Expedition Map
1 Faeburrow Elder
1 Farewell
1 Fellwar Stone
1 Fierce Guardianship
1 Flooded Strand
1 Force of Negation
1 Force of Will
1 Gifts Ungiven
1 Gitaxian Probe
1 Godless Shrine
1 Grand Abolisher
1 Grim Tutor
1 Hallowed Fountain
1 Hangarback Walker
1 Imperial Seal
1 Karn Liberated
1 Karn, the Great Creator
1 Lightning Greaves
1 Lotus Petal
1 Mana Confluence
1 Mana Crypt
1 Mana Vault
1 Marsh Flats
1 Meteor Golem
1 Misty Rainforest
1 Mox Opal
1 Mystic Confluence
1 Mystic Remora
1 Mystical Tutor
1 Necropotence
1 Otawara, Soaring City
1 Overgrown Tomb
1 Paradise Druid
1 Polluted Delta
1 Power Artifact
1 Primeval Titan
1 Reality Shift
1 Rings of Brighthearth
1 Savannah
1 Scalding Tarn
1 Scrubland
1 Sculpting Steel
1 Silence
1 Snapcaster Mage
1 Sol Ring
1 Staff of Domination
1 Swords to Plowshares
1 Tainted Pact
1 Talisman of Dominance
1 Talisman of Progress
1 Teferi's Protection
1 Teferi, Time Raveler
1 Temple Garden
1 Tezzeret, Cruel Captain
1 Thassa's Oracle
1 The One Ring
1 Thrasios, Triton Hero
1 Tinker
1 Tropical Island
1 Tundra
1 Tymna the Weaver
1 Underground River
1 Underground Sea
1 Urborg, Tomb of Yawgmoth
1 Urza's Saga
1 Urza, Lord High Artificer
1 Vampiric Tutor
1 Verdant Catacombs
1 Voltaic Key
1 Walking Ballista
1 Watery Grave
1 Windswept Heath
1 World Map
1 Worldly Tutor
```
