# Captain Sisay (key `captain_sisay`; `emiel` until 2026-12-20, `trostani` until 2026-12-08): findings

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/captain_sisay_legends.md`: Captain Sisay legends toolbox, Bracket 3, 100 cards; 34 lands, one modal creature/land and 64 other spells besides the commander. **Plan:** `code/data/plans/captain_sisay.toml`; priorities and wishes are PROVISIONAL, unmeasured. **Tiers:** t3 and t4 (`code/data/my_decks.toml`). **Ownership:** confirmed 2027-01-01 in `code/data/ownership.toml`, Temple Garden (ordered) added 2027-01-02; 74 `have`, 4 `proxy`, no missing cards (basics excluded), none provisional.

## Plan (what the deck is meant to do)
- **Engine:** eight mana creatures, rocks and Badgermole Cub develop Captain Sisay; Thousand-Year Elixir permits immediate searches, Puppet Strings adds an untap, and Seedborn Muse untaps the board on each opponent's turn. Sisay finds a legend payoff (Yoshimaru, Reki, Flowering), a threat (Aragorn and Arwen grows the whole team), mana or the answer the table needs. Twenty-three legendary cards in the library, including three lands, give the search useful targets across several jobs. Eight Elves include Reclamation Sage and Aragorn and Arwen, which do not tap for mana; the two doublers are Elspeth, Storm Slayer and Elesh Norn. Karn, Scion of Urza is a searchable card engine that works without Sisay.
- **Wins:** a grown Yoshimaru or a team attack with Akroma's Will, Craterhoof Behemoth, Overwhelming Stampede or Finale of Devastation. A creature tutor finds Muse or Craterhoof; none finds Elixir or Strings. Urza's Ruinous Blast is a searchable reset that also exiles our nonlegendary support and disabling Auras.

## Strengths and weaknesses
Not measured for the current list (no sim has run on it; see Tested). The strategic benefits and costs below are from card text and counts, not measured game outcomes.

## Tested

### 2027-01-02: Evolving Wilds => Temple Garden (JD's choice; list change only, not simulated)
- **Why:** JD ordered the Garden. Evolving Wilds always costs the turn's mana from that land drop.
- **Jobs lost:** a second landfall for Icetill Explorer and Tireless Tracker, a shuffle for Sylvan Library, and one basic fewer left in the library.
- **Jobs gained:** green or white on the turn it is played (2 life, or tapped for none); a Forest Plains, so Sunpetal Grove and Castle Ardenvale enter untapped beside it and Fortified Village can show it.
- **Counts:** lands 34, basics 22, green sources 19 and white 21 unchanged. Every recorded minimum holds with no number changed.
- **Ownership:** Temple Garden is `have` (ordered; no printing line yet), home here and lent to Garth in place of Fortified Village. Evolving Wilds (`have`) is now in no deck. 74 have, 4 proxy.
- **Engine facts (after the verdict):** both lands are Full. No sim.
- **KB:** `cardgen find --name "Temple Garden" --full` (data 2026-12-27).

### 2027-01-01 (later): Sphere of Safety => Kura, the Boundless Sky (JD's choice; list change only, not simulated)
- **Why:** JD's choice. JD's one Kura comes from the Garth deck.
- **Job lost:** the only attack tax, which grew with our enchantments and covered planeswalkers too.
- **Job gained:** a legend Sisay finds (Delighted Halfling makes it uncounterable, Natural Order and Birthing Pod reach it): a 4/4 flying deathtouch blocker that, when it dies, puts up to three lands in hand or makes an X/X Spirit, X our lands. Exile, bounce and Ultima give nothing.
- **Risks:** nothing in the list now stops a wide attack by itself.
- **Counts** (census, chance of at least one in 12 of 99 cards): legendary cards 23 => 24 (minimum 11), stax 4 => 3 (41% => 32%), tokens 5 => 6 (48% => 55%), fixing nonlands 6 => 7 (55% => 61%); creatures 32 => 33, enchantments 9 => 8; average nonland mana value unchanged (3.17); pips {W} 38 => 37, {G} 46 => 48. Every recorded minimum and maximum holds with no number changed.
- **Ownership:** Sphere of Safety (`have`) moves to Tymna/Esior; Kura is `have` (printing neo 200). From JD's tagged list the same day, Reki is `have` (was a proxy; printing plst SOK-142). 74 have, 4 proxy. **Spellbook:** refetched, 0 included, 26 near-misses.
- **Engine facts (after the verdict):** both are Full. No sim.
- **KB:** `cardgen find --name NAME --full` for both cards and the cards that meet them; `cardgen census --deck captain_sisay` on the old and new lists (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2027-01-01: Mask of Memory => Sword of Feast and Famine (JD's choice; list change only, not simulated)
- **Why:** JD's choice. JD owns the Sword: it was in the retired Korvold deck and is in no other live deck.
- **Jobs lost:** card draw on combat damage (two cards, then discard one); the cheaper cost (2 to cast and 1 to equip, now 3 and 2).
- **Jobs gained:** +2/+2; protection from black and from green; the player hit discards a card; all our lands untap, so they pay again after combat (the legend Sisay found, Elixir or Strings, Castle Ardenvale, Karn's Bastion, Minas Tirith, or mana held for Heroic Intervention, Path or Swords). Mana creatures and rocks do not untap.
- **Risks:** the protection is from our own green too: Black Panther cannot move counters onto the wearer, itself included. White, blue and red removal still hits the wearer. No cards come from the hit.
- **Counts** (census, chance of at least one in 12 of 99 cards): draw 11 => 10 (78% => 74%), protection role 6 => 7 (55% => 61%), untap role 3 => 4 (32% => 41%), discard 0 => 1, nonland ramp 15 => 16; average nonland mana value 3.15 => 3.17. Legendary cards, Game Changers (3) and every recorded minimum and maximum unchanged. By the slot rule this is a package change, not slot for slot: the card stops drawing cards.
- **Ownership:** Mask of Memory (`have`) is now in no deck; the Sword is `have` (printing plst 2XM-296). 73 have, 5 proxy. **Spellbook:** refetched, 0 included, 26 near-misses, the same combinations as before; none uses either card.
- **Engine facts (after the verdict):** both are Full. No sim.
- **KB:** `cardgen find --name NAME --full` for both cards and the cards that meet them; `cardgen census --deck captain_sisay --swap "Mask of Memory=>Sword of Feast and Famine"` (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2026-12-31 (later): Chord of Calling => Omnath, Locus of Mana; Satyr Wayfinder => Swords to Plowshares (JD's choice; list change only, not simulated)
- **Why:** JD's choice; both incoming cards are owned, and Chord was a proxy.
- **Jobs lost:** the instant-speed creature tutor, which creatures could convoke, new ones included (Muse or an answer at an opponent's end step now means Eladamri's Call to hand, or Worldly Tutor to the top); a two-mana body that took a land from four cards and put the rest in the graveyard.
- **Jobs gained:** a legend Sisay finds that keeps unspent green mana (Selvala's, Priest's and Archdruid's no longer empties) and grows with it; a second one-mana instant exile.
- **Risks:** spending the mana shrinks Omnath, he has no trample, and the bank is lost if he leaves; Swords gives its target's controller life.
- **Counts:** tutors 6 => 5 (the Creature tutors minimum of 5 now has no spare; Chord left that list's cards, as a cut card does), removal 10 => 11 (census role; 74% => 78% to see one in 12 cards), legendary cards 22 => 23 with Sisay, creatures 32 and instants 7 unchanged, average nonland mana value 3.17 => 3.15, Game Changers 3. No minimum changed.
- **Ownership:** Chord (`proxy`) and Wayfinder (`have`) are in no deck of this list now; Omnath is `have`; Swords is `have`, JD's extra copy (`copies = 2` with Tymna/Esior's). Printings: Swords ice 54; Omnath cmm 310. 73 have, 5 proxy. **Spellbook:** refetched, 0 included, 26 near-misses.
- **Engine facts (after the verdict):** Omnath is Partial (unspent green mana is not kept); Swords is Full; Chord and Wayfinder were Full. No sim.
- **KB:** `cardgen find --name NAME --full` for the cards in and out; `cardgen census --deck captain_sisay` on the old and new lists (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2026-12-31: four cheap real cards for four proxies (JD's choice; list change only, not simulated)
- **Why:** proxies give way to cheap real cards.
- **Swaps:** Temple Garden => Fortified Village; Patriar's Seal => Puppet Strings; Selvala, Heart of the Wilds => Selvala, Explorer Returned; Loran of the Third Path => She-Hulk, Jade Defender.
- **Jobs lost:** a Forest Plains that can always enter untapped (the Village is neither type, so it does not turn on Sunpetal Grove); a rock of any colour; Selvala's large mana in any colour; removal on entering that every blink repeats, and Loran's card draw. **Jobs gained:** an untap or tap for any creature; green mana and life from each parley, with a card for every player; a 4/4 reach trampler that Natural Order finds.
- **Counts:** lands 34, sources ({G} 19, {W} 21), legendary cards 21, Elves 8 and mana creatures 8 unchanged; ramp on top of the lands 14 => 13. Every minimum holds with no number changed.
- **Ownership:** the four out were proxies, the four in are ordered (She-Hulk foil). Shalai, Voice of Plenty `proxy` => `have` (ordered, woc 74). 72 have, 6 proxy. **Spellbook:** refetched, 0 included, near-misses 34 => 25.
- **Engine facts (after the verdict):** Fortified Village is Full. She-Hulk is Partial (the power-up is unmodelled). Puppet Strings is Unmodeled. Selvala, Explorer Returned is Partial and wrong as a mana source: the compiled ability only draws each player a card and adds no {G} and no life, so the engine does not treat her as a mana creature. Open for JD, not accepted.
- **KB:** `cardgen find --name NAME --full` for the cards in and out; `cardgen census --deck captain_sisay` on the new list (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2026-12-29 (later still): Sword of Forge and Frontier => Mask of Memory (JD's choice; list change only, not simulated)
- **Verdict:** slot for slot by the slot rule: one combat-damage card engine for another, both Equipment that Sisay cannot fetch.
- **Gained:** 3 mana to cast and equip instead of 5; two cards drawn to keep, then one discarded, instead of two exiled cards that must be played the same turn.
- **Lost:** +2/+2, protection from red and from green (which also stopped our own green targeting), and the additional land play.
- **Counts:** draw 10 => 10; census protection role 7 => 6 (61% => 55% for at least one in 12 of 99 cards); census nonland ramp 17 => 16 (the Sword's land play); average nonland mana value 3.17 => 3.15. All recorded minimums hold; legendary cards and Game Changers (3) unchanged.
- **Ownership:** the Sword was `proxy`; Mask of Memory is `have` (JD's copy, fic 350); Flowering of the White Tree moves `proxy` => `have` (JD is getting it, hoc 14). 63 have, 15 proxy. **Spellbook:** refetched after both swaps; 0 included, 34 near-misses, the same as before.
- **Engine facts (after the verdict):** both are Full. No sim.
- **KB:** `cardgen find --name NAME --full` for both; `cardgen census --deck captain_sisay --swap "Sword of Forge and Frontier=>Mask of Memory"` (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2026-12-29 (later): Heroes' Podium => Aragorn and Arwen, Wed (JD's choice; list change only, not simulated)
- **Why:** JD asked for the card. Podium was the cut because it is a proxy and grows only legendary creatures.
- **Job lost:** a legend anthem that scales with the number of legends, and a second way to dig for a legendary creature. Legend payoffs 4 => 3 (at least one in 12 of 99 cards, about turn 5: 41% => 32%); Sisay finds the rest.
- **Job gained:** a +1/+1 counter on each other creature, mana creatures and tokens included, and 1 life for each, on entering and on each attack. Conclave Mentor adds a counter each, Elesh Norn doubles the enters trigger, Restoration Angel and the harnessed Mind Stone repeat it. Green, so Natural Order finds it; an Elf for Priest of Titania and Elvish Archdruid. Legendary threats 4 => 5.
- **Costs:** mana value 5 => 6; little on an empty board; no evasion or protection.
- **Verdict:** a package change, not slot for slot: a legend payoff becomes a team-growing threat.
- **Counts:** creatures 31 => 32; artifacts 10 => 9; legendary cards (21 in the library) and Game Changers (3) unchanged; Elves 7 => 8; average nonland mana value 3.15 => 3.17. All recorded minimums hold with no number changed. Bracket 3.
- **Ownership:** Podium was `proxy`; Aragorn and Arwen is `have` (JD's copy, hoc 28). 61 have, 17 proxy. **Spellbook:** see the Mask of Memory entry above (fetched after both swaps).
- **Engine facts (after the verdict):** Aragorn and Arwen is labelled Full-auto (compiled from Oracle text), but each trigger gains 1 life too many: the compiled count includes the card itself, where Oracle says each other creature. Open for JD (not accepted). Podium was Unmodeled. No sim.
- **KB:** `cardgen find --name NAME --full` for both cards; `cardgen census --deck captain_sisay --swap "Heroes' Podium=>Aragorn and Arwen, Wed"` (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2026-12-29: Mondrak, Glory Dominus => Karn, Scion of Urza (JD's choice; list change only, not simulated)
- **Why:** JD wanted Mondrak in Noctis, which makes far more tokens, and a Noctis card here in return. Only four cards here make tokens for us: both Elspeths, Castle Ardenvale and Tireless Tracker.
- **Job lost:** a token doubler on a 4/4 body. Doublers 3 => 2 (at least one in 12 cards, about turn 5: 32% => 23%); Sisay still finds both. Creatures 32 => 31, so Birthing Pod and Chord of Calling have one target fewer.
- **Job gained:** a card every turn that works when Sisay is dead or cannot search. Karn costs only generic mana, grows Yoshimaru, draws from Reki when cast, and stays after Ultima and Urza's Ruinous Blast. The guide's cards and value package goes 9 => 10.
- **Verdict:** neither a slot-for-slot upgrade nor a copy of a thin role: one weak doubler for card flow. Gandalf the White was the stronger card for this deck; JD chose Karn, so Noctis keeps Gandalf.
- **Recorded minimums:** "Doublers" was min 3 (JD, 2026-12-27) and is now 2, which this swap implies; "Legendary doublers" stays at min 2 and is exactly met. All the others hold.
- **Counts:** legendary cards in the library 21, average mana value and Game Changers (3) unchanged; {W} pips 2 fewer. Bracket 3.
- **Ownership:** Karn is `have` (JD's copy, from Noctis); Mondrak was `proxy`. 60 have, 18 proxy. **Spellbook:** refetched, 0 included, 34 near-misses.
- **Engine facts (after the verdict):** Karn is Full. No sim.
- **KB:** `cardgen find --name NAME --full` for both cards; `cardgen census --deck captain_sisay --swap` with the pair (roles rules-only; `?` role tags unreviewed).

### 2026-12-28: Meltstrider Eulogist => Mother of Runes (JD's choice; list change only, not simulated)
- **Why:** the old Lurrus deck was merged into the Mikaeus list and JD wanted Mother of Runes to keep a deck. Mana value 3 => 1.
- **Job lost:** a card when a creature with a +1/+1 counter dies. The guide's cards and value package goes 10 => 9.
- **Job gained:** repeatable protection from a colour for Sisay or a payoff. The guide's protection package goes 6 => 7. She has to be out a turn before she can tap, and does nothing against sweepers that do not target or colourless removal.
- **Verdict:** a consistency gain for protecting Sisay, who has 2 toughness. All recorded minimums and maximums hold.
- **Ownership:** `have` for `have`; 59 have, 19 proxy. **Spellbook:** refetched, 0 included, 37 near-misses.
- **KB:** `cardgen find --name NAME --full` for both cards; `cardgen census --deck captain_sisay` with the pair reversed (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### 2026-12-27: Emiel the Blessed => Sword of Forge and Frontier; JD's choice (list change only, not simulated)
- **Verdict and package:** Emiel the Blessed => Sword of Forge and Frontier. JD: "I don't want sisay to be a blink deck". This changes the plan, rather than claiming a slot-for-slot upgrade: the repeatable blink and infinite-mana engine leave, and an Equipment that turns an attack into cards and a land drop comes in. Restoration Angel, The Mind Stone and Thousand-Year Elixir stay. No included Commander Spellbook combination remains (0 included, 37 near-misses); combat is the finish.
- **How the Sword works:** {3} to cast, equip {2}; +2/+2 and protection from red and from green. When the carrier deals combat damage to a player, exile the top two cards, playable this turn, and one additional land. It is not legendary, so Sisay cannot fetch it, and no creature tutor finds it. It gives no untap and no haste. Protection from green also stops our own green spells and abilities that target the carrier (Black Panther's {3} counter move) and our green Auras.
- **Role consistency (cards in a 99-card library, at least one in 12 cards):** extra-search cards 3 (3; 32%); repeatable creature-blink engine 1 => 0 (12% => 0%); census draw role 9 => 10 (70% => 74%), protection 5 => 6 (48% => 55%), counters 9 => 8, blink 3 => 2. Census also tags the Sword as ramp for the extra land (nonland ramp 16 => 17); that needs a combat hit. Role tags marked `?` are unreviewed.
- **Counts:** legendary cards in the library 22 => 21. Library nonland mana value total 208 => 207; three-drops 17 => 18, four-drops 12 => 11; library creatures 33 => 32, noncreature artifacts 9 => 10. White pips (census) 39 => 37; green 49 unchanged. Lands 34 plus one MDFC, colour sources, three doublers, eight mana creatures, seven Elves and three Game Changers unchanged.
- **Ownership:** JD's tags: the Sword is `proxy`; Relic of Legends moves `proxy` => `have`. 59 have, 19 proxy, no missing (basics excluded).
- **Checks and evidence:** the incoming card is Commander-legal and colourless. All recorded minimums and maximums hold with no number changed. List change only, not simulated; no outcome, delta or noise band exists.
- **Engine facts (after the verdict):** after export the Sword is Full. Existing non-Full support such as Elixir remains as previously recorded. No engine source was changed, and no simulation was run.
- **KB:** `code/scripts/cardgen find --name NAME --full` for the cards in and out and the targeting cards named; `census --deck captain_sisay` and the reversed pair (data 2026-12-27, roles rules-only; `?` role tags unreviewed).

### Legends toolbox package (2026-12-27): JD's choice; list change only, NOT simulated
- **Why and verdict:** JD asked for "a different strategy that is more synergistic with sisay's ability". This is one package change: more useful legendary search targets, more searches per turn cycle, and payoffs for casting or resolving those legends. It is a consistency gain for the toolbox plan, not a claim that twelve individual pairs are upgrades. It trades token production and early creature mana for answers and legends. The three doublers, eight mana creatures and seven Elves meet JD's floors exactly; retain those redundancies.
- **Out => In (all twelve together):** Avenger of Zendikar => Yoshimaru, Ever Faithful; Plains => Minas Tirith; Parallel Lives => Thousand-Year Elixir; Eldritch Evolution => Reki, the History of Kamigawa; Eyeless Watcher => Loran of the Third Path; Kozilek's Predator => Flowering of the White Tree; Awakening Zone => Shalai, Voice of Plenty; Doubling Season => Heroes' Podium; Conjurer's Closet => Thalia, Heretic Cathar; Wood Elves => Urza's Ruinous Blast; Bloom Tender => Patriar's Seal; Birds of Paradise => Relic of Legends.
- **Jobs lost:** Avenger's Plants and landfall growth; Parallel Lives' token doubling and Doubling Season's token/counter doubling; Evolution's sacrifice tutor; the Watcher's and Predator's two-token enters abilities and the token blink loop; Zone's Spawn on our upkeep; Closet's end-step blink; Wood Elves' Forest onto the battlefield; Birds' early fixing and Bloom Tender's scaling creature mana. A basic white land becomes conditional untapped white mana. The owned cuts are part of JD's chosen plan change, not claimed inferior cards.
- **Jobs gained:** Yoshimaru turns each other legendary permanent entering into a counter; Minas Tirith is a searchable white land and conditional attack-based draw. Elixir permits immediate tap abilities and one extra untap; Seal is a fixer or legendary-creature untap. Reki draws on legendary casts; Flowering adds +2/+1 and ward {1} to legendary creatures; Podium scales with the number of legendary creatures and digs for more. Loran is searchable, blinkable artifact/enchantment removal; Shalai protects you, your planeswalkers and other creatures; Thalia makes opposing creatures and nonbasic lands enter tapped. Ruinous Blast exiles nonland, nonlegendary permanents on both sides. Relic fixes mana and can tap a newly arrived legend without needing haste. Darksteel Mutation, Song of the Dryads and the other answer suites stay.
- **Costs and limits:** fewer bodies and mana creatures; token doublers have fewer producers. The Elixir and Seal are nonlegendary and no tutor in this list finds them. Ruinous Blast requires a legendary creature or planeswalker to cast, and removes our Elixir, Seal, Relic, nonlegendary mana creatures, enchantments and disabling Auras too. Shalai does not protect herself; Thalia has no effect on creatures or lands already out. Reki does not draw from lands or blinks, and Podium can miss.
- **Census odds:** 12 cards seen from a 99-card library (one commander), about turn 5. The following read the current census and a twelve-pair reverse census of the saved earlier list; arrows here are **earlier list => current list**. Tutors are additional library cards that can find at least one member, with costs and sacrifices assumed payable. Sisay is in the command zone and is never added to draw odds. Role tags marked `?` are unreviewed and may omit uses: these are access counts, not guaranteed castability, interchangeable answers or game outcomes.

| Job | Cards before / after | Direct odds before / after | Additional tutors before / after | Cards-or-tutors odds before / after |
| --- | --- | --- | --- | --- |
| Nonland mana (census family) | 20 / 16 | 94.5% / 89.5% | 7 / 6 | 98.3% / 96.0% |
| Answers (census family) | 11 / 13 | 77.8% / 83.5% | 7 / 6 | 92.3% / 93.5% |
| Cards and selection (census family) | 8 / 11 | 65.9% / 77.8% | 7 / 6 | 87.8% / 91.0% |
| Creature tutors | 7 / 6 | 60.7% / 54.9% | 0 / 0 | 60.7% / 54.9% |
| Tokens (census, makers and multipliers) | 11 / 5 | 77.8% / 48.3% | 7 / 6 | 92.3% / 77.8% |
| Team pump (census anthem) | 7 / 10 | 60.7% / 74.3% | 6 / 5 | 83.5% / 87.8% |
| Protection (census, excludes blink saves) | 3 / 5 | 32.4% / 48.3% | 0 / 5 | 32.4% / 74.3% |
| Opponent restrictions (census stax) | 3 / 4 | 32.4% / 40.9% | 7 / 6 | 74.3% / 74.3% |
| Untappers (Muse; adds Elixir and Seal) | 1 / 3 | 12.1% / 32.4% | 7 / 6 | 65.9% / 70.4% |
| Blinks (Emiel, Angel, Mind Stone; loses Closet) | 4 / 3 | 40.9% / 32.4% | 6 / 5 | 74.3% / 65.9% |
| Doublers (Oracle count, includes Norn) | 5 / 3 | 48.3% / 32.4% | 6 / 5 | 77.8% / 65.9% |
| Mana creatures (Oracle count) | 10 / 8 | 74.3% / 65.9% | 7 / 6 | 91.0% / 85.8% |
| Elves (Oracle types; Sage is not mana) | 9 / 7 | 70.4% / 60.7% | 7 / 6 | 89.5% / 83.5% |

- **Counts:** legendary cards 14 => 23 including Sisay (13 => 22 library targets; direct access 83.5% => 96.0%); creatures in the library 34 => 33, artifacts 6 => 9, enchantments 11 => 9, sorceries 5, instants 7 and planeswalkers 2 unchanged. Lands 34 plus one MDFC unchanged; basics 23 => 22. Library nonland mana value total 214 => 208; average 3.29 => 3.20. Curve at mana values 1/2/3/4/5/6/7+: 7/16/14/14/10/2/2 => 7/16/17/12/10/2/1. White pips 32 => 39; green 60 => 49. Census land sources are {G} 20 and {W} 21 plus the MDFC, unchanged, but include Three Tree City's conditional coloured activation. Excluding City gives the guide's 19 green and 21 white land slots including Meadow. Nonland white sources 9 unchanged, with Seal and Relic in Birds' and Tender's places. Game Changers exactly three, unchanged: Natural Order, Seedborn Muse, Worldly Tutor. Bracket 3; t3-t4 only.
- **Checks:** all twelve incoming cards are Commander-legal and within G/W (`code/data/scryfall_cache.json`); all twelve cuts, including the twelfth Plains, occur in `/tmp/handoff/loot-old-lists.json`. Current import list, export and trainer contain the same 100 cards. `cardgen validate`: "all decks passed"; `cardgen ownership --check`: 0 errors, 0 warnings. Commander Spellbook cache fetched 2026-12-28 UTC (2026-12-27 local): one included combination, 527-4499-5295, Selvala + Elixir + Emiel. At X = 4 a pass breaks even, at persistent X >= 5 it gains X - 4. Yoshimaru or Crusade grows a persistent creature past four; Cub adds {G} per mana tap. Priest of Titania or Archdruid can fill the same mana-tap slot with four counted Elves (three with Cub); these Oracle-derived variants are not additional included Spellbook entries and require no two-card combo.
- **Ownership:** Yoshimaru and Minas Tirith are `have`, JD's copies from the Zirda deck. The other ten incoming cards are provisional `proxy` entries: Elixir, Seal, Relic, Reki, Flowering, Podium, Loran, Shalai, Thalia, Ruinous Blast. Closet, Wood Elves, Doubling Season, Birds and Tender (`have`) go to Loot; Watcher, Predator and Zone (`have`) leave with no spare record; Avenger, Parallel Lives and Evolution were `proxy`. Proxies 12 => 19; `have` 65 => 59 (basics excluded).
- **Guide, plan and trainer:** the guide is current-list-only and includes a fetch table. The plan removes all cut-card references, has only current readiness pieces, and marks its priorities and wishes PROVISIONAL (unmeasured); the pieces row does not verify the loop's power or mana. Trainer cards, white sources, notes, prepared hands and affected questions follow the legends strategy and Oracle text. No measured result or noise band exists for this package: no simulation was run.
- **Engine facts (after the verdict; never a reason for or against the package):** the supplied worktree already contains exported records for all twelve incoming cards; no card or engine code was changed in this task. Current KB status for the incoming cards: Full — Yoshimaru, Minas Tirith, Loran, Shalai, Thalia, Relic; Full-auto — Reki and Urza's Ruinous Blast; Approximate — Thousand-Year Elixir and Patriar's Seal; Partial — Flowering of the White Tree; Unmodeled — Heroes' Podium. The complete below-Full list for JD is seventeen cards: Full-auto Captain Sisay, Eladamri's Call, Reclamation Sage, Reki and Ruinous Blast; Approximate Cub, Seal, The Mind Stone, Elixir and Three Tree City; Partial All-Fates Stalker, Storm Slayer, Flowering, Meltstrider Eulogist and Mondrak; Unmodeled Podium and Ultima. `audit --mine` reports twelve excluding the five Full-auto entries. Elixir and Seal untaps are limited to selected hand-written creature abilities, and Elixir's haste permission omits other hand-written tap abilities such as Selvala's. Flowering's legendary pump/ward, Podium's anthem/dig, Storm Slayer's token doubling/flying, Mondrak's abilities and Eulogist's draw need engine work; Cub's earthbend and Ultima are also not represented. The plan's combo row is readiness only. A paired run cannot measure these missing effects or establish this package's merits; none was run.
- **KB:** `code/scripts/cardgen map --stdout`; `digest --deck captain_sisay --stdout` (header and current-card section); `find --name NAME --full` for every current card, every cut and the opposing examples named in the guide/trainer; `census --deck captain_sisay` and all twelve reversed `--swap` pairs together, read in reverse for the before/after table; legality/identity from the cache and names/counts from the saved lists (data 2026-12-27, roles rules-only; every `?` role tag remains unreviewed).

### Fyndhorn Elves => Umezawa's Jitte (2026-12-27): NOT simulated
- **Why:** the Jin-Gitaxias deck was broken up so its real cards replace proxies; JD asked where the Jitte fits and chose this swap.
- **Out => In (a package change, not like for like):** Fyndhorn Elves (`proxy`, mana value 1) => Umezawa's Jitte (`have`, mana value 2).
- **Job lost:** one of the turn-one mana creatures, and an Elf for Priest of Titania, Elvish Archdruid and Three Tree City.
- **Job gained:** a legendary card that Sisay finds: -1/-1 on small creatures, 2 life a counter, or +2/+2. It needs a creature to deal combat damage first.
- **Counts:** ramp 15 => 14 (at least one in 12 cards: 88% => 86%); mana creatures 11 => 10 (minimum 9); Elves 10 => 9 (minimum 8); legendary cards in the 99 12 => 13 (the census counts 14 with the commander; minimum 11); artifacts 5 => 6; creatures 35 => 34.
- **Ownership:** proxies 13 => 12.
- **Engine facts:** Umezawa's Jitte is Full. No engine sim has run on this change.
- **KB:** `cardgen find --name "Umezawa's Jitte" --full`.

### Canopy Vista => Temple Garden (2026-12-26): NOT simulated
- **Why:** JD's tagged list of 2026-12-26 has Temple Garden where the repo had Canopy Vista; the records follow JD's list. It reverses the Temple Garden => Canopy Vista land swap of the Bracket 3 mana base.
- **Out => In (land for land, slot for slot):** both are Forest Plains. Temple Garden enters untapped for 2 life; Canopy Vista enters untapped only with two basics out.
- **Counts:** {G} 19 and {W} 21 sources, lands 34, basics 23 unchanged; Wood Elves still finds 12 Forest cards.
- **Checks:** Temple Garden is Commander-legal, identity G/W, not a Game Changer.
- **Ownership:** Temple Garden `proxy` (printing trk 301); Canopy Vista was `proxy`. The same list makes Boseiju, Captain Sisay and Cathars' Crusade `have`: proxies 16 => 13.
- **Engine facts:** Temple Garden is Full. No engine sim has run on this change.
- **KB:** `cardgen find --name "Temple Garden" --full` (data 2026-12-23, roles rules-only).

### Ojer Taq, Deepest Foundation => Meltstrider Eulogist (2026-12-26): NOT simulated
- **Why:** JD's choice, to fit Meltstrider Eulogist beside All-Fates Stalker. The coordinator advised keeping Ojer Taq: a doubler is part of the win, and Eulogist needs a counter source first. Ojer Taq is the dearest doubler (mana value 6) and a proxy.
- **Job lost:** a doubler (three times as many creature tokens) that Sisay finds, and a 6/6 body that returns as a land.
- **Job gained:** a card whenever a creature of ours with a +1/+1 counter dies: sweeper insurance with Cathars' Crusade, and a card for each counter-bearing token sacrificed in the loop.
- **Roles (at least one in 12 cards, about turn 5; hypergeometric, 98-card library):** doublers 6 => 5 (55% => 48%; confirmed min 4), draw 6 => 7 (55% => 61%, an overstatement: it draws only with counters).
- **Counts:** mana value 6 => 3; legendary doublers 4 => 3 (min 2), legendary cards 14 => 13 (min 11); creatures 35, lands 34, Game Changers (3) unchanged.
- **Checks:** Meltstrider Eulogist is Commander-legal, identity G, not a Game Changer; Ojer Taq was in the `captain_sisay` list on origin/main (3e5e880a5). Commander Spellbook refetched 2026-12-26: 8 included combinations (10 before; the two with Ojer Taq left).
- **Plan file:** Ojer Taq leaves the engines, the doubler rows and the loop line.
- **Ownership:** Eulogist `have` (printing eoe 197); Ojer Taq was `proxy`. Proxies 17 => 16.
- **Engine facts (after the verdict):** Meltstrider Eulogist is Partial (a body: its draw is not modelled); Ojer Taq was Partial. No engine sim has run on this change.
- **KB:** `cardgen find --name NAME --full` for Meltstrider Eulogist, Ojer Taq and Eldritch Evolution; `cardgen census --swap` (data 2026-12-23, roles rules-only).

### Inspiring Leader => All-Fates Stalker (2026-12-26): NOT simulated
- **Why:** JD asked whether All-Fates Stalker has a spot. The list had no creature that removes a creature when it enters, so no creature tutor found removal for one. Mirri was the first cut proposed; JD owns her now, so the cut is a proxy.
- **Job lost:** +2/+2 on creature tokens, only while Sisay is on the battlefield; one of 14 legendary targets in the 99.
- **Job gained:** exile a non-Assassin creature until the Stalker leaves; six of the seven creature tutors find it (not Natural Order), and a blink changes the target (the first creature returns).
- **Roles (at least one in 12 cards, about turn 5; hypergeometric, 98-card library):** removal 7 => 8 (61% => 66%); team pumps 8 => 7 (66% => 61%).
- **Counts:** mana value 3 => 4; creatures 34 => 35, enchantments 12 => 11; legendary cards 15 => 14 (confirmed min 11); lands 34, Game Changers (3) unchanged.
- **Checks:** All-Fates Stalker is Commander-legal, identity W, not a Game Changer; Inspiring Leader was in the `captain_sisay` list on origin/main (3e5e880a5).
- **Ownership:** Stalker `have` (printing eoe 3); Inspiring Leader was `proxy`; Mirri `proxy` => `have` (JD, 2026-12-26). Proxies 19 => 17.
- **Engine facts (after the verdict):** All-Fates Stalker is Partial (warp is not offered); Inspiring Leader was Unmodeled. No engine sim has run on this change.
- **KB:** `cardgen find --name NAME --full` for All-Fates Stalker, Inspiring Leader, Mirri and Emiel; `cardgen census --swap` (data 2026-12-23, roles rules-only).

### Master Chef => Conjurer's Closet (2026-12-24): NOT simulated
- **Why:** JD asked to move JD's Closet from the Lurrus deck; blink is part of this deck's plan. The cut is a proxy.
- **Job lost:** a +1/+1 counter on each creature that enters, only while Sisay is on the battlefield (Cathars' Crusade and Emiel still give counters); one of 15 legendary targets.
- **Job gained:** a free blink at each of our end steps (Eternal Witness, Avenger of Zendikar, Wood Elves, Reclamation Sage, the Watcher or the Predator). Once a turn, so no new loop; not legendary, so Sisay does not find it.
- **Roles (at least one in 12 cards, about turn 5; hypergeometric, 98-card library):** repeatable blinks 2 => 3 (23% => 33%; Emiel, the harnessed Mind Stone, the Closet). A consistency gain.
- **Counts:** mana value 3 => 5; enchantments 13 => 12, artifacts 4 => 5; creatures 34, lands 34, Game Changers (3) unchanged.
- **Checks:** Conjurer's Closet is Commander-legal, colourless, not a Game Changer; Master Chef was in the `captain_sisay` list on origin/main (59c188f9f). Commander Spellbook refetched 2026-12-24: the same 10 included combinations and 77 near-misses, none naming the Closet.
- **Ownership:** Closet `have` (printing inr 321, from the Lurrus deck); Master Chef was `proxy`. Proxies 20 => 19.
- **Engine facts (after the verdict):** the Closet is Full; Master Chef was Unmodeled. No engine sim has run on this change.
- **KB:** `cardgen find --name NAME --full` for Conjurer's Closet, Master Chef, Mirri, Inspiring Leader and Privileged Position (data 2026-12-23, roles rules-only).

### Gavony Township => Karn's Bastion (2026-12-21): NOT simulated
- **Why:** JD owns Karn's Bastion; Gavony Township was a proxy (about $4.52). JD wants the Bracket 3 decks close to proxy-free.
- **Out => In (land for land):** Gavony Township ({2}{G}{W}, {T}: a +1/+1 counter on each creature you control) => Karn's Bastion ({4}, {T}: proliferate). Both tap for {C}.
- **Job lost:** a counter on every creature, including tokens with no counter yet; Gavony is the stronger card when nothing else has put counters down.
- **Job gained:** proliferate also reaches the two Elspeths' loyalty and any other counter; the deck puts +1/+1 counters on most creatures (Master Chef on every creature that enters, Cathars' Crusade, Avenger of Zendikar's landfall, Black Panther and Badgermole Cub on lands), and Doubling Season and Conclave Mentor increase what proliferate adds. Its {4} takes any mana, so the token loop's colourless mana pays it; Gavony's {G}{W} it could not.
- **Counts:** lands 34 plus one MDFC; sources {G} 19, {W} 21 unchanged; Game Changers (3) unchanged; proxies 21 => 20.
- **Checks:** Karn's Bastion is Commander-legal, colourless, not a Game Changer; Gavony Township was in the `captain_sisay` list on origin/main (099307a4).
- **Ownership:** Karn's Bastion `have` (JD 2026-12-21; no printing line); Gavony Township was `proxy` and leaves no record (printing moc 406 removed).
- **Engine facts:** Karn's Bastion is Full ({4},{T}: proliferate at end of turn when it helps). The AI's Gavony Township logic (impls/trostani_counters.rs land_options) no longer applies to this list. No engine sim has run on this change.
- **KB:** `cardgen find --name NAME --full` for Karn's Bastion and Gavony Township; Oracle text of the deck's counter cards (data 2026-12-11).

### Temple Garden => Canopy Vista (2026-12-21): NOT simulated
- **Why:** JD wants the Bracket 3 decks close to proxy-free. Temple Garden was a proxy (about $5.25); Canopy Vista costs about $0.34.
- **Out => In (land for land):** Temple Garden => Canopy Vista. Both are Forest Plains, so Wood Elves still fetches it and Sunpetal Grove still counts it; Canopy Vista enters untapped once you control two basics (the deck runs 23), where Temple Garden cost 2 life or entered tapped.
- **Kept:** Evolving Wilds and Fabled Passage (JD's own copies, not proxies): each is a second landfall for Avenger of Zendikar and Tireless Tracker, and Icetill Explorer replays them from the graveyard.
- **Counts:** sources {G} 19, {W} 21 unchanged; lands 34 plus one modal double-faced card; Game Changers (3) unchanged.
- **Checks:** Canopy Vista is Commander-legal, G/W, not a Game Changer; Temple Garden was in the `captain_sisay` list on origin/main (099307a4).
- **Ownership:** Canopy Vista `proxy`, PROVISIONAL; Temple Garden was `proxy` and leaves no record.
- **Engine facts:** Canopy Vista had a Full record. No engine sim has run on this change.
- **KB:** `cardgen find --ident WU|UB|WB|WG --text "Add ..."`, `cardgen find --ident WUB --text "{W}, {U}, or {B}"`, `cardgen find --name NAME --full` for each incoming land (data 2026-12-11).

### The Captain Sisay list (2026-12-20): NOT simulated
- **Why:** JD's choice (2026-12-20; "approved, use captain_sisay, all proxies, not simulated"): the deck's commander becomes Captain Sisay ({2}{G}{W}, 2/2: {T}: search your library for a legendary card, put it into your hand), and Emiel the Blessed moves into the 99. The deck has 15 legendary cards in the library (7 before: Emiel was the commander, so he was not in the library) and the loop's first piece and its legendary doublers become tutor targets. The key `emiel` becomes `captain_sisay` (`--deck emiel` is refused); guide, plan file, ownership section, printings, Commander Spellbook file and this folder were renamed.
- **Out => In (nine pairs):** Emiel the Blessed (commander) => Captain Sisay (commander); Grand Abolisher => Emiel the Blessed (the 99); Emergence Zone => Three Tree City (land for land; name Elf); Clever Concealment => Elspeth, Storm Slayer; Wildwood Scourge => Mondrak, Glory Dominus; Genesis Hydra => Ojer Taq, Deepest Foundation // Temple of Civilization; Hardbristle Bandit => Selvala, Heart of the Wilds; Topiary Lecturer => Master Chef; Wall of Omens => Inspiring Leader. Still 100 cards (as a change of the 100 cards: eight pairs, and Emiel stays in the list). The Norn swap of the same day stays.
- **Job lost:** the counterspell answers (Grand Abolisher: opponents cannot cast spells or activate abilities of artifacts, creatures or enchantments on our turn; Emergence Zone: our other spells gain flash for a turn), the answer to exile, -X/-X and bounce sweepers (Clever Concealment; nothing in the list answers one now), the two {X} outlets of the infinite loop (Genesis Hydra and Wildwood Scourge scaled with the loop's colourless mana), two mana creatures (Hardbristle Bandit, Topiary Lecturer) and a 0/4 defender that drew a card (Wall of Omens). Emiel is no longer in the command zone: if he dies or is exiled he costs a card (Eternal Witness returns him from the graveyard, Sisay finds him in the library).
- **Job gained:** a repeatable tutor for legendary cards (Emiel, Mondrak, Elspeth, Storm Slayer, Ojer Taq, Elesh Norn, Elspeth, Sun's Champion, Dragonlord Dromoka, Mirri, Black Panther, Selvala, The Mind Stone, Boseiju, Three Tree City, Master Chef, Inspiring Leader). Sisay cannot tap the turn she lands (no haste), so her first search is on the next turn; Seedborn Muse untaps her in each opponent's untap step, so one turn cycle searches once on our turn and once on each opponent's turn; Delighted Halfling's coloured mana (spendable only on a legendary spell, which then can't be countered) makes Sisay, Emiel and the legendary doublers uncounterable, and Sisay's search is an ability, so no ordinary counterspell stops it. The loop (Emiel, Eyeless Watcher or Kozilek's Predator, and a doubler) now has six doublers: Doubling Season, Parallel Lives, Elesh Norn, and the three new ones Mondrak (twice the tokens), Elspeth, Storm Slayer (twice the tokens) and Ojer Taq (three times the creature tokens); Sisay finds Emiel and one of the four legendary doublers, a creature tutor finds the Watcher or the Predator. Master Chef and Inspiring Leader (Backgrounds: "commander creatures you own have ...") work from the 99 only while Sisay is on the battlefield. Selvala taps for X mana of any colours (X is the greatest power among our creatures) and Three Tree City, naming Elf, makes one colour of mana per Elf for {2} (ten Elves; Selvala replaces Topiary Lecturer in the count). Protection is Heroic Intervention, Akroma's Will (both modes while Sisay is out) and Privileged Position.
- **Costs:** Sisay is a four-mana 2/2 that needs a turn before she tutors and dies to any removal before then (protected only by Heroic Intervention, Akroma's Will, Privileged Position and the blink creatures); the deck's top end rises (total mana value of the 66 nonland cards 205 => 217; average of the 65 in the 99 3.092 => 3.277; curve at mana value 1 to 7: 9/19/13/12/8/2/2 => 8/15/15/13/9/3/2); Emiel is a four-mana card that can be countered unless it is cast with Halfling's mana. Bracket stays 3: Captain Sisay, Mondrak, Elspeth, Storm Slayer, Ojer Taq, Selvala, Master Chef, Inspiring Leader and Three Tree City are not Game Changers (3 => 3: Natural Order, Seedborn Muse, Worldly Tutor) and no two-card combination is added.
- **Counts, after (before):** creatures 34 (36) in the 99, planeswalkers 2 (1), enchantments 13 (11), instants 7 (8), sorceries 5, artifacts 4, lands 34 with one modal double-faced card; guide packages (64 spells besides the commander): ramp 15 (16), blink engine 1 (0), token engines 8 (5), Backgrounds 2 (0), finishers 4 (6), value and bodies 10 (11), protection 6 (8), tutors 7 (7), loop pieces 2, blink creatures 3, removal 5, land engine 1. Green sources 19, white 21 (unchanged); Elves 10 (unchanged).
- **Checks:** all nine incoming cards are commander-legal and inside G/W (`cardgen find --name NAME --full`: Captain Sisay WG, Three Tree City colourless, Elspeth, Storm Slayer W, Mondrak W, Ojer Taq W, Selvala G, Master Chef G, Inspiring Leader W, Emiel WG); `cardgen validate` passes (captain_sisay Game Changers = 3). Plan file `data/plans/captain_sisay.toml`: commander Sisay; `[[wish]]` rows (PROVISIONAL, unmeasured) make Emiel the Blessed (90) and the legendary doublers Mondrak, Elspeth, Storm Slayer and Ojer Taq (85, with Elesh Norn's row) tutor targets; the loop line's doubler group has six cards; the loop-piece wish fires with Emiel out (he is not the commander) and a doubler out; no row for the cards that left. Commander Spellbook refetched for Captain Sisay on 2026-12-21 (UTC; `code/scripts/spellbook-fetch.sh --force captain_sisay`): 10 included combinations (4), 77 almost included (59), no two-card combination: each is Emiel, Eyeless Watcher or Kozilek's Predator, and Parallel Lives, Doubling Season, Mondrak, Ojer Taq or Elspeth, Storm Slayer; the Elesh Norn variant is by the cards' text. The Elven Chorus near-miss (a haste source is missing) is unchanged.
- **Ownership:** JD: every incoming card is a proxy (not provisional): Captain Sisay, Mondrak, Elspeth, Storm Slayer, Ojer Taq, Master Chef, Inspiring Leader, Selvala and Three Tree City, no printing lines; Emiel the Blessed stays `have`. Grand Abolisher, Emergence Zone and Clever Concealment were `proxy`; Wildwood Scourge, Genesis Hydra, Hardbristle Bandit, Topiary Lecturer and Wall of Omens were `have` (JD's copies; no deck has them now, no spare record, printing lines removed). Totals: captain_sisay 56 `have` (61), 21 `proxy` (16) (`cardgen ownership --check`, 0 errors).
- **Engine facts (after the verdict; not a reason for or against any card):** Selvala is Full; Captain Sisay is Full-auto (compiled from Oracle text: the search takes a legendary card to hand, and which card the AI takes comes from the plan's wish rows); Elspeth, Storm Slayer, Mondrak and Ojer Taq are Partial (the token doubling is not modelled for any of them, Mondrak and Ojer Taq are bodies only; Elspeth has her loyalty abilities but not the flying clause); Three Tree City is Approximate (hand-written: names a type as it enters, taps for {C} or one colour per creature of the type less the {2}); Master Chef and Inspiring Leader are Unmodeled. These seven are below Full and go to JD in one list. All eight cuts were Full. A paired run cannot measure the three new doublers (so the sim plays the loop with Doubling Season, Parallel Lives and Elesh Norn only), the Backgrounds, or the effects of the seven below-Full cards; the loop lines are readiness-only rows (EM-L1, EM-L6).
- **KB:** `cardgen find --name NAME --full` for each of the nine incoming cards and the eight cuts (data 2026-12-11, roles rules-only, `?` role tags not used); `cardgen find --type Legendary --in-deck emiel` (8 legendary cards in the 100 before, Emiel the commander among them: Boseiju, Elspeth, Sun's Champion, Elesh Norn, Dragonlord Dromoka, The Mind Stone, Emiel, Mirri, Black Panther); `cardgen deck captain_sisay LIST --dry-run`, `cardgen validate`, `cardgen ownership --check`, `cardgen export` then `--offline`, `code/scripts/spellbook-fetch.sh --force captain_sisay`. Not simulated: no sim covers this change.

### Final Showdown => Elesh Norn, Mother of Machines (2026-12-20): NOT simulated
- **Why:** JD's choice (2026-12-20), from an Opus proposal: his one Elesh Norn moves here from Tymna/Esior because it does more in this deck. It is a third doubler for the deck's one loop and the only doubler that is a creature, so the creature tutors can find it (the guide's warning: every tutor finds a creature, and Doubling Season and Parallel Lives are enchantments).
- **Out => In:** Final Showdown => Elesh Norn, Mother of Machines (mana value 1 => 5). Creatures 35 => 36 (the commander excluded), instants 9 => 8; protection 9 => 8, token engines 4 => 5 (the guide's package counts, total 64); total mana value of the 66 nonland cards 201 => 205.
- **Job lost:** one of nine protection cards (the indestructible mode, {1}{W} in all, against destroy and damage only), the "all creatures lose all abilities" mode, and one of the two sweepers (the destroy-all mode, {3}{W}{W} more); Ultima is now the only sweeper.
- **Job gained:** a permanent entering makes each of your triggered abilities trigger an additional time, and the table's enters triggers do not trigger. The Watcher's or Predator's enters trigger happens twice, so a blink for {3} makes four tokens and nets {C}: Emiel + Eyeless Watcher or Kozilek's Predator + Norn is the loop, three cards like the existing variants (from the cards' text: Commander Spellbook does not list a Norn variant). Six of the seven tutors find her (Worldly Tutor, Eladamri's Call, Chord of Calling and Finale of Devastation at X = 5, Eldritch Evolution, Birthing Pod); Natural Order finds only a green creature. Outside the loop she doubles Emiel's counter trigger, Cathars' Crusade, Avenger of Zendikar (Plants and landfall), Craterhoof Behemoth and each blink creature's trigger (Reclamation Sage, Eternal Witness, Wood Elves, Wall of Omens).
- **Costs:** a five-drop where a one-mana instant was; the loop is now easier to assemble (a tutor finds the third piece), so the deck plays nearer the top of its t3-t4 range. Bracket stays 3: Norn is not a Game Changer (3 => 3: Natural Order, Seedborn Muse, Worldly Tutor), and no two-card combination is added.
- **Checks:** Norn is commander-legal, identity W (inside W/G); `cardgen validate` passes (emiel Game Changers = 3). Plan file `data/plans/captain_sisay.toml`: Norn joins the loop line's doubler group, the `engines` list, the doubler `[[prio]]` row and the doubler `[[wish]]` row, and the loop-piece wish now also fires with Norn out (PROVISIONAL, not measured). Commander Spellbook refetched for Emiel on 2026-12-20: 4 included (4), 59 almost included (59), no change.
- **Ownership:** Elesh Norn is `have` (JD's copy, printing one 416, moved from the Tymna/Esior deck). Final Showdown was `proxy`; no deck now, no spare record, printing line removed. Totals: emiel 60 `have` (59), 17 `proxy` (18) (`cardgen ownership --check`).
- **Engine facts (after the verdict; not a reason for or against):** Elesh Norn is Full (an entering permanent's triggers of yours happen an additional time, including artifact-token events; the opponents' enters triggers do not trigger). Final Showdown was Partial; the practice probe's `TO_FIX` row for it is removed.
- **KB:** `cardgen find --name NAME --full` for Elesh Norn and Final Showdown (data 2026-12-11, roles rules-only); `cardgen validate`, `cardgen ownership --check`, `cardgen export --offline`, `code/scripts/spellbook-fetch.sh emiel`. Not simulated: no sim covers this change.

### Seven pairs and the move to Bracket 3 (2026-12-19): NOT simulated
- **Why:** JD's choice under Wizards' 2026-12-14 Brackets update (Bracket 3, "Clash": up to three Game Changers, none of them Permanent Fast Mana, and no two-card combos). Five incoming cards are proxies he named, two are his copies from the retired Scion deck. The deck's tiers move from t4-t5 to t3-t4 (`data/my_decks.toml`).
- **Out => In:** Avacyn's Pilgrim => Delighted Halfling (mana value 1 => 1); Flawless Maneuver => Dragonlord Dromoka (3 => 6); Enlightened Tutor => Privileged Position (1 => 5); Aura Shards => Reclamation Sage (3 => 3); Teferi's Protection => Clever Concealment (3 => 4); Dionus, Elvish Archdruid => Wood Elves (4 => 3); Village Bell-Ringer => Eternal Witness (3 => 3). Creatures 33 => 35 (the commander excluded), instants 11 => 9, enchantments 11 (11), artifacts 4 (4), sorceries 5 (5), Elspeth 1 (1), lands 34 (34); total mana value 194 => 201; Game Changers 6 => 3 (Natural Order, Seedborn Muse and Worldly Tutor remain; none is Permanent Fast Mana); tutors 8 => 7 with Birthing Pod; Elves 9 => 10.
- **Job lost:** Pilgrim's {W} on turn one; a free indestructible for the creatures against a sweeper; the best artifact-or-enchantment tutor (it found the doublers); Aura Shards' free artifact or enchantment answer on every creature that enters, tokens included; Teferi's Protection, the whole-board phase-out and life lock; Dionus's untap and counter on each Elf and Village Bell-Ringer's untap, the two cards that made two-card combinations with Emiel (not allowed in Bracket 3).
- **Job gained:** Delighted Halfling taps for {C} or for one mana of any colour that can pay only a legendary spell, and that spell cannot be countered (Emiel, Mirri, Black Panther, Dragonlord Dromoka and Elspeth are legendary); Dragonlord Dromoka is a 6-mana 5/7 flying lifelink that cannot be countered and stops opponents casting spells on the deck's turn; Privileged Position gives every other permanent hexproof; Reclamation Sage, Eternal Witness and Wood Elves are creatures with enters triggers that Emiel's {3} blink repeats (an artifact or enchantment destroyed, a card back from the graveyard, a Forest onto the battlefield each blink); Clever Concealment phases out any number of the deck's nonland permanents at instant speed and convokes.
- **Costs:** the deck now has one three-card loop (Emiel, Eyeless Watcher or Kozilek's Predator, a doubler) and a no-loop win; tutors and protection are fewer. Dromoka is a six-drop where Flawless Maneuver cost nothing.
- **Checks:** all seven commander-legal, identities G or W or G/W (inside W/G); none is a Game Changer. The cuts were all in the current `emiel` list. Plan file `data/plans/captain_sisay.toml`: Aura Shards left `prio`, Village Bell-Ringer's line and the Bell-Ringer and Dionus wish rows were removed (nothing added; the new cards are PROVISIONAL and have no plan rows). Commander Spellbook was refetched for Emiel on 2026-12-19 (UTC date stamp 2026-12-20): 4 included combinations (was 6), all three-card (Emiel with Eyeless Watcher or Kozilek's Predator and Parallel Lives or Doubling Season); the two-card Bell-Ringer and Dionus combinations are gone. Open for JD: the near-miss entry for Elven Chorus is Emiel, Elven Chorus and two template pieces (a creature making two or more tokens, a haste enabler), a four-card line that the guide records; does it count as a combo under "no two-card combos"?
- **Ownership:** Delighted Halfling and Dragonlord Dromoka are `have` (JD's copies, from the retired Scion deck; printing lines carried over). Privileged Position, Reclamation Sage, Clever Concealment, Wood Elves and Eternal Witness are provisional `proxy`. The seven cuts were `proxy` and have no deck now (no spare record; Enlightened Tutor and Teferi's Protection stay `proxy` in the Zirda, Tymna/Esior and Arzakon decks). Totals: emiel 55 `have`, 22 `proxy` (`cardgen ownership --check`).
- **Engine facts (after the verdict; not a reason for or against):** Wood Elves and Reclamation Sage are Full-auto (compiled, not hand-verified); Privileged Position, Clever Concealment, Eternal Witness, Delighted Halfling and Dragonlord Dromoka are Full. Of the cuts, Teferi's Protection was Approximate and Enlightened Tutor was Full-auto; the other five were Full. The practice probe lists Eternal Witness as a new gap (its optional return resolves without asking a person; `TO_FIX` in `practice_choice_probe.rs`, open for JD).
- **KB:** `cardgen find --name NAME --full` for every card named above (data 2026-12-11, roles rules-only); `cardgen validate` (emiel Game Changers = 3), `cardgen ownership --check`, `cardgen export --offline`, `code/scripts/spellbook-fetch.sh emiel`. Not simulated: no sim covers these changes.

### Vedalken Orrery => Icetill Explorer (2026-12-18): NOT simulated
- **Why:** JD wanted Icetill Explorer in his decks; Opus picked the cut. The Orrery's job was flash for the end-step plays (Natural Order, Doubling Season, Finale of Devastation); Emergence Zone is still a one-shot flash source and Icetill replays it from the graveyard.
- **Out => In:** Vedalken Orrery => Icetill Explorer (mana value 4 => 4; an artifact for a creature): an extra land drop each turn, lands from the graveyard, and a mill on every land that enters. Creatures 32 => 33, artifacts 5 => 4; Game Changers 6 (6).
- **Job lost:** a flash source for the whole spell suite at an opponent's end step.
- **Job gained:** a second landfall for Avenger of Zendikar; replaying Evolving Wilds, Fabled Passage, Boseiju and a sacrificed Emergence Zone; ramp from the graveyard. The mill is random and can bin a loop piece or a finisher.
- **Checks:** commander-legal, identity G, not a Game Changer; the Orrery was in the current `emiel` list.
- **Engine facts (after the verdict; not a reason for or against):** Icetill Explorer is Full; the Orrery was Unmodeled.
- **KB:** `cardgen find --name NAME --full` for every card named above (data 2026-12-11, roles rules-only); `cardgen validate`, `cardgen ownership --check`, `cardgen export --offline` into a scratch directory (`decks.json` byte-identical, `cards.json` gains only the new records). Not simulated: no sim covers these changes.

### Trostani, Selesnya's Voice => Mirri, Weatherlight Duelist (2026-12-14): NOT simulated
- **Why:** JD asked how crucial Trostani is (not crucial: no loop, finisher or tutor line needs her; her job is infinite life, a defence against a race) and chose Mirri for her slot. Mirri is cheaper ({1}{G}{W}), makes the Craterhoof or Overwhelming Stampede alpha strike meet one blocker per opponent, and pillowforts while she is tapped.
- **Pair:** a small package change, not slot for slot. Job lost: infinite life with every loop, life for Sylvan Library, populate. Job gained: see above. Traps: Seedborn Muse untaps her on the opponents' turns, so the defence does nothing with Muse out; she must have been under your control since your turn began to attack; attacking taps her and a lone 3/2 can be killed.
- **Checks:** Mirri is `legal`, identity G/W inside the deck's G/W; Trostani was in the current `emiel` list. Ownership: Trostani `have` (printing sld 2429) leaves with no deck; Mirri `proxy`, PROVISIONAL.
- **Engine facts (after the verdict; not a reason for or against):** Mirri is Full (first strike, the block limit and the attack limit are modelled); Trostani was Full. A paired run could read Mirri's cast rate and combat, but the old Trostani baseline (t3 22.1%, t4 30.6%) was for a different list and is no comparison.
- **KB:** `cardgen find --name` for Mirri, Weatherlight Duelist, Trostani, Selesnya's Voice, Seedborn Muse, Elven Chorus and Craterhoof Behemoth (data 2026-12-11, roles rules-only).

### Faster Bracket 4 package, 11 pairs (2026-12-13): NOT simulated
JD's choice, approved 2026-12-13; list change only (`decklists/CHANGELOG.md` has the pairs, counts and ownership). Teleportation Circle did not come in (Opus advised against it; JD did not override) and Sphere of Safety stays. No sim has run on this list, so nothing here is a finding; the numbers below are counts and a plan.
- **Out => In:** Cultivate => Avacyn's Pilgrim; Malevolent Rumble => Paradise Druid; Serra Angel => Finale of Devastation; Felidar Retreat => Chord of Calling; Call of the Conclave => Fyndhorn Elves; Moss Diamond => Eldritch Evolution; Prayer of Binding => Vedalken Orrery; Austere Command => Avenger of Zendikar; Forest => Emergence Zone; Thalia, the Survivor => Final Showdown; Ephemerate => Elven Chorus.
- **Why (the plan's goal):** the goldfish median is 11 against a target of 11, so nothing was broken; this is the faster-package dial. More creature mana and Elves, tutors that put a loop piece onto the battlefield, white on turns 1-3 for Emiel's {W}{W}, and Elven Chorus so that any creature counts toward line 1.
- **Package (by job):**
  - Mana and ramp: Cultivate, Malevolent Rumble, Call of the Conclave, Moss Diamond => Avacyn's Pilgrim, Paradise Druid, Fyndhorn Elves, Eldritch Evolution. Mana creatures 12 (9), Elves 9 (7), rocks 3 (4). Lost: land ramp a creature sweeper cannot reach, a selection spell with a Spawn, a 3/3 token, a {G} rock.
  - Tutors to the battlefield: Serra Angel, Felidar Retreat, Moss Diamond => Finale of Devastation, Chord of Calling, Eldritch Evolution. Tutors 8 (5) with Birthing Pod. Finale with X of 10 or more is the only same-turn haste outlet for a loop; Chord with Village Bell-Ringer is nearly free (the Ringer untaps the creatures that convoked). Lost: a vanilla 4/4 flier and the landfall token and counter engine (token engines 4 (6)).
  - Board, sweeper and flash: Austere Command => Avenger of Zendikar; Thalia => Final Showdown; Prayer of Binding => Vedalken Orrery; Forest => Emergence Zone; Ephemerate => Elven Chorus. Lost: a sweeper with enchantment and artifact modes, the noncreature tax, a flash exile, the cheapest protection and a rebound replay. Protection 9 (10).
- **Counts after (before):** 100 cards, 34 lands (34), 64 spells (64), creatures 32 in the 99 (30); curve of the 64, mana value 1 to 7: 11/19/13/12/6/1/2 (9/20/12/13/7/2/1), average 2.922 (3.000); green sources 19 (20), white 21 (21); Game Changers six (six); instants 11 (10), sorceries 5 (7), enchantments 11 (12), artifacts 5 (5).
- **Rule 0:** Commander Spellbook refetched 2026-12-13 (UTC 12-14): 6 included combos (6, the same three lines), 64 near-misses (63). New near-miss worth telling the table: Emiel, Elven Chorus, a creature that makes two or more tokens when it enters (Eyeless Watcher, Kozilek's Predator, Avenger of Zendikar) and a haste source (Craterhoof Behemoth, Finale of Devastation with X of 10 or more): infinite mana of any colour and hasty tokens.
- **Plan file (not edited here):** `code/data/plans/captain_sisay.toml` names none of the cut cards, so nothing breaks. To make the plan see the new pieces, a data edit JD approves: add Avacyn's Pilgrim, Paradise Druid and Fyndhorn Elves to row 1's mana group; add a row "Emiel + Village Bell-Ringer + Elven Chorus" (`when = ["creatures>=4"]`); add Elven Chorus to a `[[wish]]` (Enlightened Tutor's target once Emiel is out).
- **What a paired run can and cannot show:** it measures the fair game only (the loops are not played by the AI: EM-L1, EM-L5, EM-L6, EM-L7). Final Showdown (Partial) and Vedalken Orrery (Unmodeled) are below Full, so a run says nothing about them; the rest of the incoming cards are Full.
- **Engine facts (after the verdict; not part of it):** Avacyn's Pilgrim, Paradise Druid, Fyndhorn Elves, Finale of Devastation, Chord of Calling, Eldritch Evolution, Avenger of Zendikar, Emergence Zone, Elven Chorus: Full. Final Showdown: Partial (only part of its Spree text is parsed, so the record reads as an all-your-creatures indestructible effect). Vedalken Orrery: Unmodeled.
- **KB:** `code/scripts/cardgen find --name NAME --full` for each of the 22 cards in the pairs; Spellbook via `code/scripts/spellbook-fetch.sh emiel`.

### The reshuffle placement pairs (2026-12-11): NOT simulated
**Goal:** move the boxes' physical copies between decks without changing the plan. Out => In (JD's choice; ownership data in `code/data/ownership.toml`, PROVISIONAL where JD has not confirmed):
- **Removal (slot for slot):** Swords to Plowshares => Path to Exile. Same job (one-mana exile), same mana value, no count changes; the controller gets a basic land tapped instead of life. Job lost: none in role; the table gains a land.
- **Ramp (package pair):** Arcane Signet => The Mind Stone. The Mind Stone is an indestructible {W} rock that survives Ultima and, harnessed ({5}{W}), blinks one other nonland permanent we control at the beginning of our end step. Arcane Signet has colourless identity and adds one mana of any colour in our commander's colour identity (here {G} or {W}). Job lost: the Signet's {G} option. The four rocks become Sol Ring, Moss Diamond, Talisman of Unity and The Mind Stone.
- **Tutor (package pair):** Green Sun's Zenith => Birthing Pod. Tutors go from five to four plus the Pod; Game Changers stay six (Aura Shards, Enlightened Tutor, Natural Order, Seedborn Muse, Teferi's Protection, Worldly Tutor). Job lost: the sorcery-speed X-cost fetch (a one-shot that shuffles back into the library) for Dionus, Elvish Archdruid, Priest of Titania or Craterhoof Behemoth. Job gained: a repeatable step-up creature tutor that replays enters triggers.
- **Akroma's Will:** the same card, proxy to `have` (ownership only).
- **Counts after (before):** 100 cards, 34 lands (34), six Game Changers (six), artifacts 5 (4).
- **Engine facts (after the verdict; not part of it).** Birthing Pod and The Mind Stone: `code/scripts/cardgen find --name NAME --full` reports each card's status; Path to Exile is the standard exile record.

### The Emiel the Blessed list (2026-12-08): NOT simulated
JD's list: the commander is Emiel the Blessed (Trostani, Selesnya's Voice moved into the 99), Bracket 4, tiers t4 and t5, 21 cards changed (`decklists/CHANGELOG.md` has each pair, the package-level change and the ownership). The engine support for Village Bell-Ringer, Eyeless Watcher and Kozilek's Predator was a separate PR (merged first). **No game of this list has been simulated**, so nothing below is a result: it is the swap breakdown, the list's counts and what a paired run could and could not measure. The paired run of the new list against the old Trostani list needs JD's approval and runs under the coordinator, on the deck's own tiers (t4 and t5).

**Old baseline, labelled as the retired list's.** JD's session of 2026-12-06 recorded a baseline for the old Trostani, Selesnya's Voice list (adaptive AI, loose profile, 1,500 games, seed 500000): t3 22.1%, t4 30.6%, Trostani resolved by turn 4 in 53-55% of games, 76-83% of wins in combat. That is a Trostani deck against t3 and t4, not a baseline for this list (a different commander and different tiers); its output files (`/tmp/handoff/trostani-b3-baseline-t3.txt` and `-t4.txt`) are not in this repository and `/tmp/handoff` is cleared from time to time, so re-run before quoting. The table below (14.7% and 18.6%) is the older 2026-11-27 baseline of the same retired list.

**What the swap does, by package** (job in, job out, Out => In):
- **Tutors (two cards become five).** In: Natural Order, Worldly Tutor, Enlightened Tutor. Job in: find the loop pieces, the doublers and Craterhoof Behemoth. Job out: a walker and two selection spells. Ugin, the Ineffable => Natural Order; Something Worth Saving => Worldly Tutor; Follow the Lumarets => Enlightened Tutor. Natural Order and Green Sun's Zenith never fetch Genesis Hydra or Wildwood Scourge (they enter with X = 0 and die); Eyeless Watcher is devoid and neither tutor can find it.
- **Loop pieces (four cards, with Emiel).** In: Eyeless Watcher, Kozilek's Predator, Village Bell-Ringer, Dionus. Job in: the three infinite lines with Emiel (Bell-Ringer, Watcher, Predator and Dionus). Job out: the life package and a counter body (Guiding Hydra). Rhox Faithmender => Eyeless Watcher; Felidar Sovereign => Kozilek's Predator; Aetherflux Reservoir => Village Bell-Ringer; Guiding Hydra => Dionus, Elvish Archdruid. The deck has no non-combat kill any more: every line ends in combat (Craterhoof Behemoth, Overwhelming Stampede, Cathars' Crusade counters), with Aura Shards clearing the opposing artifacts and enchantments first.
- **Token engines (six cards).** In: Awakening Zone, Parallel Lives. Job in: a Spawn each upkeep ({C} when sacrificed, a creature entering for Emiel, Trostani and Aura Shards) and a second doubler for the Watcher and Predator loop. Job out: the lifegain engine. Heliod, Sun-Crowned => Awakening Zone; Archangel of Thune => Parallel Lives.
- **Ramp (fifteen cards).** In: Faeburrow Elder, Bloom Tender, Elvish Archdruid, Priest of Titania, Badgermole Cub. Job in: mana creatures that are Elves or tap for many colours, the fuel of the Bell-Ringer and Dionus lines, and an amplifier (Badgermole Cub: an extra {G} whenever you tap a creature for mana, and an earthbent land that is itself a mana creature, re-triggered by Emiel's {3} blink; it adds only {G}, so it does not fix {W}{W}, and it needs mana creatures). Job out: a first striker (Mirri), a counter multiplier (Branching Evolution), a hydra (Kalonian), a six-drop (Vinelasher Adept) and a counter multiplier at level 3 (Innkeeper's Talent). Mirri, Weatherlight Duelist => Faeburrow Elder; Branching Evolution => Bloom Tender; Kalonian Hydra => Elvish Archdruid; Vinelasher Adept => Priest of Titania; Innkeeper's Talent => Badgermole Cub. Mana creatures go from five to nine; Elves from three to seven.
- **Finishers (five cards).** In: Overwhelming Stampede. Job in: trample and +X/+X for a wide board. Job out: Sunblast Angel, a sweeper that kills your own tapped creatures. Sunblast Angel => Overwhelming Stampede.
- **Removal (eight cards).** In: Song of the Dryads, Ultima. Song of the Dryads (mana value 3, a sorcery-speed Aura): job in, turn any permanent (a creature, artifact, enchantment or planeswalker) into a colourless Forest land, so it answers non-creature engines too; job out: Path to Exile, an instant-speed mana value 1 exile of a creature. An opponent's creature becomes a land that taps for {G}, and as a spell it can be countered. Path to Exile => Song of the Dryads; Swords to Plowshares and Darksteel Mutation stay. Ownership: JD owns Song of the Dryads (`have`); Path to Exile was a proxy. Ultima (mana value 5, a sorcery that destroys all artifacts and creatures and ends the turn): job in, a second sweeper that leaves enchantments, planeswalkers and ordinary lands (the engines stay) and hits the artifact and creature decks on the tiers (t5 Urza, Kinnan and Yawgmoth; t4 Prosper, Chulane, Edgar Markov, Krenko and Yuriko); job out: Elder Gargaroth, a 6/6 value body (a Natural Order and Green Sun's Zenith target, Overwhelming Stampede's big power, a blocker). It is symmetric (Emiel, the mana creatures, the tokens and the four rocks die), so it is a reset when behind or one-sided with Heroic Intervention or Teferi's Protection (everything survives or phases out); with Flawless Maneuver or Akroma's Will the creatures survive and the artifacts die. It ends the turn, so it is cast last in main phase 2, and it needs {W}{W} (21 white sources). Elder Gargaroth => Ultima, a role change and not a slot-for-slot swap: Natural Order targets go from five to four. Ownership: JD owns Ultima (`have`); Elder Gargaroth was a proxy.
- **Protection and tax.** In: Aura Shards, Teferi's Protection, Grand Abolisher; Seedborn Muse joins value and bodies. Job in: repeatable artifact and enchantment removal, protection from a sweeper that is not a destroy effect, the one card that interacts with a counterspell (on your turn), and an untap engine. Job out: a pillowfort creature, ramp, a counter spreader and a blink body. Archon of Absolution => Aura Shards; Cartographer's Survey => Teferi's Protection; The Doctor, EMH => Grand Abolisher; Ennis, Debate Moderator => Seedborn Muse.

**Counts of the list** (from the Scryfall cache and `data/decks.json`, 2026-12-08):
- 34 lands plus Witch Enchanter // Witch-Blessed Meadow (35 land slots); 64 spells besides Emiel; green sources 20, white sources 21 (counting the modal card as a white source); Forest 12, Plains 12, unchanged.
- Curve of the 66 nonland cards (Emiel and Witch Enchanter counted), mana value 1 to 6 and up: 10, 20, 12, 14, 7, 3; average mana value 2.98 (197 over 66).
- 31 creature cards (30 in the 99 and Emiel); 21 green creature cards (Natural Order fodder; Eyeless Watcher is devoid and not among them); 7 Elves; coloured pips G 46 and W 38 (hybrid and X ignored). Packages: Ramp 15, Loop pieces 4, Token engines 6, Finishers 5, Tutors 5, Value and bodies 11, Removal 8, Protection 10 (64).
- Game Changers: six (Aura Shards, Enlightened Tutor, Natural Order, Seedborn Muse, Teferi's Protection, Worldly Tutor); no mass land destruction, no extra turns.
- Ownership is provisional: 18 incoming cards are `proxy` in `[deck.emiel]` until JD confirms (Badgermole Cub, Song of the Dryads and Ultima are `have`: JD owns them; the Cub is Avatar: The Last Airbender #167, the other two default printings); Worldly Tutor and Grand Abolisher are certainly proxies (his copies are in the Tymna/Thrasios deck).

**What a paired run can and cannot measure** (engine facts, not a reason for or against any card):
- It can measure the fair game: Emiel cast by turn 3-4 (the old list's Trostani resolved by turn 4 in 53-55% of games), games with no {W}{W} on turn 4, a green source on turn 1, mana after a sweeper, how the tutors use the wish rows, and the win rate against t4 and t5.
- It cannot measure the three infinite lines: no combo lines exist for them (EM-L6) and the AI blinks at most three times a round for each source (EM-L1), so a line that is infinite on paper makes finitely many tokens, life or mana. Dionus's reset is not simulated (EM-L5; the ruling is open). The AI pays Emiel's {G/W} for every token (EM-L2). Eyeless Watcher, Kozilek's Predator and Village Bell-Ringer are modelled Full; Parallel Lives and Enlightened Tutor are Full-auto; Teferi's Protection is Approximate (JD accepted). Badgermole Cub is Approximate and not accepted: the extra {G} per creature tapped for mana is modelled and earthbend is not (the engine's creature lands revert each turn), so a paired run sees only the extra-mana half. Ultima is Unmodeled, below Full, and goes to JD in the below-Full list: the engine has no effect that ends the turn, the compiler read only "destroy all creatures", so the record has no effect, the AI never casts it and a paired run cannot measure it (engine work on hold, JD 2026-12-08; a design exists, not built). Song of the Dryads is Full. The limits are in `documents/engine-limits.md` (EM-L1 to EM-L10); none is accepted here.
- Open items found in the rename and list PR (none accepted; put to JD): Awakening Zone's upkeep "you may create a Spawn" is chosen for the person without a question (listed as a known gap in the practice probes); the AI's Cloudshift rule is still keyed to this deck (`impls/trostani_misc.rs`) although no Cloudshift is in the list.

KB: `cardgen find --name NAME --full` for each of the 21 incoming cards, Elder Gargaroth, Path to Exile, Emiel the Blessed, Thalia, the Survivor, Topiary Lecturer, Hardbristle Bandit, Black Panther, Genesis Hydra, Wildwood Scourge, Cathars' Crusade, Sphere of Safety, Restoration Angel, Sunpearl Kirin, Ephemerate, Guardian Project, Austere Command, Heroic Intervention and Craterhoof Behemoth; list counts from `data/scryfall_cache.json` (data 2026-11-22, roles rules-only; role tags not used for any judgement here).

### Baseline, registered list before the 2026-11-27 swaps (loose profile, the deck's own tiers)
| | t3 | t4 |
|---|---|---|
| Win rate (4-player baseline 25%) | 14.7% | 18.6% |

Recorded from the 2026-11-27 session. The output files (`/tmp/handoff/trostani-baseline-t3.txt` and `-t4.txt`) were lost when
`/tmp/handoff` was cleared, so the game counts and seed are not recorded here. Re-run before quoting this number.

### The nine swaps of 2026-11-27: not simulated
Eight swaps plus Vinelasher Adept for Verdant Sun's Avatar (`decklists/CHANGELOG.md` has each pair, the package-level change
and the ownership). JD's choice, not simulated. The paired test of the swapped list against the baseline is still to run
and needs JD's approval.

### Black Panther, Wakandan King for Anointed Procession (2026-11-28): modelled, not simulated
JD's choice. Package-level change (see `decklists/CHANGELOG.md`): the second token doubler goes, a two-drop that stores a counter on a
land for every creature that enters and cashes the pile in for {3} (life and a card) comes in. The paired test (Black Panther
against Anointed Procession, t3 and t4, loose, explain on) is still to run and needs JD's approval.
- **Model** (`impls/trostani_panther.rs`, `tests/cards_trostani_panther.rs`): the enters trigger for each creature and each creature
  token; the counter goes through the counter effects (Doubling Season and Innkeeper's Talent level 3 double it, Branching
  Evolution does not: a land is no creature); {3} moves all counters (a removal and a placement: every counter effect applies to what
  lands on the creature, Solemnity stops it; the Bioshift ruling and CR 122.5), gains the number removed, draws a card,
  and grows a Wildwood Scourge. The AI puts the counter on the land with the most (not Fabled Passage or Evolving Wilds while another land can take it) and
  mines at an opponent's end step onto its best creature; a person picks the land and the creature at any time.
- **Ownership:** recorded as proxy until JD says whether he owns it.
- **Rules calls put to JD (not accepted):**
  - *Life is the number removed from the land,* not the number placed: with Doubling Season, 3 come off the land, 6 land on the
    creature, you gain 3 ("that much" refers to the counters moved; a judge could read 6). No official ruling for the card was found.
  - *Opponent's Vorinclex halving a 1-counter move to 0:* the move still happens (one counter removed, 1 life, a card); only a
    prohibition (Solemnity) stops it.
  - Settled, not decisions: placement effects apply to the counters that land (CR 122.5; the Bioshift ruling), Rhox Faithmender doubles
    the life, Wildwood Scourge sees the counters as put, Solemnity stops the move.
- **Engine limit, put to JD (not accepted):** `Perm.plus` is the only store for a land's +1/+1 counters. `impls::lands::animate` does not
  carry a land's `plus` onto the creature that stands in for it, and `revert_animated` writes back only Raging Ravine's store, so
  Survey counters put on an animated land's stand-in are lost when it ends; proliferate reads `DataKey::Counters` only, so it cannot
  proliferate them. No card in this list animates a land or proliferates. The fix is in `lands.rs` (outside the Panther's file).
- **AI limit, put to JD (not accepted):** the AI mines at every opponent's end step while any land is loaded and {3} is spare (so for
  one or two counters at a time, which works against the guide's "pile them up" advice). It never mines in its own turn (to make a
  bigger attacker or to reach a Felidar Sovereign or Aetherflux Reservoir total) and never holds the pile on the land because the
  table has a sweeper, though the counters are safe there and lost on a creature.
- **Data not refreshed:** `data/spellbook/captain_sisay.json` still lists four Commander Spellbook near-combos that use Anointed Procession
  (refreshing needs the network and JD's OK). Black Panther's cast priority is the generic `eng` default, unmeasured.

### Call of the Conclave for Sterling Grove (2026-11-28): modelled, not simulated
JD's choice. Package-level change (see `decklists/CHANGELOG.md`): a two-mana 3/3 token for the populate and token plan replaces the
enchantment tutor that also shrouded the engine enchantments. The paired test (Call of the Conclave against Sterling Grove, t3 and t4,
loose, explain on) is still to run and needs JD's approval.
- **Model:** the card compiles from its Oracle text (`data/cards.json`: a spell that creates one 3/3 green Centaur token; no card code).
  `tests/cards_trostani_conclave.rs` checks the token, Trostani's life gain, Doubling Season (two tokens), Cathars' Crusade, Black Panther,
  populate, and that the AI casts it with a Forest and a Plains and is offered nothing with two Forests.
- **Ownership:** recorded as proxy until JD says whether he owns it.
- **What the deck loses (put to JD, not accepted):** the only tutor for Doubling Season and Innkeeper's Talent, and the shroud that
  protected the engine enchantments and Heliod from targeted removal. After the cut nothing in the deck gives them shroud; Heroic
  Intervention and Teferi's Protection cover an enchantment against targeted removal or a sweeper only if cast in time (Flawless Maneuver
  and Akroma's Will protect creatures only). The plan file's tutor wish for Doubling Season and Branching Evolution now finds only Emiel: neither
  tutor left (Green Sun's Zenith, Eladamri's Call) can fetch an enchantment.
- **Sterling Grove's record:** re-exporting after it left the deck changed its `data/cards.json` record (`tags` from `{"x": true}` to `{}`, `source`
  from "manual" to "pool"); no deck plays it now, so sims are unaffected.
- **AI (put to JD, not accepted):** the cast priority is the generic default for a spell with no tags (unmeasured), so the AI may play it late or hold it for
  mana a four-drop wants.
- **Adversarial review (Sol):** `tests/adv_trostani_conclave.rs`, 31 tests: 28 pass, 3 are ignored for shared engine defects in
  `engine/cast.rs` `flashback_grant` (the AI's grant of flashback): it ignores Rule of Law's one-spell limit, casts a sorcery on an
  opponent's end step, and omits an opponent's noncreature tax on the recast. The red grant is in no list of the deck; the defects are put to
  JD, not accepted. No defect specific to Call of the Conclave was found.

### Guiding Hydra for Beast Whisperer (2026-11-28): modelled, not simulated
JD's choice. Package-level change (see `decklists/CHANGELOG.md`): the Draw and selection package loses its creature-cast draw
(six cards to five); Bodies gains an X creature that spreads counters (twelve to thirteen). The paired test (Guiding Hydra against
Beast Whisperer, t3 and t4, loose, explain on) is still to run and needs JD's approval.
- **Model** (`impls/guiding_hydra.rs`, `tests/cards_trostani_guiding.rs`): base 1/0 (the data's `pow=1 tgh=0` come from Scryfall; no
  override tags, so the Genesis Hydra defect does not repeat); it enters with X counters as a placement (the doublers apply; a copy
  or a card put onto the battlefield has X = 0 and dies); at the beginning of combat on its controller's turn (`each_combat`, so a
  trigger the table may respond to) it may remove a counter and put one on each other creature its controller has (each its own
  placement; Wildwood Scourge grows once for each other non-Hydra creature). A person is asked yes or no at resolution. The AI casts it
  with up to five spare mana (priority 30 like the Scourge, only with three or more mana in total, so X is 2 or more unless an opponent's tax on creature spells cuts it) and uses the trigger when the others get at least two
  counters in all (one counter for one is a wash) and its own toughness stays above zero, deciding again as the trigger resolves.
- **Ownership:** recorded as proxy until JD says whether he owns it.
- **AI limit, put to JD (not accepted):** the AI decides each combat on counter totals only: it does not weigh who attacks, so it may
  spread counters to creatures that stay home, and it does not hold the Hydra's counters for a sweeper. A Hydra kept at one counter
  never uses the trigger.
- **Engine gaps and calls put to JD (not accepted):**
  - *A protective blink kills an X creature.* `ai/pool.rs` (`saves`, `How::Blink`) does not check that the creature survives coming back;
    Ephemerate and Restoration Angel are protectors in this deck. A Guiding Hydra (and a Wildwood Scourge) blinked "to save it" returns with no counters; a 1/0 dies. The fix is outside this card's file.
  - *Two placements for the entry counters.* The as-enters counters (`scourge_as` for Wildwood Scourge and Guiding Hydra, `kalonian_as` for Kalonian Hydra) are a
    placement separate from the enter step's own counters; with a card that adds counters at the enter step (Wildgrowth Archaic) Conclave
    Mentor or Hardened Scales would add their +1 twice (CR 614.1c and 122.6 say once). No card in this list does that.
  - *One order prompt for each creature.* A person with several counter effects out (Doubling Season, Branching Evolution, Conclave
    Mentor) is asked how to order them once for each other creature, every combat.
  - *A trigger with nothing to do is not put on the stack* (no other creature, or no counter on the Hydra), as for the other cards of this engine.

### Prayer of Binding for Teferi's Protection (2026-11-29): modelled, not simulated
JD's choice. Package-level (protection to removal; Opus's read of the guide and the code is in `/tmp/handoff/trostani-opus-prayer-plan.md`): engine protection goes from four cards
to three and removal from four to five; the deck now has no Game Changers (JD, 11/30: the deck is Bracket 2). The paired test (Prayer of Binding against Teferi's Protection, t3 and t4,
loose, explain on) is not run and needs JD's approval.
- **Loss (accepted by JD 11/29):** Teferi's Protection was the only answer to an exile, bounce or -X/-X sweeper (Farewell, an overloaded Cyclonic Rift, Toxic Deluge: one or two of
  each in the t3 and t4 pods by a rough count of the pool lists), the only shield against lethal damage and drain or combo wins, and with Heroic Intervention one of two cards protecting
  the non-creature permanents. Heroic Intervention, Flawless Maneuver and Akroma's Will still cover destroy sweepers (Blasphemous Act, Austere Command).
- **Model:** Prayer of Binding is Full (`impls/zur.rs`, the Oblivion Ring helpers): exile the best opposing nonland permanent until it leaves, gain 2. Tests in
  `cards_trostani_prayer.rs`: the AI casts it with four lands (one white) at a worthy target and holds it with none or without white; Archangel of Thune sees one gain event; the
  exiled card returns when Prayer leaves.
- **Engine changes:** (1) `data/card_overrides.toml` gives Prayer of Binding the tags `rem=exile tgt=nl flash` (as Cast Out), so the AI's removal logic treats it as removal; before it
  carried only `flash`, and without the tags the AI cast it with nothing worth exiling (checked: the test `the_ai_holds_prayer_when_nothing_is_worth_exiling` fails without them). The tags
  had three side effects, handled: the enters census row for Prayer of Binding joined the Oblivion Ring and Cast Out rows (`enters_census_double_allow.txt`); a person's cast no longer asks for a
  spell target (`human/legal.rs` `spell_targets` returns none for Prayer: it is cast with no target and its enters trigger asks, and a person may take no permanent and still gain 2); (2) Sunpearl Kirin's AI skips a permanent that holds an exiled card (`common::holds_live_exile`, used in `impls/yoshimaru_p6.rs`: the `DataKey::Oring` list has an entry whose exiled object is still in exile): it had scored Prayer of Binding 3.0 and would
  return it, handing the opponent's card back. No other deck on main plays Kirin (the Arzakon deck, which did, became `tymna_thrasios` without it), so no other deck's play changes and no same-seed check is needed. (3) Fixes from Sol's review (`adv_trostani_prayer.rs`): Prayer exiles nothing when it left the
  battlefield before its trigger resolved (the duration is over); it does not take an animated land; a person's choice is exiled whatever its AI value is (`common::oring_exile_min`).
- **Tickets from Sol's review:** T21 (flash timing), T22 (Detention Sphere and Kirin), T23 (the shared helper's animated-land and human-choice defects for the other cards of its family), T24 (a combo-response cast does not aim Prayer's trigger): see the list below. The human target list for Prayer now applies the hexproof-from and colour checks the AI path uses.
- **Limits (put to JD, not accepted):** the AI's value for Prayer ignores the card it holds, and pool opponents rarely try to free the card by destroying or bouncing Prayer (Opus's read of the
  code; not measured), which may flatter the deck; the AI's own Austere Command can pick "destroy all enchantments" and free the card (the existing mode-choice gap).
- **Spellbook:** two near-combos in `data/spellbook/captain_sisay.json` name Teferi's Protection; the file is a fetched snapshot and stays stale until the refresh JD has not yet approved.

### Ennis, Debate Moderator for Flickerwisp (2026-11-29): modelled, not simulated
JD's choice. A slot-for-slot swap in the Emiel and blink package (mana value 3 to 2, one white pip instead of two). The paired test (Ennis against
Flickerwisp, t3 and t4, loose, explain on) is still to run and needs JD's approval; it can run in the same paired test as the Mirri and Ugin pairs.
- **Model:** Ennis has an engine record and needs no card code (`impls/bulk_white.rs`; its own rules are tested in `cards_bulk_white.rs`).
  `tests/cards_trostani_ennis.rs` checks it beside the deck: the AI casts it with a Plains and a Forest and not with two Forests; Trostani gains 1
  for Ennis and 4 again when Wall of Omens returns at the end step (and it draws); Doubling Season makes the end-step counter two; the AI
  never exiles a Guiding Hydra with counters (a blink would return it as a dead 1/0); an opponent's creature is no target.
- **Ownership:** recorded as proxy until JD says whether he owns it.
- **What the deck loses (JD's choice; put to JD for the record):** Flickerwisp's flying 3/1 body and its open target: any other permanent, so it could
  blink the deck's own land (a land entering) or remove an opposing token or blocker for a turn. Ennis only exiles your own creatures.
- **Exile counting (put to JD, not accepted):** Ennis's end-step counter counts a permanent that went to exile from the battlefield and, since this branch, Ugin's
  +1 (`bulk_white::note_card_exiled`); cards exiled from the hand, the graveyard or the stack (foretell, flashback, graveyard hate) still do not count, though the
  Oracle text says "one or more cards were put into exile this turn". The AI never exiles a token with Ennis (it is valued 0), so it never cashes an Ugin Spirit that way.
- **AI limits (put to JD, not accepted):** the AI blinks a creature with Ennis only when `reenter_value` is at least 1.5, so a creature with a
  small enters trigger is skipped; it does not weigh Ennis's own counter, and it does not choose a land or a token.
- **Genesis Hydra is a blink target for the AI (put to JD, not accepted):** `reenter_value` gives it 3 (its reveal), and a Genesis Hydra blinked comes back with
  X = 0 and, by the Oracle text, dies as a 0/0. The engine keeps it alive because its data has toughness 1 (the Genesis Hydra data defect listed below,
  waiting on JD's approval). The same value is read by Emiel's and Restoration Angel's AI (and Flickerwisp's, in the decks that play it), so the fix is the data tag, not Ennis. Guiding
  Hydra, Kalonian Hydra and Wildwood Scourge are valued 0 and are never chosen.

### Mirri and Ugin for Walking Ballista and Hangarback Walker (2026-11-29): modelled, not simulated
JD's choice (11/29): take the deck's only infinite out. Package-level change (see `decklists/CHANGELOG.md`): Bodies goes from thirteen to twelve
(the two cheap X creatures leave; Mirri, a first-strike body that limits attackers, joins), Tokens and populate from three to four (Ugin
makes a 2/2 Spirit each turn and puts a card into your hand when it leaves), planeswalkers from one to two, creatures from 33 to 32. The paired test
(Mirri and Ugin against Walking Ballista and Hangarback Walker, one package, t3 and t4, loose, explain on) is still to run and needs
JD's approval.
- **What the deck loses (JD's choice; put to JD for the record):** both two-card infinites (Heliod, Sun-Crowned + Walking Ballista and Archangel of
  Thune + Walking Ballista with Heliod's lifelink, from the Commander Spellbook export of 2026-11-28), its repeatable damage outlet (Aetherflux Reservoir's 50 damage for 50 life
  stays), and both cheap X mana sinks (Genesis Hydra, Guiding Hydra and Wildwood Scourge remain, from two mana up). The Thopters Hangarback Walker left behind (one for each counter,
  doubled by Doubling Season) also go. The plan file `data/plans/captain_sisay.toml` loses the Heliod + Ballista line and its two tutor
  wishes; Heliod stays as a key card.
- **What it gains:** Mirri (3/2 first strike) taxes the attack: each opponent blocks with at most one creature when she attacks, and while she is
  tapped only one creature can attack you, which fits a plan that wins on the life total. Ugin ({6}): a 2/2 Spirit and, when the Spirit leaves, the exiled card in your hand for
  each +1 (a Trostani gain of 2, a token for Doubling Season, Cathars' Crusade, Black Panther and populate), a -3 that destroys a
  coloured permanent (the AI picks the opposing one worth most and never its own), and {2} off colourless spells.
- **Model:** both cards have engine records and need no card code (Mirri `impls/legends.rs`, Ugin `impls/karn_cards.rs`; their own
  abilities are tested in `cards_legends.rs` and `cards_karn_threats.rs`). `tests/cards_trostani_mirri_ugin.rs` checks them beside the
  deck: the AI casts Mirri with a Forest, a Plains and a third land and Ugin with six lands; Trostani gains 2 for Mirri and for each
  Spirit; Doubling Season makes two Spirits; Cathars' Crusade and populate; and that Ugin's -3 never aims at the deck's own engine.
- **Ownership:** both recorded as proxy until JD says whether he owns them.
- **Mirri is Partial in this deck until T18 and T19 are fixed or JD accepts them (put to JD, not accepted).** Her override note still says Full. The AI limits: the
  opponents' block AI does not know her restriction, so the hook trims the blocks to the blocker of the highest-power attacker, not the defender's best single
  block; and the Trostani attack AI weighs neither her block cap nor the value of her staying tapped, so it may keep her home as a blocker. A fix for T18 and T19
  together would record the restriction as a per-combat flag set by her attack trigger, not as a hook tied to her being on the battlefield.
- **The Ugin AI fix changes karn_reforged (put to JD):** `ugin_target` now skips an indestructible permanent (`impls/karn_cards.rs`), so karn_reforged
  (Ugin is in its list, tiers t4 and t5) games change whenever an opponent has an indestructible coloured permanent. It needs a same-seed drift check of
  karn_reforged t4 and t5, which needs JD's approval; the override note (`data/card_overrides.toml`, Ugin) should add "not an indestructible one" at the next
  approved export. No other deck plays Ugin or Mirri.
- **Adversarial review (Sol):** `tests/adv_trostani_mirri.rs`, 25 tests. Two defects were fixed on this branch: Mirri's cap left a second blocker on the same
  attacker (`impls/legends.rs`), and the AI's Ugin spent its last loyalty on -3 against an indestructible permanent (`impls/karn_cards.rs`). Three stay
  ignored and are tickets T18-T20 (put to JD, not accepted). No same-turn infinite was found among the 100 cards; a repeatable value loop across end
  steps exists (Restoration Angel and Ennis: the Angel blinks Ennis, Ennis exiles the Angel until the next end step, where it returns and blinks Ennis again), once per end step and not infinite.
- **Spellbook data is stale:** `data/spellbook/captain_sisay.json` (fetched 2026-11-28) still lists the two Walking Ballista combos. Refreshing it
  needs the network and JD's approval; until then do not read it as the deck's current combos.
- **Engine limits (not accepted):**
  - *Ugin's exiled card is tied to the first Spirit only.* With Doubling Season one +1 makes two Spirits; the engine ties the card to the
    first one (`ugin_plus` reads `toks.first()`), so the second Spirit leaving returns nothing. Whether the rules tie it to both tokens
    is not checked here.
  - *The AI's Ugin policy is shared with the Karn decks* (the +1 is worth 1.5, the -3 needs a coloured opposing permanent worth three or
    more); no Trostani-specific value was set.

## Engine limits and open decisions (none accepted yet; each needs JD's decision)
From the Opus triage of the three card batches (2026-11-27) and the final review of the swaps (2026-11-28).

**Limits put to JD**
- **Hushbringer / Torpor Orb and Panharmonicon with Wildwood Scourge.** Whether counters put on a creature as it enters count as
  "caused by entering" is an open rules question; the engine keeps the current behaviour until JD rules. (The deck holds no
  Panharmonicon.)
- **Branching Evolution cap.** Seventeen copies stop at 2^16, mirroring the accepted counter multiplier cap of 65536. The deck
  has one copy.
- **Cloudshift in practice mode.** A person can't spend the card with no creature to target (shared `human/legal.rs`
  `spell_targets` ignores compiled blink targets), and blinking a token exiles it for good. No sim effect: the AI never blinks
  tokens.
- **Genesis Hydra data (found 2026-11-28).** `data/cards.json` has it at 0/1, Scryfall 0/0 (the override's `tags = "xtutor"`
  drops the auto-tagged `tgh=0`), so every Hydra is X/(X+1) and survives a blink. The fix is one tag and a `cardgen export`,
  waiting on JD's approval. `hydra_x_zero_dies_as_a_zero_zero` stays ignored until then.

**Pre-existing engine tickets (none of the 75 cards reaches them today)**
- T1: replacement effects can revive a zero-counter placement when two "+1" effects stack.
- T2: above six counter modifiers, effects apply in the order found, not the best order.
- T3: the changeling type list lacks Hydra.
- T4: the subtype reader ignores face-down creatures.
- T5: no general last-known information: a dying creature loses its equipped bonus before its dies trigger reads it.
- T6: fixed (PR4) for hooks with an intervening "if" (CR 603.4, listed in `impls/intervening_if.rs`). On the stack path (a person seated, or an ability answer in hand), the remaining defect is ticket T6s. Five hooks are not (or only partly) covered (T6r-linvala covers Linvala and Keeper of the Accord): tickets T6r-map, T6r-valakut, T6r-pestilence, T6r-linvala (audit/gix/FINDINGS.md).
- T7: fixed (PR4).
- T8: block triggers bypass the trigger-copier extras (Roaming Throne).
- T9: Sphere of Safety (not in this list) counts itself but not a phased enchantment.
- T10 (found 2026-11-28 by the Guiding Hydra review): a non-lethal Dismember does not apply its -5/-5 (`engine/removal.rs` handles a shrink only by
  killing when it is already lethal); `tests/adv_trostani_guiding.rs` `real_response_shrinking_source_changes_ai_decision` stays ignored until it is fixed.
- T11: the AI's flashback grant (`engine/cast.rs` `flashback_grant`) ignores Rule of Law's one-spell limit (ignored test `granting_flashback_under_rule_of_law_cannot_cast_a_second_spell`).
- T12: the same grant casts a sorcery on an opponent's end step (ignored test `granting_flashback_on_an_opponents_end_step_does_not_cast_the_sorcery`).
- T13: the same grant omits an opponent's noncreature tax on the recast (ignored test `flashback_recast_pays_the_opponents_noncreature_tax_too`). T11-T13: no card in the trostani deck grants flashback.
- T14 (the deck reaches it): a protective blink (Ephemerate, Restoration Angel) of an X creature that returns with no counters is not checked in `ai/pool.rs`.
- T15 (the deck reaches it): the as-enters counters are a second placement beside the enter step's own (shared `scourge_as`).
- T16 (the deck reaches it): a person with several counter effects is asked the order once for each creature the Guiding Hydra's trigger touches.
- T17 (the deck reaches it): a trigger with nothing to do (no other creature, or no counter) is not put on the stack, so a person cannot respond to it.
- T18 (the deck reaches it): Mirri's "each opponent can't block with more than one creature" is a block hook tied to her being on the battlefield, so it ends if
  she leaves before blockers (ignored test `mirri_attack_trigger_survives_her_leaving_before_blockers` in `tests/adv_trostani_mirri.rs`).
- T19 (the deck reaches it): the same hook restricts only the opponent she attacks, not each opponent in a split attack (ignored test `mirri_attack_trigger_restricts_each_opponent_in_a_split_attack`).
- T20 (the deck reaches it): the generic creature tutor resolver (`impls/t3.rs`, Green Sun's Zenith) ends in the graveyard, not shuffled back into the library (ignored test
  `creature_tutor_shuffles_itself_back_after_finding_a_creature`). Fixing it changes every deck that plays the card, so it needs same-seed checks first.
- T21 (put to JD, not accepted): the AI never casts Prayer of Binding at an opponent's end step or to stop a lethal attacker, though it has flash (ignored tests
  `ai_uses_flash_prayer_at_opponents_end_step`, `ai_uses_flash_prayer_to_stop_a_lethal_attacker` in `adv_trostani_prayer.rs`): `brain.rs` takes instant or flashed sorcery removal for those
  windows and flash creatures, not a flash noncreature permanent. So Prayer is cast in the AI's own main phase, and (because of the `rem` and `flash` tags, Opus's reading of
  `combos.rs` `interrupted`, `brain.rs` `instant_removal` and `hold_value`; not run) in response to an opposing combo's key piece.
- T22 (put to JD, not accepted): Sunpearl Kirin's AI still returns a Detention Sphere that holds an opposing card (Sphere stores its links in `DataKey::Held`, not `Oring`; ignored test
  `kirin_does_not_release_a_card_held_by_detention_sphere`). The only deck that plays Kirin (trostani) does not play Detention Sphere. Not every `Held` is a hostage (Ugin's Spirit holds its own card), so the guard needs a per-card rule.
- T23 (put to JD, not accepted): the shared Oblivion Ring helper (`common::oring_exile`) takes an animated opposing land, and the same helper skips a lower-value target a person chose, for
  every card in its family; the Prayer of Binding fixes above cover only Prayer. Other decks' cards (Oblivion Ring, Banishing Light, Cast Out, Journey to Nowhere, Grasp of Fate,
  Detention Sphere and the like) are unchanged, and in practice mode (a) a person cannot cast one with no legal target (`human/legal.rs` `spell_targets`, `human/human.rs`) and (b) the target a person picks at the cast
  is ignored: `oring_etb` has no human branch, so the AI picks for them. Fixing any of it changes other decks' cards and needs same-seed checks.
- T24 (put to JD, not accepted): when the AI casts Prayer in response to an opposing combo (the `rem` and `flash` tags let `combos.rs` `interrupted` do that), the cast's target (the key piece) is
  not what Prayer's enters trigger uses: it takes the highest-value opposing permanent, so the combo can go ahead with the removal spent elsewhere (Cast Out has the same gap). Opus's reading of the code; no test
  (`interrupted` is private and `ai::combo_interrupted` takes instants only). The fix is in the card code: the interrupt's target has to reach the trigger (`g.cast_target` is restored before it resolves).

**AI gaps no batch built**
- Emiel the Blessed: the AI pays for the counter whenever it can; the designed mana reserve (for Heroic Intervention,
  populate) is not built.
- Austere Command: a known gap in the AI's mode choice, listed by the 2026-11-27 session; its exact cause is not recorded
  here, so look at the card code before quoting it.
- Anointed Procession (cut 2026-11-28 for Black Panther) had the lowest cast priority of the engine cards (32) and lost its turn's
  mana to other four-drops. The card code in `trostani_misc.rs` still lists it; no other deck's list is affected.

**Waivers JD approved (2026-11-27)**
- Teferi's Protection left this deck on 2026-11-29 (Prayer of Binding); its Approximate waiver still applies to the tymna_thrasios and karn_gilded decks (and to the pool decks that play it). The Aetherflux Reservoir AI takes the 50-life shot (with target-legality, can-it-kill
  and upkeep-win holds). Same-seed drift checks stand in for re-baselines where the card changes no other deck.

## Effects on other decks (to verify before the PR is final)
- The Aetherflux Reservoir shot changes `karn_reforged`: re-baseline it.
- Same-seed checks on the integrated branch: prosper t4 and sisay t6 (Emiel's token path), aurelia t3 (token batching).
- Wildwood Scourge, Cathars' Crusade, Branching Evolution, Mentor and the late-key rule change no other deck.
- Sunpearl Kirin's AI guard (`common::holds_live_exile`, 2026-11-29) runs only in this deck: no other deck on main plays Kirin (the Arzakon deck became `tymna_thrasios` without it), so there is no same-seed check to make.
These are sims: they need JD's approval and run under the coordinator.

## Changes to the engine's practice mode (2026-11-27 to 11-28)
- A person now chooses the card for Follow the Lumarets, Malevolent Rumble, Something Worth Saving, Satyr Wayfinder, Scout the
  City and Genesis Hydra; the AI's choices are unchanged (checked against the parent's rules, with the RNG state, on three seeds).
- Follow the Lumarets shows a person all four looked cards privately and reveals the taken card to the table. Genesis Hydra
  and Satyr Wayfinder log the revealed top cards; the taken cards are logged for people and the AI alike.
- Test-fixture exception: `enters_census_double_allow.txt` has a row for Vinelasher Adept. With the census's own Elesh Norn on
  the table the Elesh is the best creature and takes both counter instances (six counters), which the census normalises out;
  the doubling is correct.
