//! Tombstone Stairwell (impls/marchesa.rs): the rules, on hand-built positions driven through the engine's own upkeep
//! and end step (T1-T15 of the design). The AI's rules are in `ai_tombstone_stairwell.rs`, a person's choices in
//! `practice_tombstone_stairwell.rs`.

use sim_core::engine::{turn, zones};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{DataKey, Game, Val};
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);

const STAIR: &str = "Tombstone Stairwell";

/// twelve different creature cards (each card sits in one graveyard only)
const CREATURES: [&str; 12] = [
    "Llanowar Elves",
    "Burglar Rat",
    "Stinkweed Imp",
    "Festering Goblin",
    "Guttersnipe",
    "Hellkite Tyrant",
    "Accursed Marauder",
    "Notion Thief",
    "Deepglow Skate",
    "Triskelion",
    "Walking Ballista",
    "Carrion Feeder",
];

fn four() -> Game {
    table(&["emet_selch_retired", "sheoldred", "korvold-jund-sacrifice", "edgar-markov-mardu-vampires"])
}

fn two() -> Game {
    table(&["emet_selch_retired", "sheoldred"])
}

/// put these cards into p's graveyard
fn gy(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names {
        let c = take(g, p, n);
        g.player_mut(p).gy.push(c);
    }
}

/// the first `n` creature cards of `CREATURES` from `from` on, into p's graveyard
fn gy_creatures(g: &mut Game, p: PlayerId, from: usize, n: usize) {
    gy(g, p, &CREATURES[from..from + n]);
}

fn upkeep(g: &mut Game, p: PlayerId) {
    g.active = Some(p);
    turn::upkeep(g, p).unwrap();
}

fn end_step(g: &mut Game, p: PlayerId) {
    g.active = Some(p);
    turn::end_step(g, p).unwrap();
}

/// the tokens a Stairwell made that are on the battlefield, of player q
fn tombspawn(g: &Game, q: PlayerId, st: PermId) -> Vec<PermId> {
    g.player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && g.perm(m).data.get(DataKey::Tombspawn) == Some(&Val::Perm(st)))
        .collect()
}

fn all_tombspawn(g: &Game, st: PermId) -> usize {
    g.players.iter().map(|q| tombspawn(g, q.id, st).len()).sum()
}

/// p's untapped Swamps, enough for any payment
fn swamps(g: &mut Game, p: PlayerId, n: usize) {
    lands(g, p, "Swamp", n, false);
}

fn untap_lands(g: &mut Game, p: PlayerId) {
    for l in g.player(p).lands.clone() {
        g.perm_mut(l).tapped = false;
    }
}

/// a position where the Stairwell's AI controller pays its upkeep: creature cards, a payoff and the mana
fn paying_board(g: &mut Game, swamp_count: usize) -> PermId {
    gy_creatures(g, P0, 6, 4);
    perm(g, P0, "Blood Artist");
    swamps(g, P0, swamp_count);
    perm(g, P0, STAIR)
}

