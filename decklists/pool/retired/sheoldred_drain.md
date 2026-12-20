# Sheoldred, the Apocalypse — Mono-Black Drain Combo

**Retired 2026-12-11 (JD).** The deck is dismantled in the four-deck reshuffle: the Sheoldred, the Apocalypse box became the Ulamog deck (`decklists/JD/molecule_man_eldrazi.md`) and its removal and drain cards went to the Thraximundar and Mikaeus decks (`decklists/JD/noctis_artifact_recursion.md`, `decklists/JD/mikaeus_aristocrats.md`). This guide moved here from `decklists/JD/` on 2026-12-11. The `sheoldred` key left the simulator and practice catalog the same day and stays only as a testkit seat of its card code and deck AI (`testkit::retired_decks`), seated with this guide's Import list, which is the deck's last list in `data/decks.json` order (name, identity and card order kept: the tests read it with `include_str!`, so editing or moving this file changes or breaks them). Findings: `documents/audit/retired/sheoldred/FINDINGS.md`; plan file `data/plans/sheoldred.toml` (`retired = true`).


A mono-black deck that wins by drawing cards under Sheoldred, the Apocalypse: a draw source plus a converter kills the table.

---

## At a glance

> - **Commander:** Sheoldred, the Apocalypse ({2}{B}{B}, 4/5 deathtouch)
> - **Bracket:** 4. Seven Game Changers: The One Ring, Demonic Tutor, Vampiric Tutor, Orcish Bowmasters, Grim Monolith, Imperial
>   Seal, Ancient Tomb. The Blood backup (below) is an infinite drain.
> - **The engine:** each card you draw gains you 2 life, each card an opponent draws costs them 2. A **draw source** plus a
>   **converter** (turns your life gain into opponent life loss) kills the table; Bloodletter of Aclazotz and Wound Reflection
>   double it.
> - **Draw sources:** Lich's Mastery, Peer into the Abyss, Necrologia, Memory Jar, Damnable Pact.
> - **Backup win, no Sheoldred:** Exquisite Blood or Bloodthirsty Conqueror with a Bond-type card (Sanguine Bond, Enduring Tenacity, Vito, Marauding Blight-Priest, Starscape Cleric or South Wind Avatar).
> - ⚠️ **Weak to:**
>   - Sheoldred answered in the turn the kill needs her;
>   - a counterspell on your turn (Defense Grid is the only cover; bait with a smaller spell, a creature last);
>   - a mass enchantment answer after a Lich's Mastery loop;
>   - Narset, Parter of Veils (one draw a turn: kill it, or use the Blood pair and Torment);
>   - lifegain decks (slower drain; Wound Reflection and Bloodletter make up the points);
>   - decks that kill you faster than the pieces come together.

---

## Strategy

### The commander

**Sheoldred, the Apocalypse** ({2}{B}{B}, 4/5 deathtouch): +2 life per card you draw, -2 per card an opponent draws.

- **Draws become life:** one trigger per card, even in a multi-card draw; every converter and Lich's Mastery fire on each.
- **She drains the table:** 2 per opponent in their draw step (6 a round against three), plus 2 per extra card (Temple Bell, Mikokoro, Memory Jar, Rhystic Study).
- **She is never in your opening hand:** she starts in the command zone, so no tutor finds her. Each cast from the command zone costs {2} more per previous cast from there. Bonders' Enclave counts her as power 4 or more.
- **When she dies** you choose, as she hits the graveyard, whether she goes to the command zone. The choice is final.
  - Leave her in the graveyard (or in exile with Ghostform on her) only when a return card was already on her: Kaya's Ghostform attached, or Feign Death, Undying Malice or Malakir Rebirth cast on her earlier that turn. They trigger on "dies" and return her from the graveyard, so the command zone would fizzle them. A return card still in hand does nothing.
  - Otherwise command zone, and pay the tax.
- **When to cast her:**
  - Turn 2: Sol Ring on turn 1 and two Swamps, or Dark Ritual and two Swamps.
  - Turn 3: a rock (Arcane Signet, Mind Stone, Thought Vessel, Charcoal Diamond) and three lands. Turn 4: four lands. Or a turn-2 Jet Medallion ({1} off).
  - Before any symmetric draw card. Into open removal mana, cast her anyway with a protection piece in hand: the kill needs her alive in one window, and she draws out the removal first.

### K'rrik, Son of Yawgmoth

**K'rrik, Son of Yawgmoth** ({4}{B/P}{B/P}{B/P}, 2/2, lifelink) costs {4} and 6 life whatever your lands make. For each {B} in a cost you may pay 2 life instead; each black spell you cast puts a +1/+1 counter on it.

