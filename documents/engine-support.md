# Engine support for JD's decks

What the simulator and its engine do and do not do for each of JD's decks. The deck documents in `decklists/JD/` are
pilot documents: they say how to play and build the deck and carry no engine text. Anything about the simulator, the AI,
model status, plan files or practice mode lives here, one section for each deck. The text under each deck is what the
deck document said before 2026-12-03, moved word for word; nothing in it has been re-checked.

## Where the engine facts live

- **Model status of every card:** `code/scripts/cardgen audit --mine` (the authority; `m:` in the digest can lag unexported edits).
  Words: Full (hand-verified), Full-auto (compiled, not hand-verified), Approximate, Partial, Unmodeled, no record.
- **Every known engine limit, ticket and practice gap, with the decks it reaches and its status:** `documents/engine-limits.md`.
- **Results and per-change engine facts:** `documents/audit/<deck>/FINDINGS.md`; deck history in `decklists/CHANGELOG.md`.
- **AI priorities:** `code/data/plans/<deck>.toml`.
- **How the engine works:** `documents/how-it-works.md`; practice mode: `documents/practice-mode.md`.
- **Opponent tiers and the keys:** `code/data/my_decks.toml`.

## State on 2026-12-03

- **Liliana, the Last Hope, Emrakul, the Exigent Doom and Scuttlemutt** had no engine record before the list changes
  (`cardgen find` on `origin/main` shows NO RECORD: they are not in its `code/data/cards.json`). With the list changes,
  `cardgen export` builds a record for each from its compiled Oracle text and `cardgen audit` shows it as Partial (the
  cast, ward, exile and colour-change clauses are not all modelled). A worker built engine records for all three in three commits on the branch
  `lists-liliana-exigent-2026-12-03` (`efc8aeb6`, `98e6e291`, `83e9bce0`) and claimed Full for each. JD stopped the engine
  work on 2026-12-03 before any of it was reviewed, so none of it is verified, merged or pushed. The worker also reported
  two existing tests that fail identically on the base commit (`practice/tests/commander_practice_fixture.rs` and
  `sim-core/tests/ai_eldrazi_monument.rs::a15_three_rounds_on_the_deck_table`) and one difference from the design (the
  Liliana emblem makes 3 Zombies, then 6, by the Oracle text).
- **Emrakul, the Aeons Torn** (Ur-Dragon deck) is Partial per `cardgen audit`: the body and "can't be countered" are modelled; annihilator 6 is a keyword not modelled, and the status line lists the extra-turn cast trigger, protection from coloured spells and the graveyard shuffle among the clauses not built. Also,
  `code/data/plans/scion_dragons_retired.toml` has no Sneak Attack rule for it. JD approved modelling annihilator and an AI rule; the work did
  not start (stopped 2026-12-03).
- **Triskelion** left the Thraximundar list on 2026-12-03; Scuttlemutt replaced it. The engine's combo catalogue still has a
  Mikaeus + Triskelion entry (`code/rust/crates/sim-core/src/impls/mikaeus_trisk.rs`); it was left untouched.
