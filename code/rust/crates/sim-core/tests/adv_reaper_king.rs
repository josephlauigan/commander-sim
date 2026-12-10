//! Adversarial tests for Reaper King (impls/karn_gilded_cards.rs `reaper_king_etb`, the AI valuations in `t2::blink_value`,
//! `t2::pod`, `karn_gilded_cards::copy_value`, `t6_copies::copy_value`, and the legend rule in `engine/life.rs`), written
//! from the build spec (/tmp/handoff/opus-lists-1127.md section 5) and the Oracle text, not from what the code does:
//!   - "Other Scarecrows you control get +1/+1."
//!   - "Whenever another Scarecrow you control enters, destroy target permanent."
//!
//! Tests whose names start with `limit_` pin a NAMED LIMIT: they assert what the engine does today and say what the rules
//! would give; if the engine ever changes they fail and are to be turned round.

mod play_common;
use play_common::*;
use sim_core::engine::control::{self, Duration};
use sim_core::engine::{repl, zones};
use sim_core::state::{DataKey, Step, Val};
use std::sync::Arc;

const RK: &str = "Reaper King";
const TILLER: &str = "Dread Tiller";
const REAPER: &str = "The Reaper, King No More";
const KARN: &str = "Karn, Gilded Guardian";
const NORN: &str = "Elesh Norn, Mother of Machines";
const BEARS: &str = "Ainok Strike Leader"; // a 2/2
const DRAGON: &str = "Glorybringer"; // a 4/4

fn tbl() -> Game {
    let mut g = table(&["karn_gilded", "yshtola"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

/// a person at P0's seat answering the destroy question with the first choice containing `pick` (None: the first)
fn person(g: &mut Game, pick: Option<&'static str>) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.prompt.contains("destroy which permanent") {
            Answer::Pick(pick.and_then(|w| r.choices.iter().position(|c| c.contains(w))).unwrap_or(0))
        } else {
            Answer::Action(json!({"do": "pass"}))
        }
    }));
    g.humans.add(P0, h.clone());
    h
}

// ======================================================== who controls it
#[test]
fn a_stolen_reaper_king_works_for_its_controller_and_not_for_its_owner() {
    let mut g = tbl();
    let rk = perm(&mut g, P0, RK);
    assert!(control::gain_control(&mut g, P1, rk, Duration::Permanent));
    let mine = perm(&mut g, P0, "Sol Ring");
    let theirs = perm(&mut g, P1, "Mind Stone");
    let t0 = perm(&mut g, P0, TILLER); // P0's Scarecrow: not "you control" for P1's Reaper King, and P0 has none of its own now
    assert!(on(&g, mine) && on(&g, theirs), "P0's Scarecrow does not trigger the Reaper King P1 controls");
    assert!(on(&g, t0));
    perm(&mut g, P1, TILLER); // P1's Scarecrow: the Reaper King P1 controls destroys one of P0's permanents
    assert!(!on(&g, mine) || !on(&g, t0), "P1's Reaper King takes one of P0's permanents");
    assert!(on(&g, theirs), "never P1's own");
}

#[test]
fn an_opposing_scarecrow_with_their_own_reaper_king_takes_our_karn_if_it_is_the_best() {
    let mut g = tbl();
    perm(&mut g, P1, RK);
    let karn = perm(&mut g, P0, KARN);
    perm(&mut g, P1, TILLER);
    assert!(!on(&g, karn), "for an opponent's AI Karn is an opposing permanent like any other");
}

// ======================================================== legality
#[test]
fn a_person_may_destroy_their_own_hexproof_permanent_but_is_not_offered_their_own_shroud_one() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    let hex = perm(&mut g, P0, "Sylvan Caryatid"); // hexproof stops only opponents
    perm(&mut g, P0, "Argothian Enchantress"); // shroud stops everyone
    perm(&mut g, P1, DRAGON);
    let h = person(&mut g, Some("Sylvan Caryatid"));
    perm(&mut g, P0, TILLER);
    let q = h.asked().into_iter().find(|r| r.prompt.contains("destroy which permanent")).expect("asked");
    let labels = q.choices.join(" | ");
    assert!(labels.contains("Sylvan Caryatid"), "{labels}");
    assert!(!labels.contains("Argothian Enchantress"), "{labels}");
    assert!(!on(&g, hex), "destroyed");
}

