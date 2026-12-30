# Tatyova — Simic Landfall Ramp

Opponent pool deck — **Tier 1: High Bracket 2 / Low Bracket 3**. Axis: Ramp / goldfish value.

- **Commander:** Tatyova, Benthic Druid
- **Color identity:** Blue, Green
- **Bracket:** 2 under Wizards' 2026-12-14 Brackets update: no Game Changers, no two-card combos.
- **Game Changers (0):** none
- **Combos:** None.
- **Lands:** 38 (13 nonbasic + 25 basic)

## Role in the pool

Speed-to-beat for a low-interaction goldfish deck. If your deck can't pressure or disrupt a ramp player, this is the one that runs away.

## At the table

- **Plan:** Ramps with Llanowar Elves, Sakura-Tribe Elder, Wood Elves, Cultivate, Kodama's Reach, Three Visits and Lotus Cobra, then plays two or three lands a turn. Tatyova, Benthic Druid draws a card and gains 1 life for each land. Exploration, Azusa, Dryad of the Ilysian Grove, Oracle of Mul Daya, Loot, Druid Class, Summer Bloom and Wrenn and Seven add land drops.
- **Wins by:** Turns lands into a board: Avenger of Zendikar, Scute Swarm, Rampaging Baloths, Zendikar's Roil and Khalni Heart Expedition make bodies, and Beanstalk Giant, Bonny Pall's Beau, Wrenn and Seven's Treefolk and Mossborn Hydra grow with the land count. Ancient Greenwarden doubles landfall; Ramunap Excavator replays lands from the graveyard.
- **Watch out for:** It usually does little to you, so pressure it early before the land count snowballs. Avenger of Zendikar or Ancient Greenwarden with a few land drops is a huge board in one turn. Hold removal for Tatyova, Aesi and Avenger.
- **Interaction:** Counterspell, Arcane Denial, Negate and Deprive. Beast Within, Reclamation Sage and Broken Bond answer threats. Aetherize resets combat.

## Strategy

Play two or three lands a turn and turn each one into a card and a life with Tatyova. Exploration, Azusa, Dryad, Oracle of Mul Daya, Loot, Druid Class, Aesi and Summer Bloom supply the extra drops; Wrenn and Seven, Retreat to Coralhelm, Entish Restoration and Roiling Regrowth put several lands in at once. Avenger of Zendikar, Scute Swarm, Rampaging Baloths, Zendikar's Roil and Retreat to Kazandu convert the land count into a board, and the land-sized threats (Beanstalk Giant, Beau, Wrenn's Treefolk, Mossborn Hydra) end it. Interaction is light and reactive: a few counters, Beast Within and Aetherize.

## Sim modeling notes

Model these first; if any is Partial or unmodeled, this deck plays below its real strength and its results should be flagged.

Tatyova (landfall: draw + gain 1); extra land drops (Exploration, Azusa, Dryad, Oracle of Mul Daya, Loot, Druid Class, Summer Bloom, Urban Evolution); lands put in several at once (Wrenn and Seven's 0, Entish Restoration, Roiling Regrowth); Avenger/Scute Swarm/Baloths landfall token output; the land-sized threats (Beanstalk Giant, Beau, Wrenn's Treefolk); Ancient Greenwarden's doubled landfall. All are modeled (impls/t12_tatyova_teysa.rs and the compiled patterns); Fertile Footsteps waits in the hand instead of exile.

## Decklist by type (100)

**Commander (1).** Tatyova, Benthic Druid

**Creatures (27).** Aesi, Tyrant of Gyre Strait, Ancient Greenwarden, Avenger of Zendikar, Azusa, Lost but Seeking, Beanstalk Giant // Fertile Footsteps, Bonny Pall, Clearcutter, Coiling Oracle, Courser of Kruphix, Dryad of the Ilysian Grove, Eternal Witness, Llanowar Elves, Llanowar Scout, Loot, Exuberant Explorer, Lotus Cobra, Mossborn Hydra, Oracle of Mul Daya, Rampaging Baloths, Ramunap Excavator, Reclamation Sage, Sakura-Tribe Elder, Sakura-Tribe Scout, Scaled Herbalist, Scute Swarm, Sporemound, Springbloom Druid, Tireless Provisioner, Wood Elves

**Enchantments (6).** Druid Class, Exploration, Khalni Heart Expedition, Retreat to Coralhelm, Retreat to Kazandu, Zendikar's Roil

**Artifacts (4).** Arcane Signet, Sol Ring, Swiftfoot Boots, Thought Vessel

**Sorceries (11).** Broken Bond, Cultivate, Explore, Farseek, Kodama's Reach, Nature's Lore, Rampant Growth, Skyshroud Claim, Summer Bloom, Three Visits, Urban Evolution

**Instants (12).** Aetherize, Arcane Denial, Beast Within, Counterspell, Deprive, Entish Restoration, Eureka Moment, Growth Spiral, Harrow, Negate, Planar Genesis, Roiling Regrowth

**Lands (38).** Blighted Woodland, Brokers Hideout, Command Tower, Evolving Wilds, Hinterland Harbor, Myriad Landscape, Reliquary Tower, Simic Growth Chamber, Temple of Mystery, Terramorphic Expanse, Thornwood Falls, Vineglimmer Snarl, Yavimaya Coast, 14 Forest, 11 Island

**Planeswalkers (1).** Wrenn and Seven

## Import list (100)

```
1 Aesi, Tyrant of Gyre Strait
1 Aetherize
1 Ancient Greenwarden
1 Arcane Denial
1 Arcane Signet
1 Avenger of Zendikar
1 Azusa, Lost but Seeking
1 Beanstalk Giant // Fertile Footsteps
1 Beast Within
1 Blighted Woodland
1 Bonny Pall, Clearcutter
1 Broken Bond
1 Brokers Hideout
1 Coiling Oracle
1 Command Tower
1 Counterspell
1 Courser of Kruphix
1 Cultivate
1 Deprive
1 Druid Class
1 Dryad of the Ilysian Grove
1 Entish Restoration
1 Eternal Witness
1 Eureka Moment
1 Evolving Wilds
1 Exploration
1 Explore
1 Farseek
1 Growth Spiral
1 Harrow
1 Hinterland Harbor
1 Khalni Heart Expedition
1 Kodama's Reach
1 Llanowar Elves
1 Llanowar Scout
1 Loot, Exuberant Explorer
1 Lotus Cobra
1 Mossborn Hydra
1 Myriad Landscape
1 Nature's Lore
1 Negate
1 Oracle of Mul Daya
1 Planar Genesis
1 Rampaging Baloths
1 Rampant Growth
1 Ramunap Excavator
1 Reclamation Sage
1 Reliquary Tower
1 Retreat to Coralhelm
1 Retreat to Kazandu
1 Roiling Regrowth
1 Sakura-Tribe Elder
1 Sakura-Tribe Scout
1 Scaled Herbalist
1 Scute Swarm
1 Simic Growth Chamber
1 Skyshroud Claim
1 Sol Ring
1 Sporemound
1 Springbloom Druid
1 Summer Bloom
1 Swiftfoot Boots
1 Tatyova, Benthic Druid
1 Temple of Mystery
1 Terramorphic Expanse
1 Thornwood Falls
1 Thought Vessel
1 Three Visits
1 Tireless Provisioner
1 Urban Evolution
1 Vineglimmer Snarl
1 Wood Elves
1 Wrenn and Seven
1 Yavimaya Coast
1 Zendikar's Roil
14 Forest
11 Island
```
