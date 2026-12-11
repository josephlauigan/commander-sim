# Sheoldred, the Apocalypse — findings (living file)

What the simulator has taught us about this deck: strengths, weaknesses, and what was tried and why it did or didn't
work. Updated after every run. Newest evidence first; numbers are look-ahead, loose profile, vs Sheoldred's matched
tiers (t3, t4) unless noted. Older tests: README.md in this folder.

## 2026-12-07 (latest): Ob Nixilis, the Fallen => Dread Presence; Swamp => Boseiju, Who Shelters All (JD's choices, not simulated)

JD's own list change (his list of 2026-12-07 differs from the 2026-12-06 list by these two pairs). No command, seed, game count or noise band: nothing was simulated.

- **Ob Nixilis, the Fallen => Dread Presence:** slot for slot (creature for creature, mana value 5 to 4, same job: a loop starter from land drops). **Job lost:** 3 life loss to one player and three counters on each land drop. **Job gained:** on each Swamp (26, and every land with Urborg out), a card with 1 life paid (Sheoldred's draw gains 2), or 2 damage to any target and 2 life for you, which starts the Blood or Bond half of the Sanguine Bond and Exquisite Blood loop from a land drop. Aim the damage at an opponent.
- **Swamp => Boseiju, Who Shelters All:** land for land. It enters tapped and makes {C} for 2 life; an instant or sorcery cast with that mana can't be countered (a tutor or a Toxic Deluge). **Cost:** one fewer {B} source (29 of 34 lands tap for {B}, 30 counting Coffers once it has {2}, from 30 and 31) and one fewer Swamp for Dread Presence (26).
- **Counts:** lands 34, creatures 16, Game Changers 7 and ramp 13 unchanged; both incoming cards are `proxy`.
- **Engine facts (after the verdict; not part of it).** Dread Presence is Partial (body only, ticket CM-dread), so the sim plays a vanilla 3/3. Boseiju is Full (mana only): the sim taps it for free {C} and ignores the uncounterable clause. Ob Nixilis, the Fallen was Full-auto. A paired run can measure neither card's job today.
- **KB:** `scripts/cardgen find --name NAME --full` for Boseiju, Who Shelters All, Dread Presence and Ob Nixilis, the Fallen (data 2026-11-22, roles rules-only). Legality and colour identity: Dread Presence B, Boseiju colourless, both legal; the cut is in the current list.

## 2026-12-06: Yawgmoth's Will => Priest of Yawgmoth (JD's choice, not simulated)

JD's choice, made as part of the Emet-Selch, Gix and Sheoldred reallocation (his real Yawgmoth's Will goes to the Emet-Selch deck; his Priest of Yawgmoth comes from the Gix deck). No command,
seed, game count or noise band: nothing was simulated.

- **Job lost:** Will's replay of a spent Peer into the Abyss, Memory Jar or Lich's Mastery (or a countered Mastery) and the cast of Sheoldred from the graveyard. Kaya's Ghostform, Feign Death,
  Undying Malice, Malakir Rebirth and a command-zone recast remain; the guide no longer tells you to leave her in the graveyard for Will. Recursion is not one of the deck's seven packages.
- **Job gained:** a {1}{B} 1/2 whose {T}, sacrifice an artifact adds {B} equal to the artifact's mana value: a burst for the kill turn (7 to 8 mana) from any of 15 artifacts. Tap the artifact for
  its own mana first (Mind Stone or Grim Monolith nets {B}{B} on top), never sacrifice a nontoken artifact while an opponent controls Tergrid, and give it a turn on the battlefield first.
