# Garth One-Eye (key `garth`): findings (living file)

The deck's living list of strengths and weaknesses and what was tested.

**List:** `decklists/JD/arzakon_doomsday.md`, registered 2026-12-14 (JD's design; the guide is in PR #533). Commander: Arzakon (Garth One-Eye until 2026-12-14, now in the 99). Tiers t4 and t5 (JD's choice of the Bracket 4 tiers, 2026-12-14).

## Plan (what the deck is meant to do)
- **Engine:** tutors (16) find Necropotence and Doomsday; Doomsday builds a five-card pile; Necropotence draws it and sets life to exactly 1 at instant speed.
- **Win:** Near-Death Experience at the next upkeep, with Teferi's Protection holding the life total at 1 and Silence or a static lock (Grand Abolisher, Voice of Victory, Teferi, Time Raveler) stopping responses; Flare of Fortitude covers the upkeep. Arzakon's Black Lotus token (−3, the turn he lands) pays the {W}{W}{W}.
- **Rule 0:** the guide's "Bracket and Rule 0" names the single win line and tells the table it is a combo deck.

## Strengths and weaknesses
Not measured (no sim has run on this list). Nothing here is a finding yet.

## 2026-12-14: registered (JD's design; list only, not simulated)
- **Why:** JD wanted a Doomsday deck that avoids the common Thassa's Oracle / Laboratory Maniac blue piles, with very high tutor density; Garth One-Eye was chosen over a Lotho (W/B) and an Esper (Aminatou, Veil Piercer) build because it is the most unusual. Opus reviewed the draft and the swaps (Lim-Dûl's Vault, Solve the Equation, Merchant Scroll, Reflecting Pool, Raffine's Tower, Urborg in; Defense Grid left out because it taxes the deck's own end-step plays).
- **Counts (commander counted in the 100):** lands 30, creatures 11, planeswalkers 1, artifacts 12, enchantments 2, instants 26, sorceries 18; tutors 17; Game Changers 17; no banned card, no `allow_banned` waiver.
- **Ownership:** every card recorded `proxy`, PROVISIONAL (JD has not said which he owns); no printing lines; the deck is not confirmed in `ownership.toml`.
- **Engine facts (after the verdict; not a reason for or against):** Garth One-Eye and Near-Death Experience are Full; Teferi's Protection (JD's waiver, 2026-11-24), Flare of Fortitude, Hexing Squelcher and Academy Rector are Approximate; Vedalken Orrery is Unmodeled; Enlightened Tutor, Idyllic Tutor, Merchant Scroll and Vindicate are Full-auto. Garth's copies are cast in a main phase only (Oracle allows any time), and the AI has no Garth pile line, so a paired or goldfish sim measures assembly and mana, not the combo turn. Below-Full cards go to JD in one list; none is accepted yet.
- **Spellbook (Rule 0):** `code/data/spellbook/garth.json` fetched 2026-12-14 with `code/scripts/spellbook-fetch.sh garth` (JD said yes to sending the deck list to Commander Spellbook): 3 included combos (Near-Death Experience with Necropotence: win at the beginning of your next upkeep; Ad Nauseam with Teferi's Protection and with Flare of Fortitude: infinite card draw), 73 near-misses.
- **KB:** `cardgen find --name NAME --full` for every card in the list; `cardgen audit --cards` on the 91 non-basic cards.

## 2026-12-14 (later): Arzakon commander, Garth One-Eye in the 99, a protection and recovery package (JD's choices; list only, not simulated)
- **Why:** each Garth tap needs a full turn after he arrives, so his six copies pay off only in a slow game; Arzakon makes the Black Lotus at once, and an ability cannot be countered. A paper estimate (the coordinator's own Python model, not the engine; no mulligans or tutors) put a turn-3 Garth at about 2% and turn 5 at about 27 to 35%, and Arzakon costs the same five colours, so the cast turn is equal; the difference is the extra turn Garth needs before his first tap.
- **Out => In:** Drannith Magistrate, Aven Mindcensor, Opposition Agent, Toxic Deluge, Merchant Scroll, Sign in Blood => Conqueror's Flail, Flusterstorm, Dovin's Veto, Regrowth, Disenchant, Garth One-Eye; commander Garth One-Eye => Arzakon. JD approved "all the cuts" on 2026-12-14. A package change; the jobs lost and gained are in `decklists/CHANGELOG.md`.
- **Why these cards (rules read, not simulated):** Conqueror's Flail stays attached through Teferi's Protection (702.26g, 702.26h, Gatherer ruling on Teferi's Protection), as Grand Abolisher, Voice of Victory and Teferi, Time Raveler also phase back in; it is a lock piece that is not a creature and re-equips if its carrier dies; it stops spells only, and no ruling covers free spells (a free spell is still cast). Flusterstorm's storm copies are put on the stack, not cast. Dovin's Veto cannot be countered. Regrowth overlaps Yawgmoth's Will but is cheaper and not black. Disenchant answers a hate artifact or enchantment at instant speed.
- **Counts (commander counted in the 100):** lands 30, creatures 8 including Garth, planeswalkers 2, artifacts 13, enchantments 2, instants 29, sorceries 16; tutors 16; counterspells 7; Game Changers 15.
- **Ownership:** Arzakon is `have` (mbc 33, moved from the Scion deck); the rest stay `proxy`, PROVISIONAL.
- **Engine facts (after the verdict; not a reason for or against):** Arzakon, Garth One-Eye, Conqueror's Flail, Flusterstorm, Dovin's Veto, Regrowth and Disenchant are Full; the earlier below-Full list (Teferi's Protection, Flare of Fortitude, Hexing Squelcher, Academy Rector Approximate; Vedalken Orrery Unmodeled; Enlightened Tutor, Idyllic Tutor, Vindicate Full-auto) is unchanged apart from Merchant Scroll, which left. The engine casts Garth's copies in a main phase only and has no Garth pile line; the Arzakon line (the −3 Lotus, then the pile) is a sorcery-speed plan the engine can run, but a sim measures assembly and mana only.
- **KB:** `cardgen find --name NAME --full` for Arzakon, Garth One-Eye, Regrowth, Disenchant, Conqueror's Flail, Flusterstorm, Dovin's Veto, Yawgmoth's Will, Toxic Deluge, Merchant Scroll, Mox Amber; `cardgen audit --cards` on the eight cards in play.
