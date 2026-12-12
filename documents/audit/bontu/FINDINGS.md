# Bontu the Glorified (key `bontu`; it was `mikaeus` until 2026-12-11 later): findings (living file)

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/bontu_aristocrats.md`, registered 2026-12-11 (the four-deck reshuffle; JD's list). Commander (Bontu the Glorified since 2026-12-11 later; it was Mikaeus, the Unhallowed, who is now in the 99) plus 99: 33 lands (22 Swamp), eight Game Changers (Demonic Tutor, Vampiric Tutor, Imperial Seal, Necropotence, Mana Vault, Chrome Mox, Ancient Tomb, Bolas's Citadel). Bracket 4. **Tiers:** t4 and t5 (`code/data/my_decks.toml`; `allow_banned = ["Recurring Nightmare"]`, JD's house waiver, accepted 2026-12-09 for the Gix deck and 2026-12-11 for this one). **Ownership:** `code/data/ownership.toml` section `[deck.mikaeus]` is PROVISIONAL and unconfirmed; four cards are proxies JD is printing.

## Plan (what the deck is meant to do)
- **Engine:** cheap bodies (Bitterblossom, Gravecrawler, Reassembling Skeleton, Jadar, Pawn of Ulamog) and free outlets (Viscera Seer, Carrion Feeder, the Altars, Yawgmoth); each death drains through a payoff (Blood Artist, Zulaport Cutthroat, Falkenrath Noble, Bastion of Remembrance, Mirkwood Bats, Gray Merchant). Mikaeus gives other non-Humans +1/+1 and undying.
- **Wins:** the drain loops, Gray Merchant, the life-gain drains (Vito, Sanguine Bond, Exquisite Blood, Bloodthirsty Conqueror), Bolas's Citadel's ten-permanent drain.
- **Rule 0:** six infinite lines named in the guide (Bontu with Gravecrawler, Phyrexian Altar, Pitiless Plunderer and another Zombie came with the commander change, and Corpse Dance with Priest of Gix and Ashnod's Altar with the Corpse Dance swap; the other four are Yawgmoth with Mikaeus; Reassembling Skeleton with the Altars; Recurring Nightmare with Priest of Gix, Pawn of Ulamog and Ashnod's Altar, moved from the Gix deck with its accepted limit; the life-gain drain pairs). Commander Spellbook data: `code/data/spellbook/bontu.json`.

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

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