// ------------------------------------------------------------------ T1
#[test]
fn t1_every_upkeep_every_player_their_own_graveyard() {
    let mut g = four();
    let st = perm(&mut g, P0, STAIR);
    // graveyards: P0 0, P1 2, P2 3, P3 5 creature cards, mixed with a land, an instant and an artifact
    gy_creatures(&mut g, P1, 0, 2);
    gy_creatures(&mut g, P2, 2, 3);
    gy_creatures(&mut g, P3, 5, 5);
    gy(&mut g, P1, &["Swamp", "Counterspell"]);
    gy(&mut g, P2, &["Sol Ring"]);
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P0, st).len(), 0);
    assert_eq!(tombspawn(&g, P1, st).len(), 2);
    assert_eq!(tombspawn(&g, P2, st).len(), 3);
    assert_eq!(tombspawn(&g, P3, st).len(), 5);
    for q in [P1, P2, P3] {
        for t in tombspawn(&g, q, st) {
            let x = g.perm(t);
            assert!(x.token);
            assert_eq!(x.owner, q, "controlled by its creator");
            assert_eq!(&*x.name, "Tombspawn");
            assert_eq!(sim_core::engine::values::epow(&g, t), 2);
            assert_eq!(sim_core::engine::values::etgh(&g, t), 2);
            assert!(g.is_creature(t));
            assert!(sim_core::engine::values::has_type(&g, t, "zombie"));
            assert!(x.colors.has('B') && !x.colors.has('W'), "black");
            assert!(sim_core::engine::combat::has_haste(&g, t), "haste");
            assert!(!sim_core::engine::combat::tap_sick(&g, t), "no summoning sickness for its {{T}} abilities");
            assert!(!x.sick);
        }
    }
    assert_eq!(g.perm(st).data.int(DataKey::Age), 0, "no age counter at another player's upkeep");
    // the tokens last until the end step
    end_step(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 0);
    // and at the controller's own upkeep (it pays {1}{B}; P0 now has three creature cards of its own)
    gy_creatures(&mut g, P0, 10, 2);
    gy(&mut g, P0, &["Ophiomancer"]);
    swamps(&mut g, P0, 2);
    perm(&mut g, P0, "Blood Artist");
    upkeep(&mut g, P0);
    assert!(g.perm(st).on_bf, "it was paid for");
    assert_eq!(g.perm(st).data.int(DataKey::Age), 1);
    assert_eq!(tombspawn(&g, P0, st).len(), 3);
    assert_eq!(tombspawn(&g, P1, st).len(), 2);
    assert_eq!(tombspawn(&g, P2, st).len(), 3);
    assert_eq!(tombspawn(&g, P3, st).len(), 5);
}

// ------------------------------------------------------------------ T2
#[test]
fn t2_only_creature_cards_in_the_graveyard_count() {
    let mut g = four();
    let st = perm(&mut g, P0, STAIR);
    gy(&mut g, P1, &["Swamp", "Counterspell", "Sol Ring"]); // no creature cards
    let c = take(&mut g, P2, "Grave Titan");
    g.player_mut(P2).exile.push(c); // an exiled creature card gives nothing
    upkeep(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 0);
    // a modal double-faced card whose front face is a creature counts as a creature card (documented behaviour)
    gy(&mut g, P3, &["Kefka, Court Mage // Kefka, Ruler of Ruin"]);
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P3, st).len(), 1);
}

// ------------------------------------------------------------------ T3
#[test]
fn t3_intervening_if_left_or_phased_out() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    gy_creatures(&mut g, P1, 0, 3);
    // phased out (Teferi's Protection): no trigger at all
    g.perm_mut(st).phased = true;
    upkeep(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 0);
    g.perm_mut(st).phased = false;
    // it left the battlefield before the trigger resolved: the slot's own recheck finds nothing to do
    zones::die(&mut g, st, "destroy").unwrap();
    let f = g.registry.get(card(&g, STAIR)).unwrap().upkeep.unwrap();
    f(&mut g, st, P1).unwrap();
    assert_eq!(all_tombspawn(&g, st), 0);
    assert!(g.player(P0).gy.contains(&card(&g, STAIR)));
}

// ------------------------------------------------------------------ T4
#[test]
fn t4_end_step_destroys_only_its_own_tokens() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    gy_creatures(&mut g, P1, 0, 2);
    gy_creatures(&mut g, P0, 6, 3);
    perm(&mut g, P0, "Blood Artist");
    swamps(&mut g, P0, 2); // it pays {1}{B} at its own upkeep
    let snake = token(&mut g, P1, 1); // an unrelated token (Ophiomancer's Snake, Grave Titan's Zombies, Bastion's Soldier)
    upkeep(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 5);
    // a token copy of a Tombspawn was not created with the Stairwell
    let t = tombspawn(&g, P1, st)[0];
    let copy = zones::token_copy_of(&mut g, P1, t, &[]).unwrap()[0];
    assert!(g.perm(copy).data.get(DataKey::Tombspawn).is_none());
    // an opponent's end step, then (new tokens) the controller's own
    end_step(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 0);
    assert!(g.perm(snake).on_bf && g.perm(copy).on_bf, "unmarked tokens survive");
    upkeep(&mut g, P0);
    assert!(g.perm(st).on_bf);
    assert_eq!(tombspawn(&g, P0, st).len(), 3);
    end_step(&mut g, P0);
    assert_eq!(all_tombspawn(&g, st), 0);
}