- It is the life-to-mana converter; the deck has the life for it (Sheoldred, lifelink, Wound Reflection and the Blood cards).
- Once out, every {B} in any spell or activated ability costs 2 life instead; generic, {X} and colourless costs are not reduced. Each card's own life cost comes on top.
  - {B} cards (Vampiric Tutor, Imperial Seal, Kaya's Ghostform, Feign Death, Undying Malice, Malakir Rebirth, Dark Ritual): 2 life. Dark Ritual still makes {B}{B}{B}.
  - {1}{B}, {2}{B} and {3}{B} cards (Demonic Tutor, Night's Whisper, Infernal Grasp, Overkill, Toxic Deluge, Crypt Ghast, Deadly Rollick and the like): the generic part and 2 life.
  - {B}{B} (Grim Tutor, Diabolic Tutor, Enduring Tenacity, Sheoldred): 4 life. {B}{B}{B} (Bloodletter, Beseech the Mirror, Peer into the Abyss, Lich's Mastery, paid before it resolves): 6 life.
  - Necrologia ({3}{B}{B}): {3}, 4 life, plus X. Torment of Hailfire and Damnable Pact: {X} and 4 life, so Torment's X is 2 higher; Pact adds X more if aimed at yourself.
- **For the plan:** a 7- or 8-mana kill turn needs fewer lands (Mastery plus a starter, or Peer, a turn early), and turn 4 casts Sheoldred and a tutor together. Dark Ritual on turn 2 casts K'rrik; Sheoldred then costs {2} and 4 life on turn 3.
- **Safe to pay life** when Sheoldred is out, a lifelinker is attacking or the spell gains the life back, your life is about 25 or more, and the table has no burn, go-wide aggro, or Exquisite Blood plus a Bond.
- ⚠️ **Not safe** at low life, against a red or aggro table, with Phyrexian Arena, The One Ring, Ancient Tomb or the Black Gate already costing you and no Sheoldred out, or on a spell that can be countered (the life does not come back).
- ⚠️ **Never pay life once Lich's Mastery is out:** each point exiles a permanent or card.
- Count your lands first; pay life only for the pips mana can't cover.

### How the deck wins

Every Sheoldred kill is **a draw source times a converter**, sometimes times a doubler. The deck has several of each, so several lines; the Blood loop needs no Sheoldred. Every line leans on timing, protection pieces and redundancy (see "Protecting Sheoldred and the kill turn").

- **Starter:** anything that draws a card or gains life: Phyrexian Arena, Polluted Bonds, Gix, Night's Whisper, Temple Bell, Mind Stone, Black Market Connections, Diamond Mare, Crypt Ghast's extort, Mikokoro, Geier Reach Sanitarium, Bonders' Enclave, or your draw step with Sheoldred out. Leech Collector's Bloodletting starts the Blood loop but not Mastery: no life gained, nothing drawn.
- **Converter:** turns each life gain (or draw) of yours into opponent life loss.
  - **1-point** (each opponent loses 1 per gain): Marauding Blight-Priest; **Starscape Cleric** ({1}{B}, flying, can't block; offspring {2}{B} adds a second converter); **South Wind Avatar** ({3}{B}, deathtouch; also gains you the toughness of each other creature of yours that dies).
  - **Psychosis Crawler:** a 1-point converter that counts draws, not gains, so it works without Sheoldred's life gain and survives the pile of triggers (see "Traps").
  - **Bond-type** (target opponent loses that much, 2 per card, aimable at one opponent): Vito, Sanguine Bond, Enduring Tenacity. Against three opponents a 1-point converter deals 3 per card in all, a Bond-type 2.
- **Doubler:** **Bloodletter of Aclazotz** ({1}{B}{B}{B}, 2/4 flier) doubles each opponent life loss during your turn. **Wound Reflection** ({5}{B}) repeats, at the beginning of each end step (an opponent's too, so it doubles Sheoldred's draw-step drain), the life each opponent lost that turn. Together on your turn: six times the base.

#### Line 1: Lich's Mastery + a converter (the loop)

**Lich's Mastery** ({3}{B}{B}{B}, legendary enchantment): *Hexproof. You can't lose the game. Whenever you gain life, draw that many cards. Whenever you lose life, for each 1 life you lost, exile a permanent you control or a card from your hand or graveyard. When Lich's Mastery leaves the battlefield, you lose the game.*

- **Setup:** with Sheoldred and a converter out, cast Mastery and start it the same turn with a starter you can use at once: Temple Bell; Mind Stone's cash-in ({1}); Mikokoro or the Sanitarium ({2}); Bonders' Enclave ({3}, with her power of 4); a black spell with Diamond Mare out; Crypt Ghast's extort on any spell; Night's Whisper (its 2 life exiles 2 cards).
  - Your draw step, Phyrexian Arena or Polluted Bonds start it only a round later: use them only when no opponent can answer an enchantment (no open white mana, no Cyclonic Rift).
  - A tutor to the top is not a draw, and its life payment exiles cards.
- **The chain:** a draw gains 2, Mastery draws 2, each of those gains 2, until the library is empty (about 80 cards on turns 5 to 7). A draw from an empty library draws nothing, so she does not trigger.
- **Mandatory once started,** bounded by the library, not infinite. **The damage:** each card drawn is a converter trigger. A 1-point converter deals about the library size to each opponent, lethal to all three; a Bond-type twice the library in all, split as you choose (lethal to all three at a library of 60 or more).
- ⚠️ **Never cast Mastery before a converter is out:** the loop draws your library and kills nobody, and you lose when Mastery leaves.
- **Mana:** 6 plus a starter (0 or 1), Sheoldred and the converter cast earlier; any of 7 converters (the Crawler included). Usually turn 6 or 7, turn 5 with Crypt Ghast or fast mana.

#### Line 2: Peer into the Abyss aimed at yourself

**Peer into the Abyss** ({4}{B}{B}{B}, sorcery): target player draws half their library and loses half their life, rounding up.

- With Sheoldred and a 1-point converter out, cast it on yourself: you lose half your life first (before her gains, so you need at least 2 life), then draw about 41 cards, about 82 life and one trigger per card.
- One 1-point converter deals about 41 to each opponent: exactly lethal from 40 with a library of 80, so plan on two converters or a doubler. A Bond-type alone is about 82 in all, enough for two opponents. The Crawler is best: all its triggers exist once Peer resolves.
- Seven mana (eleven with Sheoldred the same turn), turn 6 or 7; a sorcery, so cover first.

#### Line 3: Necrologia aimed at yourself

**Necrologia** ({3}{B}{B}, instant): cast only during your end step; as an additional cost, pay X life; draw X cards.

- **The cheapest kill:** five mana at your own end step (Bloodletter doubles it; the table has used its main-phase mana). With Sheoldred and a 1-point converter out, X is at most your life minus 1 and your library: at 41 or more life, X = 40 deals 40 to each opponent. With Bloodletter, 21 life is enough.
- **With Peer:** Peer in the main phase, Necrologia at the end step for the rest of the library.
- **With Wound Reflection:** its trigger fires at the beginning of your end step, before you can cast Necrologia. Cast Necrologia with the trigger still on the stack and it repeats Necrologia's drain (doubled again with Bloodletter); if the trigger resolves first, it does not.
- ⚠️ **The X life is a cost:** countered, or Sheoldred removed in response, you sit at 1 life. Cover the counter with Defense Grid, the removal with Psychosis Crawler out (its damage does not depend on Sheoldred) or Boots or Coat on her; choose a smaller X when she is exposed.

#### Line 4: Memory Jar + a doubler + a converter

**Memory Jar** ({5}; {T}, sacrifice: each player exiles their hand and draws seven, then at the next end step discards and gets the old hand back).

- With Sheoldred out, cast and crack it the same turn, in your second main phase: each opponent loses 14, you gain 14, and your seven draws are seven converter triggers.
- Lethal with Bloodletter plus a converter (14 doubled to 28, plus 14 from the draws), or Bloodletter plus Orcish Bowmasters, or Wound Reflection in place of Bloodletter.
- ⚠️ Every opponent holds seven new cards and has priority while the pile resolves, and can kill Bloodletter or the converter: use Jar with Defense Grid out.

#### Line 5: Damnable Pact aimed at yourself (late)

**Damnable Pact** ({X}{B}{B} sorcery): target player draws X cards and loses X life.

- Aimed at yourself with Sheoldred out, each card gains 2 and the spell costs 1: X net. The X life is lost before her gains, so keep X below your life.
- The kill scales with mana: two converters and Bloodletter about 12 mana; one converter and Bloodletter about 22; one converter alone X = 40. Turn 8 or later; a dig engine before then.
- Aimed at an opponent it is one-player reach (3 per card with Sheoldred out) but hands them X cards: never with no punisher out.

#### Reach: Peer and Torment

- **Peer aimed at an opponent** (Sheoldred out): they draw about half their library at 2 life a card, plus half their life. Dead at 7 mana; one player.
- **Torment of Hailfire** ({X}{B}{B}): repeat X times, each opponent loses 3 life unless they sacrifice a nonland permanent or discard. The one finisher needing neither Sheoldred nor Blood: a late kill on Coffers and Ghast mana once boards and hands are thin. With Bloodletter each "loses 3" is 6, but the table picks permanents or cards, so it mostly strips them.

#### The backup: a Blood half + a Bond half

- **Blood halves** (an opponent loses life, you gain that much): **Exquisite Blood** ({4}{B}), **Bloodthirsty Conqueror** ({3}{B}{B}, 5/5 flying deathtouch).
- **Bond halves** (you gain life, an opponent loses life): **Sanguine Bond** ({3}{B}{B}); **Enduring Tenacity** ({2}{B}{B}, 4/3 enchantment creature); **Vito, Thorn of the Dusk Rose** ({2}{B}, 1/3); **Marauding Blight-Priest** ({2}{B}, 3/2). Starscape Cleric and South Wind Avatar fire on life gain too, so every converter except the Crawler pairs with a Blood half: 12 pairs.
- **The loop:** one of each on the battlefield. Any life gain or opponent life loss starts it: Blood gains N, Bond takes N from an opponent, Blood gains N again, until every opponent is dead. Destroy any piece while a trigger is on the stack and it stops after that trigger.
- ⚠️ **A Blood half is required:** two Bond halves don't loop, nor do two Blood halves.
- **Mana:** Blood 5, Bond 5, Tenacity 4, Vito or Blight-Priest 3, Starscape Cleric 2. Cheapest pair: a Blood half and Starscape Cleric (7).
- **Order:** a cheap Bond half early, the Blood half last, when the table is tapped low. Exquisite Blood (an enchantment) dodges creature removal and sweepers; Bloodthirsty Conqueror (a creature) dodges counters on noncreature spells and enchantment removal. Tutor here only when Sheoldred keeps being removed.

### Game plan

- **Turns 1-3:** a rock and cheap plays; Sheoldred on turn 2 to 4. Cheap converters (Starscape Cleric, Marauding Blight-Priest, Vito), Phyrexian Arena, Diamond Mare and Orcish Bowmasters fit beside her.
- **Turns 4-6:** Sheoldred first. Then protection (Defense Grid if a counterspell is likely, Swiftfoot Boots on her), a converter, the draw source. Tutors go to what the next piece needs (see "What to tutor for"). K'rrik fits once Sheoldred is out and your life is high.
- **The kill turn (5 to 7):** check the table's open mana, then take the line that fits:
  - Sheoldred and a 1-point converter out, 41 or more life, Grid or Crawler out: **Necrologia** at your end step.
  - Sheoldred and a converter out, six mana, a starter: **Lich's Mastery**.
  - Seven mana: **Peer into the Abyss** on yourself.
  - Table tapped low, Jar, a doubler and a converter: **Memory Jar**.
  - Sheoldred keeps dying: the **Blood pair**.
- **Go** when the table is tapped low or holds one answer at most, when the kill is two pieces and you have both, or when someone else is about to win.
- **Hold** the symmetric draw cards (Temple Bell, Memory Jar, Mikokoro, Geier Reach Sanitarium) until Sheoldred is out.

#### Draw engines and starters

- **Phyrexian Arena** ({1}{B}{B}): at your upkeep, draw and lose 1 life. **The One Ring** ({4}): {T}: add a burden counter and draw a card per counter, for 1 life per counter each upkeep.
- **Temple Bell**, **Mikokoro, Center of the Sea**, **Geier Reach Sanitarium:** each player draws, at will. Use them at an opponent's end step (on your turn with Bloodletter out: 4 per card to them); with Sheoldred out each opponent loses 2 per card.
- **Black Market Connections** (each mode chosen: Treasure 1 life, a card 2, a 3/2 body 3), **Diamond Mare** (1 life per spell of the chosen colour), **Mind Stone** (cash in for a card), Night's Whisper, Leech Collector // Bloodletting.
- **Thought Vessel:** no maximum hand size, so a big hand from Jar, Peer or Necrologia is kept.

#### Extra drain pieces

- **Orcish Bowmasters** ({1}{B}, flash): 1 damage and an Orc Army counter for each opponent draw except the first in their draw step; each card they draw under Sheoldred costs them 3. The Army is edict, Beseech and Diabolic Intent fodder.
- **Polluted Bonds** ({3}{B}{B}): each opposing land drop costs that player 2 and gains you 2 (4 with Wound Reflection). A starter for both loops, but only on their turns, where Grid gives no cover.
- **Dread Presence** ({3}{B}, 3/3): whenever a Swamp enters under your control, draw a card and lose 1 life (a Sheoldred draw), or 2 damage to any target and you gain 2. Aimed at an opponent, the damage is life loss for a Blood half and life gain for a Bond half, so either starts the loop from a land drop. 26 Swamps (every land with Urborg) trigger it. ⚠️ Never aim the damage at yourself.
- **Gix, Yawgmoth Praetor** ({1}{B}{B}): your creature's combat damage to an opponent lets you pay 1 life and draw. The deck rarely attacks (Starscape Cleric, Bloodletter and Bloodthirsty Conqueror fly; The Black Gate gives unblockable) and the trigger is symmetric: a 3-mana body.

#### Remove threats

**Toxic Deluge** ({2}{B}, sorcery): pay X life, all creatures get -X/-X until end of turn. The only sweeper, and it hits your creatures too: X = 4 kills everything with toughness 4 or less (Crypt Ghast, K'rrik, the converters) and leaves Sheoldred a 0/1.

#### Ramp

- **Rocks:** Sol Ring ({C}{C}); Arcane Signet and Charcoal Diamond (enters tapped) make {B}; Mind Stone, Thought Vessel; **Jet Medallion** (black spells cost {1} less, generic part only); **Grim Monolith** ({2}, taps for {C}{C}{C}, doesn't untap; {4}: untap it).
- **Bursts:** Lotus Petal, Dark Ritual and the Treasure from Black Market Connections (Sheoldred a turn early, or the last mana of the kill turn).
- **Priest of Yawgmoth** ({1}{B}, 1/2; {T}, sacrifice an artifact: add {B} equal to its mana value) turns a spare rock into a burst: tap Mind Stone or Grim Monolith for its mana first, then sacrifice it for {B}{B}; The One Ring gives {B}{B}{B}{B}, Memory Jar {B}{B}{B}{B}{B} (not drawn from). It needs a turn on the battlefield. Do not sacrifice a nontoken artifact while an opponent controls Tergrid: it takes the card.
- **Crypt Ghast** ({3}{B}, extort; an extra {B} per Swamp tapped) doubles the Swamps; **Cabal Coffers** is the late-game ramp; **Urborg, Tomb of Yawgmoth** makes every land a Swamp, so both count every land and Snuff Out is always cheap.
- **Ancient Tomb** ({T}: {C}{C}, 2 damage to you) is fast mana for a Mastery or Peer turn. The kill turn needs 7 to 8 mana: count the bursts before you cast Sheoldred.

### Mulligans

The first mulligan is free (see two 7-card hands), then London.

- **6 or 5 cards:** keep with 2-4 lands including a {B} source and two plays costing 3 or less. **4 cards:** keep.
- **Count turn 3-4 mana:** three lands plus a rock is Sheoldred on turn 3; four lands, turn 4. A hand of only 5-7 mana spells (Peer into the Abyss, Lich's Mastery, Wound Reflection) is a ship; K'rrik counts as a 4-mana spell.
- **Bottom first:** lands past the fourth, Peer, Memory Jar, Wound Reflection. Keep rocks, Dark Ritual, tutors and cheap converters. Temple Bell and Memory Jar are no reason to keep.
- ✅ **Keep:** Swamp, Swamp, Sol Ring, Starscape Cleric, Night's Whisper, Orcish Bowmasters, Phyrexian Arena (Sheoldred on turn 2).
- ✅ **Keep:** Swamp x3, Arcane Signet, Demonic Tutor, Marauding Blight-Priest, Lich's Mastery (Sheoldred turn 3).
- ✅ **Keep (close):** Swamp, Swamp, Mind Stone, Dark Ritual, Orcish Bowmasters, Vito, Necrologia (Dark Ritual and two Swamps cast Sheoldred on turn 2; Mind Stone and Ritual do it on turn 3 with no third land).
- ✅ **Keep:** Swamp x3, Sol Ring, Vampiric Tutor, Starscape Cleric, Defense Grid (Sheoldred turn 3, Grid as cover).
- ❌ **Ship:** Swamp, Cabal Coffers, Geier Reach Sanitarium, Bonders' Enclave, Peer into the Abyss, Wound Reflection, Lich's Mastery: one {B} source, no play before turn 5.
- ❌ **Ship:** Swamp x5, Mikokoro, Center of the Sea, Peer into the Abyss: six lands, one 7-mana spell.
- ❌ **Ship:** Swamp, Swamp, Polluted Bonds, Wound Reflection, Peer into the Abyss, Lich's Mastery, Beseech the Mirror: two lands, no rock, every spell 4 or more.

### What to tutor for

Ten cards find cards, each any card in the deck, K'rrik included. Name the card you will cast next and check its mana is there this turn or the next: a tutor that leaves none, with removal on the table, gives the table a turn to answer you.

- Cards that go **to hand** are not draws: Sheoldred gains you nothing. Cards put **on top** (Vampiric Tutor, Imperial Seal, Cruel Tutor) are taken by a draw, 2 life with Sheoldred out.
- **Demonic Tutor** ({1}{B}, hand, sorcery, Game Changer): the cheapest clean tutor; chain into the found card the same turn.
- **Vampiric Tutor** ({B}, top, instant, Game Changer): 2 life; cast it at an opponent's end step so the draw step takes the card. **Imperial Seal** ({B}, top, sorcery, Game Changer) and **Cruel Tutor** ({2}{B}, top, sorcery): 2 life each.
- **Diabolic Tutor** ({2}{B}{B}, hand, sorcery): on turn 4 it competes with Sheoldred for mana; best from turn 6.
- **Grim Tutor** ({1}{B}{B}, hand, sorcery): 3 life, none back. Skip it at low life, without Sheoldred out, and against Exquisite Blood plus Sanguine Bond or Vito.
- **Diabolic Intent** ({1}{B}, hand, sorcery): sacrifice a creature (the Orc Army, a Cleric's offspring token, a cheap body), never Sheoldred.
- **Wishclaw Talisman** ({1}{B}, then {1} and {T} per use, hand, your turn only): no life; three uses, but an opponent gains control after each use. Use it only when the card wins the game.
- **Beseech the Mirror** ({1}{B}{B}{B}): sacrifice an artifact, enchantment or token (bargain) and the found card is cast free if its mana value is 4 or less (Bloodletter, Cleric, Avatar, Grid, Mithril Coat).
- **Profane Tutor** ({1}{B} to suspend 2, hand, sorcery, cast free as the last counter comes off): no life, two mana, arrives two of your upkeeps later.

#### Priority by board

- **Sheoldred out, no converter:** the cheapest converter (Starscape Cleric, 2), or Lich's Mastery if you hold one. With a converter out too: the line in "The kill turn".
- **A kill piece in hand and a counterspell likely:** Defense Grid first; then a converter before a second protection piece.
- **Sheoldred not yet cast, no way to get there:** Sol Ring, Dark Ritual, Arcane Signet or Mind Stone.
- **Sheoldred removed twice, or a creature-removal-heavy table:** the Blood pair. **A creature wipe likely** (Damn, Toxic Deluge, Farewell shown): hold creatures in hand; find Sanguine Bond, Exquisite Blood, Wound Reflection or Mastery.
- **Opposition Agent out:** do not tutor; kill the Agent. **Tergrid or Liliana of the Veil out:** cast the found card the same turn.
- **Life 15 or less:** only tutors that cost no life (Demonic, Diabolic, Beseech, Intent, Profane).
- **K'rrik:** on turn 4 to 6 with 5 to 6 mana sources, two or more black spells in hand with three or more {B} pips, life 25 or more, and Sheoldred or a lifelinker available. Not when you already have the kill mana (Coffers, Ghast, Tomb), at low life, or against a red or aggro table.

### Protecting Sheoldred and the kill turn

Every main line needs Sheoldred to survive one window. A protection piece shows up by turn 6 in about three games in five, Defense Grid in about one in eight (a tutor finds it most of the time).

- **A counterspell on the kill spell** (Counterspell, Force of Will, Fierce Guardianship, Swan Song): **Defense Grid** ({2} artifact), each spell costs {3} more except during its controller's turn.
  - Not a hard stop (spare mana still counters), and it taxes your own instants on their turns (Feign Death, Malakir Rebirth, Snuff Out, Mithril Coat).
  - Cast it before the kill turn, not with the kill.
- **Targeted removal** (Swords to Plowshares, Path to Exile, Go for the Throat, Terminate):
  - **Swiftfoot Boots** (hexproof, equip {1}, sorcery speed: equip as soon as she lands) or **Mithril Coat** (flash; legendary creature only; stops destroy and lethal damage, not exile, bounce, -X/-X or sacrifice).
  - Or return her with **Kaya's Ghostform** (on her first), **Feign Death**, **Undying Malice** or **Malakir Rebirth** (instants; she returns tapped, with a +1/+1 counter for Feign Death and Undying Malice). They also cover -X/-X and sacrifice; Ghostform also exile. Nothing stops bounce.
- **Edicts** (Sheoldred's Edict, Plaguecrafter, Liliana of the Veil): keep tokens and cheap bodies out (the Orc Army, a Cleric's offspring token, Diamond Mare, Leech Collector, Marauding Blight-Priest), plus a cheap nontoken creature for Sheoldred's Edict. A return card in response saves her.
- **Wipes** (Damn, Toxic Deluge, Blasphemous Act, Innocent Blood): don't overextend while she is your only engine. Mastery, Wound Reflection, Polluted Bonds, Arena, Exquisite Blood and Sanguine Bond survive; the return cards also answer one.
- **Exile, bounce, Farewell, Cyclonic Rift:** Ghostform answers exile and Farewell; otherwise recast her, with the Blood pair, Torment or Jar as a second line.
- **A mass enchantment answer** (Farewell, Austere Command, Ruinous Ultimatum, overloaded Cyclonic Rift) after a Mastery loop: you lose when Mastery leaves, so cast it only when the loop kills the table that turn.
- **Steal (New Blood) or an Elk (Oko):** kill the thief (Infernal Grasp, Overkill) or the Elk, and recast her.
- **The One Ring** ({4}, indestructible) gives you (not her) protection from everything until your next turn: a good turn to cast a draw engine.

> **For the kill turn**
>
> - Cast it when the blue and white players are tapped low (Yuriko, Chulane, Atraxa, Aurelia), with Grid out a turn before.
> - Cheap pieces first, the life-cost piece (Necrologia) last, with the cover out. Keep a second line ready.

### Interaction on opponents' turns

The instant-speed answers; everything else is a sorcery. With Defense Grid out each costs {3} more on their turn.

- **Infernal Grasp** ({1}{B}, 2 life): a combo creature (Krenko, Yuriko, Korvold) or an attacker. **Go for the Throat** (nonartifact) and **Bitter Triumph** (creature or planeswalker; discard or 3 life). **Overkill** ({2}{B}): the biggest threat, or a regenerating or indestructible creature (it shrinks); not hexproof.
- **Snuff Out** ({3}{B}, or 4 life with a Swamp): a nonblack creature with no mana on a tapped-out turn. **Deadly Rollick** ({3}{B}, free while you control a commander): exile a creature, so with Sheoldred out hold it on a tapped-out turn.
- **Orcish Bowmasters** in response to an extra draw or at their end step; **Vampiric Tutor** at their end step; **Dark Ritual** or Lotus Petal to pay for an instant; **Necrologia** is the kill.
- ⚠️ **Don't fight what you can't answer:** no artifact removal, no counterspell. Feed the Swarm is the only enchantment answer; against Aluren, Intruder Alarm and Smothering Tithe, kill the creatures that use them too.

### After a stopped attempt

- **Sheoldred destroyed, exiled or bounced, or a wipe:** recast her (see "The commander" for the return-card rule). Arena, Torment, Polluted Bonds and the Blood pair carry the damage meanwhile; hold the symmetric draw cards. After a wipe, rebuild with Vito, Blight-Priest and Orcish Bowmasters first.
- **A Blood half, Bond half or Enduring Tenacity answered:** tutor for the missing piece. Vito and Marauding Blight-Priest are the cheapest Bond halves (3 mana); Tenacity is the cheapest that creature removal only delays (4 mana; it returns as an enchantment). Cast a Blood half last, once the table is tapped.
- **A converter removed:** play another, the Crawler first.
- **Peer or Necrologia countered:** the life is paid. Rebuild with the second line and keep Defense Grid out; wait until the table is tapped out to cast Peer.
- **Graveyard hate (Bojuka Bog, Voidwalker, Farewell):** hard-cast; recast Sheoldred from the command zone.
- **K'rrik answered:** costs already paid stay paid; recount your mana and recast it for {4} and 6 life if your life allows.
- **Life too low:** see "Life management"; draw with Sheoldred first.

### Life management

- **No payback:** Malakir Rebirth 2; Grim Tutor 3 (to hand, not drawn); The Black Gate 3 to enter untapped; Ancient Tomb 2 per tap; Toxic Deluge X.
- **Repaid by a draw** (2 per card with Sheoldred): Arena, The One Ring, Imperial Seal, Cruel Tutor, Vampiric Tutor, Black Market Connections, Gix, Pact, Necrologia, Peer. K'rrik: its lifelink, the Blood cards and her draws.
- **Life sources:** Sheoldred, Polluted Bonds, Diamond Mare, South Wind Avatar, Crypt Ghast's extort, K'rrik's lifelink, Exquisite Blood and Bloodthirsty Conqueror (the life the table loses), Vito's {3}{B}{B} (lifelink for your creatures).
- **Rules of thumb:** without Sheoldred, stop The One Ring, Pact aimed at you, Grim Tutor, Vampiric Tutor and the other life-cost tutors, and keep your life well above what the table can swing in a round. Against Edgar's loop pieces, pay no life at all. With K'rrik out, add up the turn's life before the first spell and leave at least 15 unless the turn wins.

### Traps

- ⚠️ **Mastery with the life-paying lines:** under Mastery every point of life lost exiles a permanent or card. Necrologia, Peer, Pact, Grim Tutor, K'rrik's life, Ancient Tomb and The Black Gate (let it enter tapped) eat your own cards: use only the free loop.
- ⚠️ **Converters and Bloodletter must be on the battlefield as each Sheoldred trigger resolves:** opponents get priority with the pile on the stack, so removal mid-pile cuts the rest of the damage. The Crawler's triggers all exist once the draw resolves.
- ⚠️ **Self-loss comes before her gains:** self-Peer at 1 life kills you, and a self-aimed Pact or Necrologia needs life above X. X greater than your library makes you lose (without Mastery).
- ⚠️ **Bloodletter doubles only on your turn,** so Necrologia at your end step is doubled and Bonds on an opponent's land drop is not.

### Common mistakes

- Playing a symmetric draw card before Sheoldred is out, or tapping out for the engines while she is your only engine against removal or a wipe (Boots first).
- Sacrificing or discarding a nontoken permanent while Tergrid is out (Mind Stone, Memory Jar, the Sanitarium), or ending the turn with 8 cards.
- Casting Toxic Deluge for an X that kills Sheoldred (5 or more) or the creatures the plan needs.
- Sending Sheoldred to the command zone when a return card is on her, or leaving her in the graveyard with only a return card in hand.

---

## Mana

35 land slots: 34 lands (26 Swamps, Urborg, Tomb of Yawgmoth, The Black Gate, Cabal Coffers, Ancient Tomb, Boseiju, Who Shelters All, Bonders' Enclave, Mikokoro, Center of the Sea and Geier Reach Sanitarium) and Malakir Rebirth // Malakir Mire (an instant that returns a creature, or a land that enters tapped and taps for {B}).

- **{B} sources:** 29 lands tap directly for {B} (26 Swamps, Urborg, The Black Gate, Malakir Mire; 30 counting Coffers once it has {2}). With Urborg every land is a Swamp, so Coffers and Crypt Ghast count all of them.
- **{C} lands:** Ancient Tomb, Boseiju and the three utility lands.
- **Ramp:** thirteen cards (see "Ramp" in "Game plan"); four are kill-turn bursts (Grim Monolith, Lotus Petal, Dark Ritual, Priest of Yawgmoth).

### Land utility

- **Snuff Out:** cannot target a black creature or a planeswalker; the 4 life needs a Swamp (every land with Urborg out).
- **The Black Gate:** taps for {B}, enters tapped unless you pay 3 life, and can make a creature unblockable by the chosen player with the most (or tied-most) life.
- **Boseiju, Who Shelters All:** enters tapped, 2 life per {C} tap. An instant or sorcery cast with that mana can't be countered: it protects a tutor or Toxic Deluge.

---

## Decklist by type (100)

**Commander (1).** Sheoldred, the Apocalypse

**Lands (34).** Ancient Tomb, Bonders' Enclave, Boseiju Who Shelters All, Cabal Coffers, Geier Reach Sanitarium, Mikokoro Center of the Sea, The Black Gate, Urborg Tomb of Yawgmoth, 26 Swamp

**Creatures (16).** Bloodletter of Aclazotz, Bloodthirsty Conqueror, Crypt Ghast, Diamond Mare, Dread Presence, Enduring Tenacity, Gix Yawgmoth Praetor, K'rrik Son of Yawgmoth, Leech Collector // Bloodletting, Marauding Blight-Priest, Orcish Bowmasters, Priest of Yawgmoth, Psychosis Crawler, South Wind Avatar, Starscape Cleric, Vito Thorn of the Dusk Rose

**Enchantments (8).** Black Market Connections, Exquisite Blood, Kaya's Ghostform, Lich's Mastery, Phyrexian Arena, Polluted Bonds, Sanguine Bond, Wound Reflection

**Artifacts (15).** Arcane Signet, Charcoal Diamond, Defense Grid, Grim Monolith, Jet Medallion, Lotus Petal, Memory Jar, Mind Stone, Mithril Coat, Sol Ring, Swiftfoot Boots, Temple Bell, The One Ring, Thought Vessel, Wishclaw Talisman

**Sorceries (14).** Beseech the Mirror, Cruel Tutor, Damnable Pact, Demonic Tutor, Diabolic Intent, Diabolic Tutor, Feed the Swarm, Grim Tutor, Imperial Seal, Night's Whisper, Peer into the Abyss, Profane Tutor, Torment of Hailfire, Toxic Deluge

**Instants (12).** Bitter Triumph, Dark Ritual, Deadly Rollick, Feign Death, Go for the Throat, Infernal Grasp, Malakir Rebirth // Malakir Mire, Necrologia, Overkill, Snuff Out, Undying Malice, Vampiric Tutor

## Import list (100)

```
1 Ancient Tomb
1 Arcane Signet
1 Beseech the Mirror
1 Bitter Triumph
1 Black Market Connections
1 Bloodletter of Aclazotz
1 Bloodthirsty Conqueror
1 Bonders' Enclave
1 Boseiju, Who Shelters All
1 Cabal Coffers
1 Charcoal Diamond
1 Cruel Tutor
1 Crypt Ghast
1 Damnable Pact
1 Dark Ritual
1 Deadly Rollick
1 Defense Grid
1 Demonic Tutor
1 Diabolic Intent
1 Diabolic Tutor
1 Diamond Mare
1 Dread Presence
1 Enduring Tenacity
1 Exquisite Blood
1 Feed the Swarm
1 Feign Death
1 Geier Reach Sanitarium
1 Gix, Yawgmoth Praetor
1 Go for the Throat
1 Grim Monolith
1 Grim Tutor
1 Imperial Seal
1 Infernal Grasp
1 Jet Medallion
1 K'rrik, Son of Yawgmoth
1 Kaya's Ghostform
1 Leech Collector // Bloodletting
1 Lich's Mastery
1 Lotus Petal
1 Malakir Rebirth // Malakir Mire
1 Marauding Blight-Priest
1 Memory Jar
1 Mikokoro, Center of the Sea
1 Mind Stone
1 Mithril Coat
1 Necrologia
1 Night's Whisper
1 Orcish Bowmasters
1 Overkill
1 Peer into the Abyss
1 Phyrexian Arena
1 Polluted Bonds
1 Priest of Yawgmoth
1 Profane Tutor
1 Psychosis Crawler
1 Sanguine Bond
1 Sheoldred, the Apocalypse
1 Snuff Out
1 Sol Ring
1 South Wind Avatar
1 Starscape Cleric
26 Swamp
1 Swiftfoot Boots
1 Temple Bell
1 The Black Gate
1 The One Ring
1 Thought Vessel
1 Torment of Hailfire
1 Toxic Deluge
1 Undying Malice
1 Urborg, Tomb of Yawgmoth
1 Vampiric Tutor
1 Vito, Thorn of the Dusk Rose
1 Wishclaw Talisman
1 Wound Reflection
```