- **Karn, Legacy Reforged:** Ulamog, the Defiler, Kozilek, Butcher of Truth, Eye of Ugin and Karn, Living
  Legacy are not modelled (Urza's Incubator is modelled; its AI names Golem, not Eldrazi); see that deck's section below.


## Gix

**Retired 2026-12-11.** The key `gix` is a retired test seat (not in `my_decks.toml`); the Gix engine, the sacrifice and drain package and Recurring Nightmare moved to the Mikaeus deck (see "Mikaeus" below).

Deck document: `decklists/pool/retired/gix_discard.md`.

### Header row

- **Simulator:** deck key `gix` (tiers t4 and t5); plan file `code/data/plans/gix.toml`; findings in `documents/audit/retired/gix/FINDINGS.md`, history in `decklists/CHANGELOG.md`

### Section "What the simulator cannot do yet"

- **The AI plays the deck from card code and a small plan, not a full strategy.** `code/data/plans/gix.toml` holds the
  priorities (mana first, Gix on curve, the cheap outlets and payoffs before the late ones), the keep rule (lands plus an
  outlet or a payoff) and the tutor wishes; none of them has been measured.
- **Engine status of the list (`code/scripts/cardgen audit --mine`).** Of the 76 unique cards (Swamp included), six are below
  Full: Varragoth, Bloodsky Sire (Partial); Volrath's Stronghold (Partial: its {1}{B}, {T} ability is not modelled; Full since the Mikaeus cards PR, see the Mikaeus section); Eldrazi Monument, Jadar, Ghoulcaller of Nephalia and Tombstone Stairwell (Approximate); Recurring Nightmare (Unmodeled: a Scryfall stub record, its ability unparsed; Full since the Mikaeus recursion PR, see the Mikaeus section); Liliana, the Last Hope is Full since PR #456. Two more are Full-auto (compiled, not hand-verified, so below Full under the project rule): Grave Pact and Fleshbag Marauder.
- **Varragoth, Bloodsky Sire is Partial (body only).** His record in `code/data/cards.json` models the 2/3 deathtouch body; Boast
  (the tutor to the top of the library) is not built, so a simulated game never searches with him.
- **Liliana, the Last Hope is Full (PR #456):** her +1 (-2/-1
  until your next turn), -2 (mill two, return a creature card) and -7 emblem are card code, for the AI and for a person.
- **Tergrid, God of Fright // Tergrid's Lantern.** The AI casts the creature and never the Lantern back face; a person
  can cast and use the Lantern.
- **Tombstone Stairwell's AI numbers are provisional.** The engine plays the card (tokens at every upkeep, the batch destroy, the upkeep payment, Altar mana for the payment, Skullclamp on a doomed token), but when to cast it and when to pay are guesses that a paired run has not tuned.
- **Eldrazi Monument's AI numbers are provisional too,** and so are the Stairwell's with it: when to cast the Monument, which creature it sacrifices and when to let the Stairwell go have not been tuned by a paired run.
- **Rest in Peace and Hushbringer** blank every card that triggers on a sacrifice (Mirkwood Bats, Susurian Voidborn's death drain for a sacrificed creature): the engine skips the sacrifice event on that death path.
- **Mikaeus's undying on a commander.** The simulator returns Gix through Mikaeus's undying (a commander comes back as a commander, with no tax), with gaps: a destroy wipe that kills Mikaeus first takes the undying with him; the return ignores Doubling Season and Solemnity; a commander an opponent has borrowed cannot use that opponent's Mikaeus; the AI cannot undie a commander a second time after its counter is removed; and a person is not offered the command zone instead.
- **The Yawgmoth loop check.** The simulator requires two nontoken undying creatures for the Yawgmoth, Mikaeus and fodder
  loop, as the rules do.
- **Recurring Nightmare was Unmodeled in this list (a Scryfall stub record; its ability text was unparsed; JD accepted the limit on 2026-12-09); it is Full since the Mikaeus recursion PR (see the Mikaeus section).**
- **Reassembling Skeleton.** The AI returns it from the graveyard only when it controls a free sacrifice outlet; this list has
  Viscera Seer, Carrion Feeder, the Altars and Yawgmoth, and whether the AI uses them for the return is unmeasured. In practice a person is offered the return ({1}{B})
  only in their own main phase with an empty stack; the card allows it whenever they have priority.
- **Gix's draw, in practice.** When an AI controls Gix and your creature deals combat damage to one of that AI's opponents,
  you are asked whether to pay 1 life and draw, but you get no chance to respond to the trigger first.
- **Vehicles crew only on your own turn, to attack.** Cryptcaller Chariot never blocks.
- **Bitter Triumph's 3 life is paid as it resolves,** so a Triumph that is countered costs no life.
- **A discarded Gix always goes to the command zone.** The simulator never leaves him in the graveyard, where a graveyard-exile
  card could have cast him.
- **"That card" triggers find the card by name.** If the discarded card leaves the graveyard and comes back before
  Necropotence's or Containment Construct's trigger resolves, the trigger can find it again.
- **Tergrid's steal always comes first.** It beats an opponent's Necropotence trigger even where turn order would let
  Necropotence resolve first.
- **Copies of one card are the same card.** With 25 Swamps, a Swamp that was exiled with permission to play and a real
  Swamp in your hand cannot be told apart.
- **A card Containment Construct exiles during the cleanup step can't be cast in that step,** so an instant or a flash
  card exiled there is lost.
- **Hypnotic Specter's discard triggers on combat damage only,** not on other damage to an opponent. Nothing in the
  decks it plays against deals that damage today.

## Karn, Gilded Guardian

**Retired 2026-12-11.** The key `karn_gilded` is a retired test seat; its cards went to the Thraximundar and Ulamog decks and the spare pile.

Deck document: `decklists/pool/retired/karn_gilded_artifacts.md`.

### Header row

- Key `karn_gilded`, tiers t4-t5; plan `code/data/plans/karn_gilded.toml`; findings `documents/audit/retired/karn_gilded/FINDINGS.md`

### Section "Limits"

The current model coverage is reported by `code/scripts/cardgen audit --mine`. The mill package includes cards awaiting
hand verification or implementation; the retained plan contains no new mill priorities or lines. Karn's card-code
decking guard (the blink choosers and his own cast) treats Laboratory Maniac and Jace on the battlefield as outlets. No performance claim is made for this list.

- **Nicol Bolas, Dragon-God is Approximate.** Only the +1 is modelled: for up to five turns after he enters, he draws a card
  and each opponent discards a card (the card says each opponent exiles a card from their hand or a permanent they
  control, so the simulator replaces the exile with a discard and never takes a permanent). His -3 (destroy target
  creature or planeswalker), his -8 and the loyalty abilities he copies from other planeswalkers on the battlefield
  (Jace, Wielder of Mysteries and Teferi, Time Raveler among them) are ignored.
- **Hexing Squelcher is Approximate.** "This spell can't be countered" and "spells you control can't be countered" are
  compiled, and ward (pay 2 life) on itself and on your other creatures is applied where a targeted effect lands: every
  removal kind, steals, the compiled tap, counter, pump, grant and phase-out effects, and the card-code tap and -X/-X
  effects found by a scan of the targeting code. An opponent's spell or ability that targets one of them costs its
  controller 2 life (a person is asked; any life total of 2 or more can pay), or is countered (the AI at 4 life or less).
  The other card-code effects that pick a target themselves (about 185 `untargetable` call sites) were not audited one by
  one; JD accepted that gap on 2026-11-05.

### Sentence removed from "Bracket and Rule 0"

These are the current packages; simulations have not evaluated this final list.

## Karn, Legacy Reforged

Deck document: `decklists/pool/retired/jin_gitaxias_retired.md`.

### Header row

- Retired 2026-12-27 (JD broke the deck up; the list is the test seat `jin_gitaxias_retired`). Deck key was `jin_gitaxias`, tiers t4-t5; findings in `documents/audit/retired/jin_gitaxias/FINDINGS.md`, history in `decklists/CHANGELOG.md`; plan file `code/data/plans/jin_gitaxias_retired.toml`. Darksteel Forge, Molecule Man and the current artifact package are Full; the limits are under Limits

### Clause removed from the strategy intro

**Every number below is a count from the list or a labelled estimate; sim results are in `documents/audit/retired/jin_gitaxias/FINDINGS.md`.**

### Sentence about the AI in the Thran Weaponry package

The AI loops only when it kills the last opponent, or with Clock out, or with one untap held back to end the pump after combat damage.

### Section "Limits (what the simulator and the engine do not do)", as it stood

- Sim results are in `documents/audit/retired/jin_gitaxias/FINDINGS.md`; nothing here is a measured number.
- Karn's mana is modelled to cast only artifact spells and to pay ability costs.
- The list has no infinite line that ends the game. The Sensei's Divining Top + Mystic Forge draw loop (with Foundry Inspector or Ugin, the Ineffable) has no payoff card, and the simulator plays no loop.
- Nevinyrral's Disk is a liability without Darksteel Forge: the AI activates it when the opponents lose clearly more than we do (indestructible is counted); whether it casts or holds the Disk before the Forge is out was not checked.
- Kozilek's Command: the simulator pays its {C}{C} with any two mana (a real table needs colourless mana); few of this deck's sources make coloured mana, so the overstatement is small. The AI spends all spare mana on X and takes the best two modes; it may not hold the card for a response.
- Karn's Bastion proliferates at the end of the turn when it helps; whether Karn's upkeep mana can pay for it at the end step in the engine was not checked.
- Liquimetal Torque's second ability is used by the AI in one case only (Karn is ready to attack and a nonartifact permanent of ours has a mana value two or more above his size); a person can always use it.
- Buster Sword's free cast needs combat damage to a player, so it does nothing when Karn is blocked. The AI casts the highest-mana-value permanent in hand that the damage covers (or an instant or sorcery worth casting free); a person picks or declines.
- Sword of the Animist can fetch only Wastes here (the deck's only basic land type; ten in the library).
- Ulamog, the Defiler, Kozilek, Butcher of Truth and Eye of Ugin are not modelled yet. The simulator plays them without their effects (no annihilator, no cast triggers, no graveyard shuffle, no protection, no ward, no cost reduction and no tutor) until the Karn engine work lands.
- Urza's Incubator: the simulator's AI names the creature type that is most common in the deck, which is Golem here, not Eldrazi, until the Karn engine work lands.
- Karn, Living Legacy is not modelled yet (Unmodeled: a stub record with her three abilities unparsed). The simulator plays her without her abilities (no Powerstone, no dig, no emblem). Her -1 is paid from Karn's upkeep mana, which lasts the turn, and from Powerstones. Practice mode does not offer a person any of her abilities yet, so at a real table she does all of this and in the simulator's practice mode she is a {4} planeswalker with no activations.

## Noctis (Emet-Selch until 2026-12-17; the old list is the test seat `emet_selch_retired`)

Deck document: `decklists/pool/retired/emet_selch_spells_retired.md` (the old Emet-Selch list, now a test seat; the live deck of the box is the Noctis deck, `decklists/JD/noctis_artifact_recursion.md`).

### Header row

- Deck key `noctis` (the old Emet-Selch list: `emet_selch` until 2026-12-17, `thraximundar` until 2026-12-05; that list is now the test seat `emet_selch_retired`); plan `code/data/plans/noctis.toml` (data only); model coverage from `code/scripts/cardgen audit --mine`

### Section "What the simulator cannot do yet"

- **Emet-Selch of the Third Seat is body-only.** The engine plays a vanilla 3/4 (the record is Partial): neither his {2} discount on spells cast from the graveyard nor his once-each-turn recast when an opponent loses life exists yet, so a paired sim of this deck measures a commander that does nothing; the rest of the deck is unaffected. The deck plays the generic policy plus `code/data/plans/emet_selch.toml` (priorities for the outlets and payoffs); no AI knows when to sacrifice a creature before the end step to set up a recast. Three things belong to the build ticket: a person's kicked Bloodchief's Thirst is priced in `human/legal.rs` (`target_extra_cost`) as a raw {2}{B} on top of the base cost, so it needs the total-cost treatment the AI path already has (`cost_of_with`) once his discount exists; `impls/self_mill.rs` gives Thraximundar a bonus by name when it scores Liliana's exhaust and nothing does the same for Emet-Selch; and the AI has no rating for him when it picks what to remove.
- **Seven new cards are Partial** (2026-12-06; each has a ticket in `documents/engine-limits.md`): Dissection Practice, Drown in the Loch (Unmodeled since the 2026-12-07 override: it has no effect, because the counter and destroy modes are not built and the invented graveyard-exile mode was removed), Ebony Charm (only its drain mode is built, after the same override), Leechridden Swamp (its compiled drain is offered, without its two-black-permanents condition; use unmeasured), Ob Nixilis, the Hate-Twisted, Rona, Sheoldred's Faithful and Vohar, Vodalian Desecrator. A paired sim of this deck measures only the cards at Full, and not the spells engine until the commander is built.
- **Five more cards are Full-auto, which counts as below Full** (compiled, not hand-verified): Cut Down, Dark Ritual, Damnation, Read the Bones and Barrin. Misery Charm and Hazel's Nocturne are Approximate after the 2026-12-07 overrides (Misery Charm's destroy and regrow modes now carry the Cleric filter; Hazel's Nocturne returns up to two creature cards; tickets CM-misery, CM-hazel).
- **The AI switches Liliana off only through a free sacrifice outlet.** With none she stays below 25 cards in the library and every creature that enters keeps milling two.
- **Other self-mill and draws ignore the library size.** Apart from Liliana's own rule, the AI's Stitcher's Supplier death mill, the fillers' enter mills once cast and Skullclamp do not read it: only casting Liliana, the Supplier, the Manipulator and Unmarked Grave stops at 30 cards in the library.
- **A new Orc Army fires no enters event for any other card.** Barad-dûr's amass wires only Liliana's trigger to it.
- **Tishana's Tidebinder silences other permanents' enters triggers.** When its trigger counters the entering creature's own ability, the simulator also skips every other permanent's enters trigger, Liliana's mill among them (no deck plays Tidebinder).
- **Mill ignores Rest in Peace.** The simulator's mill (Liliana's, Stitcher's Supplier's, the turn-based mills) puts cards into the graveyard under it; Dark Matter Manipulator's enter mill exiles them. The AI sacrifices Liliana under Rest in Peace, so only the triggers before that are affected.
- **A creature token that dies at once to 0 toughness gives no Liliana trigger** (no token this deck makes has toughness 0).
- **A person's Unmarked Grave ignores an opponent's Opposition Agent** in practice games; the AI's search honours it.
- **Unsummon is played only as removal.** The AI casts it on the opponent's most valuable creature, as if it were a destroy spell; it never casts it to protect Emet-Selch and never bounces its own enters-the-battlefield creatures. An engine commander bounced by its owner always goes to the command zone (a person may leave Emet-Selch in hand, rule 903.9b).
- **Braids's Frightful Return gets its lore counters at your upkeep, not after your draw step.** The chapter you start on happens when it enters, and each later chapter comes one step earlier in the same turn than at the table. It matters only with a Tombstone Stairwell or an Eldrazi Monument out at that upkeep, and no card of this deck does that.
- **The AI's proliferate never adds a lore counter to Braids's Frightful Return; a person's does.**
- **At chapter III the AI opponent gives up only a permanent of mana value 0 or 1.** Any other opponent loses 2 life and you draw a card; at the table an opponent usually sacrifices a spent permanent of any cost instead. The simulator therefore gives chapter III more cards and fewer creature sacrifices than the table would. In a practice game a person who is the target is made to sacrifice whenever any eligible permanent exists: the "lose 2 life and you draw" choice is not offered.

### Clause removed from "Matchups"

The list below is the cards and plans against each commander; it is not a simulated result.

## Sheoldred

**Retired 2026-12-11.** The key `sheoldred` is a retired test seat; its packages went to the Thraximundar and Mikaeus decks.

Deck document: `decklists/pool/retired/sheoldred_drain.md`.

### Header row

- Deck key `sheoldred`; plan `code/data/plans/sheoldred.toml`; model coverage from `code/scripts/cardgen audit --mine`

### Clause removed from "Matchups"

The list below is the cards and plans against each commander; it is not a simulated result.

### Cards added 2026-12-07 (engine facts, after the verdict)

- **Dread Presence is Full** (Mikaeus cards PR): the Swamp trigger is modelled, modal and event-time. Proposed limits PL-6 and PL-7 in `documents/engine-limits.md`, not accepted.
- **Boseiju, Who Shelters All is Full (mana only)**: the record gives {C} and "enters tapped", but not the 2 life paid per tap or the can't-be-countered clause, so the sim taps it for free. A paired run overstates the land slightly; practice play is the same.

## Captain Sisay (Emiel the Blessed until 2026-12-20)

Deck document: `decklists/JD/captain_sisay_legends.md`.

### Header row

- deck key `captain_sisay` (tiers t3 and t4, Bracket 3 since 2026-12-19, t4-t5 and Bracket 4 before; the key was `emiel` until 2026-12-20, when Captain Sisay became the commander and Emiel the Blessed moved into the 99, and `trostani` until 2026-12-08); plan file `code/data/plans/captain_sisay.toml`; findings in `documents/audit/captain_sisay/FINDINGS.md`, history in `decklists/CHANGELOG.md`

### Section "What the simulator cannot do yet"

- **The three infinite lines are not played.** Emiel + Village Bell-Ringer, Emiel + Eyeless Watcher or Kozilek's Predator + Doubling Season or Parallel Lives, and Emiel + Dionus have no combo lines (EM-L6), the AI blinks at most three times a round for each source (EM-L1), and whether blinking Dionus resets his once-a-turn untap is an open ruling (EM-L5), so a paired run measures the fair game. A person can play lines 1 and 2 (a person's blink is uncapped); line 3 is finite in the engine until the Dionus ruling, because his untap is keyed per Elf. The limits are in `documents/engine-limits.md`.
- **The AI plays the deck from card code and a small plan, not a full strategy.** `code/data/plans/captain_sisay.toml` holds the priorities for the engine cards and Emiel and the tutors' wish rows (no `[[line]]`). Card code decides when to use Gavony Township and Castle Ardenvale (an opponent's end step with the spare mana), when to populate and when Village Bell-Ringer is cast (EM-L7). Emiel pays his {G/W} whenever it can (EM-L2), which can take the green a finisher needs, and which creature to blink is the generic rule: there is no mana reserve for Heroic Intervention, and Austere Command's mode choice is not tuned for the deck. Black Panther's {3} move is used only at an opponent's end step with the mana to spare. The AI's Aura Shards destroys only a target worth a point or more (EM-L3).
- **Prayer of Binding's AI:** the AI casts it in its own main phase when an opposing nonland permanent is worth exiling, and holds it otherwise; it is not cast at an opponent's end step or against a lethal attacker, and cast in response to an opposing combo it may exile a different permanent from the combo piece. It does not weigh the card it holds when choosing what to protect or what to destroy, and the opposing AI rarely aims removal at it to free that card (unmeasured).
- **Badgermole Cub is Approximate** (hand-written in `impls/t6_green1.rs`; not accepted, put to JD): the extra {G} whenever a creature of yours is tapped for mana is modelled; "when it enters, earthbend 1" is not (the engine's creature lands revert each turn), so the earthbent land, its +1/+1 counter and Emiel's blink re-triggering it are absent.
- **Ultima is Unmodeled** (code/data/card_overrides.toml; below Full, put to JD, not accepted): it is in the list for strategy. The engine has no effect that ends the turn (no exile of the stack, no skipped combat, main phase 2 or end step, no cleanup), and no effect destroys all artifacts and creatures together (the compiler had read only "destroy all creatures"), so the record has no effect and the AI never casts it; a paired run cannot measure it and the sim cannot play it. Engine work is on hold (JD, 2026-12-08); a design exists and nothing is built.
- **Song of the Dryads is Full:** the permanent becomes a colourless Forest land (an opponent's creature included).
- **Awakening Zone in practice mode:** its upkeep "you may create a Spawn" is chosen for the person without a question (listed as a known gap in `practice_trigger_probe.rs`); open for JD.
- **Teferi's Protection is Approximate** (JD's standing waiver) and Parallel Lives and Enlightened Tutor are Full-auto (compiled, not hand-verified).
- **Cards that left the list on 2026-12-08** (their card code and tests stay, seated by the retired `trostani_retired` seat): the notes below describe them as they were.
  - **Guiding Hydra's AI:** the AI moves a counter at the beginning of combat when the other creatures get at least two counters in all and the
    Hydra keeps its life; it weighs counter totals only (not who attacks), never uses a Hydra kept at one counter, and a protective blink
    (Ephemerate, Restoration Angel) of a Hydra or a Wildwood Scourge is not checked: it returns with no counters and dies.
  - **Mirri, Ugin and Ennis:** the AI does not weigh Mirri's block cap or her staying tapped when it chooses attackers, and opponents' blocks do not account for her;
    her restriction ends if she leaves before blockers and covers only the opponent she attacks in a split attack. Ugin's exiled card is tied to the first of two
    Spirits under Doubling Season. Ennis's counter counts only exiles from the battlefield and Ugin's +1, and the AI never exiles a token with it.

## Tymna/Esior

Deck document: `decklists/JD/tymna_esior_replenish.md`.

### Header row

- Key `tymna_esior` (`tymna_thrasios` until 2026-12-09; the commanders are Tymna the Weaver and Esior, Wardwing Familiar since 2026-12-08); plan `code/data/plans/tymna_esior.toml`; tiers t5-t6 are placeholders pending JD's choice

### The list of 2026-12-08 (W/U/B enchantment and Replenish deck; not simulated)

Of the 42 incoming cards 19 are Full, 5 Full-auto, 1 Approximate, 12 Partial and 5 Unmodeled (the lists are in `documents/audit/tymna_esior/FINDINGS.md`, 2026-12-08 entry). Unmodeled: Court of Cunning, Donate, Elspeth Conquers Death, Polluted Cistern // Dim Oubliette, Ripples of Undeath. Partial includes Esior (body only), Illusions of Grandeur, Leyline of Hope, Cemetery Tampering, the three Overlords, Underworld Coinsmith and Ishgard. There is no engine line for the Test of Endurance finish. Replenish and Resurgent Belief are tagged as reanimation: the AI casts them only through its reanimation logic (a creature worth four or more in the graveyard), which also returns that creature with two counters; see the FINDINGS entry. The plan file carries generic rows only (provisional). The sections below describe engine units written for the earlier Doomsday list; their cards (Fblthp, Doctor Doom, Near-Death Experience, Triskaidekaphile, the Doomsday piles) have left this deck, and the code stays in the engine for other decks and tests.

### Lines added 2026-12-04 (modelled, not simulated)

Fblthp, Impossibly Lost; Doctor Doom, Unrivaled; Near-Death Experience; Triskaidekaphile (all Full) and the novel Doomsday piles. Teferi's Protection stays Approximate (JD's standing waiver); none of the lines changes it. Every utility, threshold and decision rule below is PROVISIONAL, set by the engine design and not tuned by any simulation.