// ------------------------------------------------------------------ T5
#[test]
fn t5_a_destroy_is_not_a_sacrifice() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    gy_creatures(&mut g, P0, 0, 2);
    gy_creatures(&mut g, P1, 2, 1);
    for n in [
        "Blood Artist",
        "Zulaport Cutthroat",
        "Bastion of Remembrance",
        "Marionette Apprentice",
        "Syr Konrad, the Grim",
    ] {
        perm(&mut g, P0, n);
    }
    let l1 = g.player(P1).life;
    g.active = Some(P1);
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P0, st).len(), 2);
    assert_eq!(tombspawn(&g, P1, st).len(), 1);
    let after_creation = g.player(P1).life;
    let sacrificed = g.player(P0).stats.get("creatures_sacrificed").copied().unwrap_or(0);
    end_step(&mut g, P1);
    // three deaths (the token of P1 too): Blood Artist 3 (any creature), Konrad 3 (any other creature), Zulaport 2,
    // Bastion 2 and Marionette Apprentice 2 (P0's two tokens)
    assert_eq!(after_creation - g.player(P1).life, 3 + 3 + 2 + 2 + 2);
    assert_eq!(l1, after_creation, "no drain when the tokens are made");
    assert_eq!(
        g.player(P0).stats.get("creatures_sacrificed").copied().unwrap_or(0),
        sacrificed,
        "a destroy, not a sacrifice"
    );
}

#[test]
fn t5b_mirkwood_bats_drains_on_creation_not_on_the_destroy() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Mirkwood Bats");
    gy_creatures(&mut g, P0, 0, 3);
    let l1 = g.player(P1).life;
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P0, st).len(), 3);
    assert_eq!(l1 - g.player(P1).life, 3, "one for each token created");
    let l1 = g.player(P1).life;
    end_step(&mut g, P1);
    assert_eq!(g.player(P1).life, l1, "no drain for a destroy");
}

// ------------------------------------------------------------------ T6
#[test]
fn t6_cannot_be_regenerated_but_indestructible_survives() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    gy_creatures(&mut g, P1, 0, 3);
    upkeep(&mut g, P1);
    let toks = tombspawn(&g, P1, st);
    assert_eq!(toks.len(), 3);
    g.player_mut(P1).regen_turn = Some(g.turn_stamp()); // a regeneration shield
    g.perm_mut(toks[0]).eot_kw.push("indestructible"); // Heroic Intervention's grant, until end of turn
    end_step(&mut g, P1);
    assert_eq!(tombspawn(&g, P1, st), vec![toks[0]], "only the indestructible one is left");
    g.perm_mut(toks[0]).eot_kw.clear(); // the next turn begins
    end_step(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 0, "the next end step destroys it");
}

// ------------------------------------------------------------------ T7
#[test]
fn t7_leaving_destroys_them_at_once() {
    for how in ["bounce", "destroy"] {
        let mut g = two();
        let st = perm(&mut g, P0, STAIR);
        gy_creatures(&mut g, P1, 0, 2);
        gy_creatures(&mut g, P0, 6, 2);
        upkeep(&mut g, P1);
        assert_eq!(all_tombspawn(&g, st), 4);
        match how {
            "bounce" => zones::bounce(&mut g, st).unwrap(),
            _ => zones::die(&mut g, st, "destroy").unwrap(),
        }
        assert_eq!(all_tombspawn(&g, st), 0, "{how}");
        assert!(!g.perm(st).on_bf);
    }
}

