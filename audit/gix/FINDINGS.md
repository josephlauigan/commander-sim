# Gix, Yawgmoth's Bastard discard engine: findings (living file)

What the simulator has taught us about this deck: strengths, weaknesses, and what was tested and why. No paired run or
sim has been made for this list yet, so there are no numbers here; the sections below record what is unmeasured and what
JD has accepted. The guide is `decklists/JD/gix-discard-engine-evasive-swarm.md`; the plan file is `data/plans/gix.toml`.

## Provisional AI rules (unmeasured)

These are AI policy, not rules shortcuts: the card's rules are modelled in full, and the AI's choice of when to use it
is a named constant or a heuristic that no sim has tuned. The first paired run's explain output decides them.

- **Cycling and outlets:** when to cycle the tapped lands and Archfiend of Ifnir; when Bog Witch's plan is worth it
  (`witch_plan`: a net gain over 25 on `card_worth`, black pips payable by the {B}{B}{B}, other pips need their own
  sources); Gix's X (cards worth under 35 or paid for, needs 2); the spare-card rule's constants (35, 7) and its "bonus
  at least worth" test; the `discard_bonus` weights; Bone Shards' and Bitter Triumph's discard preference (a payoff out
  and any other card with a non-negative bonus; Triumph discards whenever a payoff is out).
- **Zombies and Vehicles:** Cryptbreaker's draw (3 untapped Zombies, life over 10, library over 5; utility 2.0 at end of
  turn, 0.8 in the second main phase); the Zombie from Cryptbreaker and Zombie Infestation (utility about 0.9 to 1.5);
  Smuggler's Copter's loot (not with a library of 5 or fewer); the crew choice.
- **Faith, Moonstone and Containment Construct:** Faith of the Devoted's payment; Faith is always ordered after Bone
  Miser; Moonstone's and Construct's accept rule; Construct is declined from the end step on; the cleanup discard keeps
  `ai::cleanup_discard`; the AI prefers a madness cast to Faith's drain when the mana covers only one.
- **Madness and Aclazotz:** a madness card the mana pays for is worth 0.9 of its value as a discard (and is spare for Gix
  whatever it is worth); the Temple of the Dead's transform has utility 2.0 in the first main phase whenever payable;
  Dark Withering's madness target needs `pval` of at least 1.5; the choice of target for Tergrid's Lantern (the AI never
  casts the Lantern, so this matters only when a person casts it at an AI).
- **Doom Whisperer** (`impls/gix_backup.rs`): surveil only at 15 life or more (before the payment, `WHISPERER_LIFE_FLOOR`),
  only with 5 or more cards in the library (`WHISPERER_MIN_LIBRARY`: the surveil can bin both top cards), at most once a
  turn, only in the end-of-turn window before its own turn, utility 1.0. The general `topdeck::scry` (Kaito and other
  surveils) has no library-size guard yet (ticket below).
- **Fell the Profane // Fell Mire:** the AI plays it as a land only when short of lands (the shared modal-land rule
  `t6_lands::mdfc_land_opt`) and pays the 3 life by the shared land-payment rule.

## Accepted limitations