- **Doctor Doom** (`impls/library_out.rs`): `{T}: draw a card and lose 1 life; win if the library is empty` as an ability on the stack (an ability counter stops it; removal in response does not); summoning sickness applies, Lightning Greaves makes it ready; catalogue lines "Doctor Doom + Demonic Consultation / Tainted Pact" and "Doctor Doom + Necropotence". Tests: `tests/cards_tymna_outlets.rs`, `tests/practice_tymna_outlets.rs`.
- **Fblthp** (`impls/library_out.rs`, called from `engine/combat.rs` after each combat damage step): one trigger per combat damage step in which an opponent was dealt combat damage on the controller's turn, resolved before the next step (the source may have died in that step; a Fblthp shuffled away by the first-strike step does not trigger in the regular step); draws two, wins on an empty library, and shuffles Fblthp into the library. The AI's "Fblthp line" casts Fblthp in its first main phase with an exile spell (or Necropotence) payable, reserves that mana, and sends a connector (an attacker no opponent can block) in the attack. Tests: the two files above.
- **Near-Death Experience** (`impls/near_death.rs`): the upkeep trigger with its intervening "if" (exactly 1 life, read on resolution), resolved before the controller's other upkeep triggers; Necropotence paid on the stack (`necro_activate`, refused under a life lock); the AI's end-step line pays all but 1 life into Necropotence with its own Teferi's Protection on the stack, after a dry run of the opponents' upkeep triggers. A person gets the end-of-turn stop and priority on their own Teferi's Protection (`engine/cast.rs` opens that round for a person). Tests: `tests/cards_near_death.rs`, `tests/practice_near_death.rs`, `tests/practice_tymna_cast.rs`, `tests/adv_tymna_b.rs`.
- **Triskaidekaphile** (`impls/triskaidekaphile.rs`): no maximum hand size, the upkeep win at exactly thirteen cards in hand, `{3}{U}: draw a card`; the AI tunes the hand to thirteen (Necropotence at the end step, its draw ability and Dark Ritual or an instant before its turn) and holds at thirteen. Tests: `tests/cards_triskaidekaphile.rs`, `tests/adv_tymna_b.rs`.
- **Doomsday, the novel piles** (`impls/doomsday.rs`, only for a deck holding one of the four cards): Vault with Doctor Doom, Gifts Ungiven ("up to four"), Vault with Fblthp, Last Breath (Teferi's Protection brought to the end step for the Near-Death Experience line) and Thirteen. Main phase only. Tests: `tests/doomsday_novel.rs`.

Engine limits (for JD): no end-step Vault under Teferi, Time Raveler's +1 (an AI line choice); AI opponents remove permanents only at combo steps (existing engine behaviour); the engine resolves the active player's batch of simultaneous triggers before the opponents' (the reverse of the stack order), unreachable with today's pool because no card drains a player in their own upkeep; the Near-Death Experience dry run is an approximation of the opponents' upkeep triggers; `protect_before_go` is not set in the plan (it would also put Silence before the Basalt Monolith line); Teferi's Protection is not on the stack while Necropotence's ability resolves in the end-step line (the opponents' counter window follows at once, so the outcome is the same). Also: with Fblthp and first or double strike, end-of-combat cleanup runs only in the regular damage step, the blocker damage carried between the steps leaves out Trance Kuja's `flare_star`, and other combat-damage triggers of a step resolve before Fblthp's; the intervening "if" of Near-Death Experience and Triskaidekaphile is read when the queued trigger is processed (the engine convention, as for Felidar Sovereign), not at the instant the upkeep begins; outside this deck, any deck's AI Necropotence pays nothing while its life total is locked and a person's Necropotence in practice mode offers up to the whole life total, is refused under a life or ability lock and checks for a loss before exiling (all inert for every other deck's AI games).

### Cards changed 2026-12-08 (engine facts, after the verdict)

- **Out:** Mana Crypt, Tinker, Blightsteel Colossus and Meteor Golem moved to the Ur-Dragon deck; the plan file lost their rows (Tinker in `tutors`, Blightsteel in `pieces`, Meteor Golem in a wish and a prio row) and gained Avacyn's Pilgrim in the fast-mana priorities. **In:** Avacyn's Pilgrim, Talisman of Hierarchy, Giver of Runes and Return to Dust, all Full. Return to Dust and Giver of Runes have no plan row, so the AI rates them generically; Avacyn's Pilgrim and Talisman of Hierarchy are in the fast-mana priority row. The deck holds no banned card now, so its whole-deck waiver is removed.

### Text removed from the guide

- Format and Rule 0: the ban waiver for Mana Crypt and Tinker, and Line 5 (Tinker) with the Tinker package and the Mana Crypt references (the lines after it were renumbered).
- Strategy: "The plan retains a provisional turn-3 commander target; it has not been tuned for this partner list."
- Format and Rule 0: "Necropotence is Commander-legal in the local catalog" (the guide now says "Necropotence is Commander-legal.") and "The former Cali format remains available to pool decks in `code/data/formats.toml`; it is not this deck's format."

## Ur-Dragon

Deck document: `decklists/pool/retired/scion_dragons_retired.md` (retired 2026-12-19; the Zirda deck, later the Loot deck (`decklists/pool/retired/loot_retired.md`, retired 2026-12-30), took the `scion` slot and has its own FINDINGS in `documents/audit/retired/loot/FINDINGS.md`).

### Header row

- Retired test seat `scion_dragons_retired` (was deck key `scion`, tier T5); findings in `documents/audit/retired/scion_dragons/FINDINGS.md`, history in `decklists/CHANGELOG.md`; plan file `code/data/plans/scion_dragons_retired.toml`

### Engine status of the cards in the list (`code/scripts/cardgen find --name NAME --full`)

- **Thraximundar is Full (card code in `impls/thraximundar.rs`)** and Tiamat left the list on 2026-12-07. The plan file names Thraximundar in `bigs` and in no reanimation row, so what the AI bins or returns follows the engine's bomb-tag rule; limits L1 to L6 (accepted 2026-12-02) apply, among them that the AI's sacrifice valuation ignores the counter it gains.
- **Isshin, Two Heavens as One is Full:** attack-caused triggers of your permanents fire twice (hand tags, compiled
  triggers and hooks). The enters trigger of a token that enters attacking is not doubled, which matches the card.
- **Nibelheim Aflame is Full:** the creature-powered damage to each other creature, the flashback cost and the discard of
  the hand with the draw of four when it is cast from the graveyard.
- **Gamble is Full:** it tutors any card to hand, then discards a card at random.

### Cards changed 2026-12-08 (engine facts, after the verdict)

- **In:** Mana Crypt (Full), Tinker (Full-auto, compiled and not hand-verified, so below Full), Blightsteel Colossus (Full) and Meteor Golem (Full). **Out:** Avacyn's Pilgrim, Talisman of Hierarchy, Giver of Runes and Return to Dust (all Full). The plan file names Mana Crypt in `fastmana` and `plays` and loses Avacyn's Pilgrim from `dorks` and `plays` and Talisman of Hierarchy from `plays`; it has no row for Tinker, Blightsteel or Meteor Golem, so the AI rates them generically and whether it casts Tinker for Blightsteel is untested. Mana Crypt, Tinker, Dockside Extortionist and Emrakul are the ban waivers in `code/data/my_decks.toml` (Dockside Extortionist left the list on 2026-12-12 and the waivers are now Mana Crypt and Tinker; see "Cards changed 2026-12-12" below).

### Cards changed 2026-12-12 (engine facts, after the verdict; docs sync 2026-12-12)

- **In:** The Fire Crystal (Full), Hexing Squelcher (Approximate: ward and "can't be countered" are modelled approximately; accepted by JD 2026-11-05 for the Karn Gilded deck and carried over to the Scion deck by JD 2026-12-12) and Teeka's Dragon (Partial: body only, flying and trample modelled, rampage not; its record was generated by the export from Scryfall; accepted by JD 2026-12-12). **Out:** Dockside Extortionist, Lotho, Corrupt Shirriff and Goldspan Dragon (all Full). Dockside Extortionist is no longer a ban waiver: `allow_banned` in `code/data/my_decks.toml` is now Mana Crypt and Tinker. Recount (`code/scripts/cardgen audit --mine`, 2026-12-12): of the 100 unique cards, 5 are not Full (Partial: Dragonlord Kolaghan; Mox Tantalite; Sarkhan, Dragonsoul; Teeka's Dragon. Approximate: Hexing Squelcher) and 5 are Full-auto (Dragonspeaker Shaman; Crux of Fate; Relic of Sauron; Niv-Mizzet, the Firemind; Tinker, which `find` hides unless `--legal any` is passed because it is banned), so 10 are below Full. The plan file `code/data/plans/scion.toml` has no row for the new cards. Sim numbers are not evidence about Hexing Squelcher (Approximate) or Teeka's Dragon (Partial; rampage not modelled). `code/data/plans/scion.toml` still names Goldspan Dragon (lines 87, 149 and 153); a card that left the list has its rows skipped, so it is harmless. Accepted by JD: Hexing Squelcher's Approximate status on 2026-11-05 for the Karn Gilded deck, carried over to the Scion deck on 2026-12-12 (KG-ward, CM-squelcher in `documents/engine-limits.md`); Teeka's Dragon (Partial) on 2026-12-12 (CM-teeka).

