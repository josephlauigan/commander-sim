# Zur the Enchanter — Esper Control & Oracle

Opponent pool deck — **Tier 5: High Bracket 4**. Axis: Enchantment stax and control with a compact combo.

- **Commander:** Zur the Enchanter
- **Color identity:** White, Blue, Black
- **Bracket:** 5 under Wizards' 2026-12-14 Brackets update: 16 Game Changers; Bracket 4 stops at six. The current Game Changers list counts 16: the line below uses the older list, without Mana Drain.
- **Game Changers (15):** Cyclonic Rift, Demonic Tutor, Drannith Magistrate, Enlightened Tutor, Fierce Guardianship, Force of Will, Grand Arbiter Augustin IV, Mystical Tutor, Narset, Parter of Veils, Necropotence, Opposition Agent, Rhystic Study, Smothering Tithe, Thassa's Oracle, Vampiric Tutor
- **Combos:** Heliod, Sun-Crowned + Walking Ballista (Heliod gives the Ballista lifelink; each ping gains life and puts a counter back: unbounded damage). Solemnity + Phyrexian Unlife: no poison counters, so damage below 0 life can't kill. Thassa's Oracle is in the list without Demonic Consultation or Tainted Pact: it wins only with a near-empty library.
- **Lands:** 33 (22 nonbasic + 11 basic)

## Role in the pool

Enchantment-based stax and control. Zur fetches the lock pieces and card engines straight onto the battlefield; the counter suite protects them, and Heliod with Walking Ballista ends the game.

## At the table

- **Plan:** Zur the Enchanter attacks and puts an enchantment with mana value 3 or less onto the battlefield: Necropotence, Rhystic Study, Mystic Remora, Smothering Tithe, Rule of Law, Propaganda, Ghostly Prison, Rest in Peace, Solemnity, Blind Obedience, or an armor Aura (Ethereal Armor, Steel of the Godhead, Diplomatic Immunity) that makes Zur a hard-to-answer clock. Estrid's Invocation and Copy Enchantment copy the best engine.
- **Wins by:** Heliod, Sun-Crowned with Walking Ballista, found by Demonic Tutor, Vampiric Tutor, Mystical Tutor, Enlightened Tutor or Idyllic Tutor. Otherwise an armored, unblockable lifelinking Zur with Greater Auramancy and Lightning Greaves around it.
- **Watch out for:** Rule of Law and Eidolon of Rhetoric cap everyone at one spell a turn; Grand Arbiter Augustin IV, Propaganda and Ghostly Prison tax you; Drannith Magistrate, Opposition Agent, Narset and Grand Abolisher shut off commanders, tutors, extra draws and your instant-speed answers. Solemnity stops counters (and +1/+1-counter strategies); Rest in Peace stops graveyards. Heliod with Ballista is a sudden win.
- **Interaction:** Force of Will, Fierce Guardianship, Mana Drain, Counterspell, Dovin's Veto, Swan Song and An Offer You Can't Refuse; Swords to Plowshares, Path to Exile, Darksteel Mutation, Imprisoned in the Moon, Grasp of Fate and Aura of Silence; Cyclonic Rift, Supreme Verdict, Toxic Deluge and Winds of Rath.

## Strategy

Zur attacks every turn behind Lightning Greaves or Swiftfoot Boots and fetches the enchantment the moment calls for: a card engine (Necropotence, Rhystic Study, Mystic Remora), a lock (Rule of Law, Solemnity, Blind Obedience, Propaganda, Ghostly Prison, Rest in Peace) or an armor Aura that turns Zur into a lifelinking, unblockable threat under Greater Auramancy. Eidolon of Rhetoric, Grand Arbiter Augustin IV, Narset and Opposition Agent tax and blank the other seats while the counter suite holds the line. The tutors assemble Heliod and Walking Ballista for the kill.

## Sim modeling notes

Model these first; if any is Partial or unmodeled, this deck plays below its real strength and its results should be flagged.

Zur's attack trigger (enchantment MV ≤ 3 onto the battlefield); Necropotence card draw; Heliod + Walking Ballista; free counterspells; the spell limits (Rule of Law, Eidolon of Rhetoric); Solemnity's counter lock (with Phyrexian Unlife); the armor Auras (Ethereal Armor, Steel of the Godhead, Diplomatic Immunity); Rest in Peace graveyard exile. Delney, Estrid's Invocation and Imprisoned in the Moon are Approximate (see data/audit.toml).

## Decklist by type (100)

**Commander (1).** Zur the Enchanter

