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

## 2026-12-11 (later): Diabolic Tutor => Varragoth, Bloodsky Sire (JD's choice, not simulated)
- **Pair:** slot for slot (a tutor for a tutor, mana value 4 to 3, {B}{B} to {B}). Opus review (2026-12-11): add, medium confidence. Diabolic Tutor is an owned card (`have`), cut for a true upgrade by JD's decision; the proxy-first alternative was Exhume.
- **What the deck gains:** a repeatable tutor every turn Varragoth attacks (boast {1}{B}), a deathtouch body, sacrifice value under Grave Pact. The boast pays even if a blocker kills it.
- **What the deck loses:** a one-shot 4-mana tutor that goes to hand and cannot be killed by creature removal or by the deck's own Damnation and Toxic Deluge.
- **Counts:** creatures 14 to 15, sorceries 14 to 13, tutor spells 3 to 2 plus one repeatable; Game Changers 3 (unchanged); average mana value 2.688 to 2.672.
- **Rule 0:** the Bracket 3 tutor line now names Varragoth's boast as a repeatable tutor; no Spellbook combo uses it.
- **Open for JD:** Varragoth's printing and ownership confirmation (recorded `have`, PROVISIONAL).
- **Engine facts (after the verdict):** Varragoth is Partial (body only; boast unmodeled); a paired sim would play a vanilla 2/3 deathtouch and say nothing about the tutor. Tickets PA-varragoth and CM-varragoth now name the thraximundar deck.
