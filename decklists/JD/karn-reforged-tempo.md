# Karn, Legacy Reforged — Artifact Tempo (Colourless, Bracket 4)

Karn, Legacy Reforged is a five-mana artifact creature that is as big as your biggest artifact and, every upkeep, adds
{C} for each artifact you control. That mana can't cast nonartifact spells, but it pays for artifact spells and for every
ability cost: equip, Mystic Forge, Skullclamp and land abilities such as Karn's Bastion. The deck is built to land
him on turn 2 or 3 with fast mana, then turn each later artifact into more mana: a Sword or a Clamp ramps like a rock, so
the plan is to cast cheap artifacts, equip, and end the game with a hexproof or unblockable Karn, with Wurmcoil Engine,
Blightsteel Colossus, the three Eldrazi titans and the planeswalkers behind him. Mana Crypt and Jeweled Lotus (the turn-1 Karn line) are banned in
Commander, so the fastest start is turn 2. Emrakul, the Aeons Torn is banned in Commander too, and is played here as JD's house rule.
The deck is colourless, so All Is Dust, Ugin, the Spirit Dragon's -X and Ugin, the Ineffable's -3 hit only the
opponents' coloured permanents. It is weak to artifact removal that exiles or destroys everything (Vandalblast, Bane of
Progress, Austere Command), to Collector Ouphe, Null Rod and Stony Silence, to a counterspell on Karn when he is cast, and
to chump blockers when Karn has no evasion. **Every number below is a count from the list or a labelled estimate; sim results are in `audit/karn_reforged/FINDINGS.md`.**

