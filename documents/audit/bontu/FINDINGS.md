# Bontu the Glorified (key `bontu`; it was `mikaeus` until 2026-12-11 later): findings (living file)

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/bontu_aristocrats.md`, registered 2026-12-11 (the four-deck reshuffle; JD's list). Commander (Bontu the Glorified since 2026-12-11 later; it was Mikaeus, the Unhallowed, who is now in the 99) plus 99: 33 lands (22 Swamp), eight Game Changers (Demonic Tutor, Vampiric Tutor, Imperial Seal, Necropotence, Mana Vault, Chrome Mox, Ancient Tomb, Bolas's Citadel). Bracket 4. **Tiers:** t4 and t5 (`code/data/my_decks.toml`; no ban waiver: Recurring Nightmare left the list on 2026-12-11). **Ownership:** `code/data/ownership.toml` section `[deck.bontu]`, confirmed 2026-12-11; 23 cards are proxies (Feign Death's status is provisional).

## Plan (what the deck is meant to do)
- **Engine:** cheap bodies (Bitterblossom, Gravecrawler, Reassembling Skeleton, Jadar, Pawn of Ulamog) and free outlets (Viscera Seer, Carrion Feeder, the Altars, Yawgmoth); each death drains through a payoff (Blood Artist, Zulaport Cutthroat, Falkenrath Noble, Bastion of Remembrance, Mirkwood Bats, Gray Merchant). Mikaeus gives other non-Humans +1/+1 and undying.
- **Wins:** the drain loops, Gray Merchant, the life-gain drains (Vito, Sanguine Bond, Exquisite Blood, Bloodthirsty Conqueror), Bolas's Citadel's ten-permanent drain.
- **Rule 0:** six infinite lines named in the guide (Yawgmoth with Mikaeus; Reassembling Skeleton with the Altars; Nim Deathmantle with Priest of Gix and Ashnod's Altar, which replaced the Recurring Nightmare line on 2026-12-11; the life-gain drain pairs; Bontu with Gravecrawler, Phyrexian Altar, Pitiless Plunderer and another Zombie, from the commander change; and Corpse Dance with Priest of Gix and Ashnod's Altar, from the Corpse Dance swap). Commander Spellbook data: `code/data/spellbook/bontu.json`.

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

## 2026-12-13: Feign Death => Phyrexian Arena (JD's choice, Opus's cut, approved 2026-12-13; list change only, not simulated)
- **Why:** JD asked for Phyrexian Arena in Bontu; it was in this deck until 2026-12-11 (Arena => Infernal Tribute, "about even" in Opus's review) and his real copy comes free when the Noctis deck cuts it. Opus (2026-12-13): Arena replaces Feign Death, not Infernal Tribute (`have`, one of the 12 sacrifice outlets) and not Eldrazi Monument (`proxy`, an outlet and the token army's flying and indestructible; cutting either drops outlets to 11).
- **Pair (a package, not slot for slot):** Feign Death (`proxy`) => Phyrexian Arena (`have`). Protection becomes a draw engine; mana value 1 to 3, in an already crowded three-drop slot.
- **Job lost (Feign Death):** a {B} instant that returned one creature that dies this turn (tapped, with a +1/+1 counter): it saved a Human engine piece (Yawgmoth, Priest of Gix, Zulaport Cutthroat) from removal or a sweeper, or gave Priest of Gix a second enters trigger. Protection goes 2 to 1 and Deadly Rollick is really removal, so nothing protects a Human when {4} is not open for Nim Deathmantle (it returns Humans; Mikaeus's undying covers the non-Humans). JD asked for Feign Death back on 2026-12-12, so this reverses his own call.
- **Job gained (Phyrexian Arena):** a card every upkeep that costs no mana after it is cast, unlike Infernal Tribute, Bontu, Corpse Dance and Nim Deathmantle, which compete for mana. With Sheoldred, the Apocalypse each draw gains 2 life; with Necropotence (which skips the draw step) Arena is the one draw a turn.
- **Cost:** 1 life a turn on a deck whose guide already lists life-loss pressure as a weakness (Necropotence, Bolas's Citadel, the tutors, Dark Confidant). The life-gain drains and Sheoldred offset it; against fast aggro it is a real cost.
- **Counts after (before):** 100 cards, 33 lands as before (Fell the Profane is a 34th land face), draw engines 7 (6), protection 1 (2), instants 9 (10), enchantments 8 (7), sacrifice outlets 12 (12), free outlets 6 (6), Game Changers 8 (8), Rule 0 infinite lines 6 (6), total mana value +2.
- **Rule 0:** Commander Spellbook refetched 2026-12-13: 19 included combos (19), 346 near-misses (347); nothing new, and Arena draws no loop.
- **Ownership:** `[deck.bontu]`: Phyrexian Arena is `have` (printing fdn 322, from the Noctis section; it leaves that section in the Noctis PR, so the two PRs go together); Feign Death leaves with no deck and no spare record.
- **Engine facts (after the verdict; not a reason for or against):** Phyrexian Arena and Feign Death are Full; no new below-Full card enters.
- **KB:** `cardgen find --name NAME --full` for Phyrexian Arena, Feign Death, Infernal Tribute and Eldrazi Monument; Spellbook via `code/scripts/spellbook-fetch.sh bontu`.

## 2026-12-12 (later): Marionette Apprentice => Feign Death (JD's choice; reverses the swap below; list change only, not simulated)
- **Why:** JD moved his own Marionette Apprentice to the Noctis deck (`thraximundar`), where the Noctis PR (branch noctis-2026-12-12) records it `have`, and asked for Feign Death back here. Both are `proxy` in Bontu at the time of writing (JD has not said whether he owns a Feign Death).
- **Pair (a package, not slot for slot):** Marionette Apprentice => Feign Death. A death payoff and a body become protection; mana value 2 to 1. The list is the one before the swap below.
- **Job lost (Apprentice):** one of the two cheapest death payoffs in the list (with Blood Artist), a body and a Servo, and Loop 7 (Nim Deathmantle, Marionette Apprentice and Ashnod's Altar), which no longer exists; Rule 0 goes back to six infinite lines, and the Apprentice leaves the "any death payoff" lists of Loops 3 and 6.
- **Job gained (Feign Death):** a {B} instant that returns one creature that dies this turn (tapped, with a +1/+1 counter): it saves a Human engine piece (Yawgmoth, Priest of Gix, Zulaport Cutthroat) from a sweeper or removal, or gives Priest of Gix a second enters trigger. The earlier entry's reasons for cutting it still stand (a proxy; Nim Deathmantle and Mikaeus's undying overlap with it); it comes back because JD wants his Apprentice in the other deck.
- **Counts after (before):** 100 cards, 33 lands, 66 nonland, commander not counted; creatures 30 (31); instants 10 (9); Humans 7 (8); 1-drops 11 (10), 2-drops 16 (17); total mana value 187 (188), average 2.833 (2.848); death payoffs 8 (9); bodies and tokens 12 (13); protection 2 (1); Game Changers 8 (8); Rule 0 infinite lines 6 (7).
- **Ownership:** `[deck.bontu]`: Marionette Apprentice leaves `proxy`; Feign Death is `proxy`, PROVISIONAL again. Its printing line `1 Feign Death (afr) 103` was never removed from `code/data/printings/bontu.txt`.
- **Spellbook:** `code/data/spellbook/bontu.json` was refetched (it was fetched on 2026-12-11 with Mikaeus as the commander): 19 included combos (16), 347 near-misses (284). The three new included combos are the Nim Deathmantle, Priest of Gix and Phyrexian Altar or Ashnod's Altar line (Loop 3) and Corpse Dance, Priest of Gix and Ashnod's Altar (Loop 6), all already disclosed in the guide's Rule 0 section; none is new to the list.
- **Engine facts (not a reason for or against):** Feign Death and Marionette Apprentice are both Full.
- **KB:** `cardgen find --name "Feign Death" --full` and `--name "Marionette Apprentice" --full` (decks column before the change: bontu; the Noctis branch also lists it).

## 2026-12-12: Feign Death => Marionette Apprentice (JD's choice, approved 2026-12-12; list change only, not simulated; reversed by the entry above)
- **Pair (a package, not slot for slot):** Feign Death (a proxy) => Marionette Apprentice. Protection becomes a death payoff and a body; mana value 1 to 2. Opus review (2026-12-12): add, about 75% confident. Its alternative cut, Eldrazi Monument (a proxy), ranked second: it does a job nothing else in the list does (flying and indestructible for the token army, an upkeep outlet), and Feign Death does not.
- **Job lost (Feign Death):** a {B} instant that returns one creature that dies this turn (tapped, with a +1/+1 counter): it saved a Human engine piece (Yawgmoth, Priest of Gix, Zulaport Cutthroat) from a sweeper or removal, or gave Priest of Gix a second enters trigger. Why it was the cut: a proxy and the weakest job; Nim Deathmantle (added 2026-12-11) already returns Humans repeatedly at instant speed; the six free outlets already answer spot removal; Feign Death returns a body once, the same counter undying gives, so it is mostly redundant with Mikaeus's undying and Deathmantle in this list.
- **Job gained (Marionette Apprentice):** a {1}{B} 1/2 Human Artificer with fabricate 1 (a 1/1 Servo or a +1/+1 counter): "Whenever another creature or artifact you control is put into a graveyard from the battlefield, each opponent loses 1 life." It is one of the two cheapest death payoffs in the list (with Blood Artist), a body and a Servo, and it drains on artifacts too (Plunderer's Treasures, Servos, the Altars).
- **Counts after (before):** 100 cards, 33 lands, 66 nonland, commander not counted; creatures 31 (30); instants 9 (10); Humans 8 (7: Dark Confidant, Jadar, Pitiless Plunderer, Priest of Gix, Priest of Yawgmoth, Yawgmoth, Zulaport Cutthroat, plus the Apprentice); 1-drops 10 (11), 2-drops 17 (16); total mana value 188 (187), average 2.848 (2.833); death payoffs 9 (8); sacrifice outlets 12 (12) and free outlets 6 (6); life-gain drains 7 (7); bodies and tokens 13 (12); protection 1 (2; Deadly Rollick remains); Game Changers 8 (8); Rule 0 infinite lines 7 (6).
- **Risks:**
  - **New infinite line (Rule 0 changes): Nim Deathmantle + Ashnod's Altar + Marionette Apprentice.** Each pass: sacrifice the Servo to the Altar ({C}{C}; the Apprentice drains 1 for the other creature or artifact), sacrifice the Apprentice to the Altar ({C}{C}), Deathmantle's trigger returns it for {4}, fabricate makes a new Servo. Net 0 mana and a 1-life drain per pass; it starts free when a Servo is out, otherwise it needs {2} more for the first pass. It needs no other payoff. Stops: graveyard exile, Rest in Peace, Hushbringer, an opposing Elesh Norn, Mother of Machines (no fabricate trigger), artifact removal on Deathmantle or the Altar, exiling the Apprentice in response to the trigger. Phyrexian Altar makes only {2} a pass, so it is not a loop; with Pitiless Plunderer it becomes a four-card loop. It shares Deathmantle and Ashnod's Altar with Loop 3 (Priest of Gix), so a tutored Deathmantle now has two completing bodies. JD knows of it; Rule 0 text discloses it as Loop 7 and the Apprentice is added to the "any death payoff" lists of Loops 3 and 6. Commander Spellbook lists it as variant 2034-5003-6199; it is not in the deck's local Spellbook file, which was fetched before the Apprentice was in the list.
  - **Life-negative drain.** It gains no life: in Loop 1 (Yawgmoth, 1 life a pass) it alone does not pay the life back the way Blood Artist, Zulaport Cutthroat or Falkenrath Noble do, so keep a life-gaining payoff with it. With Exquisite Blood out, each Apprentice drain becomes life gain (Loop 4's start).
  - **Human, so no undying.** Under Mikaeus the Servo is a token and never returns. While Nim Deathmantle is on the Apprentice it is a black Zombie; whether that replaces Human is **[rules memory, unchecked]**, so do not plan on undying for it. It does not matter to Loop 7.
  - **Fragile:** a 1/2 that is vulnerable to removal and sweepers; Humans 7 => 8 against Mikaeus's coverage, though Deathmantle returns it.
  - **Skullclamp:** equipping the 1/1 Servo kills it (draw 2, drain 1); under Mikaeus the Servo is 2/2 and survives, as with the guide's existing Skullclamp note. Taking the +1/+1 counter instead gives a 2/3 that survives -2/-2 but gives up the Servo, so the Servo is the default.
  - **Bolas's Citadel:** sacrificing ten nonland permanents drains 10 plus 1 per other creature or artifact among them (the Apprentice never counts itself); a leaves-the-battlefield trigger looks back, so the Apprentice still counts the others if it goes with them **[rules memory, unchecked: CR 603.10a]**. Sacrifice as a cost is paid on activation **[rules memory, unchecked: CR 602.2]**.
- **Ownership:** `code/data/ownership.toml` `[deck.bontu]`: Feign Death leaves `proxy`; Marionette Apprentice is recorded `proxy`, PROVISIONAL (JD has not said whether he owns it; move it to `have` if he does). Printings line pending from JD.
- **Open for JD:** confirm the Apprentice is `have` and give its printing; acceptance of the seventh disclosed infinite line (he knows of it).
- **KB:** `code/scripts/cardgen find --name NAME --full` for Marionette Apprentice, Feign Death, Nim Deathmantle, Ashnod's Altar, Phyrexian Altar, Pitiless Plunderer, Hushbringer, Elesh Norn, Mother of Machines, Rest in Peace (data: Scryfall Oracle bulk 2026-12-11).

### Engine facts (after the verdict; not part of it)
- Marionette Apprentice is Full (hand-written, `impls/t3_korvold.rs`): the AI always makes the Servo and never takes the +1/+1 counter. Feign Death is Full (`cardgen find --full` on 2026-12-12; the earlier FINDINGS entries below record it as Unmodeled, which is out of date).
- The line Nim Deathmantle + Ashnod's Altar + Marionette Apprentice exists in the engine's combo catalogue (`impls/t3_lines.rs`); the sim resolves it abstractly (one answer window, then a win), and it is not limited to this deck.
- Neither a deck-level sim nor a paired sim of this pair is possible yet: the earlier entries record no sims for this deck until Bontu's and the other below-Full cards are built, and a delta here would measure nothing.

## Tested

### The registered list (2026-12-11): NOT simulated
**Goal:** a mono-black Bracket 4 sacrifice and drain deck commanded by Mikaeus, the Unhallowed, from the Gix list and the Sheoldred drain package.
**What came from where (package by package):**
- **The Gix list (70 cards kept):** Gix, Yawgmoth, Recurring Nightmare, the death payoffs, the outlets, Skullclamp, Tombstone Stairwell, Eldrazi Monument, Mikaeus himself (now the commander). The list loses its discard-payoff package (Archfiend of Ifnir, Bone Miser, Containment Construct, Cryptcaller Chariot, Faith of the Devoted, Bog Witch, Zombie Infestation, Urborg Syphon-Mage, Hypnotic Specter, Rankle, Varragoth, Beseech the Mirror, Susurian Voidborn) and the edict half (Grave Pact, Liliana of the Veil, Tergrid, Priest of Forgotten Gods, Fleshbag Marauder, Fatal Push, Massacre Wurm, Grave Titan, Diabolic Intent, Orcish Bowmasters, Mox Diamond, Lightning Greaves, The One Ring, Desert of the Glorified). Job lost: the discard engine; the edict half goes to the Thraximundar and Ulamog decks.
- **The Sheoldred list (25 cards):** Sheoldred, the Apocalypse; Bloodthirsty Conqueror; Bloodletter of Aclazotz; Vito, Thorn of the Dusk Rose; Marauding Blight-Priest; Sanguine Bond; Exquisite Blood; K'rrik, Son of Yawgmoth; Crypt Ghast; Dread Presence; Priest of Yawgmoth; Phyrexian Arena; Night's Whisper; Infernal Grasp; Snuff Out; Overkill; Deadly Rollick; Feign Death; Profane Tutor; Dark Ritual; Jet Medallion; Arcane Signet; Ancient Tomb; Geier Reach Sanitarium; The Black Gate. Job gained: the life-gain drain package and removal.
- **Out of the final list:** Cabal Ritual, Cruel Tutor and Undying Malice (proxies). **Gix in:** JD's copy.
**Counts:** 100 cards, 33 lands (22 Swamp), eight Game Changers, Bracket 4.
**Recurring Nightmare:** the house waiver and its accepted limit and Rule 0 loop moved from `gix` to the Bontu deck (engine limit CM-nightmare in `documents/engine-limits.md`).

### Engine facts (after the verdict; not part of it)
`code/scripts/cardgen audit --mine` on 2026-12-11: of the 79 unique cards, 11 are below Full: Recurring Nightmare and Feign Death (Unmodeled); The Black Gate (Partial); Bontu the Glorified (no record, unknown, treated as below Full); Eldrazi Monument, Jadar, Ghoulcaller of Nephalia and Tombstone Stairwell (Approximate); Priest of Yawgmoth and Volrath's Stronghold became Full in the Mikaeus cards PR (Dread Presence left the list); Dark Ritual and Pitiless Plunderer (Full-auto). They are open gaps for a later engine commit; no sims for this deck until they are modelled.

## 2026-12-11 (later): Arcane Signet => The Soul Stone (JD's choice, not simulated)
- **Job:** a two-mana rock. Same job, mana value 2 to 2, land for land: no role count changes.
- **Gained:** an indestructible rock (it survives Nevinyrral's-style sweeps and artifact removal) and a late recursion engine ({6}{B}, exile a creature: a creature card returns every upkeep).
- **Lost:** Signet's colour fixing, which a mono-black deck does not use.
- **Evidence:** none; the swap is a rules and mana judgement, not a sim result.

## Limits and open items
- No plan file (`code/data/plans/bontu.toml`) yet; engine work comes later (Commit C).
- The deck has no banned card since 2026-12-11 (later): Recurring Nightmare left (see the entry below).
- Ownership is confirmed 2026-12-11 (JD's lists with Have and proxy marks and printings; the earlier PROVISIONAL notes in this file are superseded).

## 2026-12-11 (later): commander change, Bontu the Glorified for Mikaeus (JD's choice, not simulated)
- **Change:** the commander is Bontu the Glorified ({2}{B}, indestructible, {1}{B} sacrifice outlet and drain). Mikaeus, the Unhallowed moves into the 99; Dread Presence is out.
- **Why:** Opus reviews on 2026-12-11 (three consults): Mikaeus is a six-drop that is killed repeatedly, Bontu is out from turn 3, survives destroy effects and damage, and makes Deadly Rollick free; the engine and the loops need no commander (Loop 1 needs Mikaeus tutored).
- **What the deck loses:** a commander that is always available for Loop 1 (Mikaeus now has to be drawn or tutored); the anthem for flyers and the undying of the 99 until he is cast.
- **Rule 0:** one added line (Loop 5, Bontu with Gravecrawler, Phyrexian Altar, Pitiless Plunderer and another Zombie); no Spellbook entry; no Game Changer change.
- **Engine facts (after the verdict):** Bontu has no engine record (unknown, treated as below Full); a paired sim cannot measure the commander until it is built. Ownership and printing of Bontu are open (recorded `proxy`, PROVISIONAL).

## 2026-12-11 (later): Snuff Out => Corpse Dance (JD's choice, not simulated)
- **Pair:** a package, not slot for slot (removal out, instant recursion in; mana value 4 to 3, no land change). Opus review (2026-12-11): add, about 70% confident; Snuff Out was the weakest job and a proxy (it cannot target the black creatures half the t4-t5 pool plays, costs 4 life, and Deadly Rollick is free with Bontu out).
- **Counts:** removal 10 to 9; recursion 5 to 6; infinite lines 5 to 6; Game Changers 8 (unchanged).
- **Rule 0:** Corpse Dance with Priest of Gix and Ashnod's Altar breaks even on mana each pass and wins with a death payoff; one of Pawn of Ulamog, Pitiless Plunderer or Jet Medallion makes mana each pass, which Bontu turns into a drain. Instant speed; graveyard order matters.
- **What the deck loses:** a free instant kill of a nonblack creature; one of two free removal spells for a combo turn.
- **Open for JD:** ownership and printing of Corpse Dance (Reserved List); acceptance of the sixth disclosed infinite line.
- **Engine facts (after the verdict):** Corpse Dance has no engine record (unknown, treated as below Full); a build needs buyback, the top-creature-card check, haste, the delayed exile and AI timing. A paired sim cannot measure it until built.

## 2026-12-11 (later): Night's Whisper => Hypnotic Specter (JD's choice, not simulated)
- **Pair:** a package, not slot for slot (a draw spell out, an evasive body in; mana value 2 to 3). Opus review (2026-12-11): do not add, about 60% confident; its own cut was Phyrexian Arena, JD chose Night's Whisper (an owned card; `copies` is now 2 in the Emet-Selch and Thraximundar sections).
- **What the deck gains:** a non-Human flier that is loop fodder and a body for Bontu and the free outlets; a random discard when it connects.
- **What the deck loses:** a cheap draw spell (draw engines 6 left: Necropotence, Phyrexian Arena, Dark Confidant, Skullclamp, Bolas's Citadel, Gix).
- **Counts:** creatures 29 to 30, sorceries 7 to 6, Game Changers 8 (unchanged).
- **Open for JD:** Hypnotic Specter's ownership and printing (recorded `proxy`, PROVISIONAL).
- **Engine facts (after the verdict):** Hypnotic Specter is Full (the discard fires on combat damage only).

## 2026-12-11 (later): no banned card: Recurring Nightmare => Nim Deathmantle, Phyrexian Arena => Infernal Tribute (JD's choices, not simulated)
- **Why:** JD no longer wants a banned card in the deck and accepts the drop in performance. Opus reviews (2026-12-11, `/tmp/handoff/opus-nightmare-bontu.md` and `opus-tribute-bontu.md`): replace Nightmare with Nim Deathmantle (about 65% confident); Infernal Tribute alone in Nightmare's slot is weaker (recursion 6 => 5, the Priest of Gix line rests on Corpse Dance alone); Tribute for Phyrexian Arena beside Deathmantle is about even; JD chose both.
- **Pairs:** Recurring Nightmare => Nim Deathmantle (slot for slot: repeatable creature recursion; mana value 3 to 2; recursion 6 => 6); Phyrexian Arena => Infernal Tribute (a draw enchantment for a draw enchantment, mana value 3 for 3).
- **What changes:**
  - Loop 3 becomes Nim Deathmantle + Priest of Gix + Ashnod's Altar, an instant-speed loop that nets {B} a pass and wins with a death payoff or through Bontu (Spellbook 586-2034-5003; Phyrexian Altar variant 586-4050-5003 breaks even per pass). Rule 0 stays at six infinite lines.
  - The banned-card line of Rule 0 and `allow_banned = ["Recurring Nightmare"]` are gone.
  - Deathmantle returns the Humans that Mikaeus's undying never covers (Yawgmoth, Priest of Gix, Zulaport Cutthroat, Pitiless Plunderer) at instant speed, for {4}, and is not stopped by graveyard exile between turns.
  - Gone with Nightmare: the cheap, almost untouchable return of any creature card at any time from the graveyard, and its sorcery-speed outlet.
  - Gone with Arena: a free card every turn from turn 3. Tribute costs {2} and a nontoken permanent a use (no tokens), so it competes with Bontu, Corpse Dance and Deathmantle for mana; it costs no life and adds three devotion.
- **Counts:** sacrifice outlets 12 => 12 (6 free), recursion 6 => 6, draw engines 6 => 6, Rule 0 infinite lines 6 => 6, devotion 66 => 66, enchantments 8 => 7, artifacts 10 => 11, average mana value 2.848 => 2.833, 33 lands, 8 Game Changers.
- **Ownership:** Nim Deathmantle and Infernal Tribute are recorded `proxy`, PROVISIONAL (JD has not said whether he owns them; no printings lines yet). Recurring Nightmare (`have`, wc98 bs72) leaves with no home and no spare record. Phyrexian Arena was a proxy here; his real copy stays in the Thraximundar deck.
- **Engine facts (after the verdict):** Nim Deathmantle is Full. Infernal Tribute is Full-auto (compiled from Oracle text, not hand-verified, so below Full under the project rule; `cardgen audit --cards`). Recurring Nightmare was Unmodeled (CM-nightmare); the deck no longer has it. Below-Full count unchanged at 11 (Tribute for Nightmare). No sim can measure these pairs until the deck's plan file and the below-Full cards are built.

## 2026-12-11 (later): engine status after the key rename
- Of the 79 unique cards, 9 are below Full (`cardgen audit --mine` after the key rename, 2026-12-11 later). Unmodeled: Corpse Dance, Feign Death. Partial: Bontu the Glorified, The Black Gate, Volrath's Stronghold. Approximate: Eldrazi Monument, Jadar, Ghoulcaller of Nephalia, Priest of Yawgmoth, Tombstone Stairwell. That audit ran while `data/cards.json` was stale (`cardgen find` says four card names differ from the data files: run `cardgen export`, which JD approves first), so its statuses for the new cards are not reliable; the hand recount in `documents/engine-support.md` (Mikaeus section) is the better figure until the export is run. No sims for this deck until the open gaps are built.

## Recount (docs sync 2026-12-12)
`code/scripts/cardgen audit --mine` after the Feign Death swap (#504): of the 79 unique cards, 6 are not Full (Unmodeled: Corpse Dance. Partial: Bontu the Glorified, The Black Gate. Approximate: Eldrazi Monument, Jadar, Ghoulcaller of Nephalia, Tombstone Stairwell) and 2 are Full-auto (Pitiless Plunderer, Infernal Tribute), so 8 are below Full. Feign Death is Full. Earlier counts in this file (11 and 9) are dated records.