**Creatures (12).** Delney, Streetwise Lookout, Drannith Magistrate, Eidolon of Rhetoric, Esper Sentinel, Grand Abolisher, Grand Arbiter Augustin IV, Heliod, Sun-Crowned, Mesa Enchantress, Opposition Agent, Sun Titan, Thassa's Oracle, Walking Ballista

**Planeswalkers (1).** Narset, Parter of Veils

**Enchantments (23).** All That Glitters, Aura of Silence, Blind Obedience, Copy Enchantment, Darksteel Mutation, Diplomatic Immunity, Estrid's Invocation, Ethereal Armor, Ghostly Prison, Grasp of Fate, Greater Auramancy, Imprisoned in the Moon, Mirrormade, Mystic Remora, Necropotence, Phyrexian Unlife, Propaganda, Rest in Peace, Rhystic Study, Rule of Law, Smothering Tithe, Solemnity, Steel of the Godhead

**Artifacts (11).** Arcane Signet, Azorius Signet, Dimir Signet, Fellwar Stone, Lightning Greaves, Orzhov Signet, Sol Ring, Swiftfoot Boots, Talisman of Dominance, Talisman of Hierarchy, Talisman of Progress

**Sorceries (5).** Demonic Tutor, Idyllic Tutor, Supreme Verdict, Toxic Deluge, Winds of Rath

**Instants (14).** An Offer You Can't Refuse, Counterspell, Cyclonic Rift, Dark Ritual, Dovin's Veto, Enlightened Tutor, Fierce Guardianship, Force of Will, Mana Drain, Mystical Tutor, Path to Exile, Swan Song, Swords to Plowshares, Vampiric Tutor

**Lands (33).** Adarkar Wastes, Arcane Sanctum, Caves of Koilos, City of Brass, Command Tower, Drowned Catacomb, Exotic Orchard, Flooded Strand, Glacial Fortress, Godless Shrine, Hall of Heliod's Generosity, Hallowed Fountain, Isolated Chapel, Marsh Flats, Morphic Pool, Polluted Delta, Raffine's Tower, Reliquary Tower, Sea of Clouds, Underground River, Vault of Champions, Watery Grave, 4 Island, 3 Swamp, 4 Plains

## Import list (100)

```
1 Adarkar Wastes
1 All That Glitters
1 An Offer You Can't Refuse
1 Arcane Sanctum
1 Arcane Signet
1 Aura of Silence
1 Azorius Signet
1 Blind Obedience
1 Caves of Koilos
1 City of Brass
1 Command Tower
1 Copy Enchantment
1 Counterspell
1 Cyclonic Rift
1 Dark Ritual
1 Darksteel Mutation
1 Delney, Streetwise Lookout
1 Demonic Tutor
1 Dimir Signet
1 Diplomatic Immunity
1 Dovin's Veto
1 Drannith Magistrate
1 Drowned Catacomb
1 Eidolon of Rhetoric
1 Enlightened Tutor
1 Esper Sentinel
1 Estrid's Invocation
1 Ethereal Armor
1 Exotic Orchard
1 Fellwar Stone
1 Fierce Guardianship
1 Flooded Strand
1 Force of Will
1 Ghostly Prison
1 Glacial Fortress
1 Godless Shrine
1 Grand Abolisher
1 Grand Arbiter Augustin IV
1 Grasp of Fate
1 Greater Auramancy
1 Hall of Heliod's Generosity
1 Hallowed Fountain
1 Heliod, Sun-Crowned
1 Idyllic Tutor
1 Imprisoned in the Moon
1 Isolated Chapel
1 Lightning Greaves
1 Mana Drain
1 Marsh Flats
1 Mesa Enchantress
1 Mirrormade
1 Morphic Pool
1 Mystic Remora
1 Mystical Tutor
1 Narset, Parter of Veils
1 Necropotence
1 Opposition Agent
1 Orzhov Signet
1 Path to Exile
1 Phyrexian Unlife
1 Polluted Delta
1 Propaganda
1 Raffine's Tower
1 Reliquary Tower
1 Rest in Peace
1 Rhystic Study
1 Rule of Law
1 Sea of Clouds
1 Smothering Tithe
1 Sol Ring
1 Solemnity
1 Steel of the Godhead
1 Sun Titan
1 Supreme Verdict
1 Swan Song
1 Swiftfoot Boots
1 Swords to Plowshares
1 Talisman of Dominance
1 Talisman of Hierarchy
1 Talisman of Progress
1 Thassa's Oracle
1 Toxic Deluge
1 Underground River
1 Vampiric Tutor
1 Vault of Champions
1 Walking Ballista
1 Watery Grave
1 Winds of Rath
1 Zur the Enchanter
4 Island
3 Swamp
4 Plains
```