#[test]
fn a_person_is_not_offered_an_opponents_hexproof_permanent() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    perm(&mut g, P1, "Sylvan Caryatid");
    let h = person(&mut g, None);
    perm(&mut g, P0, TILLER);
    let q = h.asked().into_iter().find(|r| r.prompt.contains("destroy which permanent")).expect("asked");
    assert!(!q.choices.join(" | ").contains("Sylvan Caryatid"));
}

#[test]
fn the_ai_skips_a_creature_with_hexproof_from_a_colour_of_the_source() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    let pro = perm(&mut g, P1, DRAGON);
    g.perm_mut(pro).eot_kw.push("hx_B"); // hexproof from black: Reaper King is black too
    let other = perm(&mut g, P1, "Mind Stone");
    perm(&mut g, P0, TILLER);
    assert!(on(&g, pro));
    assert!(!on(&g, other));
}

#[test]
fn a_phased_out_permanent_is_not_a_target() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    let out = perm(&mut g, P1, DRAGON);
    g.perm_mut(out).phased = true;
    let other = perm(&mut g, P1, "Mind Stone");
    perm(&mut g, P0, TILLER);
    assert!(on(&g, out));
    assert!(!on(&g, other));
}

// ======================================================== the AI's ranking
#[test]
fn the_ai_takes_an_opposing_commander_over_a_bigger_permanent() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    let big = perm(&mut g, P1, DRAGON);
    let cmd = perm(&mut g, P1, BEARS);
    g.perm_mut(cmd).is_cmd = true;
    perm(&mut g, P0, "Sol Ring"); // not a target
    perm(&mut g, P0, "Vampire Nighthawk");
    perm(&mut g, P0, TILLER);
    assert!(!on(&g, cmd), "the commander of the opponent whose board is worth most");
    assert!(on(&g, big) || g.perm(big).plus < 0);
}

#[test]
fn the_ai_takes_a_stax_piece_over_a_slightly_better_body() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    let study = perm(&mut g, P1, "Rhystic Study");
    let body = perm(&mut g, P1, BEARS);
    perm(&mut g, P0, TILLER);
    assert!(!on(&g, study), "a stax piece");
    assert!(on(&g, body));
}

#[test]
fn the_ai_takes_an_untapped_mana_creature_in_the_first_rounds() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    g.round = 1;
    let elf = perm(&mut g, P1, "Llanowar Elves");
    let rock = perm(&mut g, P1, "Mind Stone");
    perm(&mut g, P0, TILLER);
    assert!(!on(&g, elf));
    assert!(on(&g, rock));
}

#[test]
fn a_creature_that_comes_back_is_not_the_kill() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    let undying = perm(&mut g, P1, "Young Wolf"); // undying: it would return with a counter
    let plain = perm(&mut g, P1, "Llanowar Elves");
    perm(&mut g, P0, TILLER);
    assert!(on(&g, undying) || g.perm(undying).plus > 0, "it came back or was left alone: a gift, not a kill");
    assert!(!on(&g, plain));
}

#[test]
fn the_destroy_goes_to_a_land_when_nothing_else_is_worth_it_the_key_land_first() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    lands(&mut g, P1, "Forest", 2, false);
    lands(&mut g, P1, "Gaea's Cradle", 1, false);
    let tok = token(&mut g, P1, 3); // a token worth under the floor, that the Tiller's counter does not kill
    perm(&mut g, P0, TILLER);
    let names: Vec<String> = g.player(P1).lands.iter().map(|&l| g.db.get(g.perm(l).card()).name.to_string()).collect();
    assert_eq!(names.len(), 2, "one land destroyed: {names:?}");
    assert!(!names.iter().any(|n| n == "Gaea's Cradle"), "the key land: {names:?}");
    assert!(on(&g, tok));
}

