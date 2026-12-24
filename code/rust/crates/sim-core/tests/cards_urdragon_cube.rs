//! Cosmic Cube (The Ur-Dragon deck, 11-26): "Ward {2}. Whenever you attack, look at the top six cards of your library. You
//! may cast a spell from among them with mana value less than or equal to the greatest power among attacking creatures
//! you control without paying its mana cost. Put the rest on the bottom of your library in a random order." Card code:
//! `cube_attack` in impls/t45_urdragon.rs; the free cast's cost increases: `mana::cost_of_free`. The bot's behaviour;
//! the person's prompts are in practice_urdragon_cube.rs.
//!
//! Every test fires the trigger the way the engine does (`combat::attack_triggers`), or holds the queue
//! (`g.resolving += 1`, change the board, `stack::flush_triggers`) to probe resolution time.

mod deck_fixture;
use deck_fixture::{table, table_with};
mod play_common;
use play_common::*;
use sim_core::engine::mana::{cost_of, cost_of_free};
use sim_core::engine::{combat, removal, stack, zones};
use sim_core::ids::CardId;

const CUBE: &str = "Cosmic Cube";

fn tbl() -> Game {
    let mut g = table(&[
        "scion_dragons_retired",
        "miirym-temur-dragons",
        "urza-mono-blue-artifacts",
        "zur-esper-enchantment-control",
    ]);
    g.active = Some(P0);
    g
}

fn stat(g: &Game, name: &str) -> i64 {
    g.player(P0).stats.get(name).copied().unwrap_or(0)
}

/// every card p owns outside the command zone, stack and opposing zones: nothing may vanish
fn total(g: &Game) -> usize {
    let p = g.player(P0);
    p.library.len()
        + p.hand.len()
        + p.gy.len()
        + p.exile.len()
        + p.perms.iter().chain(p.lands.iter()).filter(|&&m| !g.perm(m).token && g.perm(m).on_bf).count()
}

/// put these cards on top of P0's library, the first name on top
fn top(g: &mut Game, names: &[&str]) -> Vec<CardId> {
    let cs: Vec<CardId> = names.iter().map(|n| take(g, P0, n)).collect();
    for &c in cs.iter().rev() {
        g.player_mut(P0).library.push(c);
    }
    cs
}

/// the library as these cards over `filler` Islands (a library with nothing else in it)
fn only(g: &mut Game, names: &[&str], filler: usize) -> Vec<CardId> {
    let isl = card(g, "Island");
    g.player_mut(P0).library = vec![isl; filler];
    top(g, names)
}

