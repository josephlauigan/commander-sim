# Garth One-Eye — Doomsday into Near-Death Experience (five colours, Bracket 4)

A five-colour Bracket 4 deck that tutors for Doomsday and Necropotence, builds a five-card pile, and wins at its own upkeep with Near-Death Experience while Teferi's Protection holds its life total at exactly 1. Garth One-Eye is the commander: a Black Lotus copy pays for the white, and Regrowth, Terror and Disenchant are instant-speed answers from the command zone.

**Status:** a proposed list. The deck is not registered in `code/data/my_decks.toml`, has no deck key, tiers or printings, and has not been simulated.

---

## At a glance

> - **Commander:** Garth One-Eye ({W}{U}{B}{R}{G}, 5/5). *{T}: Choose a card name that hasn't been chosen from among Disenchant, Braingeyser, Terror, Shivan Dragon, Regrowth, and Black Lotus. Create a copy of the card with the chosen name. You may cast the copy.*
> - **Bracket:** 4. Seventeen Game Changers, many tutors, no extra turns, no mass land destruction.
> - **The engine:** Necropotence (pays life for cards and sets life to exactly 1 at instant speed) plus Doomsday (five chosen cards on top of the library, half your life lost).
> - **The win:** Near-Death Experience. *At the beginning of your upkeep, if you have exactly 1 life, you win the game.* It is checked when the trigger goes on the stack and again when it resolves.
> - **The lock:** Teferi's Protection holds your life total until your next turn. Silence, Grand Abolisher, Voice of Victory and Teferi, Time Raveler stop opponents' responses.
> - ⚠️ **Weak to:**
>   - life gain, damage or a second effect in your upkeep while Teferi's Protection has ended (answer: Flare of Fortitude, a static lock);
>   - removal on Necropotence before Doomsday resolves (no card delivers the pile);
>   - a counterspell on Teferi's Protection after you are at 1 life (pay down only behind Silence or a static lock);
>   - a library of five or fewer cards: every draw spell kills you once Necropotence has taken the pile.

---

## Strategy

### The commander

**Garth One-Eye** ({W}{U}{B}{R}{G}, 5/5, legendary Human Wizard). Each name can be used once per Garth. A copy that is not cast ceases to exist and the name is used up.

- **Black Lotus copy:** {0}, sacrifice: three mana of one colour. Make it at the last opponent's end step before the combo turn; it stays on the battlefield as a token until used. Three {W} pays for Near-Death Experience's {W}{W}{W}.
- **Regrowth copy:** returns a countered Doomsday, Near-Death Experience or Teferi's Protection to hand.
- **Terror and Disenchant copies:** instant answers to a hate piece or a lifegain creature.
- **Braingeyser copy ({X}{U}{U}):** a backup way to draw the pile if Necropotence is gone.
- **Shivan Dragon:** not used.
- **Garth is an accelerator, not a dependency.** Without him the one-turn line costs about 11 mana instead of about 8.
- **He is a card the combo can lose:** he needs one full round untapped before his ability works. Mother of Runes, Veil of Summer, Force of Negation and the other counters protect him.
- **The command zone is safe from Doomsday.** Recasting Garth costs {2} more each time and starts a new round of summoning sickness; a new Garth has a fresh list of six names.

### The packages

- **Win and engine (6):** Near-Death Experience, Teferi's Protection, Doomsday, Necropotence, Ad Nauseam, Snuff Out.
  - **Necropotence** is required: it is the only card that sets life to exactly 1 at instant speed for any amount, and it draws the pile for life, not mana.
  - **Snuff Out** ({3}{B}, or 4 life with a Swamp) is a 5-to-1 dial and a free removal spell.
  - **Ad Nauseam** is the first cut when room is needed.
- **Protection spells (6):** Silence, Orim's Chant, Veil of Summer, Flare of Fortitude, Borne Upon a Wind, Teferi, Time Raveler.
  - **Flare of Fortitude** ({2}{W}{W}, or sacrifice a nontoken white creature; Garth is white): until end of turn your life total can't change. It covers the upkeep trigger.
  - **Borne Upon a Wind** and **Teferi, Time Raveler** let you cast Doomsday and Near-Death Experience at instant speed.
- **Counterspells (5):** Force of Will, Mana Drain, Pact of Negation, Force of Negation, Swan Song.
  - Force of Will's alternative cost is 1 life: never at 1 life, and impossible while Teferi's Protection locks your life.
  - Pact of Negation only on the combo turn: its upkeep trigger resolves under Near-Death Experience's.