// ======================================================== doublers and the second instance
#[test]
fn the_second_instance_with_no_opposing_permanent_left_takes_something_of_ours() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    perm(&mut g, P0, NORN);
    let theirs = perm(&mut g, P1, "Sol Ring"); // one target for two instances
    let tok = token(&mut g, P0, 1);
    perm(&mut g, P0, TILLER);
    assert!(!on(&g, theirs), "the first instance takes the opposing permanent");
    assert!(!on(&g, tok), "the second finds none: the trigger must target, so it takes our worst (the token)");
}

#[test]
fn a_fire_crystal_copy_of_the_reaper_destroys_once_and_the_real_reaper_stays() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    perm(&mut g, P1, "Sol Ring");
    perm(&mut g, P1, "Mind Stone");
    let r = perm(&mut g, P0, REAPER); // takes the Sol Ring
    let before = g.player(P1).perms.len();
    zones::token_copy_of(&mut g, P0, r, &[(DataKey::CopySac, Val::Player(P0))]).unwrap();
    assert_eq!(g.player(P1).perms.len(), before - 1, "one destroy for the copy entering");
    assert!(on(&g, r), "the legend rule keeps the card");
}

// ======================================================== the legend rule, the Mirror and the copy
#[test]
fn the_legend_rule_still_keeps_the_better_of_two_ordinary_legends() {
    // the Mirror rule must change nothing else: two real Reaper Kings, one tapped, one untapped: the untapped stays
    let mut g = tbl();
    let a = perm(&mut g, P0, RK);
    perm(&mut g, P1, "Sol Ring"); // for the real card's destroy to take
    g.perm_mut(a).tapped = true;
    let tok = zones::token_copy_of(&mut g, P0, a, &[]).unwrap();
    assert_eq!(tok.len(), 1);
    assert!(!on(&g, a) || !on(&g, tok[0]), "the legend rule left one");
    assert!(on(&g, tok[0]) && !on(&g, a), "the untapped copy beat the tapped card: the unchanged measures");
}

// ======================================================== limits
/// NAMED LIMIT 1 (changelings): the engine's all-types list has no Scarecrow, so a changeling is not a Scarecrow. The rules
/// give it every creature type, Scarecrow included, and Reaper King would trigger.
#[test]
fn limit_a_changeling_is_not_a_scarecrow() {
    let mut g = tbl();
    perm(&mut g, P0, RK);
    let big = perm(&mut g, P1, DRAGON);
    perm(&mut g, P0, "Changeling Outcast");
    assert!(on(&g, big), "no trigger today (the rules: a changeling is a Scarecrow, the Dragon would be destroyed)");
}

/// a Scarecrow entering when Reaper King entered at the same time is a named limit (2): permanents enter one at a time here,
/// so Reaper King entering after the Tiller does not see it (the rules, CR 603.6a, say it does)
#[test]
fn limit_reaper_king_entering_after_a_scarecrow_does_not_see_it() {
    let mut g = tbl();
    let big = perm(&mut g, P1, DRAGON);
    perm(&mut g, P0, TILLER);
    perm(&mut g, P0, RK);
    assert!(on(&g, big) || g.perm(big).plus < 0, "no destroy: one at a time (a simultaneous entry would trigger it)");
}

// ======================================================== counters and the lord
#[test]
fn the_lords_pump_does_not_stack_with_a_second_reaper_king_for_the_reaper_king_itself() {
    let mut g = tbl();
    let a = perm(&mut g, P0, RK);
    perm(&mut g, P1, "Sol Ring"); // for the destroy to take
    let t = perm(&mut g, P0, TILLER);
    let n = g.perm(t).plus;
    repl::put_counters(&mut g, P0, t, -n); // no counters: 3/5 under the lord
    let p0 = sim_core::engine::values::epow(&g, t);
    // an opponent's Reaper King pumps only its own controller's Scarecrows
    perm(&mut g, P1, RK);
    assert_eq!(sim_core::engine::values::epow(&g, t), p0);
    assert_eq!(sim_core::engine::values::epow(&g, a), 6);
}