### Clause removed from the commander section

The loop was worked by hand from the Oracle text and also appears as a combo-catalogue line; it hasn't been simulated.

## Molecule Man (Ulamog, the Infinite Gyre until 2026-12-14; key `ulamog` until 2026-12-17)

Deck document: `decklists/JD/molecule_man_eldrazi.md`.

- **Simulator:** deck key `molecule_man` (`ulamog` until 2026-12-17; tiers t4 and t5); plan file `code/data/plans/molecule_man.toml` (not written: engine work comes later); findings in `documents/audit/molecule_man/FINDINGS.md`. No sims have been run.
- **Engine status of the list (`code/scripts/cardgen audit --mine`, 2026-12-11).** Of the 84 unique cards, 26 are below Full. Approximate: Desolation Twin, Eldrazi Monument, Ur-Golem's Eye, Void Winnower. Full-auto: Ulamog's Dreadsire. Partial: Artisan of Kozilek, Conduit of Ruin, Emrakul, the Promised End, Endbringer, Eye of Ugin (land utility ignored), Forsaken Monument, It That Betrays, Kozilek, Butcher of Truth, Kozilek, the Great Distortion, Matter Reshaper, Oblivion Sower, Reality Smasher, Spawnsire of Ulamog, Thought-Knot Seer, Ulamog's Crusher, Ulamog, the Ceaseless Hunger, Ulamog, the Defiler, Ulamog, the Infinite Gyre, Warping Wail, Zhulodok, Void Gorger. Unmodeled: Mind's Eye. Most Eldrazi are body-only, so a paired sim cannot measure their cast triggers or annihilator; these are engine facts and not part of any card verdict.
- **Titan recast package (2026-12-12, list only, not simulated; `documents/audit/molecule_man/FINDINGS.md`).** The list now has 90 unique cards, 23 of them Partial, Approximate or Unmodeled (`code/scripts/cardgen audit --mine`). Incoming cards: Planar Portal, Ring of Three Wishes, Crystal Ball and Blasting Station are Full-auto (compiled from Oracle text, not hand-verified); Planetarium of Wan Shi Tong and Spawnbed Protector are Partial; Helm of Possession is Unmodeled; Sanctum of Ugin, Conduit Pylons, Crystal Grotto and Surveillance Room read Full (mana only), and Sanctum's tutor trigger is not modelled; Hidden Grotto, Altar of Dementia and Portal to Phyrexia are Full, and Zhalfirin Void reads Full (mana only); Altar of Dementia's record mills only the controller. Conduit Pylons, Crystal Grotto and Surveillance Room needed `paths_ok` overrides (`card_overrides.toml`, section `# --- ulamog-titan-recast`) because `cardgen export` refused them as cards that run through two paths, as it did for Hidden Grotto and Zhalfirin Void. That is 27 below Full counting the four Full-auto cards. Ring of Three Wishes' generated record stores its wish-counter payment as a cost the DSL rejects, so its tutor does not activate yet. Left to the engine plan, open for JD (not accepted): Planetarium's free cast, Spawnbed Protector's target and Scions, Helm of Possession, Sanctum of Ugin's tutor and the AI's use of the five tutors that find a titan or any card (Eye of Ugin, Conduit of Ruin, Sanctum of Ugin, Planar Portal, Ring of Three Wishes). Rows for the new probe gaps (Helm of Possession, Ring of Three Wishes, Sanctum of Ugin, Planetarium, possibly Blasting Station) are written after the pre-merge test run shows them. The Commander Spellbook file `code/data/spellbook/molecule_man.json` was refetched by the Mind's Eye => Phyrexian Portal PR (2026-12-12): 2 included combos, unchanged, so the guide's two infinite lines stand against the 15 new cards.
- **Open gaps (Commit C):** the cast triggers and annihilator of the Eldrazi, Eye of Ugin's cost reduction and tutor, Conduit of Ruin's reduction, Forsaken Monument's extra {C}, and Mind's Eye (which left the list on 2026-12-12; Phyrexian Portal, Unmodeled, took its place). Census and probe allow rows hold them until they are built (Mind's Eye's row was removed when it left; Phyrexian Portal has none yet); all open for JD (not accepted).
- **Mind's Eye => Phyrexian Portal (2026-12-12, list only, not simulated; docs sync 2026-12-12).** Phyrexian Portal is Unmodeled (the export's generated record leaves its {3} ability unparsed; accepted by JD 2026-12-12, CM-portal), as Mind's Eye was, so the counts hold (`code/scripts/cardgen audit --mine`, 2026-12-12: 90 unique cards, 23 not Full, plus 4 Full-auto: Blasting Station, Crystal Ball, Ring of Three Wishes, Planar Portal; 27 below Full). The `ulamog: Mind's Eye` row left `practice_trigger_probe.rs`; a row for Phyrexian Portal, if `practice_ability_probe.rs` finds one (its `activated()` filter takes the {3} ability), is written after the pre-merge test run. The AI's use of the six tutors (Eye of Ugin, Conduit of Ruin, Sanctum of Ugin, Planar Portal, Phyrexian Portal, Ring of Three Wishes) is left to the engine plan. Open for JD (not accepted): the Unmodeled status.
- **Eldrazi core PR (Full since):** Ulamog, the Infinite Gyre; Kozilek, Butcher of Truth; Ulamog's Crusher; Artisan of Kozilek; Darksteel Colossus; the generic annihilator N (tag `annihilator=N`), the graveyard-shuffle trigger (`GyShuffle`, owner-controlled, the commander passes through the graveyard first) and Darksteel/Blightsteel's shuffle replacement are modelled. Drift: Blightsteel Colossus (jin_gitaxias, scion) and Darksteel Colossus now really shuffle and no longer die (before, Blightsteel was inserted at a random index); a mill containing a Colossus moves the whole batch first. Proposed limits (none accepted; `documents/engine-limits.md`): ELD-AI, ELD-CAST (cast triggers resolve before their spell goes on the stack, engine-wide), ELD-INV (direct graveyard pushes skip the shuffle), ELD-TOK, ELD-CMD, ELD-L2, ELD-COL-616, ELD-TAX; the look-ahead still sends a Remanded, Lapsed or bounced non-commander spell to the graveyard.
- **Eldrazi Temple and Shrine of the Forsaken Gods (record says Full, mana only):** the mana restriction (Temple's {C}{C} pays only for colourless Eldrazi spells and abilities; Shrine's pays only for colourless spells and needs seven or more lands) is not modelled; the record taps for unrestricted {C}{C}. Open for JD (not accepted).
- **T3a (2026-12-11):** Ulamog's Dreadsire is Full: its ward (sacrifice a permanent with mana value 1 or greater) is modelled for a person and the AI (T2-9 fixed). Proposed limits T3-WARD-AI and T3-WARD-DSL (compiled targeted effects can still aim at a Dreadsire the AI cannot pay for, as they do for Valgavoth and Emrakul, the Exigent Doom), open for JD (not accepted).

## Lurrus (the sacrifice-loop list since 2026-12-28)

Deck document: `decklists/JD/lurrus_aristocrats.md`.

- **Simulator:** deck key `lurrus`, tiers t4 and t5; no plan file; findings in `documents/audit/lurrus/FINDINGS.md`. No sims have been run on this list.
- **Engine status of the list (2026-12-28, `code/scripts/cardgen audit --mine`).** Of the 79 unique cards, 9 are not Full. Unmodeled: Ritual of the Machine. Partial: Bontu the Glorified, Lake of the Dead, Plague Belcher (its enters trigger), Putrid Goblin (persist), The Masamune. Approximate: Jadar, Ghoulcaller of Nephalia, Syr Konrad, the Grim, Tombstone Stairwell. Open for JD (not accepted) unless `documents/engine-limits.md` records his acceptance.
- **Combos with no catalogue line:** seven included Commander Spellbook combinations, all known from the Mikaeus list (`KNOWN_GAPS` in `code/rust/crates/sim-core/tests/spellbook.rs`).
- Most cards come from the Mikaeus list: see "Mikaeus" below for their history.

## Lurrus, the old sacrifice-lock list (Thraximundar and Noctis until 2026-12-17; the test seat `lurrus_edicts_retired` since 2026-12-28)

Deck document: `decklists/pool/retired/lurrus_edicts_retired.md`.

- **Simulator:** deck key `lurrus` (tiers t3 and t4; renamed from `noctis` 2026-12-17, which was renamed from `thraximundar` 2026-12-16, a key that was also the Emet-Selch lineage's name 2026-12-03 to 12-05); plan file `code/data/plans/lurrus.toml` (win-line rows only; engine work comes later); findings in `documents/audit/lurrus/FINDINGS.md`. No sims have been run.
- **Engine status of the list (2026-12-11).** Of the 83 unique cards, 16 are below Full (after the T1 PR, where Exhume and Impulse are Full; Varragoth, Bloodsky Sire is in for Diabolic Tutor, 2026-12-11 later). Approximate: Hexing Squelcher. Full-auto: Baleful Strix, Butcher of Malakir, Chainer's Edict, Damnation, Diabolic Edict, Dictate of Erebos, Fleshbag Marauder, Grave Pact, Raise Dead, Read the Bones, Sheoldred's Edict, Stroke of Genius. Partial: Varragoth, Bloodsky Sire (body only; the boast is not built), Cornered by Black Mages (T1-L1, T1-L10: the Wizard's ping never goes on the stack; a person is not asked which opponent), Phyrexian Metamorph (T1-L7, T1-L9: a person cannot copy a cardless token or an artifact land); both open for JD (not accepted).
- **Open gaps (Commit C):** Chainer's Edict and Diabolic Edict did not ask a person for the target player or opponent (fixed by T3a, below; Cornered by Black Mages left the list on 2026-12-12); the other probe rows are listed in the census and probe allow rows. Open for JD (not accepted).
- **T2 and T3a (2026-12-11):** Baleful Strix and Damnation are Full (Damnation resolves through the shared wipe path, so it enforces "can't be regenerated"). T3a fixed T2-2 to T2-7: Chainer's Edict, Diabolic Edict, Raise Dead, Read the Bones and Stroke of Genius are Full (a person chooses the target player or the card on cast, orders the bottomed cards, and the AI pays X for Stroke and never casts it at X = 0); Sheoldred's Edict stays Full-auto until JD accepts T3-MODE-RES (its mode is chosen as it resolves). Still Full-auto with a reproduced defect (ignored tests in `tests/cards_fullauto_verify.rs`): Butcher of Malakir (T2-1), Grave Pact and Dictate of Erebos (T2-10), fixed by T3b. Proposed limits (none accepted, `documents/engine-limits.md`): T3-AI-RES, T3-ORDER, T3-MODE-RES, T3-STROKE-AI, T3-SAC-AI, T3-EDICT-EMPTY, T3-RAISE-COPY.

- **Noctis, Prince of Lucis plan and later swaps (2026-12-12, list only, not simulated; docs sync 2026-12-12).** Thraximundar left the list and Noctis, Prince of Lucis became the commander; the key stays `thraximundar` until a separate rename PR. Recount (`code/scripts/cardgen audit --mine`, 2026-12-12): of the 85 unique cards, 7 are not Full and 6 are Full-auto, so 13 are below Full. Partial: Noctis (body only: the graveyard casting and the finality counter are not modelled), Lurrus of the Dream-Den (body only: the recast is not modelled), Whip of Erebos (the engine's version returns a creature for good, with no haste and no end-step exile), Jidoor, Aristocratic Capital // Overture (the Overture half is not modelled; a sim plays a tapped Island), Varragoth, Bloodsky Sire and Phyrexian Metamorph. Approximate: Syr Konrad, the Grim. Full-auto: Warren Soultrader, Grave Pact, Dictate of Erebos, Sheoldred's Edict, Butcher of Malakir and Skullport Merchant (in for Commissar Severina Raine, Full-auto, on 2026-12-12 later). Full: Orzhov Signet (in for Wayfarer's Bauble), Lotho, Corrupt Shirriff (in for Jet Medallion), Elas il-Kor, Marionette Apprentice, Animate Dead, Skullclamp, Prairie Stream. No paired sim can measure the list: Noctis and Lurrus are body-only, so the engine cannot play the recasts it is built around. Syr Konrad, the Grim (Approximate): the ledger records JD's acceptance on 2026-12-02 (CM-konrad, LIL-L L4), given while he was in the Gix list, carried over to the Noctis list by JD 2026-12-12. Accepted by JD 2026-12-12: the Partial statuses of Noctis, Lurrus, Whip of Erebos and Jidoor (CM-noctis, CM-lurrus, CM-whip, CM-jidoor) and Skullport Merchant (Full-auto). Open for JD (not accepted): Varragoth and Phyrexian Metamorph (Partial).

## Mikaeus (retired 2026-12-28, merged into Lurrus; the test seat `mikaeus_retired`)

Deck document: `decklists/pool/retired/mikaeus_retired.md`.

- **Simulator:** deck key `mikaeus` (renamed `bontu` on 2026-12-11 later and back on 2026-12-19; `--deck bontu` is now refused) (tiers t4 and t5; no banned card since 2026-12-11 later); plan file `code/data/plans/mikaeus.toml` (not written: engine work comes later); findings in `documents/audit/mikaeus/FINDINGS.md`. No sims have been run.
- **Engine status of the list (2026-12-11).** Of the 79 unique cards, 8 are below Full (recounted after the T2 verification and the Mikaeus PRs: the list below is the authority). Approximate: Eldrazi Monument, Jadar, Ghoulcaller of Nephalia, Tombstone Stairwell. Full-auto: Pitiless Plunderer (Dark Ritual became Full in the T2 hand-verification below). Partial: The Black Gate. Full since the Mikaeus cards PR: Priest of Yawgmoth, Volrath's Stronghold (Dread Presence left the list). No record (unknown, treated as below Full): Bontu the Glorified, the commander since 2026-12-11 (later; Dread Presence left the list), and Corpse Dance (in for Snuff Out, 2026-12-11 later). Full-auto also: Infernal Tribute (in for Phyrexian Arena, 2026-12-11 later; compiled from Oracle text, not hand-verified). Feign Death became Full in the Mikaeus recursion PR. Nim Deathmantle (in for Recurring Nightmare) is Full.
- **Recurring Nightmare and Feign Death are Full (Mikaeus recursion PR):** a person activates Recurring Nightmare (target first, then the costs); the AI makes value activations and runs the Priest of Gix, Pawn of Ulamog and Ashnod's Altar loop from the combo catalogue when it kills. Proposed limits M1-L1 to M1-L14 in `documents/engine-limits.md`, none accepted. Recurring Nightmare left the Bontu deck on 2026-12-11 (later): JD no longer wants a banned card in it, and Nim Deathmantle (Full; the Priest of Gix and Ashnod's Altar loop is named in Priest's record) took its slot, so the card is in no live deck and the sim work serves the retired seats. Infernal Tribute is Full-auto (compiled from Oracle text, not hand-verified, so below Full under the project rule): hand-verifying it would check the {2}, sacrifice a nontoken permanent, draw a card ability and the AI's choice of what to feed it.
- **Marionette Apprentice => Feign Death (2026-12-12, list only; docs sync 2026-12-12).** Feign Death and Marionette Apprentice are both Full. Recount (`code/scripts/cardgen audit --mine`, 2026-12-12): of the 79 unique cards, 6 are not Full and 2 are Full-auto, so 8 are below Full. Unmodeled: Corpse Dance. Partial: Bontu the Glorified (it had no record on 2026-12-11; the audit now lists its "can't attack or block unless a creature died under your control this turn" condition as not modelled), The Black Gate (land utility ignored). Approximate: Eldrazi Monument, Jadar, Ghoulcaller of Nephalia, Tombstone Stairwell. Full-auto: Pitiless Plunderer, Infernal Tribute. Eldrazi Monument and Tombstone Stairwell (Approximate): the ledger records JD's acceptance on 2026-12-01 (CM-monument, MON-M, CM-stairwell), given for the Gix list, carried over to the Bontu list (Monument also to Ulamog) by JD 2026-12-12. Jadar, Ghoulcaller of Nephalia (a ticket, CM-jadar), The Black Gate, Bontu the Glorified, Corpse Dance, Pitiless Plunderer and Infernal Tribute: proposed, not accepted.
- **Open gaps (Commit C):** the Spellbook combos Gravecrawler + Pitiless Plunderer + Viscera Seer and + Carrion Feeder have no catalogue line; Infernal Tribute is Full-auto (not hand-verified). Bontu the Glorified (Partial since the export: its sacrifice ability is compiled; only the attack and block condition is unparsed) needs a build for that condition before the commander plays correctly. Open for JD (not accepted).
- **T2 hand-verification (2026-12-11):** Dark Ritual is Full. Pitiless Plunderer stays Full-auto: in a wipe it loses the trigger for creatures that die with it (T2-8; ignored test, proposed limit, not accepted). Grave Pact and Dictate of Erebos (if played) share T2-10.