// ------------------------------------------------------------------ T8
#[test]
fn t8_cumulative_upkeep_costs_one_black_more_each_time() {
    let mut g = two();
    let st = paying_board(&mut g, 6);
    for (age, spent) in [(1, 2), (2, 4), (3, 6)] {
        untap_lands(&mut g, P0);
        upkeep(&mut g, P0);
        assert!(g.perm(st).on_bf, "age {age}");
        assert_eq!(g.perm(st).data.int(DataKey::Age), age);
        let tapped = g.player(P0).lands.iter().filter(|&&l| g.perm(l).tapped).count();
        assert_eq!(tapped, spent, "age {age} costs {spent} mana");
        end_step(&mut g, P0);
    }
    untap_lands(&mut g, P0);
    upkeep(&mut g, P0); // age 4: the AI lets it go
    assert!(!g.perm(st).on_bf);
    assert!(g.player(P0).gy.contains(&card(&g, STAIR)), "sacrificed to the graveyard");
    // no age counter at an opponent's upkeep
    let mut g = two();
    let st = paying_board(&mut g, 2);
    upkeep(&mut g, P1);
    assert_eq!(g.perm(st).data.int(DataKey::Age), 0);
    assert!(g.perm(st).on_bf);
}

#[test]
fn t8b_colourless_mana_cannot_pay_it_is_sacrificed_after_the_tokens() {
    let mut g = two();
    gy_creatures(&mut g, P0, 6, 4);
    let korvold = perm(&mut g, P0, "Korvold, Fae-Cursed King"); // whenever you sacrifice a permanent: a counter and a card
    perm(&mut g, P0, "Mirkwood Bats");
    lands(&mut g, P0, "Wastes", 4, false); // no {B}
    let st = perm(&mut g, P0, STAIR);
    let (l1, hand, plus) = (g.player(P1).life, g.player(P0).hand.len(), g.perm(korvold).plus);
    upkeep(&mut g, P0);
    assert!(!g.perm(st).on_bf);
    assert!(g.player(P0).gy.contains(&card(&g, STAIR)));
    // a sacrifice, not a destroy: Korvold saw the Stairwell sacrificed
    assert_eq!(g.perm(korvold).plus, plus + 1);
    assert_eq!(g.player(P0).hand.len(), hand + 1);
    // tokens first: this upkeep's four Tombspawn were made (Mirkwood Bats drained for each) and then destroyed by the
    // leaves trigger
    assert_eq!(all_tombspawn(&g, st), 0);
    assert_eq!(l1 - g.player(P1).life, 4);
}

// ------------------------------------------------------------------ T9
#[test]
fn t9_the_destroy_is_simultaneous_so_grave_pact_finds_real_creatures() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Grave Pact");
    gy_creatures(&mut g, P0, 0, 2);
    gy_creatures(&mut g, P1, 2, 1);
    let a = perm(&mut g, P1, "Llanowar Elves");
    let b = perm(&mut g, P1, "Burglar Rat");
    upkeep(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 3);
    end_step(&mut g, P1);
    // P0's two Tombspawn died: two edicts, and P1's own Tombspawn died in the same event, so P1 sacrifices both real creatures
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf, "P1 sacrificed both nontoken creatures");
}

#[test]
fn t9b_an_outlet_is_not_used_when_it_would_feed_the_edicts() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Grave Pact");
    perm(&mut g, P0, "Goblin Bombardment");
    gy_creatures(&mut g, P0, 0, 2);
    gy_creatures(&mut g, P1, 2, 1);
    let a = perm(&mut g, P1, "Llanowar Elves");
    let b = perm(&mut g, P1, "Burglar Rat");
    upkeep(&mut g, P1);
    let life = g.player(P1).life;
    end_step(&mut g, P1);
    assert_eq!(g.player(P1).life, life, "Goblin Bombardment was not used on the doomed tokens");
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf);
    assert_eq!(all_tombspawn(&g, st), 0);
}