| | |
|---|---|
| **Commander** | Karn, Legacy Reforged ({5}, legendary artifact creature — Golem, power and toughness each equal to the greatest mana value among artifacts you control; colourless) |
| **Bracket** | 4: six Game Changers, one lock and one one-sided sweeper (Nevinyrral's Disk with Darksteel Forge); no infinite line that ends the game. Played against Tier 4 and Tier 5 |
| **Game Changers (6)** | Ancient Tomb, Grim Monolith, Mana Vault, Mishra's Workshop, Mox Diamond, The One Ring |
| **House rule** | Emrakul, the Aeons Torn is banned in Commander and is in this list by JD's house rule (`allow_banned` for `karn_reforged` in `data/my_decks.toml`). Do not take it out for legality |
| **Simulator** | Deck key `karn_reforged`, tiers t4-t5; findings in `audit/karn_reforged/FINDINGS.md`, history in `decklists/CHANGELOG.md`; plan file `data/plans/karn_reforged.toml`. Darksteel Forge, Molecule Man and the current artifact package are Full; the limits are under Limits |
| **Buys** | None: every card not owned is proxied; current statuses are in `data/ownership.toml` |

## Strategy

### The commander

**Karn, Legacy Reforged** ({5}, colourless). *Karn's power and toughness are each equal to the greatest mana value among
artifacts you control. At the beginning of your upkeep, add {C} for each artifact you control. This mana can't be spent to
cast nonartifact spells. Until end of turn, you don't lose this mana as steps and phases end.*

- He is an artifact himself, so he is at least 5/5 and counts himself. Blightsteel Colossus (mana value 12) makes him 12/12; Darksteel Forge (mana value 9) makes him 9/9.
- The mana comes at upkeep and lasts the turn: with six artifacts that is {C}{C}{C}{C}{C}{C} for artifact spells and
  abilities, on top of your lands. The twelve nonartifact spells in the deck (six planeswalkers, All Is Dust, Molecule Man, Kozilek's Command and the three Eldrazi titans) need lands,
  Sol Ring or other rocks, not Karn's mana. Mishra's Workshop pays for artifact spells only, so it also can't cast them.
- **Fast starts.** Turn 2 Karn needs {5}: Sol Ring plus Ancient Tomb, Mana Vault, Grim Monolith, Lotus Petal or
  Mishra's Workshop, or Mox Diamond plus Mana Vault, Grim Monolith or Mishra's Workshop. Mox Opal needs three artifacts,
  so it is not a turn-2 piece.
- **If he is removed.** Command Beacon ({T}, sacrifice) puts him into your hand from the command zone, so he is cast
  from hand without commander tax (from the command zone the recasts cost {7}, then {9}). Swiftfoot Boots (hexproof), Lightning Greaves (shroud and haste) and Mithril Coat (indestructible) keep him
  alive; Champion's Helm gives hexproof for equip {1} because he is legendary.
  **Darksteel Forge** ({9}) gives every artifact you control indestructible, Karn and the whole artifact board included, against destroy effects
  and lethal damage; Karn's upkeep mana pays for it. None of them stops an exile or bounce wipe. **Nevinyrral's Disk** ({4}, enters
  tapped; {1}, {T}: destroy all artifacts, creatures and enchantments) is a one-sided sweeper only while Darksteel Forge is out:
  Karn and every artifact we control are indestructible, the Disk included, so the opponents' permanents die and only a
  nonartifact creature of ours (Molecule Man and any Eldrazi titan; Kozilek and Emrakul then shuffle your graveyard in) goes with them. Without the Forge it destroys Karn and the whole artifact board,
  so it is useless or harmful then: do not activate it. Karn's upkeep mana pays its {1}.

### The packages

1. **Fast mana (16 cards).** Sol Ring, Mana Vault, Grim Monolith, Mox Opal, Lotus Petal, Mox Diamond, Unstable Obelisk,
   Liquimetal Torque, Thran Dynamo, Mind Stone, Thought Vessel, Everflowing Chalice, Worn Powerstone, Coalition Relic, Fellwar Stone and Solemn
   Simulacrum. Every one is also an artifact for Karn's count. Unwinding Clock untaps the artifacts you control during an opponent's untap step. Unstable Obelisk
   taps for {C} every turn and, late, for {7} and {T} (Karn's mana pays) is sacrificed to destroy any permanent. Liquimetal Torque
   taps for {C} or makes a nonland permanent an artifact until end of turn: Ugin, the Spirit Dragon becomes an artifact and Karn
   grows to 8/8; a person can also aim it at an opponent's permanent while Karn, the Great Creator is out, which stops that
   permanent's activated abilities for the turn. *Chrome Mox, Mox Amber, Arcane
   Signet and Commander's Sphere are not in the list: they cannot make mana with a colourless commander.*
2. **Cheap artifacts (5).** Ornithopter, Hangarback Walker, Foundry
   Inspector, Retrofitter Foundry and Wayfarer's Bauble raise Karn's count for little, and Hangarback
   Walker and Retrofitter Foundry are mana sinks for the Karn mana.
3. **Card flow and tutors (7).** Skullclamp turns every X/1 into cards, The One Ring protects and draws, Mystic Forge
   plays the top artifact, Scroll Rack sinks Karn's mana, Sensei's Divining Top finds the next piece,
   Expedition Map fetches the land you need (an Urza land, Mutavault, Rogue's Passage), Sculpting Steel copies the best artifact (it can't copy Karn while he is on the battlefield without losing one to the legend rule),.
4. **Equipment and threats (12).** Six Swords and equipment (Fire and Ice, Feast and Famine,
   Buster Sword, Sword of the Animist, Batterskull, Umezawa's Jitte), Shadowspear, Champion's Helm and Whispersilk
   Cloak (unblockable and shroud), Wurmcoil Engine, Steel Hellkite and Blightsteel
   Colossus. Rogue's Passage ({4}, {T}) makes Karn unblockable too, paid by Karn's mana. Sword of the Animist ({2}, equip {2}
   paid by Karn's mana) gives +1/+1 and, each time the equipped creature attacks, puts a basic land (a Wastes) onto the battlefield tapped:
   lands that cast the nonartifact cards, the titans and the stuck six-drops and bigger. Buster Sword ({3}, equip {2}) gives +3/+2 and, when the
   equipped creature deals combat damage to a player, draws a card and then casts a spell from hand with mana value up to that damage
   for free. Karn's power is his greatest artifact's mana value (9 with Darksteel Forge, 12 with Blightsteel), so a hit deals 8 to 15
   damage and casts nearly anything in hand: Molecule Man, a planeswalker, Mycosynth Lattice, Blightsteel.
5. **Planeswalkers (6).** Tezzeret, Cruel Captain, Karn, the Great Creator (opponents' artifacts can't use their abilities),
   Karn, Scion of Urza, Karn, Living Legacy, Ugin, the Ineffable and Ugin, the Spirit Dragon. **Karn, Living Legacy** ({4}, loyalty 4, a
   nonartifact spell: lands and rocks cast it, not Karn's mana). +1: a tapped Powerstone token, an artifact that taps for {C} that pays
   for artifact spells and abilities only; each one is one more artifact for Karn's upkeep mana and for Tezzeret's loyalty trigger.
   -1: pay any amount of mana, look at that many cards from the top of your library, put one into your hand and the rest on the bottom
   in a random order; Karn's upkeep mana lasts the turn, so it pays the {X} (and so do the Powerstones), and with eight artifacts that is
   a dig eight deep. -7: an emblem, "tap an untapped artifact you control: this emblem deals 1 damage to any target": with Unwinding Clock
   it fires again in each opponent's untap step, and with Mycosynth Lattice every permanent you control can tap for it. She is its own name, so the legend
   rule never touches her beside the other two Karns; Karn's Bastion proliferates her loyalty with the others. She is weak to a table that
   attacks her: at loyalty 5 after the first +1 she dies to a token board (Krenko's or Edgar's tokens) or any creature with power 5 or more,
   and Powerstone tokens do not block, so she is a card for turns when the table is not attacking her.
6. **Interaction (7).** Pithing Needle, Duplicant, Spine of Ish Sah, All Is Dust, The Mightstone and
   Weakstone (-5/-5 or draw two, and it is an artifact that Karn's mana pays for), Kozilek's Command ({X}{C}{C} instant, choose two:
   exile a creature with mana value X or less, scry X then draw, X 0/1 Spawn tokens, or exile X cards from graveyards; lands and
   rocks pay, not Karn's mana) and Nevinyrral's Disk (a sweeper that works only with Darksteel Forge, see above).
7. **Late engines (4) and enablers (2).** Mycosynth Golem, Mycosynth Lattice (every permanent becomes an artifact, so Karn's upkeep mana
   counts every permanent you control and his size is the greatest mana value among your permanents; it also makes everything
   colourless, which turns off All Is Dust and Ugin, the Spirit Dragon's -X, so don't count them live with it out; with Karn,
   the Great Creator it locks the opponents' lands, see below), Platinum Angel, Molecule Man ({6}, a legendary 5/5 colourless
   creature: nonland cards in your hand have miracle {0}, so the card you draw first each turn can be cast for {0}; a stuck seven-drop
   drawn that way costs nothing, and Scroll Rack or Sensei's Divining Top can set the top card first; it is a nonartifact spell, so Karn's
   mana cannot pay for it), Quicksilver Amulet and Steel Overseer. Quicksilver Amulet ({4}, {T}: put a creature card from your hand
   onto the battlefield, at instant speed and without casting it, so a counterspell and cast triggers never see it) is paid by Karn's mana:
   it puts Blightsteel Colossus, Mycosynth Golem or a titan (Kozilek, Ulamog or Emrakul, which then skips its cast trigger: no four cards, no
   half-library exile, no extra turn) onto the battlefield for
   {4}. It works only from the hand (not the command zone: after Command Beacon returns Karn to your hand it can put him in), and with only 15 other creatures it often has nothing worth casting: keep
   it for a hand that holds a seven-drop or bigger.
8. **The pump (3).** Thran Weaponry ({4}, echo {4}; you may choose not to untap it; {2}, {T}: all creatures get +2/+2 for as long as it
   remains tapped), with Voltaic Key ({1}, {T}: untap target artifact) and Galvanic Key (flash; {3}, {T}: untap target artifact). Karn's mana pays
   for all of it. On the rules as written (no official ruling was found) every activation gives its own +2/+2 while Weaponry stays tapped, so with
   all the activations on the stack before any resolves, untapping Weaponry in response to each one and activating it again, the pumps stack:
   the two Keys can untap it twice, so three activations (+6/+6) for about {10}, and a Key can untap the other Key, but that only restores one
   untap for each one spent. Use it only after blockers are declared with Karn unblocked (Whispersilk Cloak, Rogue's Passage): it pumps every
   creature, so before blocks it grows the blockers, and left tapped through the opponents' turns it grows their attackers. Play it with
   Unwinding Clock out, which untaps Weaponry at the next opponent's untap step and ends the pump, or hold back one untap to end it yourself. The AI loops only when
   it kills the last opponent, or with Clock out, or with one untap held back to end the pump after combat damage.
   Echo is paid at the next upkeep: order Karn's mana trigger first and pay it with his mana. Removal on Weaponry in response makes every
   pending activation do nothing.

9. **The Eldrazi titans (5).** Ulamog, the Defiler, Kozilek, Butcher of Truth, Emrakul, the Aeons Torn, Eye of Ugin and Urza's Incubator. The
   three titans are colourless creatures, not artifacts: Karn's mana cannot cast them, lands and rocks pay, and Darksteel Forge does not cover them.
   - **Kozilek** ({10}, 12/12): when you cast it, draw four cards (a refuel). Annihilator 4. When it is put into a graveyard from anywhere, its
     owner shuffles their graveyard into their library.
   - **Ulamog** ({10}, 7/7 before counters): when you cast it, target opponent exiles the top half of their library, rounded up. It enters with
     +1/+1 counters equal to the greatest mana value among cards in exile and has annihilator X, X being its +1/+1 counters. The cast trigger
     resolves before Ulamog does, so the cards it exiles count. Ward, sacrifice two permanents: an opponent who targets it pays two permanents
     or the spell or ability is countered.
   - **Emrakul** ({15}, 15/15 flier): can't be countered; when you cast it, take an extra turn after this one (a second Karn upkeep and a second attack).
     Protection from spells that are one or more colours: coloured removal spells and coloured damage spells (Swords to Plowshares, Path to Exile,
     Blasphemous Act) cannot target or hurt her, while a wrath, Toxic Deluge, an edict, an overloaded Cyclonic Rift and any ability of a coloured
     permanent still can. Annihilator 6. Shuffles the graveyard in like Kozilek. Banned in Commander: JD's house rule.
   - **Eye of Ugin** (legendary land that makes no mana): colourless Eldrazi spells you cast cost {2} less (the three titans, All Is Dust and
     Kozilek's Command). {7}, {T}: search your library for a colourless creature card, reveal it and put it into your hand: a titan, Wurmcoil Engine,
     Blightsteel Colossus, Platinum Angel and the rest. Karn's mana pays the {7}: with seven artifacts, his upkeep alone pays one tutor each turn.
     Expedition Map can fetch it.
   - **Urza's Incubator** ({3} artifact): as it enters, name Eldrazi; creature spells of that type cost {2} less (the three titans, not All Is Dust or
     Kozilek's Command). It is an artifact, so Karn's mana pays for it and it counts toward Karn's size and upkeep mana.
   - **What each titan costs:** {10} Kozilek, {10} Ulamog, {15} Emrakul at base; {8}, {8} and {13} with Eye of Ugin; {6}, {6} and {11} with Eye and
     the Incubator; {4}, {4} and {9} with Ugin, the Ineffable out as well (it takes {2} off every colourless spell). Lands and rocks pay all of it.
   - **What Karn's mana does pay:** the Incubator, Eye's {7} tutor, Quicksilver Amulet's {4}, equip for Swiftfoot Boots (Lightning Greaves equips for {0}, so Karn's mana pays only the Boots' {1}; either gives a
     titan haste) and Grim Monolith's {4} untap (which turns Karn's mana into {C}{C}{C} from the Monolith that can pay for a titan). Mystic Forge lets you cast a
     titan from the top of your library, paid with lands and rocks.
   - **The free routes keep the cast trigger:** Buster Sword's free cast on a combat hit of 10 or more damage (Kozilek, Ulamog) or 15 or more (Emrakul), and
     Molecule Man's miracle {0} on the first card you draw each turn. Quicksilver Amulet puts a titan in without casting it and loses the trigger.
   - **The Disk and the Forge:** the titans are not artifacts, so Darksteel Forge does not make them indestructible and Nevinyrral's Disk destroys
     them; Kozilek and Emrakul then shuffle the graveyard back in. With Mycosynth Lattice out, every permanent is an artifact: the Forge covers the
     titans, Karn's size and upkeep count them (Emrakul makes Karn 15/15), and every spell is colourless, which turns off Emrakul's protection.
   - **They are all colourless,** so All Is Dust and Ugin, the Spirit Dragon's -X spare them. None of them answers a combo on its own cast.

### How the deck wins

1. **Commander damage and combat.** Karn is 5/5 at minimum. Equipped and unblockable (Whispersilk Cloak, Rogue's Passage)
   he needs 21 commander damage: four hits as a 5/5, and fewer as he grows (Blightsteel makes him 12/12) or carries a
   Sword or Batterskull.
2. **Karn, the Great Creator + Mycosynth Lattice.** Every opposing permanent is an artifact and its activated abilities can't
   be activated, so the opponents' lands stop making mana.
3. **Wurmcoil, Blightsteel and the Ugins** close when the commander plan is stopped.
4. **The titans.** Lands and rocks cast Kozilek or Ulamog ({10}, down to {4} with Eye of Ugin, the Incubator and Ugin, the Ineffable) and Emrakul
   ({15}, down to {9}). Each attack of a titan makes the defender sacrifice four, six or X permanents of their choice, lands included, so a
   few swings strip a board.
5. **The Living Legacy emblem.** Karn, Living Legacy reaches loyalty 7 after three +1s, so the -7 comes on her fourth turn (her third if Karn's Bastion proliferates her at the end of her first two turns); its -7 emblem
   turns every untapped artifact into a 1-damage ping at instant speed, which clears X/1 token boards and finishes a player when the artifact
   board is large.

### Game plan

Turn 1: a fast rock or a cheap artifact. Turn 2-3: Karn, with a protection piece ready if you can.
Each upkeep: count the artifacts, then spend Karn's mana first (on equip, Mystic Forge, Skullclamp, Rogue's Passage, Karn's Bastion and
artifact spells) and keep lands and rocks for the nonartifact cards. Wasteland can destroy only a nonbasic land; Strip
Mine any land. Use them on a utility or fixing land when it costs the opponent the most.

### Mulligans

Keep: any hand with a fast rock and Karn in reach (two or more of Sol Ring, Mox Diamond, Ancient Tomb, Mana Vault, Grim
Monolith, Mox Opal, Lotus Petal, Mishra's Workshop); any hand with a cheap artifact engine (Skullclamp plus Hangarback
Walker or Ornithopter) and a land. Mulligan: only lands with no artifact; only five-plus-drops; no land and no fast mana.

## Limits (what the simulator and the engine do not do)

- Sim results are in `audit/karn_reforged/FINDINGS.md`; nothing here is a measured number.
- Karn's mana is modelled to cast only artifact spells and to pay ability costs.
- The list has no infinite line that ends the game. The Sensei's Divining Top + Mystic Forge draw loop (with Foundry Inspector or Ugin, the Ineffable) has no payoff card, and the simulator plays no loop.
- Nevinyrral's Disk is a liability without Darksteel Forge: the AI activates it when the opponents lose clearly more than we do (indestructible is counted); whether it casts or holds the Disk before the Forge is out was not checked.
- Kozilek's Command: the simulator pays its {C}{C} with any two mana (a real table needs colourless mana); few of this deck's sources make coloured mana, so the overstatement is small. The AI spends all spare mana on X and takes the best two modes; it may not hold the card for a response.
- Karn's Bastion proliferates at the end of the turn when it helps; whether Karn's upkeep mana can pay for it at the end step in the engine was not checked.
- Liquimetal Torque's second ability is used by the AI in one case only (Karn is ready to attack and a nonartifact permanent of ours has a mana value two or more above his size); a person can always use it.
- Buster Sword's free cast needs combat damage to a player, so it does nothing when Karn is blocked. The AI casts the highest-mana-value permanent in hand that the damage covers (or an instant or sorcery worth casting free); a person picks or declines.
- Sword of the Animist can fetch only Wastes here (the deck's only basic land type; ten in the library).
- Ulamog, the Defiler, Kozilek, Butcher of Truth, Emrakul, the Aeons Torn and Eye of Ugin are not modelled yet. The simulator plays them without their effects (no annihilator, no cast triggers, no graveyard shuffle, no protection, no ward, no cost reduction and no tutor) until the Karn engine work lands.
- Urza's Incubator: the simulator's AI names the creature type that is most common in the deck, which is Golem here, not Eldrazi, until the Karn engine work lands.
- Karn, Living Legacy is not modelled yet (Unmodeled: a stub record with her three abilities unparsed). The simulator plays her without her abilities (no Powerstone, no dig, no emblem). Her -1 is paid from Karn's upkeep mana, which lasts the turn, and from Powerstones. Practice mode does not offer a person any of her abilities yet, so at a real table she does all of this and in the simulator's practice mode she is a {4} planeswalker with no activations.

### Affinity, copy land and named-ability denial

Mycosynth Golem gives your artifact creature spells affinity for artifacts. Hall of Echoes can become a copy of a
creature you control until end of turn for {5}, and disables your legend rule for the turn. Pithing Needle names a card
and stops activated abilities of sources with that name except mana abilities. These support artifact deployment,
reuse a creature for a turn, and disrupt an opposing ability; the Needle supplies no untap or evasion ability.

## Mana

28 lands: Ancient Tomb, Mishra's Workshop, Urza's Saga, Darksteel Citadel, Command Beacon, Urza's Mine, Urza's Power Plant,
Urza's Tower, Hall of Echoes, Wasteland, Mutavault, Inventors' Fair, Rogue's Passage, Karn's Bastion, War Room, Bonders' Enclave, Buried Ruin,
Eye of Ugin and ten Wastes. The three Urza lands make {C}{C}{C} together and Urza's Saga fetches an artifact with mana cost {0} or {1} (Sol Ring,
Mana Vault, Mox Opal, Lotus Petal, Mox Diamond, Ornithopter, Voltaic Key, Pithing Needle, Wayfarer's Bauble, Skullclamp,
Shadowspear, Sensei's Divining Top, Expedition Map, Mycosynth Golem, Retrofitter Foundry). With
the sixteen mana artifacts, that is 43 mana sources before Karn (Eye of Ugin makes no mana). Karn's Bastion ({T}: {C}; {4}, {T}: proliferate) is paid by Karn's
mana: it adds a loyalty counter to every planeswalker (Karn, the Great Creator, Karn, Scion of Urza, Karn, Living Legacy, Tezzeret and both Ugins), a charge
counter to Everflowing Chalice, +1/+1 counters to Hangarback Walker, and a lore counter to Urza's Saga. War Room draws for {3} and no life, because Karn has no
colours. Bonders' Enclave draws for {3} and {T} when you control a creature with power 4 or more (Karn is at least 5/5).
Ten Wastes are the only basic lands, so Sword of the Animist and Wayfarer's Bauble each find one of ten; neither can find Eye of Ugin, a nonbasic land that
Expedition Map can fetch. Eye of Ugin taps for nothing: it is a reducer and a tutor, not a mana source.

## Bracket and Rule 0

**Bracket 4,** with six Game Changers: **Ancient Tomb**, **Grim Monolith**, **Mana Vault**, **Mishra's Workshop**,
**Mox Diamond** and **The One Ring**. It has one extra turn (Emrakul, the Aeons Torn's cast trigger). It does have land destruction (Wasteland, one land).

Disclose before the game:

- **The six Game Changers** above.
- **Lock:** Karn, the Great Creator with Mycosynth Lattice (the opponents' lands can't be activated).
- **Infinite card draw, no kill:** Sensei's Divining Top with Mystic Forge and Foundry Inspector (or Ugin, the Ineffable) draws the library; no card in the list turns it into damage. There is no infinite line that ends the game.
- **One-sided sweeper:** Nevinyrral's Disk with Darksteel Forge destroys the opponents' artifacts, creatures and enchantments while our artifacts are indestructible.
- **Repeatable damage:** Karn, Living Legacy's -7 emblem pings for 1 for each untapped artifact; it is not an infinite and not a lock, but it can kill a table with a large artifact board.
- **Land destruction:** Wasteland.
- **Extra turn and annihilator:** Emrakul, the Aeons Torn takes one extra turn when it is cast, and it is banned in Commander, played here as JD's house rule. Ulamog (annihilator X), Kozilek (4) and Emrakul (6) make the defending player sacrifice that many permanents of their choice each time they attack, lands included; Ulamog also exiles half of an opponent's library when it is cast.
- **Tutors:** Urza's Saga (an artifact with mana cost {0} or {1}), Expedition Map (a land) and Karn, the Great Creator's -2 (an artifact from exile).
- **Fast mana:** Sol Ring, Mana Vault, Grim Monolith, Mox Opal, Lotus Petal, Mox Diamond, Ancient Tomb and Mishra's Workshop.

Re-check the official list at https://commanderbrackets.com/faq before an event.

## Decklist by type (100)

**Commander (1).** Karn, Legacy Reforged

**Creatures (15).** Blightsteel Colossus, Duplicant, Emrakul the Aeons Torn, Foundry Inspector, Hangarback Walker, Kozilek Butcher of Truth, Molecule Man, Mycosynth Golem, Ornithopter, Platinum Angel, Solemn Simulacrum, Steel Hellkite, Steel Overseer, Ulamog the Defiler, Wurmcoil Engine

**Lands (28).** Ancient Tomb, Bonders' Enclave, Buried Ruin, Command Beacon, Darksteel Citadel, Eye of Ugin, Hall of Echoes, Inventors' Fair, Karn's Bastion, Mishra's Workshop, Mutavault, Rogue's Passage, Urza's Mine, Urza's Power Plant, Urza's Saga, Urza's Tower, War Room, Wasteland, 10 Wastes

**Planeswalkers (6).** Karn Living Legacy, Karn Scion of Urza, Karn the Great Creator, Tezzeret Cruel Captain, Ugin the Ineffable, Ugin the Spirit Dragon

**Artifacts (48).** Batterskull, Buster Sword, Champion's Helm, Coalition Relic, Darksteel Forge, Everflowing Chalice, Expedition Map, Fellwar Stone, Galvanic Key, Grim Monolith, Lightning Greaves, Liquimetal Torque, Lotus Petal, Mana Vault, Mind Stone, Mithril Coat, Mox Diamond, Mox Opal, Mycosynth Lattice, Mystic Forge, Nevinyrral's Disk, Pithing Needle, Quicksilver Amulet, Retrofitter Foundry, Scroll Rack, Sculpting Steel, Sensei's Divining Top, Shadowspear, Skullclamp, Sol Ring, Spine of Ish Sah, Swiftfoot Boots, Sword of Feast and Famine, Sword of Fire and Ice, Sword of the Animist, The Mightstone and Weakstone, The One Ring, Thought Vessel, Thran Dynamo, Thran Weaponry, Umezawa's Jitte, Unstable Obelisk, Unwinding Clock, Urza's Incubator, Voltaic Key, Wayfarer's Bauble, Whispersilk Cloak, Worn Powerstone

**Sorceries (1).** All Is Dust

**Instants (1).** Kozilek's Command

## Import list (100)

```
1 All Is Dust
1 Ancient Tomb
1 Batterskull
1 Blightsteel Colossus
1 Bonders' Enclave
1 Buried Ruin
1 Buster Sword
1 Champion's Helm
1 Coalition Relic
1 Command Beacon
1 Darksteel Citadel
1 Darksteel Forge
1 Duplicant
1 Emrakul, the Aeons Torn
1 Everflowing Chalice
1 Expedition Map
1 Eye of Ugin
1 Fellwar Stone
1 Foundry Inspector
1 Galvanic Key
1 Grim Monolith
1 Hall of Echoes
1 Hangarback Walker
1 Inventors' Fair
1 Karn's Bastion
1 Karn, Legacy Reforged
1 Karn, Living Legacy
1 Karn, Scion of Urza
1 Karn, the Great Creator
1 Kozilek's Command
1 Kozilek, Butcher of Truth
1 Lightning Greaves
1 Liquimetal Torque
1 Lotus Petal
1 Mana Vault
1 Mind Stone
1 Mishra's Workshop
1 Mithril Coat
1 Molecule Man
1 Mox Diamond
1 Mox Opal
1 Mutavault
1 Mycosynth Golem
1 Mycosynth Lattice
1 Mystic Forge
1 Nevinyrral's Disk
1 Ornithopter
1 Pithing Needle
1 Platinum Angel
1 Quicksilver Amulet
1 Retrofitter Foundry
1 Rogue's Passage
1 Scroll Rack
1 Sculpting Steel
1 Sensei's Divining Top
1 Shadowspear
1 Skullclamp
1 Sol Ring
1 Solemn Simulacrum
1 Spine of Ish Sah
1 Steel Hellkite
1 Steel Overseer
1 Swiftfoot Boots
1 Sword of Feast and Famine
1 Sword of Fire and Ice
1 Sword of the Animist
1 Tezzeret, Cruel Captain
1 The Mightstone and Weakstone
1 The One Ring
1 Thought Vessel
1 Thran Dynamo
1 Thran Weaponry
1 Ugin, the Ineffable
1 Ugin, the Spirit Dragon
1 Ulamog, the Defiler
1 Umezawa's Jitte
1 Unstable Obelisk
1 Unwinding Clock
1 Urza's Incubator
1 Urza's Mine
1 Urza's Power Plant
1 Urza's Saga
1 Urza's Tower
1 Voltaic Key
1 War Room
1 Wasteland
1 Wayfarer's Bauble
1 Whispersilk Cloak
1 Worn Powerstone
1 Wurmcoil Engine
10 Wastes
```