- **Counts after (before):** creatures 16 (15), sorceries 14 (15), artifacts 15 (15); one card from mana value 3 to 2; average 2.91 (2.92); Game Changers 7 (7).
- **Considered and not chosen:** Lightning Greaves (a second protection equipment beside Swiftfoot Boots: shroud also stops your own targeting, and it does nothing against a counterspell, the
  deck's weak spot), Reanimate and Necromancy. JD chose Priest of Yawgmoth for the burst mana.
- **Ownership:** Priest of Yawgmoth keeps its status (JD's copy moves from the Gix deck); Yawgmoth's Will leaves this deck's records (its copy moves to the Emet-Selch deck).
- **Engine facts (after the verdict; not part of it):** Priest of Yawgmoth is Approximate (regex-tagged "dork"), so a paired run would not measure its burst. Ticket in `documents/engine-limits.md`.

- **KB:** `scripts/cardgen find --name NAME --full` for Priest of Yawgmoth, Yawgmoth's Will, Lightning Greaves, Swiftfoot Boots, Peer into the Abyss, Memory Jar, Lich's Mastery, Mind Stone, Grim Monolith
  (catalog data 2026-11-22, roles rules-only).

## 2026-12-05: Sheoldred combo rebuild, 22 pairs (JD's choice, not simulated)

**Verdict (JD's choice; no sim evidence either way).** The deck stops being a draw-and-drain list and becomes a Sheoldred combo list: every Sheoldred kill is a draw source times a converter, sometimes times a doubler, and the deck now has several of each. The Exquisite Blood / Bond loop stays as the backup that needs no Sheoldred. JD approved the plan after five Opus consults (rebuild, kill lines, the kept-card option, combo and protection; Oracle-checked; the access numbers are Opus's Monte Carlo models, not win rates). Lists, ownership, printings and documents only: no engine, AI or test code changed. Generated or data files that moved: `tests/fixtures/my_decks_parsed.json` (the deck guard), `data/cards.json` (8 auto-compiled records from `cardgen export`: Cruel Tutor, Feign Death, Lich's Mastery, Necrologia, South Wind Avatar, Starscape Cleric, Undying Malice, Wound Reflection; these change how the engine plays those cards, so they are a data change JD should confirm) and the plan-file rows below.

**Not slot-for-slot (a package change).** The pairs are matched by job, not by card type. JD kept Gix, Polluted Bonds, Ob Nixilis the Fallen, Torment of Hailfire, Phyrexian Arena and The Black Gate, which the first plan had cut (JD, 2026-12-05, after the "why are these cut" discussion); Urborg came in for a Swamp instead. Conqueror's Flail is not in the plan (JD: not adding it).

**Out => In, with the job each card does:**
- Syphon Mind => **Lich's Mastery**: the loop (draw gains 2, Mastery draws 2, until the library is empty). Lost: a four-mana sorcery that makes each opponent discard and draws you a card for each (a starter; 6 life with Sheoldred out).
- Vault Plunderer => **Starscape Cleric**: a 1-point converter, a flier that can't block (offspring adds a second one). Lost: a body that draws a card for a target player (a starter).
- Fate Unraveler => **Bloodletter of Aclazotz**: a doubler (opponent life loss on your turn is doubled). Lost: a second draw punisher.
- Ambition's Cost => **Imperial Seal**: a one-mana tutor (top of the library), Game Changer. Lost: a draw-three for you (a starter; 6 life back with Sheoldred, but 3 life paid).
- Cost of Brilliance => **Diabolic Intent**: a tutor (sacrifice a creature). Lost: draw two for a target player (a starter, or a drain aimed at an opponent).
- Decorum Dissertation (a proxy) => **Wishclaw Talisman**: a tutor (three uses, but an opponent gains control after each). Lost: a repeatable (paradigm) draw two for a target player.
- Seizan, Perverter of Truth => **Beseech the Mirror**: a tutor that can cast the found card free (mana value 4 or less) by sacrificing an artifact, enchantment or token. Lost: a symmetric draw engine (each upkeep each player loses 2 and draws two).
- Howling Mine => **Cruel Tutor**: a tutor (top of the library). Lost: a symmetric extra draw each turn.
- Ill-Gotten Inheritance => **Crypt Ghast**: ramp (each Swamp tapped adds another {B}). Lost: a repeatable drain and a Mastery starter.
- Underworld Dreams => **Grim Monolith**: a burst rock, Game Changer. Lost: a draw punisher that worked without Sheoldred.
- Invoke Despair => **Lotus Petal**: free one-shot mana. Lost: a five-mana edict that drains and draws.
- Rooftop Assassin => **Mithril Coat**: protection (flash, indestructible Equipment; it attaches to a legendary creature). Lost: a flash flying lifelink body that kills a damaged creature.
- Sephiroth's Intervention => **Kaya's Ghostform**: protection (returns her if she dies or is exiled). Lost: an instant that destroys a creature and gains 2 life (removal and a starter).
- Foolish Fate => **Feign Death**: protection (instant, returns her tapped with a counter). Lost: instant removal for any creature (plus 3 life loss with infusion).
- Witch of the Moors => **Undying Malice**: the same protection. Lost: a repeatable edict and recursion.
- Swamp => **Defense Grid**: protection against counterspells on your turn; the only counterspell cover in the deck.
- Swamp => **Urborg, Tomb of Yawgmoth**: land for land; every land is a Swamp (Coffers and Crypt Ghast count them all).
- Swamp => **Ancient Tomb**: a fast land (Game Changer; 2 damage a tap).
- Swamp => **Malakir Rebirth // Malakir Mire**: a land that is also instant-speed protection.
- Exsanguinate => **Necrologia**: the cheapest self-aimed kill (5 mana at your end step; X life as a cost). Lost: the Coffers finisher that needs no Sheoldred, which Torment partly keeps.
- Gray Merchant of Asphodel => **South Wind Avatar**: a converter (and a deathtouch blocker). Lost: a devotion drain; the other copy of Gray Merchant stays in the Gix deck.
- Read the Bones => **Wound Reflection**: a second doubler (an end-step repeat of the life each opponent lost that turn). Lost: a draw-two with scry 2 (a starter; 4 life back with Sheoldred, 2 paid).

**Package view (before => after).** The new Sheoldred lines package (Mastery, Peer, Necrologia, Jar, Pact; two doublers; the converters) is built from the old drain pieces; the old "punish their draws" and "make them draw" packages shrink to Orcish Bowmasters, Psychosis Crawler, Temple Bell, Mikokoro and the Sanitarium. Protection goes from 2 cards (Swiftfoot Boots, Yawgmoth's Will) to 7 plus Malakir Rebirth; tutors from 5 to 10; the Blood backup keeps its two Blood halves and shares 6 of the converters.

**Counts after (before), computed from `data/decks.json` and `data/scryfall_cache.json` (commander not counted; Malakir Rebirth // Malakir Mire counts as a land slot here, the guide's by-type list files it with the instants):**
- Land slots 35 (36), Swamps 27 (31); 30 lands tap directly for {B} (31 with Coffers).
- Creatures 15 (17), enchantments 8 (7), nonland artifacts 15 (11), sorceries 15 (18), instants 11 (10; 12 with Malakir).
- Ramp 12 (9): Sol Ring, Arcane Signet, Mind Stone, Thought Vessel, Charcoal Diamond, Jet Medallion, Grim Monolith, Lotus Petal, Dark Ritual, Crypt Ghast, Black Market Connections and K'rrik (one-shot bursts 3).
- Converters 7 (5): 1-point 4 (2), Bond-type 3 (3). Doublers 2 (0). Draw sources that can be aimed at yourself 5 (3: Peer, Pact, Jar; Necrologia and Mastery are new).
- Tutors 10 (5). Protection 7 plus Malakir (2). Interaction 9 (12). Flash and instant cards 14 (12).
- Game Changers 7 (4): The One Ring, Demonic Tutor, Vampiric Tutor, Orcish Bowmasters (kept) and Grim Monolith, Imperial Seal, Ancient Tomb (new). Bracket stays 4.
- Average mana value of the nonland cards 2.95 over 64 cards (3.24 before; Torment of Hailfire and Damnable Pact counted as 2, Malakir Rebirth counted as a land slot; counted as a 1-mana instant it is 2.92 over 65). Black cards 48 (50).

**Opus's access models (not win rates; Monte Carlo on the play, 99 cards, opponents at 40, tutors counted as free in "cards only"):**
- Any Sheoldred line, cards only, by turn 5 / 6 / 7: 65.5 / 70.7 / 75.2%; without using a tutor 14.6 / 17.1 / 19.7%. Mastery 58.3 / 63.6 / 68.1; Peer or Necrologia 56.6 / 62.2 / 67.1; the Blood line 59.9 / 65.1 / 69.7.
- Cards and mana together (a strict goldfish): any Sheoldred line 5.1 / 15.8 / 28.9%; Mastery 1.6 / 7.2 / 16.2; Peer or Necrologia 4.4 / 13.3 / 24.4; the Blood line 4.1 / 13.2 / 23.8; any line 7.0 / 20.4 / 34.5.
- These were run for the new list and for two earlier candidate lists. The list JD had until today was not run in the same model, so there is no measured before and after: do not read these rows as an improvement on it.
- Both models treat Gix, Polluted Bonds, Ob Nixilis, Torment, Phyrexian Arena and the draw engines as blanks, and ignore K'rrik and opposing interaction.

**The weak spot: kill-turn protection, not access.** Every main line needs Sheoldred to survive one window. Some protection piece is seen by turn 6 in about 61% of games (turn 4: 54%), but Defense Grid, the only counterspell cover, in about 12% (78% counting a tutor that finds it). Necrologia leans on that cover most (the X life is paid on casting); the play rule is to cast it only with Grid out or Psychosis Crawler out (its damage does not need Sheoldred). The second cost is mana: the kill turn needs 7 to 8 mana and the one-shot bursts are Grim Monolith, Lotus Petal and Dark Ritual.

**Kept cards (Oracle-checked by Opus).** Phyrexian Arena is a real starter (a free draw each upkeep; with Mastery it starts the loop). Torment of Hailfire is the one finisher that needs neither Sheoldred nor Blood. Polluted Bonds and Ob Nixilis are small but real once Wound Reflection, Bloodletter or Exquisite Blood are out. Gix is weak (the deck rarely attacks; the trigger is symmetric). The Black Gate is fine, but its 3 life is a Mastery trap (let it enter tapped once Mastery is out).

**Traps recorded in the guide:** Mastery with no converter out draws your library and kills nobody, and you lose when it leaves; every life payment under Mastery exiles a card (Necrologia, Peer, K'rrik, Ancient Tomb, The Black Gate, Grim Tutor); Necrologia countered leaves you at 1 life; removal on a converter or on Bloodletter while the pile of triggers resolves cuts its damage (the Crawler's triggers all exist once the draw resolves); self-Peer with one converter is exactly lethal; a Narset-style draw cap turns every draw-source line off.

**Ownership.** Out: all `have` except Decorum Dissertation (a proxy); no spares file. In: all 22 are `proxy`, PROVISIONAL (JD did not say whether he owns them; the ownership file already has real copies elsewhere that stay there: Urborg in the Emet-Selch and Tymna/Thrasios decks, Diabolic Intent in the Emet-Selch deck, Imperial Seal and Lotus Petal in the Karn, Gilded Guardian deck, Ancient Tomb, Grim Monolith and Mithril Coat in the Karn, Legacy Reforged deck). Proxy-first check: 17 of the 18 cards that leave are owned (`have`) and go because the plan no longer uses their job, not as one-for-one upgrades; the proxy alternatives Opus named earlier (Damnable Pact => Necrologia, Thought Vessel => Wound Reflection) were not taken. JD approved the 22 pairs as listed. Printings: the 18 out cards' lines and 4 Swamps are removed; no printing lines were added for the 22 incoming cards (waiting for JD).

**Model status (engine facts, after the verdict; none of them changed a card or count).** 8 of the incoming cards are below Full: Lich's Mastery, Feign Death, Undying Malice and Wound Reflection Unmodeled; Necrologia and Starscape Cleric Partial; Cruel Tutor and South Wind Avatar Full-auto (compiled from Oracle text). Going to JD as one list. `cardgen export` added the 8 auto-compiled records to `data/cards.json` and the same 8 cards to `data/scryfall_cache.json`; no card code was written. The other 14 incoming cards are Full. Plan file: the rows that named Exsanguinate (`plays`), Underworld Dreams, Fate Unraveler, Howling Mine and Ambition's Cost are dropped, because the plan test rejects a row naming a card not in the deck; nothing in the plan names the new cards. **What a paired run can and cannot measure:** it cannot see the main plan (Mastery, Necrologia and Wound Reflection are not built; the AI aims Peer at itself only with a big library and high life, caps a self-aimed Pact at X = 6, and nothing plans a kill turn); under JD's rule numbers for the below-Full cards are evidence for nothing. It can measure the Blood line, Bloodletter, Peer and Pact as cast today, and the ramp and protection. Build first, then one paired run (t3 and t4, loose, explain on).

**To check in the first run (paired, new list against the old, t3 and t4, loose, explain on, after the build):** how often Sheoldred survives to the kill turn and which protection piece saved her; Defense Grid cast rate before the kill; Necrologia cast with and without cover; how many games reach Mastery, Peer or Necrologia by turn 7 and how many of those kill; the Blood loop as the backup after a second Sheoldred removal; the plan-timing numbers for turn-3 and turn-4 Sheoldred.

**Documents.** `decklists/JD/sheoldred_drain.md` is rewritten for the new plan (its file name still says "drain"; renaming it touches `data/my_decks.toml`, `rust/crates/sim-cli/src/decks.rs` and an agent doc, so it is left for an engine-side change). `decklists/CHANGELOG.md` has the change entry.

KB: `scripts/cardgen find --name NAME --full` for the 22 incoming cards and the six kept ones; counts from `data/decks.json` and `data/scryfall_cache.json`; Opus's catalog queries are in `/tmp/handoff/opus-sheoldred-option1.md` (data 2026-11-22, roles rules-only; role tags were not used and are unreviewed).

## 2026-11-29 (later): Snuff Out for a person

A person casting Snuff Out in practice mode could not pay its alternative cost: with a Swamp and no mana the cast was refused, and with mana the choice of 4 life was never offered (only the AI paid it). Fixed: a person who controls a land that is a Swamp now (Urborg counts, a dual under Blood Moon or a phased-out land does not), has at least 4 life, can change their life total (not under Flare of Fortitude or Teferi's Protection) and can pay the cost increases (Thalia's {1}) is offered "pay 4 life instead" (a choice beside the mana cost when both can be paid). Under K'rrik the {B} is not asked about again. The person also gets a window to respond to an opponent's ability or trigger with only the Swamp open. The AI is unchanged (it still pays only above 12 life, with its printed-Swamp test). The 4 life is lost when the cast is committed, after every question the person can cancel; one exception is a named limit: paying life resolves life-loss triggers at once, so an opponent's trigger can give a human opponent priority before Snuff Out is on the stack (Bloodthirsty Conqueror, then Silence); the Phyrexian-mana and Citadel life payments and the AI's Snuff Out share it. Tests: `rust/crates/sim-core/tests/practice_snuff_out.rs`. No simulation was run.

## 2026-11-27: Painful Lesson => Diamond Mare (JD's choice, not simulated)

**Not slot-for-slot (a package change).** Out: Painful Lesson ({2}{B} sorcery: target player draws two cards and loses 2 life; a proxy in this deck). In: Diamond Mare ({2} artifact creature, Horse 1/3: *as it enters, choose a color; whenever you cast a spell of the chosen color, you gain 1 life*; JD owns it; commander-legal, colourless so it fits the deck's black identity, not a Game Changer). The Opus consult (`/tmp/handoff/opus-diamond-mare.md`) recommended cutting Vault Plunderer, an owned card, and rated Painful Lesson the stronger of the two: with Sheoldred out it is two draws at the lowest-life opponent, 6 life (4 from the draws and 2 from the spell), against 3 for Vault Plunderer (one draw and 1 life). JD chose to cut Painful Lesson, a proxy, so the cut is the stronger card.
**Job lost:** one of the draw-two sorceries that punish an opponent. The deck still has Cost of Brilliance and Sign in Blood for the same job (draw two, lose 2), plus Vault Plunderer, Temple Bell, Howling Mine and the rest of the package. **Job gained:** a cheap lifegain source that does not need Sheoldred. With her out of play, one black spell turns on the cards that ask whether you gained life this turn (Witch of the Moors, Leech Collector, Foolish Fate's infusion) and feeds the Bond halves (Vito, Marauding Blight-Priest, Sanguine Bond, Enduring Tenacity). The 1/3 body is a minor second job. It is not a Line 1 half: with both halves out any black spell starts the loop, but the trigger resolves before the half being cast is on the battlefield.
**Package view (before => after).** Make them draw 10 => 9 (Painful Lesson out). Own draw and life 11 => 12 (Diamond Mare in; the lifegain enabler sits with the life payoffs; placement is this entry's, the Opus consult did not name a package). Punish their draws, drain finishers, mana and tutors, and interaction unchanged.
**Counts after (before):** creatures 18 (17), sorceries 17 (18), enchantments 7 (7), instants 10 (10), artifacts 11 (11, the guide's artifact line excludes artifact creatures), nonland artifacts including Psychosis Crawler and Diamond Mare 13 (12), lands 36 (36); black spells in the 99 50 (51), so K'rrik gets a counter from one fewer card; average mana value of the nonland cards, Sheoldred included, 3.23 (3.25), X spells counted at X = 0; nonland cards of mana value 5 or more 14 (14); Game Changers 4 (4); cards with flash 2 (2); mana rocks 5 (5). Gray Merchant's devotion is unchanged (neither card is a permanent with black mana symbols). Painful Lesson was a {2}{B} spell that K'rrik paid {2} and 2 life for; Diamond Mare costs {2} and neither K'rrik nor Jet Medallion reduces it.
**Evidence there is:** only older lists, correlation only. Painful Lesson was cast in 10.7% to 15.5% of games and won 45.6% to 51.1% of those in the 2026-10-13 and 2026-10-17 analyze runs (`audit/sheoldred/2026-10-13-seph-package/analyze-t1.txt`, `analyze-t4.txt`, `audit/sheoldred/2026-10-17-adnaus/K0-analyze-adaptive.txt`). No evidence for Diamond Mare in this deck.
**Opus's estimate (not measured):** a small gain. About 1 life per black spell, so roughly 5 to 10 life in a game where it lands by turn 3, assuming 8 to 12 black spells a game (no sim reports casts by colour; the `spells_cast` player stat exists, so a goldfish could count them). Its real value is turning on the "if you gained life" cards while Sheoldred is off the battlefield (she is removed 0.41 / 0.52 times a game at t3 / t4 in the 11-23 baseline). A paired run (1,500 games a tier, about +-2.4) will almost certainly read as noise, because the simulator wins Line 1 as soon as both halves are out and gives no credit for a starter.
**Model status:** NO RECORD in `data/card_overrides.toml` or `rust/` until it is built (`cardgen deck` reports it as Partial, body only: the colour choice and the trigger are not modeled, so a run before the build would measure a 1/3 body). `data/plans/sheoldred.toml` no longer names Painful Lesson in `plays` (the plan-file test requires every named card to be in the deck); the lesson gate in `sheoldred.rs` is left as it is. Diamond Mare needs no `plays` entry.
**Named limits proposed (Opus's build spec; JD has not accepted them):** L1, prepared copy casts do not trigger it: Leech Collector's Bloodletting is cast as a copy and `mine::cast_copy_with` never fires the cast event, so K'rrik misses those copies too; the fix would reach every cast hook in the engine and needs its own review, and the limit costs about 1 life a turn while Leech is prepared. L2, it reads printed colours, so a spell whose colour was changed on the stack is read wrongly (no such card in the pool, as far as Opus knows).
**To check in the first run (paired, t3 and t4, loose, explain on, new list against the old list on the same engine, after Diamond Mare is built):** Diamond Mare's cast round and how often it is cast; the Witch of the Moors and Foolish Fate triggers in games without Sheoldred out (Witch's end-step trigger and Foolish Fate's infusion, with the life coming from Diamond Mare); and the make-them-draw package without Painful Lesson (Cost of Brilliance, Sign in Blood, Vault Plunderer, Temple Bell, Howling Mine, Memory Jar, Seizan, Bloodgift Demon, Mikokoro and the Sanitarium: cast rates and the life they take from opponents).

## 2026-11-26 (later): Massacre Wurm => Ill-Gotten Inheritance (JD's choice, not simulated)

**Not slot-for-slot (a package change).** Out: Massacre Wurm ({3}{B}{B}{B}: -2/-2 to every opposing creature, and each opposing death costs its controller 2; the list's one-sided sweeper). In: Ill-Gotten Inheritance ({3}{B} enchantment: at each of your upkeeps 1 damage to each opponent and you gain 1; {5}{B}, sacrifice: 4 damage to one opponent and you gain 4; model status Full; a proxy). Job lost: the one-sided answer to go-wide boards, so Toxic Deluge is the only sweeper left. Job gained: a cheap, repeating drain. At a table it is also a Line 1 starter (its upkeep damage and life gain trigger Exquisite Blood and the Bond halves), but the simulator wins Line 1 as soon as the two halves are assembled and needs no starter (`impls/combos.rs`, `t45_edgar.rs`), so a run does not measure that role. Counts: interaction 13 to 12, drain finishers 14 to 15, creatures 18 to 17, enchantments 6 to 7, nonland cards of mana value 5 or more 15 to 14, average mana value 3.28 to 3.25; Game Changers unchanged at 4.
**Evidence there is:** only older lists: the Wurm was cast in 40% (t3) and 45% (t4) of the games it was drawn and won 40.5% / 52.1% of the games it was cast in in the package S swap run (48% / 65% in the separate 11-07 analyze run; see the entries below), and the deck lost most to fast combat decks (Aurelia, Marwyn, Krenko, Edgar Markov), the boards the Wurm answered. No evidence for Ill-Gotten Inheritance in this deck.
**To check in the first run (paired, new list against the old list on the same engine):** how often the enchantment is cast, how often the AI sacrifices it, its drain per game (expected 3 damage and 1 life at each of your upkeeps once it is out against three opponents), and the win rate against the go-wide decks (Aurelia, Marwyn, Krenko, Edgar Markov) against the old list.

## 2026-11-26: Marchesa split, Sheoldred refocused (JD's choice, not simulated)
*Note (2026-11-27): Painful Lesson, named below as part of this package, left the list for Diamond Mare; see the entry above. The lines below are the record of 11-26 and are not changed.*
**Goal.** JD split the old list in two. The sacrifice and recursion half (Mikaeus + Triskelion, the aristocrats outlets and payoffs, the graveyard start) went to a new Marchesa deck (`audit/emet_selch/FINDINGS.md`), and Sheoldred keeps the draw punisher, own draw and drain finisher engine, with 26 cards in for the 26 out. One package change, not 26 single swaps: the pairs below are matched by job so they read as slot trades, but most are not slot-for-slot (mana value or role differs), and the test unit is the whole list.

**Package view (cards in each package, before => after; 99 cards plus the commander, the 30 Swamps counted in mana).**
| Package | Before | After | What changes |
|---|---|---|---|
| Punish their draws | 2 | 4 | Orcish Bowmasters, Psychosis Crawler in (Underworld Dreams, Fate Unraveler stay) |
| Make them draw | 7 | 10 | Temple Bell, Bloodgift Demon, Painful Lesson in (Howling Mine, Memory Jar, Seizan, Cost of Brilliance, Vault Plunderer, Mikokoro, the Sanitarium stay) |
| Own draw and life | 9 | 11 | Night's Whisper, Sign in Blood, Black Market Connections, Castle Locthwain in; Bolas's Citadel, Call of the Ring out |
| Drain finishers | 10 | 15 | Vito, Marauding Blight-Priest, Bloodthirsty Conqueror, Polluted Bonds, Ill-Gotten Inheritance in |
| Mana, tutors, K'rrik (with the 30 Swamps) | 43 | 47 | Sol Ring, Thought Vessel, Charcoal Diamond, Urborg, Vampiric Tutor, Profane Tutor in; Barad-dûr, Phyrexian Tower out |
| Interaction | 7 | 12 | Infernal Grasp, Go for the Throat, Bitter Triumph, Feed the Swarm, Snuff Out, Toxic Deluge in; Nevinyrral's Disk out |
| Aristocrats and the Mikaeus line | 15 | 0 | All out: Mikaeus, Triskelion, Yawgmoth, Viscera Seer, Ashnod's Altar, Skullclamp, Zulaport Cutthroat, Blood Artist, Sephiroth Fabled SOLDIER, Grave Pact, Accursed Marauder, Deadly Dispute, Silence the Echo, Undercity Dire Rat, Dreadhorde Invasion |
| Graveyard start | 6 | 0 | All out: Entomb, Reanimate, Animate Dead, Phyrexian Delver, Grave Titan, Perigee Beckoner |
Yawgmoth's Will stays (it replays a turn and can cast Sheoldred from the graveyard with no tax).

**Out => In (26 pairs, by job; from `git diff origin/main -- data/decks.json`).**
Mikaeus, the Unhallowed => Vito, Thorn of the Dusk Rose; Triskelion => Bloodthirsty Conqueror; Yawgmoth, Thran Physician => Marauding Blight-Priest; Grave Pact => Polluted Bonds; Viscera Seer => Orcish Bowmasters; Zulaport Cutthroat => Painful Lesson; Blood Artist => Temple Bell; Ashnod's Altar => Psychosis Crawler; Sephiroth, Fabled SOLDIER => Bloodgift Demon; Skullclamp => Night's Whisper; Deadly Dispute => Sign in Blood; Accursed Marauder => Infernal Grasp; Silence the Echo => Snuff Out; Undercity Dire Rat => Go for the Throat; Dreadhorde Invasion => Feed the Swarm; Entomb => Vampiric Tutor; Animate Dead => Profane Tutor; Reanimate => Sol Ring; Grave Titan => Ill-Gotten Inheritance; Nevinyrral's Disk => Toxic Deluge; Perigee Beckoner => Bitter Triumph; Bolas's Citadel => Black Market Connections; Phyrexian Delver => Thought Vessel; Call of the Ring => Charcoal Diamond; Barad-dûr => Castle Locthwain; Phyrexian Tower => Urborg, Tomb of Yawgmoth.

**Roles lost.** The Mikaeus + Triskelion two-card infinite damage (it won 57.8% (t3) of the games Triskelion was cast in, Mikaeus 50.5% / 54.4%: correlation, below), the Yawgmoth + Mikaeus + Gray Merchant loop, the aristocrats drain and its sacrifice outlets, the graveyard start (Entomb into Reanimate or Animate Dead; Grave Titan, Phyrexian Delver), Bolas's Citadel's card flow, Nevinyrral's Disk (the reset button that also destroyed Sheoldred), Perigee Beckoner's protection, Barad-dûr and Phyrexian Tower.
**Roles gained.** Combo redundancy: the Exquisite Blood loop had one Blood half (Exquisite Blood) and two Bond halves (Sanguine Bond, Enduring Tenacity), 2 pairs; it now has two Blood halves (plus Bloodthirsty Conqueror) and four Bond halves (plus Vito, Marauding Blight-Priest), 8 pairs, and Polluted Bonds starts it on any opposing land drop. Draw punishers 2 => 4 (Orcish Bowmasters, Psychosis Crawler), cheap make-them-draw (Painful Lesson, Temple Bell, Bloodgift Demon), real own draw (Night's Whisper, Sign in Blood, Black Market Connections), a symmetric sweeper (Toxic Deluge) and a cheap drain enchantment (Ill-Gotten Inheritance), cheap interaction (Infernal Grasp, Go for the Throat, Bitter Triumph, Feed the Swarm, Snuff Out: cheap or free answers for the combat decks), two more tutors (Vampiric, Profane: 5 in all, against 3 and Entomb), and cheaper mana (Sol Ring, Thought Vessel, Charcoal Diamond). Feed the Swarm is also an enchantment answer (Invoke Despair is the only other).

**Counts after (before):** creatures 17 (23), enchantments 7 (8), artifacts 11 (11), sorceries 18 (14), instants 10 (7), lands 36 (36); Game Changers 4 (3): The One Ring, Demonic Tutor, Orcish Bowmasters, Vampiric Tutor (Bolas's Citadel left); cards with flash 2 (1): Orcish Bowmasters, Rooftop Assassin; mana rocks 5 (2); lands that make {B} without help 32 (31, with Cabal Coffers separate); average mana value of the nonland cards, Sheoldred included, 3.25 (3.38), X spells counted at X = 0; nonland cards of mana value 5 or more 14 (16). Dark Confidant is not in the list (it is not a draw, so Sheoldred does not trigger).
**Model status:** all 26 incoming cards are Full (`cardgen find --full`), and `cardgen audit --mine` reports 0 not Full for the 71 unique cards. Three cards already in the list are Full-auto, compiled from Oracle text and not hand-verified: Dark Ritual, Ob Nixilis, the Fallen and Sephiroth's Intervention. The plan file `data/plans/sheoldred.toml` now puts Torment of Hailfire, Painful Lesson and Temple Bell in `plays` (the gate for their Sheoldred-specific AI) and no longer carries Perigee Beckoner's priority line (the plan-file test requires every named card to be in the deck). The old arm of a paired run is played on this plan file, so it plays Beckoner without its priority of 52, unlike on main: a small bias against the old arm, to remember when reading the paired result. The old list also casts Torment of Hailfire now (the Torment gate reads the plan's `plays`), so the paired result is not card-for-card comparable with the 11-23 baseline; bound the Beckoner bias from the explain output (the old arm's Beckoner cast rate and average round against the baseline). How the AI plays the cards that make a table draw: Painful Lesson goes at the lowest-life opponent while Sheoldred is out, otherwise at itself above 6 life; Temple Bell is tapped at the end of an opponent's turn, or in the main phase when it kills, and only while a draw punisher is out (Sheoldred, Underworld Dreams or Fate Unraveler; Orcish Bowmasters does not count); Howling Mine, Mikokoro and the Sanitarium likewise wait for a punisher.

**Why (evidence from the 11-23 baseline, an older list, correlation only).** Drain was 72% (t3) and 74% (t4) of the damage dealt (29.6 of 40.9, 26.5 of 35.7 a game) and 40.3% / 51.8% of eliminations, so the plan is the drain engine and the combo half is a second plan. The loop pieces had the highest win rates when cast: Exquisite Blood 74.4% (t3, cast in 21.1% of games) and 66.8% (t4, 17.3%), Sanguine Bond 57.5% and 60.9%, Enduring Tenacity 54.8% and 49.8%. The lowest cards when cast included Ashnod's Altar (24.3% t3, 23.4% t4), Viscera Seer (30.2% t3, 30.0% t4), Grave Pact (30.7% t3, 27.4% t4) and, at t4, Dreadhorde Invasion (26.3%). Cards often stuck in hand: Call of the Ring and Torment of Hailfire 0.0% (never cast: untagged), Yawgmoth's Will 7.2% / 3.8%, Entomb 14.7% / 22.0%, Memory Jar 17.1% / 15.8%, Peer into the Abyss 21.8% / 23.6%, Ambition's Cost 29.4% / 27.6%, Phyrexian Delver 30.5% / 32.7%, Bolas's Citadel 34.1% / 25.6%, Triskelion 34.9% / 30.3%, K'rrik 36.9% (t3). The deck lost most to fast combat (Aurelia 13.5%, Marwyn 9.1%, Tergrid 7.7% at t3; Krenko 14.3%, Edgar Markov 11.7% at t4), so the refill is cheap removal, a sweeper and Bowmasters. Evidence for individual incoming cards is from older lists: Orcish Bowmasters +2.0 (t3) and +0.5 (t4) on 10-19; Massacre Wurm (later swapped for Ill-Gotten Inheritance, above) won 48% (t3) and 65% (t4) of the games it was cast in on 11-07. Sheoldred's own win rate when cast was +0.2 (t3) and +0.1 (t4): games where she is cast are won at about the deck's average, so redundancy in the finishers is worth more than extra protection for her.

**Not measured.** Whether the new list wins more or less than the old one; the effect of any single incoming card; the loss of the Mikaeus + Triskelion combo (Mikaeus +18.9 / +25.5, Triskelion +26.1 / n.a. when cast in the 11-23 run, whose list differed); whether the combat decks hurt less; anything for Marchesa. The 11-23 baseline's list also differed in the old arm (Cabal Ritual in, Deadly Rollick out).
**To check in the first run (paired, t3 and t4, loose, explain on, new list against the current main list):** the win rate against the old list on the same engine; plan-online timing against the baseline (online by T3 13% / 15%, by T4 49% / 53%, resolved median turn 4.0); how often Yawgmoth's Will, Temple Bell, Painful Lesson, Torment of Hailfire and Polluted Bonds are cast (Torment is now in `plays`; Will was never cast by the AI); whether the 5-drops are stuck in hand (Polluted Bonds, Bloodgift Demon, Bloodthirsty Conqueror, Psychosis Crawler, K'rrik and Peer at 7); and how often Bowmasters, Crawler and Snuff Out are cast and what they hit.
**Limits.** Engine PR #408 (Yawgmoth readiness: two nontoken undying creatures for the Yawgmoth loop) changes the old list's baselines, so the old arm must run on the same engine as the new list. The AI does not cast Yawgmoth's Will (priority 0; the plan file has no mechanism for it), so the Will turn is untested. A person can use Temple Bell, Castle Locthwain, Woe Strider, Sign in Blood, Black Market Connections and Bloodgift Demon in practice mode (fixed with this change). AI limits on the new cards, each for JD to accept or have fixed: the AI aims Sign in Blood only at itself and Bloodgift Demon only at itself above 10 life, so aiming them at an opponent under Sheoldred is a person's play; the AI's draw-punisher count (`draw_toll`) names Sheoldred, Underworld Dreams and Fate Unraveler but not Orcish Bowmasters, so with Bowmasters as the only punisher out the AI does not open the Temple Bell, Mikokoro, Sanitarium or Damnable Pact windows, and Peer into the Abyss's kill check ignores it too; the plan's rocks-first priority names Arcane Signet and Jet Medallion only, not Sol Ring, Charcoal Diamond, Thought Vessel or Mind Stone. Practice only: Bloodgift Demon's target is not re-checked when its trigger resolves, and Black Market Connections asks a person for its modes after the response window. Four Full-auto cards are in the lists (Dark Ritual, Ob Nixilis, Sephiroth's Intervention here; Grave Pact in Marchesa). Urborg, Tomb of Yawgmoth makes every land a Swamp, opponents' lands included; whether the simulator lets opponents tap their lands for {B} under it was not checked.

## Baseline 2026-11-23 (main f1ffd896, Stage 3; look-ahead, loose, 1,500 games per tier, seed 500000)
t3 **31.7%** (about ±2.4 at 95%, binomial arithmetic), t4 **28.9%** (±2.3): **30.3% over t3, t4**. 4-player baseline 25%; average rounds survived 9.1 (t3), 8.1 (t4). Raw (`--analyze`):
`audit/stage3-baseline-2026-11-23/sheoldred-analyze.txt`.
**Not comparable with the baselines below.** This is the first run on the new engine (exact X and alternative-cost pricing, hybrid mana, the Stage 2 filters) and on the current
list (the 11-22 swaps: Damnable Pact, Enduring Tenacity, Cabal Ritual, Jet Medallion are in it; Ad Nauseam and Vito are out). The 11-07 baseline (t3 30.6%, t4 28.2%) ran on main 7c622f5f
with the old list, so the +1.1 and +0.7 are inside the noise and cannot be assigned to any change.

- **How it wins:** t3 combo 54.3% of wins, damage 45.7%; t4 damage 59.2%, combo 40.6%, timeout 0.2%. It eliminates 0.97 (t3) and 0.91 (t4) opponents a game. t3: combo 44.3%, drain 40.3%,
  combat 7.2%, other 4.7%, triggers 3.4%. t4: drain 51.8%, combo 30.8%, other 6.9%, combat 6.4%, triggers 3.8%. Damage dealt a game: 40.9 (t3), 35.7 (t4), drain 29.6 (72%) and 26.5 (74%).
- **How it loses:** t3 eliminated in 68.3% of games (round 8.9): Aurelia combat 13.5%, Marwyn combat 9.1% and combo 7.9%, Tergrid combat 7.7%, Atraxa poison 4.3%, Aurelia commander damage 4.2%,
  Tergrid poison 2.1%, Atraxa combat 2.1%. t4 71.1% (round 7.8): Krenko combat 14.3% and triggers 6.0%, Edgar Markov combat 11.7%, combo 3.3% and drain 2.9%, Chulane combo 6.9%, Yuriko triggers 6.7%
  and combat 4.1%.
- **Plan timing** (first opponent drained by Sheoldred), t3 / t4: online by T3 13% / 15%, T4 49% / 53%, T5 70% / 71%, T6 81% / 80%, T8 88% / 86%; at all 90.3% / 87.7%. She resolves in 90.9% / 88.3%
  of games, median turn 4.0 (mean 4.7 / 4.5). Sephiroth flips in 3.1% / 3.9% of games; creatures sacrificed a game 1.60 / 0.37.
- **Often stuck in hand** (cast in under half the games drawn), t3 / t4: Call of the Ring 0.0% and Torment of Hailfire 0.0% (both flagged "never cast by the sim: untagged"), Yawgmoth's Will 7.2% / 3.8%,
  Entomb 14.7% / 22.0%, Memory Jar 17.1% / 15.8%, Peer into the Abyss 21.8% / 23.6%, Ambition's Cost 29.4% / 27.6%, Phyrexian Delver 30.5% / 32.7%, Bolas's Citadel 34.1% / 25.6%, Triskelion 34.9% / 30.3%;
  t3 only: Exsanguinate 32.7%, K'rrik 36.9%; t4 only: Animate Dead 26.0%, Reanimate 32.0%.
- **Most removed by opponents (per game),** t3 / t4: Sheoldred 0.41 / 0.52, Yawgmoth, Thran Physician 0.03 / 0.05, then Sanguine Bond, Enduring Tenacity (0.03 each), Exquisite Blood, Leech Collector, Grave
  Pact (0.02) at t3; Mind Stone and Jet Medallion (0.03), Sephiroth, Sanguine Bond, Enduring Tenacity, Exquisite Blood (0.02) at t4.

What the numbers say (correlation, not causation):
- **Drain is the engine, and Sheoldred is the target.** Drain is 72% (t3) and 74% (t4) of damage dealt and 40.3% / 51.8% of eliminations; she is removed 0.41 / 0.52 times a game, far above any other card.
  Her win rate when cast is 31.8% / 29.0% (+0.2 / +0.1): in games where she is cast the deck wins at about its own average, so being cast is not what separates wins from losses here.
- **The deck loses to fast combat.** Aurelia, Marwyn and Tergrid (t3) and Krenko and Edgar Markov (t4) combat are the biggest single losses (13.5%, 9.1%, 7.7%; 14.3%, 11.7%). The output does not say
  what Sheoldred's life gain did in those games: unmeasured.
- **The finishers are drain payoffs.** Exquisite Blood wins 74.4% (t3, cast in 21.1% of games) and 66.8% (t4, 17.3%); Sanguine Bond 57.5% and 60.9%; Enduring Tenacity 54.8% and 49.8%. A high win rate when
  cast can mean the card helps or that it is only cast in games already going well (the output's own note), so the size of their effect needs a paired run.
- **The graveyard half is still barely played.** Yawgmoth's Will is cast in 7.2% / 3.8% of the games it is drawn, Entomb 14.7% / 22.0%, Memory Jar 17.1% / 15.8%, and the sim never casts Call of the Ring or
  Torment of Hailfire (untagged). The 11-07 note below recorded the same gap (Entomb 6-10%, Will 4-5%); Entomb is higher here, Will about the same. A different build: read it as the direction only.
  Any win rate for the untagged cards is unmeasured.
- **First numbers for the 11-22 swaps.** Enduring Tenacity (above) and Damnable Pact (t3: cast in 6.7% of games, wins 48.0%, +16.3) look like payoffs; Cabal Ritual is the lowest card at t4 (22.2% when cast, -6.8, cast in
  11.1% of games); Jet Medallion 30.8% (-0.8) at t3. The creature-sacrifice count differs between the tiers (1.60 at t3, 0.37 at t4); the output does not say why: unmeasured.

## 2026-11-24: Cabal Ritual => Deadly Rollick (JD's choice; one paired run, below)
JD approved the swap on 2026-11-24. Package-level, not slot-for-slot (a ritual out, a removal spell in). **Why:** Cabal Ritual was the lowest card at t4 in the 11-23 baseline (22.2% win when cast, -6.8, cast in 11.1% of games), a proxy, and the 11-22 entry below added it to bring Sheoldred out on turn 3 or 4. **In:** Deadly Rollick ({3}{B} instant: exile target creature; free if you control a commander, so free while Sheoldred is out; model status Full; JD owns it, in the Yoshimaru deck, so it is entered here as a proxy until the Karn change settles which deck keeps it). **Job lost:** a two-mana ritual ({B}{B}{B}, or {B}{B}{B}{B}{B} with seven cards in the graveyard) that pays for a turn-3 or turn-4 Sheoldred or an instant on the opponent's turn; the deck keeps Dark Ritual, Arcane Signet, Mind Stone and Jet Medallion for that. **Job gained:** exile removal that costs nothing once Sheoldred is on the battlefield, for the combat decks the baseline says beat the deck (Aurelia, Marwyn, Tergrid, Krenko, Edgar Markov), and it can be held on a turn where the mana goes to something else. It does nothing before Sheoldred is out except at four mana, and it cannot answer a wipe or a noncreature engine.
**Counts after (before):** instants 7 (7); sorceries 14 (14); creatures, enchantments, artifacts (11) and lands (36) unchanged; Game Changers 3 (3); cards with the flash keyword 1 (1), Rooftop Assassin.
**Model status:** Deadly Rollick is Full (`cardgen deck` report). `data/plans/sheoldred.toml` does not name Cabal Ritual or Deadly Rollick, so no row changed.
**To check in the first run:** how often Deadly Rollick is cast and how often for free (cast with Sheoldred out) against paid; what it targets (the table's biggest threat, or a creature that is not a threat); Sheoldred's cast turn and plan timing without Cabal Ritual against the baseline (median turn 4.0, online by T4 49% / 53%, resolves 90.9% / 88.3%); and the losses to fast combat (Aurelia, Marwyn, Tergrid, Krenko, Edgar Markov) against the baseline's 13.5%, 9.1%, 7.7%, 14.3% and 11.7%.

**Paired run 2026-11-24** (new list with Deadly Rollick against the old list with Cabal Ritual, t3 and t4, loose, 1,500 games per tier, seed 500000, commit 551d1d00; output `sims-2026-11-24/sheoldred-paired.txt`): t3 new 33.7%, old 33.1% (new minus old **+0.5**, noise +-2.5); t4 new 28.5%, old 27.1% (**+1.4**, noise +-2.4): **no clear effect** at either tier. The tool prints the current (new) list as the baseline, so its deltas (-0.5 and -1.4) are old minus new.


## 2026-11-22: Ad Nauseam => Damnable Pact, Vito => Enduring Tenacity (JD's choice, not simulated)
Two swaps, neither slot-for-slot. **Damnable Pact** ({X}{B}{B} sorcery: target player draws X cards and loses X life; model status Full; a proxy) takes
Ad Nauseam's slot. Ad Nauseam put cards into the hand (not draws, so Sheoldred gave nothing) for their mana values, at instant speed; in the 11-07 analyze run it
was cast in 16.6% (t3) and 11.4% (t4) of the games it was drawn, and its swap tests (10-17, an older, lower-curve list) ran from -2.0 to +1.6 over
t3-t5 (+1.6, for Restless Bloodseeker, was the best), all inside the noise.
The Pact's cards are draws, so Sheoldred fires: aimed at an opponent with Sheoldred out each card costs them 3 life (2 from her and 1 from the spell, plus 1 per card
for each Underworld Dreams and Fate Unraveler), and aimed at yourself under Sheoldred each card nets you 1 life. It is a sorcery (your own turn), it hands the
opponent X cards when no punisher is out, and its life cost is X, not the mana values. The Game Changers go from 4 to 3 (Bolas's Citadel, Demonic Tutor, The One
Ring); still Bracket 4 on the combos. **Enduring Tenacity** ({2}{B}{B}, a 4/3 enchantment creature with Vito's life-gain drain; when it dies as a creature it returns
as an enchantment that is not a creature; model status Full; a proxy) takes Vito, Thorn of the Dusk Rose's slot. Vito was one of the better cards by win rate when
cast in the 11-07 analyze run (cast in 16.3% of the games at t3, won 47.5% of them, +18.0; 41.4% at t4; correlation only, older list). Tenacity costs one more
(four, not three, and it competes with Sheoldred for the four-mana turn), has no lifelink activation ({3}{B}{B}), and is a 4/3 body; what it gains is that creature
removal, sacrifice and edicts only delay it (its first death brings it back as an enchantment that still drains), so only enchantment removal, exile and bounce
answer it, and Exquisite Blood plus Tenacity is the same two-card infinite drain as Blood plus Vito. The coordinator and Opus advised keeping Vito (Opus called
Tenacity a sidegrade); this is JD's call. How the AI plays them (no plan-file line for Tenacity, cast like Vito; the Pact is in the plan's `plays`): the Pact takes the most X the spare mana allows (a smaller X when that already kills); with a draw punisher out it aims at the lowest-life opponent whose library is longer than X, who can be targeted and whose life can change (their own Sheoldred cancels 2 a card of the toll), for a kill or a drain of 10 or more at X of 2 or more; otherwise it draws for itself when X is 2 or more (at most 6, at most half the library) and life stays at 12 or more after each card's cost (the spell plus any opposing Sheoldred, Underworld Dreams, Fate Unraveler or Orcish Bowmasters toll), or 7 or more with only our own Sheoldred out, where life rises. Counts
after: creatures 23 (23), sorceries 14 (13), instants 7 (8), Game Changers 3 (4); devotion goes up by one (Tenacity has {B}{B}, Vito had one {B}). Not measured. To check in the first run: how
often the Pact is cast and at whom, how often it ends a game, the opponents' cards it hands out, Tenacity's cast rate and how often it returns as an enchantment, the
loss rate to enchantment-light removal decks, and the games where Sheoldred is out by turn 4.

## 2026-11-22: Massacre Wurm => Cabal Ritual (JD's choice, not simulated)
Cabal Ritual ({1}{B} instant: add {B}{B}{B}, or {B}{B}{B}{B}{B} with seven or more cards in your graveyard; model status Full; a proxy) takes Massacre
Wurm's slot. It is not slot-for-slot: a six-mana wipe and finisher is traded for a one-card burst of mana. What the deck gives up: Massacre Wurm was the guide's
answer to go-wide boards (Krenko, Edgar Markov, Marwyn, Aurelia, Chatterfang; its -2/-2 on entering, and 2 life for each creature that dies) and a drain piece
(three devotion for Gray Merchant). In the 11-07 analyze run, on an older list, it won 48.2% of the games it was cast in at t3 (cast in 6.8%) and 64.9% at t4
(7.5%): among the best cards by win rate when cast (correlation only); the swap run that added it (11-07 package S, Vanquish the Weak => Massacre Wurm) had it cast in
40% / 45% of the games it was drawn and winning 40.5% / 52.1% of those. Krenko ended 13.9% of t4 games by combat and 5.3% by triggers in the 11-07 baseline, and combat decks are the deck's third weakness; the guide now sends go-wide
boards to Nevinyrral's Disk (it kills your own creatures too) and single targets to Foolish Fate and Overkill; Grave Pact's edict takes only one token at a time,
and the list has no one-sided sweeper. What it gains: a second ritual beside Dark Ritual. Three
lands plus Cabal Ritual is four mana, Sheoldred on turn 3 with nothing spare (Dark Ritual leaves one spare), and six mana with threshold; two lands make
three mana on turn 2. Rituals cost a card, and the deck resolved Sheoldred on turn 6.0 on average in the 10-15 run (weakness 2). With K'rrik out it costs {1} and
2 life; with Jet Medallion out it costs {B} and nets two mana (four with threshold). Counts after: creatures 23 (24), instants 8 (7), rituals 2 (1); Game Changers 4 (unchanged); the 63 nonland cards still average 3.4 mana value (3.43 to
3.37), so Ad Nauseam still costs about 2 life a card. The plan file has no line for either card: the engine uses Cabal Ritual as extra mana only when a spell
would otherwise be short, and whether the AI sets up a turn-3 Sheoldred with it was not checked. Not measured. To check in the first run: how often Sheoldred is
out by turn 3 or 4 against 6.0 on average, how often Cabal Ritual is cast and how often the graveyard has seven cards for threshold, and the loss rates to Krenko,
Edgar Markov and the other go-wide decks against the 11-07 baseline.

## 2026-11-22: Fellwar Stone => Jet Medallion (JD's choice, not simulated)
Jet Medallion ({2}, an artifact: black spells cost {1} less; model status Full, with its own test) takes Fellwar Stone's slot. Fellwar Stone
made only a colour an opposing land could produce, so it was a weak rock in a mono-black deck. The Medallion cuts only the generic part of a
cost, so the black spells with generic mana in their cost get cheaper (Sheoldred itself is {2}{B}{B}, Gray Merchant, Grave Titan, Massacre
Wurm, Sanguine Bond and the other finishers) and {B}-only spells (Dark Ritual, Entomb) get nothing. It is not slot-for-slot: a
rock that made mana is traded for a cost reducer, so the deck has two rocks (Arcane Signet, Mind Stone) instead of three and the same
number of artifacts. The plan file's early-cast priority (`data/plans/sheoldred.toml`, rocks while she is not out) now names Jet Medallion
in place of Fellwar Stone. Not measured; a paired test at t3-t4 was offered and not run.

## 2026-11-09: Wander Off => K'rrik, Son of Yawgmoth (JD's choice, not simulated this time)
K'rrik ({4}{B/P}{B/P}{B/P}, lifelink, {B} in any cost payable with 2 life, +1/+1 counter per black spell; model status
Full) takes Wander Off's slot ({3}{B} instant, exile target creature). Wander Off was low by win rate when cast in the
11/07 analyze run (-3.4, cast in 13.6% of games). K'rrik was tested once in this deck: 2026-10-19 (Ulna Alley Shopkeep =>
K'rrik, t3 32.2% -> 31.5%, -0.7, noise ±2.4: neutral). It was cast in 62% of the games it was drawn, around round 7.6,
and stuck 38%: weakness 2 (Sheoldred comes late) applies to a 7-mana legend too. The deck now has 30 Swamps and Cabal
Coffers, so the life-for-mana trade matters less than the lifelink and the cheaper black spells (Massacre Wurm, Grave
Titan, Gray Merchant, Exsanguinate). What it costs: an instant-speed exile for a creature. Measure over t3-t4 in the
next baseline: K'rrik's cast and stuck numbers.

## 2026-11-07: Screeching Soulbreaker => Reanimate (JD's choice, not simulated)
Reanimate ({B}, owned; it left the list for Animate Dead earlier today) comes back next to Animate Dead, so the
graveyard start has two reanimation spells: Entomb into either is a six-drop on turn 2. It takes a creature card from
any graveyard; you lose life equal to its mana value. Model status: Full. Screeching Soulbreaker ({2}{B} 1/4 flier,
drain 1 on attack) was the cut: win rate when cast -3.0 in the 11/07 analyze run, never tested.
Not measured, for the reason given for Animate Dead below: the AI has no Entomb-into-reanimation line and barely casts
Entomb (6-10% of the games drawn) or Yawgmoth's Will (4-5%), so a paired run would measure Reanimate only as a late
answer to a dead creature (it was cast in about 5.5% of games when it was in the list, winning 48% of those at t4,
+20). The deck loses a flying blocker and a drain creature. Check Reanimate's and Animate Dead's drawn / cast numbers
in the next `--analyze`; a real measure waits on the graveyard AI line (follow-up 1).

## 2026-11-07: Al Bhed Salvagers => Witch of the Moors (t3-t4, loose, 2,000 games per list per tier, look-ahead, paired)
Result: **t3 31.6% -> 32.5% (+0.9), t4 25.5% -> 26.9% (+1.4), noise ±1.6 per tier: about +1.2 over t3-t4, positive
both times but inside the noise.** **Adopted (JD's pick, 2026-11-07): Witch of the Moors is in the list.** Raw: `2026-11-07-witch/salvagers-to-witch.txt`.
Witch of the Moors (JD pulled it) was modeled for this test (Full, card code in sheoldred.rs): at your end step, if you
gained life this turn, each opponent sacrifices a creature and a creature card comes back from your graveyard to hand.
JD chose the cut (Al Bhed Salvagers, the lowest win rate when cast in the 11/07 analyze run, -4.2).
Why: the fit is real (Sheoldred's own draw trigger gains 2 a turn, and Blood Artist, Zulaport, Exquisite Blood, Vito
and Gray Merchant gain more, so the trigger is on most turns once Witch lands), but **Witch is stuck in hand in about
half the games it's drawn (stuck 48% at t3, 51% at t4; cast around round 6.4-6.9)** against Salvagers' 37% (round
5.0-5.9): a 5-drop competing with Sheoldred and the other late cards for mana (weakness 2). Where it lands, the games
look better (win rate when cast 42% / 39% against Salvagers' 33% / 32%: correlation, not causation). Damage +0.6 a game,
plan timing and the death causes unchanged. Good in this deck when cast; the question is the mana, not the card.

## 2026-11-07: Reanimate => Animate Dead (JD's choice, not simulated)
Animate Dead ({1}{B}, Aura; owned, from the retired Seph deck) replaces Reanimate ({B}, lose life equal to the mana
value). One more mana, no life paid; it still takes a creature card from any graveyard and returns legendaries (Persist
would not). The creature gets -1/-0 and is sacrificed if the Aura leaves, so enchantment removal (and Farewell) answers
it. Model status: Full (`rean=animate`). Not measured: Reanimate won 48% of the t4 games it was cast in (+20) but was
cast in only 5.5% of games, and the rest of the graveyard half (Entomb, Yawgmoth's Will) is barely played by the AI,
so a paired run would say little until that AI gap is fixed. Check its drawn / cast numbers in the next `--analyze`.

## Baseline 2026-11-07 (after package S as adopted; main 7c622f5f; look-ahead, loose, 10,000 games per tier, seed 500000)
t3 **30.6%** (29.7-31.5), t4 **28.2%** (27.3-29.0): **29.4% over t3, t4**, against 27.4% in Baseline B (t3 28.2%, t4
26.6%; 2,000 games per tier). +2.4 and +1.6: a change against Baseline B needs about ±2.1 per tier to be clear, so this
is a borderline gain, the first measure of package S as adopted (Diabolic Tutor kept, Darksteel Plate cut for Diabolic
Intent). The paired run of the earlier version (Diabolic Tutor out) was +1.9 / -0.3. The analyze run (2,000 games per
tier) is in `audit/baseline-2026-11-07/sheoldred-analyze.txt`. Raw: `audit/baseline-2026-11-07/sheoldred.txt`.

**Analyze (2,000 games per tier).** t3: eliminated in 70.5% of games (round 8.8), mostly by combat: Aurelia 12.8% (and 4.3%
commander damage), Marwyn 9.9% (and 8.1% combo), Tergrid 8.7%, Atraxa poison 4.3%. t4: 72.0% (round 7.8): Krenko 13.9% combat
and 5.3% triggers, Edgar Markov 10.1% and 4.4% combo, Chulane combo 8.0%, Yuriko triggers 6.0%. Package S cards: Massacre
Wurm wins 48% (t3) and 65% (t4, +37) of the games it is cast in, the go-wide answer it was picked for, but sits in hand
(cast 36% of the games drawn, t3); Diabolic Intent +15 (t3); Reanimate +20 (t4); Dreadhorde Invasion +0.1 (t4, neutral).
Entomb (cast 6-10% of the games drawn) and Yawgmoth's Will (4-5%) are still nearly never cast: the AI gap stays open.

## 2026-11-07: card-pile package S, adopted (paired swap run; t3, t4, look-ahead, loose, 1,500 games per list per tier, main b84ab9e6 with #292)
Raise Dead => Reanimate, Cast Away Doubt => Entomb, Diabolic Tutor => Diabolic Intent, Vanquish the Weak => Massacre Wurm,
Dark Deal => Yawgmoth's Will, Otherworld Atlas => Dreadhorde Invasion, Swamp => Barad-dûr (JD's spare-card pile,
`audit/jd-packages/2026-11-06-card-pile/`). **NO CLEAR EFFECT:** t3 28.2% -> 30.1% (+1.9, noise ±2.7), t4 27.5% -> 27.2%
(-0.3, ±2.7). Game shape unchanged: plan online 91.3% -> 91.5% (t3) and 87.5% -> 86.5% (t4), rounds survived, damage
and who eliminates it all inside noise.

Why nothing moved: the graveyard half is barely played. Entomb is cast in 6% / 9% of the games it is drawn (stuck in
hand 94% / 91%) and Yawgmoth's Will 8% / 4% (stuck 92% / 96%): the AI has no Entomb-into-Reanimate line for this deck
and gives Yawgmoth's Will priority 0 (the preflight warned). Reanimate is cast 47% / 34%. The cards that did play:
Dreadhorde Invasion 68% / 67% (round 5.0 / 4.3), Diabolic Intent 51% / 54%, Massacre Wurm 40% / 45%. What left was cast
more (Raise Dead 82-85%, Vanquish the Weak 81%) but won less when cast (Raise Dead 30% / 29% of the games it was cast in, Vanquish the Weak 26% / 23%); Dark Deal and Otherworld Atlas were
cast in only 14-17% of their games.

**Adopted by JD 2026-11-07 with one change, untested:** Diabolic Tutor stays and Diabolic Intent takes Darksteel Plate's
slot (Swiftfoot Boots is the protection now). Open: an Entomb / Reanimate / Yawgmoth's Will line for the AI, without
which three of the seven cards are close to dead in the sim. Raw:
`audit/jd-packages/2026-11-06-card-pile/runs/S-sheoldred.txt`.

## Baseline B 2026-11-06 (after #278-#284; main 63d783b5; look-ahead, loose, 2,000 games per tier, seed 500000)
t3 **28.2%** (26.3-30.3), t4 **26.6%** (24.7-28.5): **27.4% over t3, t4**, against 27.5% in the morning: no change. It includes her
Ad Nauseam fix (entry below) and the new Tier 3 Atraxa (#279). Raw: `audit/baseline-2026-11-06-b/sheoldred.txt`.

## 2026-11-06: Ad Nauseam held only with room for four cards (engine fix, branch t6-ai; T3-T4, loose, look-ahead, 2,000 per tier, seed 500000)
The AI kept mana up for Ad Nauseam even with a full hand, where it would never cast it (it casts Ad Nauseam only with room
for four cards). The Tier 6 decks already had the fix (C1b: stops held for Ad Nauseam 340 -> 144); JD approved it for
Sheoldred. Before (the #276 build) **28.2% over t3-t4** (27.6% / 28.8%); after **28.1%** (27.9% / 28.2%): no change,
inside the noise. Why: the wasted holds were turns late in a game with a full hand, when the mana had no better use, so
freeing it bought little. Kept because it is correct, not because it wins.

## Baseline 2026-11-06 (after the rewire, Doomsday and Phase C engine work)
Sheoldred, t3 / t4, 2,000 games per tier, seed 500000, loose, look-ahead, build ef343cc1: **27.7%** (25.8-29.7) / **27.2%**
(25.3-29.2), **27.5% over t3, t4**. Old build (main 1e027077, 2026-11-05): 28.8% (26.8-30.8) / 28.9% (27.0-30.9), 28.8% over t3, t4.
Change -1.1 / -1.7, average -1.3: inside the noise (all intervals overlap, each under 2 points), though both tiers move the
same way; not a proven loss. This is the first number for the Coffers drain package list (11/04; the old-build run already had it).
Engine changes that can touch this deck: C3 (the t3 pool has Atraxa, so infect is now combat damage and a poison threat; the
deck has no attack tax of its own) and opponents casting their commander on time (+1.5), which makes the table a little stronger.
That is the only plausible source of a small drop. No C2 card is in the deck; C1/C1b and the rewire do not touch it.
Raw: `audit/baseline-2026-11-06/sheoldred.txt` and `sheoldred-2026-11-05-oldbuild.txt`.

## 2026-11-04: Coffers drain package (JD's choice; not simulated)
Sanguine Bond, Exquisite Blood, Vito, Thorn of the Dusk Rose, Grim Tutor and Torment of Hailfire in for Seymour Flux,
Lethal Throwdown, Necrosquito, Phyrexian Rager and Burrog Banemaker (JD 11/04: Necrosquito leaves rather than Raise Dead,
which stays as the cheap way to recover a combo piece or Gray Merchant). Why: with 31 Swamps, Cabal Coffers is big mana on
its own, and in Y'shtola's Coffers tests Exquisite Blood + Sanguine Bond was the piece that worked (cast in 68% of the
games drawn, 61% wins when cast). Vito makes it any two of three; Grim Tutor is the third tutor. Triskelion stays (the
Mikaeus combo). Game Changers unchanged (4). No number yet: measure over T3-T4.

## 2026-11-04: Cabal Coffers for Command Tower (JD's physical deck; not simulated)
31 Swamps make Coffers a big-mana land on its own (six Swamps out: net {B}{B}{B}{B}) for Exsanguinate and the big
turns. Command Tower made only {B} here. No number yet: the next baseline (T3-T4) measures it.

## Current state (2026-10-15)
Win rate vs T4: **30.1%** (1,000 games, seed 1015, main 0f49b7d).

## Strengths
- **Drain wins:** 76% of the opponents it eliminates go by drain (30 of its 46 damage a game). Card-draw punishers
  and draw engines have the highest win rates when cast: Memory Jar 53%, Painful Lesson 50%, Read the Bones 49%,
  Howling Mine 49%, Underworld Dreams 48%.

## Weaknesses (by evidence)
1. **Combo decks at T4:** Heliod's combo kills it in 19% of games, Prosper's in 9%; Sheoldred has few ways to stop a
   combo.
2. **Sheoldred comes late:** resolves on turn 6.0 on average (by turn 6 in 53% of games, never in 19%); the first
   drain comes by turn 6 in 52% of games.
3. **Combat decks:** Krenko (12%) and Yuriko (7%) by combat.

## What was tried, and why it did or didn't work
### 2026-10-19: Ulna Alley Shopkeep => K'rrik, Son of Yawgmoth (T3, loose, 2,000 games per list, look-ahead; T4 stopped by JD)
Result: **T3 32.2% -> 31.5%, -0.7 (noise ±2.4): neutral.** Raw: `2026-10-19-krrik/t3.txt`. Ulna Alley Shopkeep was
the cut (second-lowest win rate when cast in the 10/19 card report).
Why: K'rrik is cast in 62% of the games it is drawn (Shopkeep 76%), around round 7.6, and stuck 38%; Sheoldred's
timing (turn 6.4), the plan rate and damage are unchanged. By the time the 7-mana legend is down most of the deck's
black spells are already cast, so paying life for {B} rarely matters; the AI also casts him eagerly only at 16+ life.
Found on the way: the shared Phyrexian-mana rule checked the starting life for every pip, so three {B/P} at 12 life
could go to 6; fixed on this branch (9c68a6a) to count the life already paid.

### 2026-10-19: Stir Up Trouble => Orcish Bowmasters, full run (T3-T4, loose, 2,000 games per list, look-ahead)
Result: **T3 +2.0 (±2.6), T4 +0.5 (±2.4): about +1.2 over t3-t4, positive but within noise.** Raw:
`2026-10-19-bowmasters/full-stir-up-trouble-t3.txt`, `t4.txt`.
Why: Bowmasters is cast in 88-91% of the games it is drawn, around round 5.4-6.1, against Stir Up Trouble's 79-86%
(stuck 14-21%). Damage +0.9 to +1.7 a game; plan timing and game length unchanged. At T3 the Atraxa losses drop
(8.2 -> 6.4%); at T4 the deck still dies to Heliod combo (17%) and Krenko (12%) as before, which a 1/1 pinger doesn't
stop. A small, real-looking edge over a weak card, smaller than the quick read suggested.

### 2026-10-19: Orcish Bowmasters for three cards (quick read: T3-T4, loose only, 700 games per list, look-ahead)
| Cut (=> Orcish Bowmasters) | T3 | T4 | Average |
|---|---|---|---|
| Stir Up Trouble | +3.3 | +1.9 | +2.6 |
| Fetid Imp | +3.3 | +1.3 | +2.3 |
| Soul Enervation | +1.4 | +2.1 | +1.8 |
Noise ±3.9-4.3 per cell. **Leans good: about +2.2 over t3-t4, all six cells positive, none beyond noise alone.** The
cuts share one baseline per tier (30.9% T3, 29.4% T4), so they are not independent; a full run of one cut is needed
to confirm. Raw: `2026-10-19-bowmasters/<cut>-<tier>.txt`.
Why: Bowmasters is cast in 84-90% of the games it is drawn, early (round 5.5-6.5), and wins 38-48% of the games it is
cast in. Damage to opponents rises in every cell (+0.7 to +3.7 a game): Howling Mine and Seizan hand opponents
extra draws, each a ping and a bigger Orc Army. The plan (Sheoldred out) comes no sooner, so the gain is extra
pressure, not speed. JD would buy a second copy (the Sauron copy stays).

| Change | Result | Why |
|---|---|---|
| AI: look-ahead ramp bonus (`ramp_w` 1; audit/ramp/2026-10-15) | T4 -1.9 (noise +-2) | Rocks come down first, and the late payoffs are cast less (Howling Mine 50% -> 43% of games drawn, Peer into the Abyss 31% -> 26%); Sheoldred's timing is unchanged (6.0). Merged off. |

**2026-10-17 land audit** (branch `land-audit2`, `rust/agents/report-land-audit2.md`): 12 lands across the decks now make only the mana their Oracle text allows (filter lands, Rugged Prairie, Mystic Gate, Spire of Industry, Exotic Orchard, Cavern of Souls, Spectator Seating, Hidden Grotto and others; Sulfur Falls and Fabled Passage were too strict). Same-seed check (adaptive AI, 300 games per tier, matched tiers): 40.1 → 39.2, inside the noise (about ±5). No measurable change to this deck.

### Ad Nauseam (2026-10-17 night; branch `adnaus`; would be the deck's first Game Changer, bracket 3 allows three)
Card report (adaptive, 1,000 games per tier, `audit/sheoldred/2026-10-17-adnaus/K0-analyze-adaptive.txt`): lowest win
rate when cast: Stir Up Trouble (bottom two at T3 and T4), Fetid Imp, Soul Enervation, Restless Bloodseeker (T3, T5).
The shared Ad Nauseam AI was fixed during these tests (see audit/kefka/FINDINGS.md: own-turn casts, flipping past a
full hand, a one-board floor; and the look-ahead overriding "hold mana").
| Swap (Ad Nauseam in for) | Result over t3–t5 | Why |
|---|---|---|
| Stir Up Trouble / Restless Bloodseeker (adaptive, old AI) | -1.5 / -2.0 | Cast on its own turn, down to 16–18 life, discarded back to seven. |
| Stir Up Trouble (look-ahead, old AI) | +0.7 (+2.7, +0.9, -1.4) | |
| Stir Up Trouble / Restless Bloodseeker (adaptive, new AI) | -0.9 / -0.5 | |
| **Restless Bloodseeker (look-ahead, new AI + hold credit, 1,000 paired per tier)** | **+1.6 (t3 +2.0, t4 +0.7, t5 +2.2; ±3.1–3.7)** | The best Ad Nauseam result, positive in every tier but still noise. Cast in 30% of the games it's drawn (twice Kefka's and Y'shtola's), wins 47% when cast vs 28–36% for Restless Bloodseeker; eliminations -1.8 (T3), -0.6 (T4). The lowest curve of the three decks (average mana value 2.98) and no hand-size problem. Baseline unchanged by the AI fixes (29.0% vs 29.5%). |
**Reading it:** the best home for Ad Nauseam among JD's decks. A 2,000-paired run would settle it. **Applied (JD, 2026-10-17): Ad Nauseam in, Restless Bloodseeker out (to bulk).**

## 2026-10-18: band calibration (proposed swaps, NOT applied; see audit/bands/REPORT.md)
Band 2 (T3-T4). Proposed: Gray Merchant of Asphodel to Seph FS, Necrosquito (spare) in. Final: **30.6% vs T3, 30.8% vs T4** (avg 30.7%; current 32.5 / 33.1 at 1,000). Why: Sheoldred was at the top of band 2; Gray Merchant is a better fit in Seph FS (32 Swamps), and losing it costs Sheoldred ~2 points, which tightens band 2.

## 2026-10-18: AI audit re-measure (branch ai-audit; 2,000 games per profile, look-ahead)
**31.9% vs T3, 31.6% vs T4** (before 30.6 / 30.8): +1, within noise. Protection held for Sheoldred; Ad Nauseam in the second main; Memory Jar waits for a punisher; Seizan, Necrosquito valued; Rooftop Assassin condition.

## 2026-10-19: K'rrik, Son of Yawgmoth modeled (smoke run only: Stir Up Trouble => K'rrik, T3, loose, 50 games, adaptive)
Modeled (impls/krrik.rs, engine/mana.rs): with K'rrik out the AI pays 2 life for a black pip its mana cannot pay,
only while its life stays at 15 or more afterwards; his own {B/P} costs use the 10-life Phyrexian rule; each black
spell adds a +1/+1 counter. Floor 15: Sheoldred's drain/gain plan makes life a resource, but at T3 the table kills from
around 12 in one round, and 15 stays clear of that. Cast priority 70 at 16+ life.
Smoke result: 32.0% -> 32.0% (0.0, noise ±5.7). Why: drawn 28% of games, cast in 64% of those (Stir Up Trouble 79%),
first cast round 6.3 vs 4.4: a 7-mana body that comes down later than the cheap spell it replaced; wins when cast
33% vs 36%. Needs a full-size run before judging.

## 2026-11-01: recalibration stage 2 remeasure

Sheoldred, t3 / t4: **15.9% / 17.2%** (average 16.5%) with the hand AI on (default) (2000 games, seeds 500000-501999, loose, look-ahead, defaults, rc=0; `audit/recal/stage2-2026-11-01.md` section 4, build efe45425). `AI_HAND=0` (generic + plan file): 17.4 / 17.4, level (average delta -0.8 [-2.5, +0.8]). Stage 1, same seeds: 17.8 / 17.6 (hand AI on). The 10/18 AI audit numbers (31.9 / 31.6) are from an older build and list. Fitted t3 knobs: 18.7% (+2.8 [+0.5, +5.1]).

## 2026-11-04 (late): AI changes, not simulated (JD: no sims for this batch)

- **Blood Artist**: drains once per Artist (two Artists drained once per death), and only when a creature dies (it fired for any permanent).

The numbers above predate these changes; a re-run on the deck's own tiers would show their effect.

- **Zulaport Cutthroat** drains once per Zulaport (two drained once) and for its own death; **Blood Artist** also for its own death (the dying creature had left the battlefield before the drains were counted). Not simulated either.

## 2026-11-29 — JD final list

JD's choice, not simulated. No command, seed, game count, AI result or noise band: no simulations were run.
Package changes below describe Oracle jobs, not measured gains. Size/singleton/commander/colour checks pass; final lists total 100.

- Sign in Blood => Read the Bones: lost targeted two-card draw and life loss; gained scry 2 before two-card draw and life loss. Check: Commander-legal, B fits B; cut present in base list. Model in: Full-auto (compiled, not hand-verified) (compiled from Oracle text).
- Snuff Out => Baleful Mastery: lost potentially mana-free nonblack creature destruction; gained creature or planeswalker exile, discounted by giving an opponent a draw. Check: Commander-legal, B fits B; cut present in base list. Model in: Full (compiled: exile target creature or planeswalker. Card code (impls/card_models.rs): the alternative cost {1}{B} (altcost slot); paid that way, an opponent (the least threatening) draws a card as it resolves, before the exile. The AI pays {1}{B} only when {3}{B} can't be paid).
- Castle Locthwain => Swamp: lost black source with life-paid draw; gained basic black mana. Check: Commander-legal, B fits B; cut present in base list. Model in: Full (basic land).
- Bloodgift Demon => Decorum Dissertation: lost flying body with upkeep targeted draw/life loss; gained repeatable paradigm targeted draw/life loss. Check: Commander-legal, B fits B; cut present in base list. Model in: Full (target player draws two and loses 2 life (an opponent once Kefka, Ruler of Ruin is out, the lowest life; yourself before); Paradigm: exiled as it resolves, a free copy at the start of each of your first main phases).
- Urborg, Tomb of Yawgmoth => Swamp: lost makes every land a Swamp; gained basic black mana. Check: Commander-legal, B fits B; cut present in base list. Model in: Full (basic land).

Exact-list reconciliation: The Black Gate was absent from the base checkout; the final file has 31 Swamps (base 30), not the brief's parenthetical 30. The two approved land cuts, one extra basic and the Gate produce the final 36 lands.

Model status: see `scripts/cardgen audit --mine` (the below-Full cards of the final lists are assigned to the later engine4 packages); Full-auto is compiled, not hand verified. No new plan rows or engine behavior were added.

KB: map; digest for all six base decks; find --name NAME --full --legal any for every named card; nine cache queries with --json --legal any (data 2026-11-22T10:01:57.873+00:00, roles rules-only; ? tags unreviewed).

## 2026-11-29 (later): Baleful Mastery => Snuff Out (JD's choice, not simulated)

JD's decision, undoing the Snuff Out => Baleful Mastery pair of his 11/29 final list. No simulation was run: no command, seed, game count or noise band, and no paired test. Swap checks done: Snuff Out is Commander-legal, not a Game Changer, black (fits a mono-black deck), and Baleful Mastery was in `data/decks.json` for this deck.
- **Baleful Mastery => Snuff Out (slot for slot: spot removal for spot removal, an instant for an instant, mana value 4 for 4, no count changes).** Job lost: exile of a creature or a planeswalker, in any colour, for {3}{B} or {1}{B} while an opponent draws a card (with Sheoldred out that draw costs the opponent 2 life); exile beats recursion and indestructible. Job gained: destroy target nonblack creature for {3}{B}, or for 4 life with no mana while you control a Swamp (31 of the 36 lands are Swamps), so it answers a threat on a turn you tapped out and gives no opponent a card.
- **What the swap costs.** Snuff Out cannot target a black creature or a planeswalker, and it destroys instead of exiling. Six of the ten t3/t4 commanders in the guide's tier line are black (Atraxa, Korvold, Tergrid, Edgar Markov, Prosper, Yuriko), so it cannot answer those commanders themselves. The 4 life is also real in a deck that pays life for its tutors, The One Ring and Damnable Pact, and it matters most without Sheoldred out.
- **Counts:** unchanged. Instants 10 (10), total mana value and average unchanged (both cards are mana value 4), Game Changers, lands and colour pips unchanged.
- **Ownership (`data/ownership.toml`):** Snuff Out is `proxy` in this deck, as it was before the final lists (it is not in the spare list; JD did not say he owns a copy); Baleful Mastery leaves the proxy list. No printing line either way. Nothing goes to `[spare]`.
- **Model status:** Snuff Out is Full (free for 4 life with a Swamp; destroys a nonblack creature). No plan row names either card; none was added.
- **Spellbook:** `data/spellbook/sheoldred.json` was not re-fetched for this change. No combo was checked for Snuff Out.
- **To check in the first run:** how often the AI pays the 4 life, and whether the nonblack limit leaves the deck without an answer to a black commander at t3 and t4.

KB: find --name "Snuff Out" --full --legal any; find --name "Baleful Mastery" --full --legal any (data 2026-11-22, roles rules-only; role tags unreviewed).