// ------------------------------------------------------------------ T10
#[test]
fn t10_rest_in_peace_exiles_the_destroyed_tokens_with_no_death_triggers() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Blood Artist");
    perm(&mut g, P1, "Rest in Peace");
    gy_creatures(&mut g, P0, 0, 2);
    let life = g.player(P1).life;
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P0, st).len(), 2);
    end_step(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 0);
    assert_eq!(g.player(P1).life, life, "they were exiled, never died: Blood Artist did not trigger");
}

// ------------------------------------------------------------------ T11
#[test]
fn t11_doublers_double_the_tokens_all_marked() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P1, "Doubling Season");
    gy_creatures(&mut g, P1, 0, 3);
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P1, st).len(), 6);
    end_step(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 0);
}

// ------------------------------------------------------------------ T12
#[test]
fn t12_mikaeus_pumps_a_tombspawn_and_marchesa_returns_nothing() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P0, "Marchesa, the Black Rose");
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    gy_creatures(&mut g, P0, 0, 2);
    upkeep(&mut g, P1);
    let toks = tombspawn(&g, P0, st);
    assert_eq!(toks.len(), 2);
    assert_eq!(sim_core::engine::values::epow(&g, toks[0]), 3, "a non-Human Zombie gets Mikaeus's +1/+1");
    assert_eq!(sim_core::engine::values::etgh(&g, toks[0]), 3);
    g.perm_mut(toks[1]).plus = 1; // a dethrone counter
    let on_bf = g.player(P0).perms.len();
    end_step(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 0);
    assert!(g.marchesa_due.is_empty(), "a token is never returned");
    assert_eq!(g.player(P0).perms.len(), on_bf - 2, "no undying return either");
}

// ------------------------------------------------------------------ T13
#[test]
fn t13_an_opponents_creation_triggers_see_the_tokens() {
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P1, "Chatterfang, Squirrel General");
    perm(&mut g, P1, "Terror of the Peaks");
    gy_creatures(&mut g, P1, 0, 2);
    let life = g.player(P0).life + g.player(P1).life;
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P1, st).len(), 2);
    let squirrels = |g: &Game| {
        g.player(P1)
            .perms
            .iter()
            .filter(|&&m| g.perm(m).token && sim_core::engine::values::has_type(g, m, "squirrel"))
            .count()
    };
    assert_eq!(squirrels(&g), 2, "Chatterfang's Squirrels, one for each token");
    // Terror of the Peaks: damage equal to the power of each creature that enters: 2 for each Tombspawn (2 power) and 1
    // for each Squirrel (1 power), aimed at anyone
    assert_eq!(life - (g.player(P0).life + g.player(P1).life), 2 * 2 + 2);
    end_step(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 0);
    assert_eq!(squirrels(&g), 2, "the Squirrels stay");
}

// ------------------------------------------------------------------ T14
#[test]
fn t14_two_stairwells_both_stay_the_world_rule_is_not_modelled() {
    // limit L1: documented behaviour. Both World enchantments stay, each makes its own tokens.
    let mut g = two();
    let a = perm(&mut g, P0, STAIR);
    let b = perm(&mut g, P1, STAIR);
    gy_creatures(&mut g, P1, 0, 3);
    perm(&mut g, P1, "Blood Artist");
    swamps(&mut g, P1, 2); // P1 pays the cumulative upkeep of its own Stairwell
    assert!(g.perm(a).on_bf && g.perm(b).on_bf);
    upkeep(&mut g, P1);
    assert_eq!(tombspawn(&g, P1, a).len(), 3);
    assert_eq!(tombspawn(&g, P1, b).len(), 3);
    end_step(&mut g, P1);
    assert_eq!(all_tombspawn(&g, a) + all_tombspawn(&g, b), 0);
}