fn names(g: &Game, cs: &[CardId]) -> Vec<String> {
    cs.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn lib_names(g: &Game, from: usize, to: usize) -> Vec<String> {
    names(g, &g.player(P0).library[from..to])
}

fn land_named(g: &Game, name: &str) -> bool {
    g.player(P0).lands.iter().any(|&l| g.perm(l).on_bf && g.perm(l).name == name)
}

fn in_lib(g: &Game, name: &str) -> bool {
    g.player(P0).library.iter().any(|&c| &*g.db.get(c).name == name)
}

fn with_cube(powers: &[i32]) -> (Game, Vec<PermId>) {
    let mut g = tbl();
    perm(&mut g, P0, CUBE);
    let atk: Vec<PermId> = powers.iter().map(|&p| token(&mut g, P0, p)).collect();
    (g, atk)
}

fn fire(g: &mut Game, atk: &[PermId]) {
    combat::attack_triggers(g, P0, atk, P1).unwrap();
}

// ------------------------------------------------------------------ positive
#[test]
fn t01_fires_once_per_combat_not_once_per_attacker_and_casts_what_fits() {
    let (mut g, atk) = with_cube(&[6, 2]);
    top(&mut g, &["Hellkite Tyrant", "Ancient Brass Dragon", "Forest", "Island", "Mountain", "Plains"]);
    let before = total(&g);
    fire(&mut g, &atk);
    assert_eq!(stat(&g, "jr_cube_trigger"), 1, "one trigger for two attackers");
    assert!(has_perm(&g, P0, "Hellkite Tyrant"), "the 6-MV card is cast for a 6-power attacker");
    assert!(!has_perm(&g, P0, "Ancient Brass Dragon"), "the 7-MV card is not");
    assert!(in_lib(&g, "Ancient Brass Dragon"));
    assert_eq!((stat(&g, "jr_cube_cast"), stat(&g, "jr_cube_mv")), (1, 6));
    assert_eq!(total(&g), before);
}

#[test]
fn t02_the_cap_is_the_greatest_power_not_the_sum_and_not_the_first_attacker() {
    // powers 2 then 6: the sum is 8 (would allow the 7-MV card), the first is 2 (would not allow the 6-MV one)
    let (mut g, atk) = with_cube(&[2, 6]);
    top(&mut g, &["Ancient Brass Dragon", "Hellkite Tyrant", "Forest", "Island", "Mountain", "Plains"]);
    fire(&mut g, &atk);
    assert!(has_perm(&g, P0, "Hellkite Tyrant"));
    assert!(!has_perm(&g, P0, "Ancient Brass Dragon"));
    // and with only the 7-MV card to cast nothing is cast
    let (mut g, atk) = with_cube(&[2, 6]);
    top(&mut g, &["Ancient Brass Dragon", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let lib = g.player(P0).library.len();
    fire(&mut g, &atk);
    assert!(!has_perm(&g, P0, "Ancient Brass Dragon"));
    assert_eq!(g.player(P0).library.len(), lib, "nothing cast: all six at the bottom");
}

#[test]
fn t03_mana_value_equal_to_the_power_is_castable_and_one_more_is_not() {
    for (power, cast) in [(6, true), (5, false)] {
        let (mut g, atk) = with_cube(&[power]);
        top(&mut g, &["Hellkite Tyrant", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
        fire(&mut g, &atk);
        assert_eq!(has_perm(&g, P0, "Hellkite Tyrant"), cast, "power {power}");
    }
}

#[test]
fn t04_the_power_is_read_as_the_trigger_resolves_raised() {
    let (mut g, atk) = with_cube(&[4]);
    top(&mut g, &["Hellkite Tyrant", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    g.resolving += 1;
    fire(&mut g, &atk);
    g.resolving -= 1;
    g.perm_mut(atk[0]).pow = 6; // pumped in response
    stack::flush_triggers(&mut g).unwrap();
    assert!(has_perm(&g, P0, "Hellkite Tyrant"), "the 6-MV card is cast off a creature that now has 6 power");
}

#[test]
fn t05_the_power_is_read_as_the_trigger_resolves_lowered() {
    let (mut g, atk) = with_cube(&[6, 2]);
    top(&mut g, &["Hellkite Tyrant", "Arcane Signet", "Forest", "Island", "Mountain", "Plains"]);
    g.resolving += 1;
    fire(&mut g, &atk);
    g.resolving -= 1;
    zones::die(&mut g, atk[0], "destroy").unwrap(); // the 6-power attacker dies in response
    stack::flush_triggers(&mut g).unwrap();
    assert!(!has_perm(&g, P0, "Hellkite Tyrant"), "6 is out of reach with a 2-power attacker left");
    assert!(has_perm(&g, P0, "Arcane Signet"), "the 2-MV card is cast");
}

#[test]
fn t06_no_attacker_left_at_resolution_means_a_cap_of_zero() {
    let (mut g, atk) = with_cube(&[3]);
    top(&mut g, &["Sol Ring", "Mox Jasper", "Forest", "Island", "Mountain", "Plains"]);
    g.resolving += 1;
    fire(&mut g, &atk);
    g.resolving -= 1;
    zones::die(&mut g, atk[0], "destroy").unwrap();
    stack::flush_triggers(&mut g).unwrap();
    assert!(has_perm(&g, P0, "Mox Jasper"), "mana value 0 fits a cap of 0");
    assert!(!has_perm(&g, P0, "Sol Ring"), "mana value 1 does not");
}

#[test]
fn t07_the_other_five_go_to_the_bottom_and_the_library_is_one_smaller() {
    let (mut g, atk) = with_cube(&[6]);
    let six = top(&mut g, &["Hellkite Tyrant", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let before: Vec<CardId> = g.player(P0).library.clone();
    let n = before.len();
    fire(&mut g, &atk);
    let after = g.player(P0).library.clone();
    assert!(has_perm(&g, P0, "Hellkite Tyrant"));
    assert_eq!(after.len(), n - 1);
    let mut bottom: Vec<CardId> = after[..5].to_vec();
    let mut others: Vec<CardId> = six[1..].to_vec();
    bottom.sort();
    others.sort();
    assert_eq!(bottom, others, "the five others are the bottom five");
    assert_eq!(after[5..], before[..n - 6], "the rest of the library is below the new top, in order");
    assert_eq!(after.last(), before.get(n - 7), "the new top is the original seventh card");
    assert!(!after.contains(&six[0]) || six[0] == after[0], "the cast card left the library");
}

#[test]
fn t08_the_bottom_order_is_random_from_the_game_stream_and_repeatable() {
    let run = |seed: u64| -> Vec<String> {
        let mut g = table_with(&["scion_dragons_retired", "miirym-temur-dragons"], seed, 40);
        g.active = Some(P0);
        perm(&mut g, P0, CUBE);
        let a = token(&mut g, P0, 6);
        only(&mut g, &["Hellkite Tyrant", "Forest", "Island", "Mountain", "Plains", "Swamp"], 10);
        fire(&mut g, &[a]);
        lib_names(&g, 0, 5)
    };
    assert_eq!(run(3), run(3), "the same seed gives the same order");
    let orders: Vec<Vec<String>> = (1..=8).map(run).collect();
    assert!(orders.iter().any(|o| *o != orders[0]), "different seeds order the five differently: {orders:?}");
}

#[test]
fn t09_with_fewer_than_six_cards_it_looks_at_all_of_them() {
    let (mut g, atk) = with_cube(&[6]);
    only(&mut g, &["Hellkite Tyrant", "Forest", "Island"], 0);
    fire(&mut g, &atk);
    assert!(has_perm(&g, P0, "Hellkite Tyrant"));
    let mut got = lib_names(&g, 0, 2);
    got.sort();
    assert_eq!(got, vec!["Forest", "Island"]);
}

#[test]
fn t10_an_empty_library_does_nothing() {
    let (mut g, atk) = with_cube(&[6]);
    g.player_mut(P0).library.clear();
    let life = g.player(P0).life;
    fire(&mut g, &atk);
    assert!(g.player(P0).library.is_empty());
    assert!(g.player(P0).alive && g.player(P0).life == life, "no draw and no loss");
    assert_eq!(stat(&g, "jr_cube_cast"), 0);
}

#[test]
fn t11_only_lands_in_the_six_casts_nothing_and_changes_no_count() {
    let (mut g, atk) = with_cube(&[9]);
    top(&mut g, &["Forest", "Island", "Mountain", "Plains", "Swamp", "Bayou"]);
    let (n, tot) = (g.player(P0).library.len(), total(&g));
    fire(&mut g, &atk);
    assert_eq!(g.player(P0).library.len(), n);
    assert_eq!(total(&g), tot);
    assert_eq!(stat(&g, "jr_cube_cast"), 0);
    assert!(g.player(P0).lands.is_empty(), "nothing was put onto the battlefield either");
}

#[test]
fn t12_a_permanent_cast_free_pays_nothing_and_is_not_attacking() {
    let (mut g, atk) = with_cube(&[6]);
    lands(&mut g, P0, "Forest", 2, false);
    top(&mut g, &["Hellkite Tyrant", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let (tax, spells) = (g.player(P0).tax, g.player(P0).spells_this_turn);
    fire(&mut g, &atk);
    let t = perms_named(&g, P0, "Hellkite Tyrant");
    assert_eq!(t.len(), 1);
    assert!(!g.perm(t[0]).tapped, "it enters untapped");
    assert!(!g.in_combat.contains(&t[0]) && !g.player(P0).attackers.contains(&t[0]), "and not attacking");
    assert!(g.player(P0).lands.iter().all(|&l| !g.perm(l).tapped), "no land was tapped");
    assert_eq!(pool_total(&g, P0), 0);
    assert_eq!(g.player(P0).tax, tax, "commander tax is unchanged");
    assert_eq!(g.player(P0).spells_this_turn, spells + 1, "it was cast");
}

#[test]
fn t13_tiamat_cast_off_the_cube_searches_for_five_dragons() {
    let (mut g, atk) = with_cube(&[7]);
    top(&mut g, &["Tiamat", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let hand = g.player(P0).hand.len();
    fire(&mut g, &atk);
    assert!(has_perm(&g, P0, "Tiamat"));
    assert_eq!(g.player(P0).hand.len(), hand + 5, "\"if you cast it\": five Dragons to hand");
}

#[test]
fn t14_the_rest_are_on_the_bottom_before_the_spell_resolves() {
    // Nature's Lore (cast free, cap 2) must find Bayou, which is one of the five put on the bottom: with the five still
    // held in the trigger's hands the library would have no Forest to fetch
    let (mut g, atk) = with_cube(&[2]);
    only(&mut g, &["Nature's Lore", "Bayou", "Island", "Swamp", "Plains", "Mountain"], 8);
    fire(&mut g, &atk);
    assert_eq!(stat(&g, "jr_cube_cast"), 1);
    assert!(land_named(&g, "Bayou"), "Nature's Lore found the only Forest, from the bottom five");
}

#[test]
fn t14b_a_tutor_cast_off_the_cube_can_find_one_of_the_five() {
    let (mut g, atk) = with_cube(&[2]);
    only(&mut g, &["Demonic Tutor", "Terror of the Peaks", "Island", "Swamp", "Plains", "Mountain"], 8);
    fire(&mut g, &atk);
    assert_eq!(stat(&g, "jr_cube_cast"), 1);
    assert!(g.player(P0).hand.iter().any(|&c| &*g.db.get(c).name == "Terror of the Peaks"));
}

#[test]
fn t15_an_extra_combat_triggers_again() {
    let (mut g, atk) = with_cube(&[6]);
    top(&mut g, &["Forest", "Island", "Mountain", "Plains", "Swamp", "Bayou"]);
    fire(&mut g, &atk);
    fire(&mut g, &atk);
    assert_eq!(stat(&g, "jr_cube_trigger"), 2);
}

#[test]
fn t16_an_opponents_attack_does_not_trigger_the_cube() {
    let (mut g, _) = with_cube(&[]);
    let theirs = token(&mut g, P1, 6);
    top(&mut g, &["Hellkite Tyrant", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let lib = g.player(P0).library.clone();
    combat::attack_triggers(&mut g, P1, &[theirs], P0).unwrap();
    assert_eq!(stat(&g, "jr_cube_trigger"), 0);
    assert_eq!(g.player(P0).library, lib);
}

#[test]
fn t17_the_trigger_still_resolves_after_the_cube_is_bounced() {
    let (mut g, atk) = with_cube(&[6]);
    let cube = perms_named(&g, P0, CUBE)[0];
    top(&mut g, &["Hellkite Tyrant", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    g.resolving += 1;
    fire(&mut g, &atk);
    g.resolving -= 1;
    zones::bounce(&mut g, cube).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    assert!(has_perm(&g, P0, "Hellkite Tyrant"), "an ability on the stack is independent of its source");
}

#[test]
fn t18_two_cubes_trigger_twice_on_different_cards() {
    let (mut g, atk) = with_cube(&[6]);
    perm(&mut g, P0, CUBE);
    top(
        &mut g,
        &[
            "Hellkite Tyrant",
            "Forest",
            "Island",
            "Mountain",
            "Plains",
            "Swamp",
            "Dragonlord Dromoka",
            "Forest",
            "Island",
            "Mountain",
            "Plains",
            "Swamp",
        ],
    );
    let before = total(&g);
    fire(&mut g, &atk);
    assert_eq!(stat(&g, "jr_cube_trigger"), 2);
    assert!(has_perm(&g, P0, "Hellkite Tyrant") && has_perm(&g, P0, "Dragonlord Dromoka"), "both are cast");
    assert_eq!(total(&g), before);
}

#[test]
fn t19_a_countered_free_spell_goes_to_the_graveyard() {
    let (mut g, atk) = with_cube(&[7]);
    lands(&mut g, P1, "Island", 2, false);
    hand(&mut g, P1, &["Counterspell"]);
    top(&mut g, &["Ancient Brass Dragon", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let before = total(&g);
    fire(&mut g, &atk);
    assert!(!has_perm(&g, P0, "Ancient Brass Dragon"), "the opponent counters the free Dragon");
    let tyrant = card(&g, "Ancient Brass Dragon");
    assert!(g.player(P0).gy.contains(&tyrant), "a countered spell goes to its owner's graveyard");
    assert!(!g.player(P0).library.contains(&tyrant) && !g.player(P0).exile.contains(&tyrant));
    assert_eq!(total(&g), before);
}

// ------------------------------------------------------------------ adversarial: the AI's choice and legality
#[test]
fn t20_the_ai_skips_counterspells_and_wipes() {
    let (mut g, atk) = with_cube(&[5]);
    top(&mut g, &["Crux of Fate", "Fierce Guardianship", "Terror of the Peaks", "Forest", "Island", "Mountain"]);
    fire(&mut g, &atk);
    assert!(has_perm(&g, P0, "Terror of the Peaks"));
    assert_eq!(stat(&g, "jr_cube_cast"), 1);
    assert!(in_lib(&g, "Crux of Fate") && in_lib(&g, "Fierce Guardianship"));
}

#[test]
fn t21_removal_with_nothing_to_hit_and_a_wipe_are_not_cast() {
    let (mut g, atk) = with_cube(&[6]);
    top(&mut g, &["Crux of Fate", "Swords to Plowshares", "Forest", "Island", "Mountain", "Plains"]);
    let (n, tot) = (g.player(P0).library.len(), total(&g));
    fire(&mut g, &atk);
    assert_eq!(stat(&g, "jr_cube_cast"), 0);
    assert_eq!((g.player(P0).library.len(), total(&g)), (n, tot), "all six at the bottom");
    assert!(g.player(P0).gy.is_empty());
}

#[test]
fn t21b_removal_with_a_worthwhile_target_is_cast_at_it() {
    let (mut g, atk) = with_cube(&[1]);
    let victim = perm(&mut g, P1, "Hellkite Tyrant");
    top(&mut g, &["Swords to Plowshares", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    fire(&mut g, &atk);
    assert!(!g.perm(victim).on_bf, "Swords exiled the only creature the table has");
}

#[test]
fn t22_spark_double_and_twinflame_wait_for_the_garth_line() {
    // the line's pieces are in the library and in hand: Garth line alive; Spark Double is held (a Garth to come, Season and
    // Twinflame in hand)
    let mut g = tbl();
    perm(&mut g, P0, CUBE);
    hand(&mut g, P0, &["Garth One-Eye", "Doubling Season", "Twinflame"]);
    lands(&mut g, P0, "Forest", 3, false);
    lands(&mut g, P0, "Island", 1, false);
    lands(&mut g, P0, "Swamp", 1, false);
    lands(&mut g, P0, "Plains", 1, false);
    lands(&mut g, P0, "Mountain", 1, false);
    top(&mut g, &["Spark Double", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let a = token(&mut g, P0, 4);
    assert!(sim_core::impls::t45_urdragon_combos::spark_hold(&g, P0), "precondition: the hold is on");
    fire(&mut g, &[a]);
    assert!(!has_perm(&g, P0, "Spark Double"), "held for the Garth line");
    assert!(in_lib(&g, "Spark Double"));
    // the same with the line dead (no Garth anywhere): it is cast
    let mut g = tbl();
    perm(&mut g, P0, CUBE);
    top(&mut g, &["Spark Double", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let garth = card(&g, "Garth One-Eye");
    g.player_mut(P0).library.retain(|&c| c != garth);
    let a = token(&mut g, P0, 4);
    assert!(!sim_core::impls::t45_urdragon_combos::spark_hold(&g, P0));
    fire(&mut g, &[a]);
    assert_eq!(stat(&g, "jr_cube_cast"), 1, "cast once the line is dead (it enters as a copy of the attacker)");
}

#[test]
fn t22b_twinflame_waits_while_the_garth_line_is_alive_and_is_cast_when_it_is_dead() {
    let mut g = tbl();
    perm(&mut g, P0, CUBE);
    top(&mut g, &["Twinflame", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let a = token(&mut g, P0, 2);
    assert!(sim_core::impls::t45_urdragon_combos::garth_line_alive(&g, P0), "precondition: Garth, Spark, Season held");
    let (spells, tot) = (g.player(P0).spells_this_turn, total(&g));
    fire(&mut g, &[a]);
    assert_eq!(g.player(P0).spells_this_turn, spells, "Twinflame is not cast while the line is alive");
    assert_eq!(total(&g), tot);
    let mut g = tbl();
    perm(&mut g, P0, CUBE);
    top(&mut g, &["Twinflame", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let garth = card(&g, "Garth One-Eye");
    g.player_mut(P0).library.retain(|&c| c != garth);
    let a = token(&mut g, P0, 2);
    assert!(!sim_core::impls::t45_urdragon_combos::garth_line_alive(&g, P0));
    let spells = g.player(P0).spells_this_turn;
    fire(&mut g, &[a]);
    assert_eq!(g.player(P0).spells_this_turn, spells + 1, "cast once the line is dead");
}

#[test]
fn t23_a_cast_lock_keeps_everything_in_the_library() {
    for lock in ["Drannith Magistrate", "Rule of Law"] {
        let (mut g, atk) = with_cube(&[6]);
        perm(&mut g, P1, lock);
        if lock == "Rule of Law" {
            let st = g.turn_stamp();
            let sol = card(&g, "Sol Ring");
            g.player_mut(P0).turn_casts = Some((st, vec![sol])); // one spell already cast this turn
        }
        top(&mut g, &["Hellkite Tyrant", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
        let (n, tot) = (g.player(P0).library.len(), total(&g));
        fire(&mut g, &atk);
        assert!(!has_perm(&g, P0, "Hellkite Tyrant"), "{lock}");
        assert_eq!((g.player(P0).library.len(), total(&g)), (n, tot), "{lock}: nothing vanished");
    }
}

#[test]
fn t24_cost_increases_are_still_paid_for_a_free_cast() {
    // the function itself
    let mut g = tbl();
    let sol = card(&g, "Sol Ring");
    assert_eq!(cost_of_free(&g, P0, sol), (0, String::new()), "no increase: free");
    assert_eq!(cost_of(&g, P0, sol), (1, String::new()), "cost_of is the printed cost, unchanged");
    perm(&mut g, P1, "Grand Arbiter Augustin IV");
    assert_eq!(cost_of_free(&g, P0, sol), (1, String::new()), "Grand Arbiter Augustin IV: {{1}} more");
    perm(&mut g, P2, "Aura of Silence");
    assert_eq!(cost_of_free(&g, P0, sol), (3, String::new()), "plus Aura of Silence's {{2}} on an artifact");
    // the Eminence takes the {1} off a Dragon spell
    let tyrant = card(&g, "Hellkite Tyrant");
    assert_eq!(cost_of_free(&g, P0, tyrant), (0, String::new()), "Eminence cancels the {{1}} on a Dragon");
}

#[test]
fn t24b_the_ai_pays_the_increase_when_it_can_and_skips_the_card_when_it_cannot() {
    for open in [1, 0] {
        let (mut g, atk) = with_cube(&[1]);
        perm(&mut g, P1, "Grand Arbiter Augustin IV");
        let ls = lands(&mut g, P0, "Forest", open, false);
        top(&mut g, &["Sol Ring", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
        let tot = total(&g);
        fire(&mut g, &atk);
        assert_eq!(has_perm(&g, P0, "Sol Ring"), open == 1, "{open} land open");
        if open == 1 {
            assert!(g.perm(ls[0]).tapped, "the {{1}} was paid");
        } else {
            assert!(in_lib(&g, "Sol Ring"), "it went to the bottom");
        }
        assert_eq!(total(&g), tot);
    }
}

#[test]
fn t24c_a_dragon_under_the_increase_with_eminence_costs_nothing() {
    let (mut g, atk) = with_cube(&[6]);
    perm(&mut g, P1, "Grand Arbiter Augustin IV");
    top(&mut g, &["Hellkite Tyrant", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    fire(&mut g, &atk);
    assert!(has_perm(&g, P0, "Hellkite Tyrant"), "no land needed");
}

#[test]
fn t24d_two_increases_add_up() {
    for (lands_open, cast) in [(2, false), (3, true)] {
        let (mut g, atk) = with_cube(&[1]);
        perm(&mut g, P1, "Grand Arbiter Augustin IV");
        perm(&mut g, P2, "Aura of Silence");
        lands(&mut g, P0, "Forest", lands_open, false);
        top(&mut g, &["Sol Ring", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
        fire(&mut g, &atk);
        assert_eq!(has_perm(&g, P0, "Sol Ring"), cast, "{lands_open} lands for {{3}}");
    }
}

#[test]
fn t24e_trinisphere_makes_a_free_spell_cost_three() {
    let g = {
        let mut g = tbl();
        perm(&mut g, P1, "Trinisphere");
        g
    };
    let sol = card(&g, "Sol Ring");
    assert_eq!(cost_of_free(&g, P0, sol).0, 3);
}

#[test]
fn t25_the_ai_skips_an_x_spell() {
    let (mut g, atk) = with_cube(&[3]);
    top(&mut g, &["Walking Ballista", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let n = g.player(P0).library.len();
    fire(&mut g, &atk);
    assert!(!has_perm(&g, P0, "Walking Ballista"));
    assert_eq!(g.player(P0).library.len(), n);
}

#[test]
fn t26_a_mandatory_additional_cost_is_paid_or_the_card_skipped() {
    // a creature to sacrifice besides the attacker
    let (mut g, atk) = with_cube(&[1]);
    let fodder = token(&mut g, P0, 1);
    top(&mut g, &["Village Rites", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let hand = g.player(P0).hand.len();
    fire(&mut g, &atk);
    assert_eq!(stat(&g, "jr_cube_cast"), 1);
    assert!(!g.perm(fodder).on_bf || !g.perm(atk[0]).on_bf, "a creature was sacrificed");
    assert_eq!(g.player(P0).hand.len(), hand + 2, "Village Rites drew two");
    // nothing that can be sacrificed: Alexios can't be, and it is the only creature
    let mut g = tbl();
    perm(&mut g, P0, CUBE);
    let alexios = perm(&mut g, P0, "Alexios, Deimos of Kosmos");
    top(&mut g, &["Village Rites", "Forest", "Island", "Mountain", "Plains", "Swamp"]);
    let tot = total(&g);
    fire(&mut g, &[alexios]);
    assert_eq!(stat(&g, "jr_cube_cast"), 0, "nothing to sacrifice: skipped");
    assert_eq!(total(&g), tot);
    assert!(in_lib(&g, "Village Rites"));
}

#[test]
fn t27_ward_two() {
    let mut g = tbl();
    let cube = perm(&mut g, P0, CUBE);
    assert_eq!(g.db.get(card(&g, CUBE)).ward, 2);
    // an opponent with nothing to pay with: the effect is countered and the Cube stays
    removal::apply_removal(&mut g, Some(P1), cube, "destroy", None).unwrap();
    assert!(g.perm(cube).on_bf, "ward {{2}} unpaid");
    // with two open: paid, and the Cube is destroyed
    let ls = lands(&mut g, P1, "Island", 2, false);
    removal::apply_removal(&mut g, Some(P1), cube, "destroy", None).unwrap();
    assert!(!g.perm(cube).on_bf, "ward {{2}} paid");
    assert!(ls.iter().all(|&l| g.perm(l).tapped));
    // the controller pays nothing to target its own
    let mut g = tbl();
    let cube = perm(&mut g, P0, CUBE);
    removal::apply_removal(&mut g, Some(P0), cube, "destroy", None).unwrap();
    assert!(!g.perm(cube).on_bf);
}

#[test]
fn t28_the_full_combat_path_triggers_once_per_combat() {
    let mut g = tbl();
    perm(&mut g, P0, CUBE);
    perm(&mut g, P0, "Goldspan Dragon");
    top(&mut g, &["Forest", "Island", "Mountain", "Plains", "Swamp", "Bayou"]);
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(stat(&g, "jr_cube_trigger"), 1);
}

#[test]
fn the_cube_has_threat_value_and_no_ability_text() {
    let g = tbl();
    let c = card(&g, CUBE);
    assert_eq!(g.registry.get(c).and_then(|i| i.pval), Some(5.0));
    assert!(g.db.get(c).abilities.is_empty(), "dsl = []: the card code is the only path");
}
