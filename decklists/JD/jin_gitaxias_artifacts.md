# Jin-Gitaxias, Progress Tyrant — Artifact Ramp and Infinite Mana (Bracket 4)

A blue artifact deck built on Jin-Gitaxias, Progress Tyrant: eight tutors, fast mana and cost reducers assemble an infinite colourless-mana line (Rings of Brighthearth, Power Artifact or Isochron Scepter) and a mana sink ends the game the same turn; a midrange artifact board and a spare-mana draw engine keep the deck busy when the combo stalls.

*Rebuilt on 2026-12-20 from the Karn, Legacy Reforged list (the deck key was `karn_reforged` and this file was `karn_reforged_ramp.md` until 2026-12-21, when both were renamed to `jin_gitaxias` and `jin_gitaxias_artifacts.md`; `--deck karn_reforged` is now refused). Karn, Legacy Reforged is now one of the 99.*

*Five land swaps on 2026-12-20 (later, JD's choice after a goldfish): Command Beacon => Tolaria West, Cavern of Souls => Seat of the Synod, and Buried Ruin, Mishra's Workshop and Inventors' Fair => Island. See "Mana" and "Monte Carlo evidence".*

*One more swap on 2026-12-20 (later still, JD's choice): Transmute Artifact => Muddle the Mixture. See "Monte Carlo evidence".*

---

## At a glance

> - **Commander:** Jin-Gitaxias, Progress Tyrant ({5}{U}{U}, 5/5, legendary Phyrexian Praetor). Copies your first artifact, instant or sorcery spell each turn; counters an opponent's first artifact, instant or sorcery spell each turn.
> - **Bracket:** 4 (as registered; to be re-evaluated, see "Bracket and Rule 0"), against Tiers 4 and 5. Ten Game Changers under Wizards' 2026-12-14 list: Ancient Tomb, Grim Monolith, Mana Vault, Mox Diamond, Mox Opal, Cyclonic Rift, Force of Will, Mystical Tutor, Mana Drain, The One Ring. Three two-card infinite colourless-mana lines.
> - **The plan:**
>   - **Ramp hard, turns 1-5:** 17 mana pieces and cost reducers, the Urza lands and Ancient Tomb. Sapphire Medallion takes {1} off Jin and the blue spells with generic mana in their cost.
>   - **Assemble infinite mana:** eight tutors, Urza's Saga and the transmutes of Tolaria West and Muddle the Mixture find the pieces; Jin copies the first tutor you cast each turn, so Fabricate finds two cards.
>   - **Win the same turn:** spend the mana on Walking Ballista, Rocket Launcher, Stroke of Genius or Staff of Domination draws; Jin's counter, Force of Will, Pact of Negation and Mana Drain protect the turn.
>   - **If the combo stalls, beat down:** Wurmcoil Engine, Myr Battlesphere, Blightsteel Colossus, Steel Hellkite and the equipment.
>   - **Never waste a turn:** Endless Atlas, Retrofitter Foundry, Shark Typhoon, Skullclamp, Sensei's Divining Top, Mystic Forge and The One Ring turn spare mana into cards or bodies.
> - **Wins:** infinite colourless mana into a mana sink (the ping finishers, a draw-out, or Staff of Domination drawing the library to find one); Blightsteel Colossus (one infect hit); an artifact board with equipment.
> - **Goldfish evidence (a Monte Carlo script with no opponents, not the engine):** ready to win by turn 8 in 43.5% of games (the old Karn list: 25%); Jin on the battlefield by turn 6 in 66% (Karn: 84%). See "Monte Carlo evidence".
> - ⚠️ **Weak to:**
>   - a counterspell on Jin or on the combo piece, and artifact hate (Collector Ouphe, Null Rod, Stony Silence, Vandalblast, Bane of Progress, Austere Command);
>   - Jin is a seven-mana spell that needs {U}{U}, and Karn's mana cannot pay for it (see "The commander");
>   - a slow start: Jin is on the battlefield by turn 6 in 66% of goldfish games, so the early turns rest on the rocks, the tutors and the combo, not the commander.

---

## Strategy

### The commander

**Jin-Gitaxias, Progress Tyrant** ({5}{U}{U}, 5/5, Legendary Creature — Phyrexian Praetor). *Whenever you cast an artifact, instant, or sorcery spell, copy that spell. You may choose new targets for the copy. This ability triggers only once each turn. (A copy of a permanent spell becomes a token.) Whenever an opponent casts an artifact, instant, or sorcery spell, counter that spell. This ability triggers only once each turn.*

- **The copy is the first artifact, instant or sorcery you cast each turn once Jin is on the battlefield, whatever it is:** cast Jin before the spells you want copied, then lead with the one you most want twice. A tutor (Fabricate, Reshape, Whir of Invention) finds two cards; Sol Ring or Mana Vault becomes two rocks (a copy of a permanent spell is a token); Stroke of Genius draws twice. Cast a cheap spell you do not want twice only after the one you do.
- **The counter is once each turn, for the first spell only:** an opponent's second artifact, instant or sorcery spell in that turn is not countered. Force of Will, Pact of Negation and Mana Drain cover the rest.
- **He costs {5}{U}{U}.** Sapphire Medallion makes him {4}{U}{U}. Karn, Legacy Reforged's upkeep mana ("can't be spent to cast nonartifact spells") cannot pay for him or for any blue spell, so the blue spells and Jin come from Islands, rocks and the other lands. Etherium Sculptor and Foundry Inspector discount artifact spells only, and Ugin, the Ineffable discounts colourless spells only: none of them discounts Jin.
- **If he is removed,** he can go back to the command zone and each recast costs {2} more (commander tax: rules memory, unchecked). Command Beacon and Cavern of Souls left the list on 2026-12-20: nothing puts him into your hand without the tax, and nothing makes him uncounterable (Jin's own counter and the counterspells protect him).
- **Jin is not needed to win:** the infinite lines work without him. He is the engine for turns when the combo is not assembled yet, and the protection when it is.

### The packages

- **Combo: infinite mana (12).** Rings of Brighthearth, Basalt Monolith, Grim Monolith, Voltaic Key, Galvanic Key, Everflowing Chalice, Metalworker, Staff of Domination, Isochron Scepter, Dramatic Reversal, Sculpting Steel and Power Artifact (lines in "How the deck wins").
- **Combo: finishers (3).** Walking Ballista, Stroke of Genius and Rocket Launcher.
  - **Walking Ballista** ({X}{X}; {4}: a counter; remove a counter: 1 damage to any target) turns any amount of mana into damage at instant speed.
  - **Rocket Launcher** ({4}; {2}: 1 damage to any target; destroy it at the beginning of the next end step; activate only if you have controlled it continuously since the beginning of your most recent turn): cast it a turn early, or search for it with the artifact tutors; it needs no blue mana.
  - **Stroke of Genius** ({X}{2}{U}, instant): target player draws X cards. With infinite mana, an opponent draws their library out, and Jin copies it for a second target; one more cast the same turn is not copied.
- **Tutors (8).** Fabricate, Whir of Invention, Reshape, Tezzeret the Seeker, Tezzeret, Cruel Captain, Mystical Tutor, Trinket Mage and Tribute Mage; Urza's Saga, Tolaria West and Muddle the Mixture are three more.
  - **Fabricate** ({2}{U} sorcery): any artifact card to hand.
  - **Whir of Invention** ({X}{U}{U}{U} instant, improvise): an artifact card with mana value X or less onto the battlefield; your artifacts can pay part of it.
  - **Reshape** ({X}{U}{U} sorcery): sacrifice an artifact as an additional cost; an artifact card with mana value X or less onto the battlefield.
  - **Tezzeret the Seeker** ({3}{U}{U}, loyalty 4): +1 untaps up to two artifacts; -X puts an artifact card with mana value X or less onto the battlefield.
  - **Tezzeret, Cruel Captain** ({3}, loyalty 4): -3 fetches an artifact card with mana value 1 or less to hand (Sol Ring, Mana Vault, Mox Opal, Mox Diamond, Lotus Petal, Voltaic Key, Sensei's Divining Top, Skullclamp, Retrofitter Foundry, Everflowing Chalice, Walking Ballista); 0 untaps a target artifact or creature.
  - **Trinket Mage** ({2}{U}): an artifact card with mana value 1 or less to hand. **Tribute Mage** ({2}{U}): an artifact card with mana value 2 to hand (Grim Monolith, Isochron Scepter, Umezawa's Jitte, Lightning Greaves, the 2-mana rocks, Galvanic Key, Endless Atlas, Etherium Sculptor).
  - **Mystical Tutor** ({U}, instant): an instant or sorcery card on top of the library (Dramatic Reversal, Stroke of Genius, Force of Will, Reshape).
  - **Tolaria West** (land, enters tapped, {T}: {U}; transmute {1}{U}{U}, discard it, sorcery speed): a card with mana value 0 to hand: Mox Opal, Mox Diamond, Lotus Petal, Pact of Negation, Everflowing Chalice, Walking Ballista (the library holds it at mana value 0), Ancient Tomb, Urza's Saga or an Urza land. It is a land early and a tutor late, and the transmute is an ability, not a spell, so Jin does not copy it (rules memory, unchecked).
  - **Muddle the Mixture** ({U}{U} instant): counter target instant or sorcery spell; or transmute it ({1}{U}{U}, discard it, sorcery speed): a card with mana value 2 to hand, both halves of two infinite lines (Isochron Scepter or Dramatic Reversal, Power Artifact or Grim Monolith) or any of Arcane Signet, Endless Atlas, Etherium Sculptor, Fellwar Stone, Galvanic Key, Lightning Greaves, Mind Stone, Reshape, Sapphire Medallion, Thought Vessel, Umezawa's Jitte, Cyclonic Rift and Mana Drain. The transmute is an ability, so Jin does not copy it; a cast Muddle is an instant and he copies it (rules memory, unchecked).
- **Mana and cost reducers (17).** Sol Ring, Mana Vault, Thran Dynamo, Mox Opal, Mox Diamond, Lotus Petal, Fellwar Stone, Karn, Legacy Reforged, Etherium Sculptor, Foundry Inspector, Solemn Simulacrum, Unwinding Clock, Arcane Signet, Urza, Lord High Artificer, Mind Stone, Thought Vessel and Sapphire Medallion; Basalt Monolith, Grim Monolith and Everflowing Chalice are in the combo package.
  - **Sapphire Medallion** ({2}): blue spells cost {1} less (generic mana only, rules memory, unchecked: Jin, Force of Will, Tezzeret the Seeker and the tutors with a generic part; not Ugin's Binding, which is colourless).
  - **Karn, Legacy Reforged** ({5}): at your upkeep, {C} for each artifact you control, kept until end of turn; it pays for artifact spells and abilities only (equip, Endless Atlas, Retrofitter Foundry, Isochron Scepter's {2}, the Monolith untaps, Walking Ballista's {4}). He is also a 5/5 or bigger body.
  - **Unwinding Clock** ({4}): your artifacts untap during each other player's untap step, so rocks, The One Ring and Endless Atlas work again on their turns.
  - **Mox Opal** needs three artifacts (Seat of the Synod counts); **Fellwar Stone** makes a colour an opponent's land can make; **Arcane Signet** makes blue (Jin's colour identity).
  - **Urza, Lord High Artificer** ({2}{U}{U}, 1/4 legendary creature): when he enters, a 0/0 Construct artifact token that gets +1/+1 for each artifact you control; tap an untapped artifact you control: add {U}; {5}: shuffle your library, exile the top card, and you may play it free this turn. Every artifact that makes no mana (Isochron Scepter, Skullclamp, the equipment, Retrofitter Foundry, Endless Atlas, Seat of the Synod, the Construct) becomes a blue source for Jin's {U}{U}, the blue tutors and Stroke of Genius. His mana is an ability of Urza, not of the artifact, so tapping a rock for Urza's {U} replaces its own mana that turn. He is a creature: a wipe or spot removal takes the mana with him. With infinite mana, his {5} plays the whole library free.
- **Card flow and mana sinks (10).** The One Ring, Mystic Forge, Sensei's Divining Top, Karn, Scion of Urza, Sai, Master Thopterist, Skullclamp, Ugin, the Ineffable, Endless Atlas, Retrofitter Foundry and Shark Typhoon.
  - **Endless Atlas** ({2}; {2}, {T}: draw a card; only with three or more lands with the same name: the 20 Islands).
  - **Retrofitter Foundry** ({1}): {3}: untap it; {2}, {T}: a 1/1 Servo; {1}, {T}, sacrifice a Servo: a 1/1 flying Thopter; {T}, sacrifice a Thopter: a 4/4 Construct. A sink at every mana amount, and the tokens are artifacts for Mox Opal, Karn and Reshape's sacrifice.
  - **Shark Typhoon** ({5}{U} enchantment): whenever you cast a noncreature spell, an X/X flying Shark, X the spell's mana value; or cycle it ({X}{1}{U}) for an X/X Shark at instant speed.
  - **Skullclamp** ({1}, equip {1}): +1/-1; when the equipped creature dies, draw two. A 1/1 Servo or Thopter equipped dies at once (toughness 0).
  - **The One Ring** ({4}): protection from everything until your next turn when cast; at your upkeep you lose 1 life for each burden counter; {T}: a burden counter, then draw a card for each. **Mystic Forge** lets you cast artifact and colourless spells from the top of the library ({T}, pay 1 life: exile the top card). **Sensei's Divining Top**: {1}: look at three; {T}: draw, then put Top on top.
  - **Karn, Scion of Urza** ({4}, loyalty 5): +1 reveal two, an opponent chooses one for your hand, the other is exiled with a silver counter; -1 returns a silver-counter card; -2 a Construct. **Ugin, the Ineffable** ({6}): colourless spells cost {2} less; +1 a 2/2 Spirit that returns the exiled card when it leaves; -3 destroys a coloured permanent. **Sai** ({2}{U}): a 1/1 flying Thopter for each artifact spell you cast.
- **Midrange threats (8).** Wurmcoil Engine, Myr Battlesphere, Blightsteel Colossus, Steel Hellkite, Batterskull, Umezawa's Jitte, Sword of Feast and Famine and Karn Liberated.
  - **Blightsteel Colossus** ({12}, 11/11 trample, infect, indestructible): one hit that connects kills a player (10 poison). Whir of Invention and Reshape put it in without casting it; Ugin, the Ineffable makes it cost {10}.
  - **Karn Liberated** ({7}, lands and rocks pay, not Karn's mana): +4 a card from a hand, -3 exile a permanent, -14 restart the game with the cards he exiled. After one -3 he sits at loyalty 3.
- **Interaction (7).** Force of Will, Pact of Negation, Mana Drain, Muddle the Mixture, Cyclonic Rift, Ugin's Binding and Snap.
  - **Force of Will:** pay 1 life and exile a blue card from your hand instead of paying its cost. The deck has 20 blue cards (Force of Will included), so the exile usually exists.
  - **Pact of Negation:** free; at your next upkeep pay {3}{U}{U} or lose the game. Cast it only when you can pay.
  - **Mana Drain** ({U}{U}): counter a spell; at your next main phase add {C} equal to its mana value.
  - **Muddle the Mixture** ({U}{U} instant): counter target instant or sorcery spell only (a creature, artifact, enchantment or planeswalker spell is not hit); its transmute is a tutor (see "Tutors").
  - **Cyclonic Rift** ({1}{U}): bounce a nonland permanent you don't control; overloaded ({6}{U}) it bounces each one, a one-sided reset.
  - **Ugin's Binding** ({2}{U}, devoid): bounce a nonland permanent you don't control at instant speed, and Jin copies it; whenever you cast a colourless spell with mana value 7 or more (Myr Battlesphere, Karn Liberated, Blightsteel Colossus), you may exile it from your graveyard to return each nonland permanent you don't control.
  - **Snap** ({1}{U}, instant): return target creature to its owner's hand, then untap up to two lands, so it costs no mana net. Jin copies it (the first instant each turn): the copy bounces a second creature and untaps two more lands, two mana ahead. Its mana value is 2, so Isochron Scepter can imprint it for a free bounce each turn (Jin copies the Scepter's cast copy too; not infinite, the Scepter taps). On your own creature it rebuys an enters effect (Trinket Mage, Tribute Mage, Urza's Construct) or saves Jin from removal. Mystical Tutor finds it.
- **Protection (2).** Lightning Greaves (shroud, haste, equip {0}) and Whispersilk Cloak (can't be blocked, shroud, equip {2}); both stop your own equip abilities from targeting the creature, so equip the Swords, Batterskull and Jitte first.
- **Lands (32).** 20 Islands, Mystic Sanctuary and 11 utility lands (see "Mana").

### How the deck wins

Six lines make infinite colourless mana or infinite draws, and a seventh wins without either. The mana pays Walking Ballista's counters, Rocket Launcher's {2}, Stroke of Genius's X, or the draws of Staff of Domination. Combo mana is colourless: Stroke of Genius also needs a real {U}.

- **Rings of Brighthearth + Basalt Monolith** (Commander Spellbook 4131-4235): tap the Monolith for {C}{C}{C}, pay {3} to untap it and {2} to copy that untap; the first pass needs {2} from elsewhere.
- **Power Artifact + Basalt Monolith or Grim Monolith** (two cards, arithmetic from the Oracle text): Power Artifact makes the enchanted artifact's activated abilities cost {2} less, never below one mana, so Basalt Monolith untaps for {1} (it taps for three: a net gain of two a pass) and Grim Monolith untaps for {2} (a net gain of one). Enchant the Monolith.
- **Isochron Scepter + Dramatic Reversal:** imprint Dramatic Reversal ({1}{U}, mana value 2) on the Scepter; {2}, {T}: copy it and cast the copy free, untapping every nonland permanent you control, the Scepter included. It is infinite when your untapped rocks make more than the Scepter's {2}; the engine's check wants three or more mana from rocks and creatures. The mana is colourless unless a blue source untaps too: with Urza, Lord High Artificer out, every artifact the copy untaps taps for {U} again, so the loop makes infinite blue mana (arithmetic from the Oracle text, not a Spellbook id), and his {5} then plays the library free.
- **Metalworker + Staff of Domination** (Spellbook 578-2645): Metalworker ({T}: reveal artifact cards in hand, add {C}{C} for each) must not be summoning sick; with three artifact cards in hand besides the Staff, tap it for six, pay {3} and tap the Staff to untap Metalworker and {1} to untap the Staff, a net two each pass. The Staff's {5}, {T}: draw a card also draws the library.
- **Voltaic Key + Rings of Brighthearth + Metalworker** (Spellbook 578-617-4235): with two or more artifact cards in hand and Metalworker not summoning sick (the old guide's count for Galvanic Key is three). **Voltaic or Galvanic Key + Rings + Everflowing Chalice** (Spellbook 617-4235-4563 and 3911-4235-4563): Chalice with four or more charge counters for Voltaic Key, six or more for Galvanic Key. Sculpting Steel can copy Rings of Brighthearth.
- **Sensei's Divining Top + Mystic Forge + Foundry Inspector** (Spellbook 777-985-5078): infinite card draw. It draws the library but makes no mana and has no payoff of its own: use it to find the finisher or protection, not as a kill. Etherium Sculptor discounts artifact spells like the Inspector does.
- **Blightsteel Colossus:** one infect hit kills, so a hasty or unblockable Colossus (Lightning Greaves, Whispersilk Cloak) is a one-card finish that needs no combo.

When the combo is not there, win with the board: Wurmcoil Engine, Myr Battlesphere, Steel Hellkite, Batterskull, Umezawa's Jitte, Sword of Feast and Famine, the 4/4 Constructs from Retrofitter Foundry and the Sharks from Shark Typhoon.

### Game plan

- **Turn 1-3:** a fast rock or a cheap artifact; Sol Ring, Mana Vault, Mox Opal or Mox Diamond early. Find a blue source (an Island, Mox Opal, Lotus Petal, Arcane Signet) before the blue tutors.
- **Turn 3-5:** tutors for the pieces of the closest infinite line, led by whichever spell is best copied. Sapphire Medallion, Etherium Sculptor and Foundry Inspector first if a tutor is in hand.
- **Turn 4-6:** Jin if mana is spare and the combo is not ready; hold Force of Will, Pact of Negation or Mana Drain with the combo turn.
- **Combo turn:** cast the piece that completes the line, protect it, then spend the mana on the finisher. Keep a blue mana for Stroke of Genius.
- **Every turn the combo is not there:** use the spare mana on Endless Atlas, Retrofitter Foundry, Shark Typhoon, Skullclamp, Sensei's Divining Top, Mystic Forge and The One Ring. An idle turn (four or more mana and under half spent) happens in about 12% of goldfish turns.

### Mulligans

- ✅ **Keep:** a blue source, a rock or two, and a tutor or an engine; or a combo piece with the tutor for its partner.
- ❌ **Ship:** only lands; no blue source and no way to get one (Mox Opal, Arcane Signet, Lotus Petal, Fellwar Stone, Talon Gates); only seven-drops.

### What to tutor for

- **Urza's Saga, chapter III:** an artifact with mana cost {0} or {1} onto the battlefield: Sol Ring, Mana Vault, Mox Opal, Mox Diamond, Lotus Petal, Voltaic Key, Skullclamp, Sensei's Divining Top, Retrofitter Foundry, Everflowing Chalice (no counters). Walking Ballista's cost is {X}{X}, so Saga does not find it.
- **Tezzeret, Cruel Captain, Trinket Mage:** the same cards plus Walking Ballista (the library holds it at mana value 0).
- **Fabricate:** any artifact card to hand, and Jin's copy fetches a second. **Reshape, Whir of Invention, Tezzeret the Seeker:** onto the battlefield. **Tolaria West** ({1}{U}{U}, discard, sorcery speed): any card with mana value 0 to hand (the mana-value-0 pieces above, Pact of Negation, a land). **Muddle the Mixture** ({1}{U}{U}, discard, sorcery speed): any card with mana value 2 to hand, the missing half of the Scepter line (Isochron Scepter, Dramatic Reversal) or of the Power Artifact + Grim Monolith line.
- **Academy Ruins** ({1}{U}, {T}: an artifact card from the graveyard on top of the library) rebuys a Ballista or Rings (Buried Ruin, the one-shot rebuy to hand, left on 2026-12-20). **Mystic Sanctuary** puts an instant or sorcery from the graveyard on top (enters untapped with three other Islands).
- **What to look for:** a blue source if none; the missing piece of the closest infinite line; a finisher once the line is assembled (Walking Ballista first: it needs no blue mana); protection (Force of Will, Pact, Mana Drain) when the combo is one piece away.

### Protecting the turn

- **Jin's counter** stops the first artifact, instant or sorcery an opponent casts each turn; the second goes through.
- **Force of Will, Pact of Negation, Mana Drain** counter anything; Pact needs {3}{U}{U} at your next upkeep (infinite mana pays it). Mana Drain's mana arrives at your next main phase, so it funds the turn after. **Muddle the Mixture** counters an instant or a sorcery only, for {U}{U}.
- **Cyclonic Rift** (bounce a blocker or a removal target at instant speed; overloaded, every permanent of theirs) and **Ugin's Binding** protect the board from a creature or a permanent that threatens it.
- **Against a sweeper or artifact hate:** Lightning Greaves and Whispersilk Cloak protect one creature; Ugin, the Ineffable's -3 and Cyclonic Rift answer a coloured threat. Nothing in the list stops Vandalblast overloaded or Bane of Progress, so assemble the combo before it can be cast, or hold a counter.
- **The One Ring** gives protection from everything until your next turn when cast: cast it into a table that can swing for lethal, then stop tapping it when the life loss matters.

### Common mistakes

1. Casting a tutor or a rock before Jin in the turn Jin comes down: the copy is the first artifact, instant or sorcery you cast while he is on the battlefield, so cast Jin first, then the spell you most want twice.
2. Paying for a blue spell or Jin from Karn's mana: it pays for artifact spells and abilities only.
3. Casting Pact of Negation without {3}{U}{U} for the next upkeep.
4. Casting Rocket Launcher the turn you want to use it: it must have been under your control since the beginning of your most recent turn.
5. Equipping Lightning Greaves or Whispersilk Cloak before the other equipment: their shroud stops your own equip abilities.
6. Attacking with a bare Karn, Legacy Reforged or Jin into untapped blockers while the combo is one tutor away.
7. Casting Karn Liberated with Karn's mana: he is a nonartifact spell.
8. Leaving Mana Vault tapped into your draw step at a low life total (1 damage), or tapping Ancient Tomb (2 damage) at one.

---

## Monte Carlo evidence

Goldfish runs (no opponents; one player, 10 turns, 25,000 games per list on each of two seeds), from a standalone Python script, not the engine. Absolute rates run 2-4 points low for every deck; gaps between lists are good to about 1-2 points (the two seeds agree within about 1 point on every number below, within 0.5 point on most). "Ready to win" is an infinite-mana engine on the battlefield plus a usable finisher (Walking Ballista, a Rocket Launcher held since the start of the turn, Stroke of Genius with a real {U}, or the Staff of Domination's draw with a kill card in the library or hand; the Top and Mystic Forge draw line does not count); the script was reviewed four times (Sol and Fable) before the first of these runs; the Muddle the Mixture code added for jin7 (about 40 lines and eight tests) was tested but not reviewed separately. The list in this file is **jin7**, averaged over two seeds; **jin6** is the list before the Muddle the Mixture swap of 2026-12-20 (later still: Transmute Artifact => Muddle the Mixture), and **jin4b** the list before the five land swaps:

- **Jin on the battlefield:** by turn 4 21%, turn 5 46%, turn 6 66% (jin6: 22%, 47%, 67%; jin4b: 21%, 44%, 64%; the old Karn list: 84% by turn 6).
- **Ready to win:** by turn 6 16%, turn 8 43.5%, turn 10 67% (jin6: 17%, 45%, 68%; jin4b: 18%, 47%, 71%; Karn: 6%, 25%, 48%).
- **Engine on the battlefield (infinite mana, no finisher required):** by turn 6 22%, turn 8 49.5% (jin6: 23%, 50.5%; jin4b: 24%, 52.5%).
- **Ready to win or board power 8 or more:** by turn 6 60%, by turn 8 88.5% (jin6: 60%, 88.5%; jin4b: 61%, 89%; Karn: 71% and 90%).
- **Games with a turn stuck on a blue pip (turns 1-8):** 14% (jin6: 16%; jin4b: 25%).
- **Idle turns (turns 2-8, four or more mana and under half spent):** 11.6% (jin6: 11.9%; jin4b 12.1%; Karn: 10%).
- **Tolaria West:** transmuted in 7.7% of games, mostly for Everflowing Chalice, Walking Ballista, Mox Opal and Lotus Petal (Mox Diamond next).
- **Muddle the Mixture:** transmuted in 23.2% of games (both seeds 23.3% and 23.2%). In a goldfish its counter has no target, so the script never casts it and only the transmute counts. It fetched Power Artifact in 31% of those games, Isochron Scepter 28%, Dramatic Reversal 18%, Galvanic Key 14%, Grim Monolith 8% and Etherium Sculptor 1% (the script picks the first mana value 2 card the closest line misses).
- **Transmute Artifact, in jin6:** cast in 27.5% of games (seed 21; first cast by turn 6 in 10% of games, the rest on turns 7-10), so it was a late card; it put the artifact onto the battlefield without casting it, which a transmute to hand cannot do.
- **The Muddle trade, plainly:** the swap costs about 1-2 points of wins in a goldfish (ready to win by turn 6, 8 and 10: 17 / 45 / 68% => 16 / 43.5 / 67%; both seeds agree, the turn-8 drop is 1.7 points) and Jin comes down about half a point later by turn 6 (67% => 66%); blue shortfalls improve by about two points (16% => 14%) and idle turns by about a quarter of a point. The goldfish cannot see the counter (opponents never cast anything) nor the price: Transmute Artifact is a very expensive Reserved List card that JD does not have, and JD asked for the cut for that reason.
- **The land swaps, plainly (the jin4b to jin6 step, unchanged):** the five swaps bring Jin down sooner (about 2.6 points more games with Jin out by turn 6) and cut blue shortfalls by about a third (25% to 16% of games), and they cost about 2.5 points of wins by turn 10 (71% to 68%) in a goldfish with no opponents; the loss comes from cutting Mishra's Workshop (the fastest artifact start) and Inventors' Fair (an artifact tutor), because the three-swap list that keeps them loses nothing. JD chose all five (he does not want Mishra's Workshop or Inventors' Fair in the deck). With only the three swaps that keep Workshop and Fair (jin6b: Tolaria West, Seat of the Synod, an Island for Buried Ruin), Jin by turn 6 is 65%, ready to win by turn 6, 8 and 10 is 18%, 47% and 71% (no loss), and blue shortfalls are 20%.
- **How the list got there:** a first Jin draft was 56% (commander by turn 6) and 38% (ready by turn 8); five rocks for weaker cards moved it to 66% and 43%; Power Artifact and Rocket Launcher to 46% for turn 8; five swaps for busier turns (Sapphire Medallion, Endless Atlas, Ugin's Binding, Shark Typhoon, Retrofitter Foundry) to 47% and 12.1% idle (jin4b); the five land swaps to 45% (jin6); Muddle the Mixture for Transmute Artifact to 43.5% (jin7).
- **What it leaves out:** opponents never interact; the counterspells (Muddle the Mixture's counter included), Cyclonic Rift and Ugin's Binding are never cast; Jin's counter ability is not modelled. It makes the deck look less busy than it is. The details are in `documents/audit/jin_gitaxias/FINDINGS.md`, and the script and its outputs (`mc.py`, `big7/jin4b_s21.json` ... `jin7_s22.json`) are in `code/data/saves/2026-12-20-karn-jin/` in the main checkout (untracked).

---

## Known limits of the list

- Pithing Needle left with the rebuild: the deck has no answer to an opposing activated-ability combo or a planeswalker except Cyclonic Rift, Ugin's Binding and Ugin, the Ineffable's -3 (coloured permanents only).
- Most of the tutors (Fabricate, Whir of Invention, Reshape, Tezzeret the Seeker, Mystical Tutor, Trinket Mage, Tribute Mage; Muddle the Mixture's counter and transmute) need blue mana; with no blue source in the first hand the deck's main engine is slow.
- Karn, Legacy Reforged's mana does not reach Jin or the blue spells.
- Seat of the Synod is an artifact land: Null Rod, Stony Silence and Collector Ouphe stop its mana, and Vandalblast, Bane of Progress and Austere Command destroy it with the rocks.
- The land swaps of 2026-12-20 (later) gave up Mishra's Workshop's {C}{C}{C} start and Inventors' Fair's artifact tutor, and Cavern of Souls's uncounterable Jin and Command Beacon's way to save the commander tax; Buried Ruin's one-shot rebuy is gone too (Academy Ruins stays).
- Commander Spellbook was refetched for this list (after the Jin rebuild, and again after the land swaps and after the Muddle the Mixture swap of 2026-12-20: 11 included combos, 152 almost included each time; after Coalition Relic => Urza, Lord High Artificer on 2026-12-21: 11 included, 158 almost included, and no included combo names Urza; after Kuldotha Forgemaster => Snap the same day: 11 included, 159 almost included) and every Spellbook id cited above is in the file; the lines marked "arithmetic from the Oracle text" and the Isochron Scepter line are not Spellbook combos.

---

## Mana

32 lands: 20 Island, Mystic Sanctuary, Tolaria West, Seat of the Synod, Ancient Tomb, Urza's Saga, Temple of the False God, Urza's Mine, Urza's Power Plant, Urza's Tower, Talon Gates of Madara, War Room and Academy Ruins.

- **Blue:** 23 lands make {U} on their own: 20 Islands, Mystic Sanctuary (the Island type), Tolaria West (enters tapped) and Seat of the Synod (untapped, an artifact); plus Mox Opal, Mox Diamond, Lotus Petal, Fellwar Stone, Arcane Signet and Talon Gates of Madara ({1}, {T}: any colour); with Urza, Lord High Artificer out, every untapped artifact. Before the land swaps of 2026-12-20 (later) there were 18 (17 Islands and Mystic Sanctuary), and Cavern of Souls made blue only for a creature spell of the named type.
- **Colourless:** the three Urza lands make seven mana together ({C}{C}, {C}{C}{C}, {C}{C}); Ancient Tomb ({C}{C}, 2 damage) and Temple of the False God ({C}{C} with five or more lands). Mishra's Workshop ({C}{C}{C}, artifact spells only) left in the same change.
- **Endless Atlas** needs three lands with the same name: the 20 Islands. Mystic Sanctuary's name is its own.
- **Tolaria West** enters tapped; its transmute ({1}{U}{U}, discard, sorcery speed) fetches a card with mana value 0 (see "What to tutor for"). **Seat of the Synod** is an artifact: it counts for Mox Opal's metalcraft, for Karn, Legacy Reforged's upkeep mana and as a sacrifice for Reshape, and it dies to the artifact removal named in "Known limits".
- **War Room** draws for {3} and one life (Jin's commander identity is one colour). **Urza's Saga** makes Constructs and tutors. **Academy Ruins** rebuys artifacts.
- **Mana pieces:** thirteen rocks (Sol Ring, Mana Vault, Thran Dynamo, Mox Opal, Mox Diamond, Lotus Petal, Fellwar Stone, Arcane Signet, Mind Stone, Thought Vessel, Basalt Monolith, Grim Monolith, Everflowing Chalice), Metalworker, Urza, Lord High Artificer, Solemn Simulacrum and Karn, Legacy Reforged, with Etherium Sculptor, Foundry Inspector and Sapphire Medallion as cost reducers.

---

## Bracket and Rule 0

**Bracket 4 as registered (tiers t4-t5).** JD, 2026-12-20: the 2026-12-14 Brackets update waits for its own change, so the bracket is to be re-evaluated in that later change. The Game Changers below are stated by hand under Wizards' 2026-12-14 list, as JD gave it (not checked against Wizards' page here, and the repo's Game Changer flags predate the update and flag only eight of these):

- **Ten Game Changers:** Ancient Tomb, Grim Monolith, Mana Vault, Mox Diamond and Mox Opal (the five Permanent Fast Mana cards; Mishra's Workshop, the sixth, left on 2026-12-20 (later)), Cyclonic Rift, Force of Will, Mystical Tutor, Mana Drain and The One Ring.

Tell the table before the game:

- **Three two-card infinite colourless-mana lines:** Rings of Brighthearth + Basalt Monolith; Power Artifact + Basalt Monolith or Grim Monolith; Isochron Scepter + Dramatic Reversal (with three or more mana from rocks). More with three cards (Metalworker + Staff of Domination; Voltaic or Galvanic Key + Rings + Metalworker or Everflowing Chalice).
- **How it ends the game:** Walking Ballista, Rocket Launcher, Stroke of Genius (an opponent draws out) or the Staff's draws finding one. Infinite card draw with no kill: Sensei's Divining Top + Mystic Forge + Foundry Inspector.
- **Tutors:** Fabricate, Whir of Invention, Reshape, Tezzeret the Seeker, Tezzeret, Cruel Captain, Mystical Tutor, Trinket Mage, Tribute Mage, Urza's Saga, Tolaria West (transmute for a mana value 0 card) and Muddle the Mixture (transmute for a mana value 2 card).
- **Counterspells and Jin's counter:** Force of Will, Pact of Negation, Mana Drain, Muddle the Mixture (instants and sorceries only), and Jin counters an opponent's first artifact, instant or sorcery spell each turn.
- **One-sided resets:** Cyclonic Rift overloaded and Ugin's Binding's graveyard ability bounce every nonland permanent the opponents control.
- **Restart:** Karn Liberated's -14 restarts the game with the cards he exiled. Say so before the game.
- **No extra turns, no mass land destruction.**
- **Infect:** Blightsteel Colossus (10 poison from one hit).

Re-check the official list at https://commanderbrackets.com/faq before an event.

---

## Decklist by type (100)

**Commander (1).** Jin-Gitaxias, Progress Tyrant

**Lands (32).** Academy Ruins, Ancient Tomb, Mystic Sanctuary, Seat of the Synod, Talon Gates of Madara, Temple of the False God, Tolaria West, Urza's Mine, Urza's Power Plant, Urza's Saga, Urza's Tower, War Room, 20 Island

**Artifacts (33).** Arcane Signet, Basalt Monolith, Batterskull, Endless Atlas, Everflowing Chalice, Fellwar Stone, Galvanic Key, Grim Monolith, Isochron Scepter, Lightning Greaves, Lotus Petal, Mana Vault, Mind Stone, Mox Diamond, Mox Opal, Mystic Forge, Retrofitter Foundry, Rings of Brighthearth, Rocket Launcher, Sapphire Medallion, Sculpting Steel, Sensei's Divining Top, Skullclamp, Sol Ring, Staff of Domination, Sword of Feast and Famine, The One Ring, Thought Vessel, Thran Dynamo, Umezawa's Jitte, Unwinding Clock, Voltaic Key, Whispersilk Cloak

**Planeswalkers (5).** Karn Liberated, Karn, Scion of Urza, Tezzeret the Seeker, Tezzeret, Cruel Captain, Ugin, the Ineffable

**Enchantments (2).** Power Artifact, Shark Typhoon

**Instants (11).** Cyclonic Rift, Dramatic Reversal, Force of Will, Mana Drain, Muddle the Mixture, Mystical Tutor, Pact of Negation, Snap, Stroke of Genius, Ugin's Binding, Whir of Invention

**Sorceries (2).** Fabricate, Reshape

**Creatures (14).** Blightsteel Colossus, Etherium Sculptor, Foundry Inspector, Karn, Legacy Reforged, Metalworker, Myr Battlesphere, Sai, Master Thopterist, Solemn Simulacrum, Steel Hellkite, Tribute Mage, Trinket Mage, Urza, Lord High Artificer, Walking Ballista, Wurmcoil Engine

## Import list (100)

```
1 Academy Ruins
1 Ancient Tomb
1 Arcane Signet
1 Basalt Monolith
1 Batterskull
1 Blightsteel Colossus
1 Cyclonic Rift
1 Dramatic Reversal
1 Endless Atlas
1 Etherium Sculptor
1 Everflowing Chalice
1 Fabricate
1 Fellwar Stone
1 Force of Will
1 Foundry Inspector
1 Galvanic Key
1 Grim Monolith
1 Isochron Scepter
1 Jin-Gitaxias, Progress Tyrant
1 Karn Liberated
1 Karn, Legacy Reforged
1 Karn, Scion of Urza
1 Lightning Greaves
1 Lotus Petal
1 Mana Drain
1 Mana Vault
1 Metalworker
1 Mind Stone
1 Mox Diamond
1 Mox Opal
1 Muddle the Mixture
1 Myr Battlesphere
1 Mystic Forge
1 Mystic Sanctuary
1 Mystical Tutor
1 Pact of Negation
1 Power Artifact
1 Reshape
1 Retrofitter Foundry
1 Rings of Brighthearth
1 Rocket Launcher
1 Sai, Master Thopterist
1 Sapphire Medallion
1 Sculpting Steel
1 Seat of the Synod
1 Sensei's Divining Top
1 Shark Typhoon
1 Skullclamp
1 Snap
1 Sol Ring
1 Solemn Simulacrum
1 Staff of Domination
1 Steel Hellkite
1 Stroke of Genius
1 Sword of Feast and Famine
1 Talon Gates of Madara
1 Temple of the False God
1 Tezzeret the Seeker
1 Tezzeret, Cruel Captain
1 The One Ring
1 Thought Vessel
1 Thran Dynamo
1 Tolaria West
1 Tribute Mage
1 Trinket Mage
1 Ugin's Binding
1 Ugin, the Ineffable
1 Umezawa's Jitte
1 Unwinding Clock
1 Urza's Mine
1 Urza's Power Plant
1 Urza's Saga
1 Urza's Tower
1 Urza, Lord High Artificer
1 Voltaic Key
1 Walking Ballista
1 War Room
1 Whir of Invention
1 Whispersilk Cloak
1 Wurmcoil Engine
20 Island
```