- **Tutors (17):**
  - **Any card to hand:** Demonic Tutor, Grim Tutor, Diabolic Intent, Diabolic Tutor, Tainted Pact, Beseech the Mirror, Intuition, Gifts Ungiven.
  - **To the top of the library:** Vampiric Tutor, Imperial Seal, Mystical Tutor (instants), Worldly Tutor (creatures), Enlightened Tutor (artifact or enchantment), Lim-Dûl's Vault (resets the top five).
  - **Enchantments and instants:** Idyllic Tutor (an enchantment: Necropotence), Solve the Equation (an instant or sorcery: Doomsday, Teferi's Protection, Silence, Borne Upon a Wind), Merchant Scroll (a blue instant).
  - **Targets, in order:** Necropotence, Doomsday, then a static lock (Grand Abolisher, Voice of Victory, Teferi, Time Raveler). Near-Death Experience and Teferi's Protection come from the pile.
- **Draw (5):** Brainstorm, Ponder, Preordain, Sign in Blood, Night's Whisper. Brainstorm is a second pile-drawer on an instant-speed turn.
- **Mana (13):** Sol Ring, Grim Monolith, Chrome Mox, Mox Diamond, Lotus Petal, Dark Ritual, Cabal Ritual, Arcane Signet, Fellwar Stone, Mind Stone, Chromatic Lantern, Coalition Relic, Mox Amber (live while Garth is out).
- **Flash source (1):** Vedalken Orrery (makes no mana).
- **Creatures (7):** Hexing Squelcher, Grand Abolisher, Voice of Victory, Mother of Runes, Imperial Recruiter, Academy Rector, Ranger-Captain of Eos.
  - **Grand Abolisher** is the best lock: no spells and no artifact, creature or enchantment abilities from opponents during your turn.
  - **Hexing Squelcher** makes your spells uncounterable. It is the fourth or fifth protection piece, never a pile card.
  - **Academy Rector:** when it dies, exile it and put an enchantment (Necropotence or Near-Death Experience) onto the battlefield.
  - **Imperial Recruiter** and **Ranger-Captain of Eos** find the locks (Grand Abolisher, Voice of Victory, Mother of Runes).
- **Interaction (4):** Swords to Plowshares, Path to Exile, Toxic Deluge, Vindicate. Toxic Deluge also kills your own lock creatures and Garth at X of 5 or more.
- **Hate and disruption (4):** Drannith Magistrate, Aven Mindcensor, Opposition Agent, Duress.
  - **Duress** ({B}, sorcery): see an opponent's hand and take a noncreature, nonland card. Cast it before going, to learn whether a counterspell, removal or life-gain answer is waiting.
- **Recovery (1):** Yawgmoth's Will.

### How the deck wins

- **Near-Death Experience at your upkeep.** Reach exactly 1 life, cast Near-Death Experience, then Teferi's Protection with the life payments on the stack. Teferi's Protection phases your permanents out, so the enchantment is safe through the opponents' turn and phases back in before your upkeep.
- **Life arithmetic (Necropotence line).** Doomsday leaves you on floor(life / 2). Taking four cards with Necropotence costs 4 more, so you must start Doomsday at 10 life or more; from 40 you end at 20, then 16, then pay 15 more to reach 1.
- **The fall-back is fair:** Hexing Squelcher, Grand Abolisher and Voice of Victory are bodies, but the deck has no real clock.

### Game plan

- **Turns 1-2:** a rock or ritual and a cantrip or tutor; Mother of Runes if you have it.
- **Turns 3-4:** Necropotence, or tutor for it. Cast a static lock (Grand Abolisher) a turn early.
- **Turns 4-5:** Garth if the table is not hunting him; keep a counterspell up.
- **The combo turn (one turn, about 8 mana from lands and rocks, plus a flash source):**
  1. Main phase 1: Silence (if no static lock), then Doomsday ({B}{B}{B}).
  2. Pay Necropotence 4 life for the top four cards. They arrive at this turn's end step. Leave the fifth card in the library as a buffer.
  3. End step: Dark Ritual, crack Emergence Zone (or use Orrery or Borne Upon a Wind), cast Near-Death Experience (Black Lotus copy for {W}{W}{W}).
  4. Cast Teferi's Protection. Hold priority and pay Necropotence down to exactly 1. Teferi's Protection resolves and locks your life at 1.
  5. Upkeep: cast only Flare of Fortitude (sacrificing Garth) if an answer appears. Win.
- **Pile, top to bottom:** Near-Death Experience, Teferi's Protection, Dark Ritual, Flare of Fortitude, then a buffer card that is never taken.
- **Without a flash source:** Brainstorm in hand draws the pile in the main phase (about 10 mana), or a two-turn version leaves the pile in hand for a round.

### Mulligans

- ✅ **Keep:** a tutor or two and a land base with {B}, a rock or ritual, and no more than one expensive spell.
- ❌ **Ship:** no black source; a hand of Near-Death Experience and Teferi's Protection with no Doomsday or tutor; four or more cards that need {W}{W}{W}.

### What to tutor for

- **Necropotence first**, then **Doomsday**, then a **static lock**; a **flash source** (Enlightened Tutor finds Vedalken Orrery, Mystical Tutor finds Borne Upon a Wind).
- **Beseech the Mirror** bargained with the Black Lotus token or Lotus Petal casts Doomsday or Necropotence for free.
- After Doomsday the library holds five cards or fewer: Vampiric Tutor, Imperial Seal and the other top-of-library tutors only reorder the pile, and Intuition and Gifts Ungiven put pile cards in the graveyard.

### Life rules

- **At exactly 1 life, never cast:** Ad Nauseam, Night's Whisper, Sign in Blood on yourself, Vampiric Tutor, Imperial Seal, Grim Tutor, Snuff Out for 4 life, Toxic Deluge above X of 0. Never crack a fetch, pay for a shock, or pay Force of Will's life.
- **Cards that kill you from an empty library:** the cantrips and every draw spell, Mind Stone's draw, Borne Upon a Wind and Teferi's -3. Cast Borne Upon a Wind before Doomsday.
- **Pay down only with Teferi's Protection on the stack** and only behind Silence or a static lock.
- **Cast Near-Death Experience before Teferi's Protection.** Teferi's Protection phases it out.
- **Opponents' Swords to Plowshares on your creature** gives you life and breaks the win. A static lock stops it.

### Protecting the combo

- **Cheapest near-airtight package:** Grand Abolisher on the battlefield a turn early, Flare of Fortitude for the upkeep, Silence in hand as a backup.
- **Still open:** land abilities, triggered abilities and a counter aimed at Near-Death Experience's trigger.
- **If Garth dies:** recast him for {2} more, or use the 11-mana line without the Lotus.

### Common mistakes

1. Paying life down before Silence or a static lock has resolved.
2. Casting Teferi's Protection before Near-Death Experience.
3. Emptying the library with Necropotence (always leave a buffer card).
4. Casting a draw spell after Doomsday.
5. Tapping Garth for something else the turn before the combo.

---

## The 99

**Commander:** Garth One-Eye

**Win and engine (6):** Near-Death Experience, Teferi's Protection, Doomsday, Necropotence, Ad Nauseam, Snuff Out

**Protection spells (6):** Silence, Orim's Chant, Veil of Summer, Flare of Fortitude, Borne Upon a Wind, Teferi, Time Raveler

**Counterspells (5):** Force of Will, Mana Drain, Pact of Negation, Force of Negation, Swan Song

**Tutors (17):** Demonic Tutor, Vampiric Tutor, Imperial Seal, Grim Tutor, Diabolic Intent, Diabolic Tutor, Tainted Pact, Beseech the Mirror, Mystical Tutor, Worldly Tutor, Enlightened Tutor, Idyllic Tutor, Intuition, Gifts Ungiven, Solve the Equation, Merchant Scroll, Lim-Dûl's Vault

**Draw (5):** Brainstorm, Ponder, Preordain, Sign in Blood, Night's Whisper

**Mana and flash (14):** Sol Ring, Grim Monolith, Chrome Mox, Mox Diamond, Lotus Petal, Dark Ritual, Cabal Ritual, Arcane Signet, Fellwar Stone, Mind Stone, Chromatic Lantern, Coalition Relic, Mox Amber, Vedalken Orrery

**Creatures (7):** Hexing Squelcher, Grand Abolisher, Voice of Victory, Mother of Runes, Imperial Recruiter, Academy Rector, Ranger-Captain of Eos

**Interaction (4):** Swords to Plowshares, Path to Exile, Toxic Deluge, Vindicate

**Hate and disruption (4):** Drannith Magistrate, Aven Mindcensor, Opposition Agent, Duress

**Recovery (1):** Yawgmoth's Will

**Lands (30):** Emergence Zone, Command Tower, Reflecting Pool, Urborg, Tomb of Yawgmoth, Marsh Flats, Flooded Strand, Misty Rainforest, Scalding Tarn, Godless Shrine, Watery Grave, Hallowed Fountain, Sacred Foundry, Blood Crypt, Breeding Pool, Overgrown Tomb, Temple Garden, Savai Triome, Indatha Triome, Raugrin Triome, Zagoth Triome, Raffine's Tower, 3 Plains, 2 Swamp, 2 Island, 1 Mountain, 1 Forest

**Left out because they cost or gain life without a choice:** Mana Vault, the Talisman cycle, painlands, Mana Confluence, City of Brass, Phyrexian Arena, Bitterblossom, Dark Confidant, Infernal Contract, Sylvan Library (it never triggers under Necropotence), and any lifelink commander. Banned: Jeweled Lotus, Tolarian Academy, Mana Crypt, Dockside Extortionist.