JD accepted these on 2026-12-02 (named limits L1, L6, L7, L8b, L9, L-A, L-F, L-C1, L-C2 and L-D1 reach this list; the
guide's "What the simulator cannot do yet" states each in plain words). Drana's L4 and the Lantern policy were accepted
earlier and are in the guide too.

- **L1 (2026-12-02):** Vehicles crew only on their controller's turn, before combat, to attack. Smuggler's Copter never
  loots when it blocks and Cryptcaller Chariot never blocks.
- **L4 (accepted earlier):** Drana's first-strike counters arrive after this combat's regular damage (combat damage is one
  step). The engine status of Drana is Approximate.
- **L6 (2026-12-02):** Bitter Triumph's 3 life is paid as it resolves, so a countered Triumph costs none.
- **L7 (2026-12-02):** a commander discarded from the hand always goes to the command zone (the owner may legally leave it
  in the graveyard).
- **L8b (2026-12-02):** graveyard cards have no object identity. Necropotence's, Moonstone's and Containment Construct's
  "that card" triggers can find a card that left the graveyard and came back before the trigger resolves; only a person
  acting with the trigger on the stack can cause it. Its test is ignored with this reason (`adv_gix_a2`).
- **L9 (2026-12-02):** Tergrid's steal is inline, not a trigger: it always beats an opponent's own Necropotence, even where
  APNAP would let Necropotence resolve first.
- **L-A (2026-12-02):** copies of one card can't be told apart: with 27 Swamps, an exiled-and-playable Swamp and a real one
  in hand are the same card.
- **L-F (2026-12-02):** nothing exiled "playable this turn" during cleanup can be cast in that cleanup (Containment
  Construct's card). The AI never casts in cleanup, so only a person loses the option.
- **L-C1 (2026-12-02):** Asylum Visitor under engine tickets T6 and T7: the fast path resolves the active player's upkeep
  triggers first, and the Visitor's "no cards in hand" check runs only as it resolves. It misses a draw only on an
  opponent's upkeep with an empty hand and an upkeep trigger that gives them a card (Herald's Horn in edgar t4, Padeem in
  urza t5). Its test is ignored with this reason (`adv_gix_c`).
- **L-C2 (2026-12-02):** Hypnotic Specter triggers on combat damage only (Oracle: any damage to an opponent). Size today:
  zero; nothing in any deck gives it noncombat damage.
- **L-D1 (2026-12-02, interim until PR3):** Falkenrath Noble does not drain on its own death (1 life each way per Noble
  death); the same gap exists in Cordial Vampire, Vengeful Bloodwitch, Rundvelt Hordemaster and Butcher of Malakir. Its
  test is ignored with the PR3 reason (`adv_gix_d`). The first Gix baseline waits on PR3, so no measured run has it.
- **Policy:** the AI never casts Tergrid's Lantern; a person can cast and use it.

Accepted too but not reaching this list (named in the PR text only): L10 (cards exiled with permission are held in the hand
list), L-B (one taken card per card id), L-C (other raw-hand choosers can use an exiled card), L-D (Gitrog misses milled
lands and counts land deaths singly), L-E (discard triggers from a mana ability's cost resolve early).

Fixed, not limits: L2 (AI opponents now choose their discards for a compiled "discards N") and L5 (Gix's draw for
opposing creatures); L3 does not occur (`adv_fell_mire_from_moonstone_exile`).

## Engine tickets that touch this deck

- **PR3 (engine correctness, before any baseline):**
  - the dies look-back: delete the `fire_inner` guard so a dying permanent's non-self triggers fire (Falkenrath Noble's own
    death); `adv_falkenrath_its_own_death_drains_for_the_ai` is ignored on it;
  - surveil fires `CardsToGy` on the AI's and a person's path (`adv_doom_whisperer_surveil_to_graveyard_fires_cards_to_gy`
    is ignored on it);
  - one `LandFace` rule for every non-land card entering as a land, `mdfc_land_go` on the shared pay-3-life helper
    (Spelunking, Blood Moon, Thalia and Archon, `life_locked`), and `tapped` passed into the land play instead of tapping
    the land afterwards.
- **PR4 (T6 and T7):** Batch C's recommendation (Asylum Visitor, L-C1); Opus design consult first.
- **T-wipe:** creatures in a wipe die one at a time, so a "whenever a creature dies" creature that dies early is no longer a
  source for the later ones (CR 603.10a).
- **AI scry and surveil with a tiny library:** `topdeck::scry` has no library-size guard.
- **Practice-UX list:** compiled sacrifice-cost abilities with a target (Death Cultist, Grima Wormtongue) should ask the
  target at activation, with a cancel, as Blightspeaker does; Rankle's modes are asked at resolution, not as the trigger
  goes on the stack.
