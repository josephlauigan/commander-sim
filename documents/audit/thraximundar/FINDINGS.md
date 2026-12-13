# Thraximundar (key `thraximundar`; the same key named the Emet-Selch lineage 2026-12-03 to 2026-12-05): findings (living file)

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/thraximundar_edicts.md`, registered 2026-12-11 (the four-deck reshuffle; JD's list). Commander plus 99: 35 lands (15 nonbasic, 8 Swamp, 7 Island, 5 Mountain: the basic split is PROVISIONAL), three Game Changers (Demonic Tutor, Orcish Bowmasters, Tergrid, God of Fright). Bracket 3. **Tiers:** t3 and t4 (`code/data/my_decks.toml`). **Ownership:** `code/data/ownership.toml` section `[deck.thraximundar]` is PROVISIONAL and unconfirmed; 11 cards are proxies JD is printing.

## Plan (what the deck is meant to do)
- **Engine:** edicts and forced sacrifice (Chainer's Edict, Diabolic Edict, Sheoldred's Edict, Liliana's Triumph, Innocent Blood, Fleshbag Marauder, Plaguecrafter, Merciless Executioner, Cornered by Black Mages, Liliana of the Veil) while counterspells (Counterspell, Mana Drain, Swan Song, An Offer You Can't Refuse) and Hexing Squelcher protect the one spell that matters.
- **Wins:** Thraximundar (haste, an edict on each attack, a counter per sacrifice), Grave Pact or Dictate of Erebos with an outlet, Archon of Cruelty, Grave Titan, Butcher of Malakir, Massacre Wurm.
- **Rule 0:** no two-card infinite combo (the Spellbook file `code/data/spellbook/thraximundar.json` lists none); the Grave Pact or Dictate of Erebos sacrifice lock is named.

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

## Tested

### The registered list (2026-12-11): NOT simulated
**Goal:** a Grixis Bracket 3 edict and counterspell deck with Thraximundar as commander.
**What came from where (package by package):**
- **Scion (one):** Thraximundar. Scion loses its hasty edict backup (`documents/audit/scion/FINDINGS.md`, 2026-12-11).
- **The Gix list (nine): Grave Pact, Liliana of the Veil, Tergrid, Priest of Forgotten Gods, Fleshbag Marauder, Fatal Push, Massacre Wurm, Grave Titan, Diabolic Intent.** The Mikaeus deck takes the rest of the Gix list.
- **The Sheoldred list (eleven): Toxic Deluge, Go for the Throat, Infernal Grasp, Snuff Out, Bitter Triumph, Phyrexian Arena, Night's Whisper, Diabolic Tutor, Jet Medallion, Cabal Coffers, Urborg, Tomb of Yawgmoth.**
- **Conjurer's Closet and Hexing Squelcher (JD's copies):** in. **Ponder:** out of the final list (a proxy).
- **A blue-and-red base:** Counterspell, Mana Drain, Swan Song, An Offer You Can't Refuse, Baleful Strix, Phyrexian Metamorph, Cursed Mirror, Orcish Bowmasters, the Talismans, the check lands and shocks, and eleven printed proxies (Merciless Executioner, Cornered by Black Mages, Dictate of Erebos, Ashnod's Altar, Damnation, Animate Dead, Reanimate, Exhume, Entomb, Archon of Cruelty, Drowned Catacomb).
**Counts:** 100 cards, 35 lands, three Game Changers, Bracket 3.
**Job lost in the decks the cards left (Out):** the Gix list loses its edict and removal half; the Sheoldred list loses its removal, card flow and Coffers; the Scion deck loses Thraximundar.

### Engine facts (after the verdict; not part of it)
`code/scripts/cardgen audit --mine` on 2026-12-11: of the 83 unique cards, 8 are below Full (after the T1, T2 and T3a PRs, where Exhume and Impulse became Full, with Varragoth, Bloodsky Sire in for Diabolic Tutor, 2026-12-11 later): Cornered by Black Mages, Phyrexian Metamorph and Varragoth, Bloodsky Sire (Partial; Varragoth: only the body is modelled, the boast is not built; Cornered and Metamorph: T1-L1, T1-L7, T1-L9 and T1-L10 are open for JD, not accepted); Hexing Squelcher (Approximate); Butcher of Malakir, Dictate of Erebos, Grave Pact and Sheoldred's Edict (Full-auto: the first three lose the triggers of creatures that die after them in a wipe, fixed by the T3b PR; Sheoldred's Edict chooses its mode on resolution, proposed limit T3-MODE-RES open for JD). Baleful Strix, Damnation, Chainer's Edict, Diabolic Edict, Fleshbag Marauder, Raise Dead, Read the Bones and Stroke of Genius are Full. They are open gaps for a later engine commit; no sims for this deck until they are modelled.

## Limits and open items
- No plan file (`code/data/plans/thraximundar.toml`) yet; engine work comes later (Commit C).
- Ownership is confirmed 2026-12-11 (JD's lists with Have and proxy marks and printings; the earlier PROVISIONAL notes in this file are superseded). Also: the basic-land split (8 Swamp, 7 Island, 5 Mountain) is a default to confirm.

## 2026-12-12 (later): Mind Stone => Urza's Incubator (name Zombie) and Viscera Seer => Warren Soultrader (JD's choice; list change only, not simulated)
- **Pairs, by package:**
  - **Mana and cost reduction:** Mind Stone (`proxy`) => Urza's Incubator ({3} artifact: "As this artifact enters, choose a creature type. Creature spells of the chosen type cost {2} less to cast."), naming Zombie. **Slot for slot:** the same role family (mana acceleration), mana value 2 to 3 (one higher), no land change, and the acceleration pieces stay at 11.
  - **Sacrifice fodder and outlets:** Viscera Seer (`have`; JD chose this cut) => Warren Soultrader ({2}{B} 3/3 Zombie Goblin Wizard: "Pay 1 life, Sacrifice another creature: Create a Treasure token."). **Not slot for slot:** the same job (a creature sacrifice outlet) but mana value 1 to 3, two higher, so it is a package change. Opus review (2026-12-12): Soultrader yes, about 65% confident; the Incubator a defensible, marginal add, about 50-55% (Command Beacon, a land that is not in this deck, was the free alternative for the recast tax in the same consult; JD declined it on 2026-12-12).
- **Job lost:**
  - Mind Stone: a {C} for every spell, mana on an opponent's turn for generic costs (it makes only {C}, so it cannot pay a {U}{U} counter's blue pips), a card late. It made no colour, so no colour source is lost.
  - Viscera Seer: a {B} turn-1 body, scry 1 per sacrifice, and a free outlet that can sacrifice itself as the last body (one more edict under Grave Pact, or a dodge of exile). Soultrader sacrifices only another creature.
- **Job gained:**
  - The Incubator takes {2} off every cast of Thraximundar, the first and each recast (his generic part is at least {4}, so the full {2} always applies), and off Fleshbag Marauder and Warren Soultrader (each {B} with it out; with Jet Medallion out it adds only {1} more on each, because Jet already took {1}).
  - Soultrader makes a Treasure of any colour for each creature sacrificed, for 1 life each: fixing and ramp toward {U}{B}{R} and the recast, and the Treasures survive our own sweeper. It is a 3/3 body that survives small -X/-X effects and pings. Every sacrifice still grows Thraximundar and triggers Grave Pact or Dictate of Erebos.
  - Better than Seer in most mid- and late-game states (mana is the constraint: a seven-mana commander, {B}{B}{B} enchantments, 6-8 mana finishers); worse on turn 1 and as the self-sacrificing last body.
- **Which type to name:** Zombie. The commander is a Zombie and is cast more than once. Zombie 3 (Thraximundar, Fleshbag Marauder, Warren Soultrader); Warrior 3 (Fleshbag Marauder, Butcher of Malakir, Merciless Executioner); Human 2; Orc 2; Phyrexian 2; Goblin 2. With one cast of each, Zombie and Warrior both save {6} ({4} with Jet out); Zombie wins by {2} on every recast of the commander. Grave Titan's Zombie tokens are not cast, so it never helps them.
- **Cost table** (tax first, then reductions, floored at the coloured pips: Rule 601.2f from rules memory, unchecked; the repo's `code/rust/crates/sim-core/tests/cost_order.rs` encodes the same order). Thraximundar is {4}{U}{B}{R}; the tax is {2} per earlier cast from the command zone. First cast / second / third:
  - nothing out: 7 / 9 / 11
  - Jet Medallion or The Fire Crystal: 6 / 8 / 10
  - Urza's Incubator alone: 5 / 7 / 9
  - Incubator and Jet (or Crystal): 4 / 6 / 8
  - Incubator, Jet and Crystal: 3 ({U}{B}{R}) / 5 / 7. The first cast lands exactly on the coloured floor.
  - Warren Soultrader and Fleshbag Marauder: 3 with nothing out; 2 with Jet; {B} with the Incubator, with or without Jet. The Fire Crystal does not apply (they are not red).
- **Counts after (before), commander not counted:** 100 cards, 35 lands, 64 nonland (unchanged); creatures 15 (15); artifacts 15 (15); mana rocks 8 (9); reducers 3 (2); the three are Jet Medallion, The Fire Crystal and Urza's Incubator; acceleration pieces 11 (11); Zombies 3 including the commander (2); Warriors 3 (3); mana value 1: 10 (11), 2: 25 (26), 3: 16 (14), total 174 (171), average 2.719 (2.672); pips unchanged; sacrifice fodder and outlets 7 (7); free repeatable outlets 3 (3); the three are Warren Soultrader, Ashnod's Altar and Goblin Bombardment, and Priest of Forgotten Gods is a conditional fourth; noncreature outlets 2 (2); red cards 5 (5); enchantments 5 (5); edicts 10, punishers and engines 6, counterspells and protection 5, removal 9, reanimation 4, card flow 11 (unchanged); Game Changers 3 (neither card is one).
- **Loops: none.**
  - Every sacrifice consumes a creature and nothing in the list returns one repeatedly (no persist or undying, Gravecrawler, Nim Deathmantle or Animation Module). Treasure is mana and nothing turns mana back into creatures at a profit. The longest chain is Grave Pact or Dictate of Erebos, Tergrid and any outlet: bounded by the opponents' creatures, and it is the lock Rule 0 already names. With Soultrader it also makes a Treasure each time.
  - Spellbook file `code/data/spellbook/thraximundar.json` (fetched 2026-12-11): 0 included combos; no near-miss names Soultrader or the Incubator; cutting Seer removes seven near-misses that each need a missing card.
  - **Watch item (rules memory, unchecked):** Animation Module, which is already a Spellbook near-miss with Thraximundar and Ashnod's Altar, would give Soultrader a chain with Thraximundar (a counter makes a Servo, the Servo is sacrificed for a Treasure that pays for the next Servo); with Soultrader alone each pass costs 1 life and nothing here gains life, so that chain is bounded by the life total. With Ashnod's Altar instead it is a true infinite: sacrifice a Servo for {C}{C}, take the counter, pay {1} for a new Servo, net +{C} each pass (Spellbook near-miss 2034-3289-3490: infinite colourless mana and +1/+1 counters, missing only Animation Module; the Altar and Thraximundar are already in the deck). It is not in the deck; do not add it. "No two-card infinite" and Bracket 3 stand.
- **Risks:**
  - **The Incubator is symmetric.** Its text is "Creature spells of the chosen type cost {2} less", not "you cast": an opponent's Zombie creature spells get cheaper too. Rare at t3-t4; the guide's Rule 0 part tells the table.
  - **Artifact removal** on the Incubator: a three-mana card that does nothing on the board, and a turn-3 Incubator is a turn without an edict or {U}{U} up. (The rock it replaces is as exposed.)
  - **Soultrader's life and fragility:** 1 life per Treasure, on top of shocks, Mana Confluence, Underground River, Spire of Industry and Snuff Out; it dies to creature removal and to the deck's own Damnation and Toxic Deluge (sacrifice the other bodies in response: each is a Treasure and a Pact trigger). Altar and Bombardment remain the outlets that survive.
  - **Thin fodder stays thin:** Soultrader cannot sacrifice itself, and with Seer gone the cheapest body is a two-drop. The edict bodies (Fleshbag, Executioner, Plaguecrafter) still make us sacrifice one creature on resolution, so use a token for the edict and keep the body as later fodder.
  - **The gain is small.** Opus's back-of-envelope generic-mana goldfish put the Incubator's effect on his first-cast turn at a small fraction of a turn; it was not an engine sim, its output was not kept, and it counts neither Soultrader's Treasures nor the recast savings, so treat it as unmeasured.
- **Ownership:**
  - Mind Stone (`proxy`) leaves this deck's records. Viscera Seer is `have`; JD owns a second copy that stays in the Bontu deck, so its `copies` there is 1 again and this deck's record goes.
  - Urza's Incubator and Warren Soultrader are recorded `proxy`, PROVISIONAL: JD's two Incubators are `have` in the Scion and Ulamog decks, and he has not said whether he owns a third Incubator or a Soultrader. Move either to `have` if he does.
- **Below Full, for JD's one list:** Warren Soultrader (Full-auto: compiled from Oracle text, not hand-verified). Urza's Incubator is Full; Mind Stone and Viscera Seer, the cards leaving, are Full. The deck's other below-Full cards (see "The registered list" above) are unchanged.
- **Open for JD:** the printings of both new cards (`code/data/printings/thraximundar.txt` is untouched and still lists Mind Stone and Viscera Seer lines; Goblin Bombardment's line is also pending); whether he owns a third Urza's Incubator or a Soultrader; the engine limits below, proposed, not accepted.
- **KB:** `cardgen find --name NAME --full` for Urza's Incubator, Warren Soultrader, Viscera Seer, Animation Module (and, in the Opus consult, Thraximundar, Mind Stone, Jet Medallion, The Fire Crystal, Fleshbag Marauder, Grave Pact, Dictate of Erebos, Goblin Bombardment, Ashnod's Altar, Priest of Forgotten Gods and others); counts recomputed from `code/data/decks.json` and `code/data/scryfall_cache.json` (data 2026-12-11, roles rules-only).

### Engine facts (after the verdict; not part of it)
- **Urza's Incubator is Full** (`impls/t45_urdragon.rs`), with one gap: the engine applies the {2} only to spells cast by the Incubator's owner (`incubator_cost`: `owner(g, src) == caster`), while the Oracle text is symmetric, so a sim makes opponents' Zombies full price. Proposed as a limit, not accepted; JD's acceptance is not recorded.
- **The AI's type choice** (`galadriel::choose_type`) counts creature types in hand, library, graveyard, battlefield and the commander, plus 2 for each matching creature on the battlefield. After the swap Zombie and Warrior tie at 3, so it names Zombie only when a Zombie is on the battlefield or by card order: a sim may name Warrior. Proposed as a limit, not accepted.
- **Warren Soultrader is Full-auto** (compiled from Oracle text; also used as an altar in `impls/t45_urza_yawgmoth.rs` and `impls/t3_lines.rs`). Below Full: it goes to JD with the list above and is not accepted yet.
- **A paired sim cannot yet measure the pairs:** the deck's other below-Full cards are built first, and a delta inside noise is evidence for nothing.

## 2026-12-12: Exhume => Goblin Bombardment (JD's choice; list change only, not simulated)
- **Pair:** Exhume (`proxy`) => Goblin Bombardment ({1}{R} enchantment: "Sacrifice a creature: This enchantment deals 1 damage to any target."). **Not slot for slot:** a reanimation sorcery becomes a free noncreature sacrifice outlet and reach; mana value 2 to 2. Opus review (2026-12-12): worth the slot, about 65% confident; Exhume is the cut it would least regret. Alternatives it ranked below: Fellwar Stone (`proxy`; pure rocks 8 to 7 and red rocks 6 to 5, reanimation stays 5) and Ashnod's Altar (outlet for outlet, which keeps the free outlets at 2 and defeats the point).
- **Package:** sacrifice fodder and outlets (6 to 7), taking from reanimation (5 to 4).
- **Job lost:** the {1}{B} mass reanimation that turns a turn-2 Entomb into Archon of Cruelty or Grave Titan. Animate Dead, Reanimate, Raise Dead and Entomb remain (two of them put a creature straight onto the battlefield). Exhume is symmetric: an edict and Grave Pact deck fills the opponents' graveyards with the creatures it made them sacrifice, and Exhume hands each opponent one back (the old guide hedged it with "use it when ours is the bigger one"). It was a proxy and the weakest job in the plan; the Varragoth entry below named it as the proxy-first cut.
- **Job gained:**
  - A second noncreature free outlet beside Ashnod's Altar. Grave Pact or Dictate of Erebos and Bombardment are not creatures, so they survive the deck's own Damnation and Toxic Deluge; the lock needs a body to sacrifice, and the sweeper removes the bodies (Toxic Deluge can leave a creature with toughness above X), so it restarts when more fodder arrives (flash in Dictate in response to a sweeper: each death is an edict).
  - Every activation sacrifices a creature, so it also puts a counter on Thraximundar.
  - A separate Bombardment ping kills X/1 chaff (mana dorks, 1/1 tokens) so the next edict hits the real threat (not the edict that the same sacrifice triggers: the Pact or Dictate trigger from paying the cost resolves first, so an opponent can sacrifice the targeted X/1 to it), finishes a planeswalker, and is a noncombat finish under Grave Pact with Grave Titan out.
- **Counts after (before), commander not counted:** 100 cards, 35 lands, 64 nonland (unchanged); creatures 15 (15); enchantments 5 (4); sorceries 12 (13); curve and average mana value unchanged (total 171, 2.672); pips B 51 (52), R 6 (5); red cards 5 (4); the five are Chaos Warp, Cursed Mirror, Hexing Squelcher, The Fire Crystal and Goblin Bombardment; edicts 10 and punishers and engines 6 (unchanged); sacrifice fodder and outlets 7 (6); free repeatable outlets 3 (2); the three are Viscera Seer, Ashnod's Altar and Goblin Bombardment, and Priest of Forgotten Gods is a conditional fourth; noncreature outlets 2 (1); reanimation 4 (5); Game Changers 3 (unchanged).
- **Red mana:** one {R}, not a turn-2 must-cast. Red is the lightest colour (14 lands make {R}, 6 red rocks, against 20 black lands); The Fire Crystal makes it cost {R}.
- **Rule 0:** Goblin Bombardment joins the lock's outlet list (Viscera Seer, Priest of Forgotten Gods, Ashnod's Altar); the ping is named a noncombat finish. The "no two-card infinite" line stands: the Spellbook file `code/data/spellbook/thraximundar.json` lists no included combo and none of its near-misses is missing Goblin Bombardment; no loop by hand (no persist or undying creature, no Nim Deathmantle, no Gravecrawler).
- **Risks:**
  - Enchantment removal now hits several lock pieces (Grave Pact, Dictate of Erebos, Goblin Bombardment, Animate Dead); Chaos Warp is the only answer back.
  - Fodder is thin (15 creatures, most of them finishers or edict bodies): three free outlets compete for few bodies, so Bombardment is a lock and reach piece here, not an aristocrats engine.
  - The sacrifice is a cost, so a creature targeted by exile, theft or bounce can be sacrificed in response for value and a Pact trigger (rules memory, unchecked; this includes Thraximundar himself, who returns to the command zone with the usual tax).
- **Ownership:** Goblin Bombardment is recorded `proxy`, PROVISIONAL: JD has not said whether he owns it (move it to `have` if he does); no printing line yet. Exhume (`proxy`) leaves the records.
- **Open for JD:** Goblin Bombardment's ownership and printing (`code/data/printings/thraximundar.txt` still lists the Exhume line, untouched until JD's printings arrive).
- **KB:** `cardgen find --name NAME --full` for Goblin Bombardment, Exhume, Grave Pact, Dictate of Erebos, Ashnod's Altar, Viscera Seer, Priest of Forgotten Gods, Toxic Deluge, Damnation, Thraximundar, Chaos Warp; counts recomputed from `code/data/decks.json` and `code/data/scryfall_cache.json`.

### Engine facts (after the verdict; not part of it)
- **Goblin Bombardment is Full.** The AI aims it only at the weakest opponent or a lethal one, never at a creature or planeswalker (accepted 2026-11-30), so a sim will not show the X/1-clearing role.
- **Exhume is Full, but its numbers are PROVISIONAL** (limits T1-L6 and T1-L14 are open).
- **No earlier sim says anything about this deck.** The 2026-11-30 Emet-Selch-lineage paired run (both cards in a five-card package, another list, an older engine) had deltas inside noise: it is evidence for nothing here.
- **No sim is possible yet:** the deck's below-Full cards are built first (see "The registered list" above), so a paired sim could not measure the pair either way.

## 2026-12-11 (later): Diabolic Tutor => Varragoth, Bloodsky Sire (JD's choice, not simulated)
- **Pair:** slot for slot (a tutor for a tutor, mana value 4 to 3, {B}{B} to {B}). Opus review (2026-12-11): add, medium confidence. Diabolic Tutor is an owned card (`have`), cut for a true upgrade by JD's decision; the proxy-first alternative was Exhume.
- **What the deck gains:** a repeatable tutor every turn Varragoth attacks (boast {1}{B}), a deathtouch body, sacrifice value under Grave Pact. The boast pays even if a blocker kills it.
- **What the deck loses:** a one-shot 4-mana tutor that goes to hand and cannot be killed by creature removal or by the deck's own Damnation and Toxic Deluge.
- **Counts:** creatures 14 to 15, sorceries 14 to 13, tutor spells 3 to 2 plus one repeatable; Game Changers 3 (unchanged); average mana value 2.688 to 2.672.
- **Rule 0:** the Bracket 3 tutor line now names Varragoth's boast as a repeatable tutor; no Spellbook combo uses it.
- **Open for JD:** Varragoth's printing and ownership confirmation (recorded `have`, PROVISIONAL).
- **Engine facts (after the verdict):** Varragoth is Partial (body only; boast unmodeled); a paired sim would play a vanilla 2/3 deathtouch and say nothing about the tutor. Tickets PA-varragoth and CM-varragoth now name the thraximundar deck.