// ------------------------------------------------------------------ T15
#[test]
fn t15_divine_visitation_loses_the_mark_the_angels_stay() {
    // limit L8: documented behaviour (not built). Divine Visitation turns the tokens into 4/4 Angels with no mark.
    let mut g = two();
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P1, "Divine Visitation");
    gy_creatures(&mut g, P1, 0, 2);
    upkeep(&mut g, P1);
    assert_eq!(all_tombspawn(&g, st), 0);
    let angels = g
        .player(P1)
        .perms
        .iter()
        .filter(|&&m| g.perm(m).token && sim_core::engine::values::has_type(&g, m, "angel"))
        .count();
    assert_eq!(angels, 2);
    end_step(&mut g, P1);
    let angels = g
        .player(P1)
        .perms
        .iter()
        .filter(|&&m| g.perm(m).token && sim_core::engine::values::has_type(&g, m, "angel"))
        .count();
    assert_eq!(angels, 2, "they stay");
}

/// the card data: types E, {2}{B}{B}, no tags, no compiled abilities, the override's status and note
#[test]
fn the_record_is_an_approximate_enchantment_with_no_tags_and_no_abilities() {
    let g = two();
    let d = g.db.get(card(&g, STAIR));
    assert!(!d.creature && d.perm);
    assert_eq!(d.generic, 2);
    assert_eq!(&*d.pips, "BB");
    assert!(d.abilities.is_empty());
    assert!(!d.tag(sim_core::tag::Tag::Tokup) && !d.tag(sim_core::tag::Tag::Tok));
    assert!(P3.index() == 3);
}

// ------------------------------------------------------------------ S1: "each player creates" is one effect
#[test]
fn s1_every_count_is_fixed_before_any_token_trigger_resolves() {
    // P1's Terror of the Peaks (it damages as the tokens enter) kills P0's Dockside Extortionist: that is one more creature
    // card in P0's graveyard. The wave is one effect with every count fixed first: P0's two creature cards make two
    // Tombspawn (the old one-player-at-a-time wave counted the Extortionist too and made three).
    let mut g = table(&["emet_selch_retired", "korvold-jund-sacrifice"]);
    g.log = Some(vec![]);
    let st = perm(&mut g, P0, STAIR);
    perm(&mut g, P1, "Terror of the Peaks");
    let birds = perm(&mut g, P0, "Dockside Extortionist");
    gy_creatures(&mut g, P1, 0, 2);
    gy_creatures(&mut g, P0, 2, 2);
    upkeep(&mut g, P1);
    assert!(!g.perm(birds).on_bf, "Terror's damage killed the Extortionist (the position the test needs)");
    assert_eq!(tombspawn(&g, P0, st).len(), 2, "P0's count was fixed before the damage");
    assert_eq!(tombspawn(&g, P1, st).len(), 2);
}

// ------------------------------------------------------------------ N1: a copied token trigger has no cumulative upkeep
#[test]
fn n1_a_copy_of_the_token_trigger_makes_tokens_but_no_cumulative_upkeep() {
    let mut g = two();
    gy_creatures(&mut g, P0, 6, 3);
    perm(&mut g, P0, "Blood Artist");
    swamps(&mut g, P0, 2);
    let st = perm(&mut g, P0, STAIR);
    let f = g.registry.get(card(&g, STAIR)).unwrap().upkeep.unwrap();
    g.active = Some(P0);
    g.trig_current = Some(0); // `stack::run_copy` runs a copied trigger's hook with trigger id 0
    f(&mut g, st, P0).unwrap();
    g.trig_current = None;
    assert_eq!(tombspawn(&g, P0, st).len(), 3, "the copy made its tokens");
    assert_eq!(g.perm(st).data.int(DataKey::Age), 0, "no age counter and no payment for a copy");
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped));
}
