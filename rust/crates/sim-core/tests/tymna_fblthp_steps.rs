//! Damage-step timing and arming regressions for Fblthp's library-out trigger.
mod play_common;
use play_common::*;
use sim_core::engine::{combat, zones};
use sim_core::impls::library_out as out;
use sim_core::state::Step;
use std::sync::{Arc, Mutex};

const FB: &str = "Fblthp, Impossibly Lost";

fn game() -> (Game, PermId) {
    let mut g = table(&["tymna_thrasios", "sheoldred", "gix"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    let f = perm(&mut g, P0, FB);
    g.perm_mut(f).sick = true;
    g.player_mut(P0).library.truncate(20);
    (g, f)
}

#[test]
fn first_strike_resolves_before_the_regular_attackers_connect() {
    let (mut g, f) = game();
    let a = token(&mut g, P0, 2);
    g.perm_mut(a).eot_kw.push("first strike".into());
    token(&mut g, P0, 2);
    g.player_mut(P0).library.truncate(3);
    seat(&mut g, P0, vec![picks(&[0, 1]), pick(0)]);
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.player(P1).life, 36);
    assert_eq!(g.player(P0).hand.len(), 2);
    assert_eq!(g.player(P0).library.len(), 2);
    assert!(!g.perm(f).on_bf && !g.over);
}

#[test]
fn all_defenders_take_first_strike_before_the_trigger_resolves() {
    let (mut g, _) = game();
    for _ in 0..2 {
        let a = token(&mut g, P0, 2);
        g.perm_mut(a).eot_kw.push("double strike".into());
    }
    // Both first-strike hits happen, then drawing the two-card library wins before either regular hit.
    g.player_mut(P0).library.truncate(2);
    seat(&mut g, P0, vec![picks(&[0, 1]), pick(2), pick(0), pick(1)]);
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.winner, Some(P0));
    assert_eq!(g.player(P1).life, 38);
    assert_eq!(g.player(P2).life, 38);
}

#[test]
fn simultaneous_death_preserves_trigger_in_either_attacker_order() {
    for source_first in [false, true] {
        let (mut g, f) = game();
        g.perm_mut(f).sick = false;
        let a = token(&mut g, P0, 2);
        g.perm_mut(a).fly = true;
        token(&mut g, P1, 3);
        let order = if source_first { vec![0, 1] } else { vec![1, 0] };
        seat(&mut g, P0, vec![picks(&order), pick(0)]);
        combat::combat(&mut g, P0).unwrap();
        assert!(!g.perm(f).on_bf);
        assert_eq!(g.player(P1).life, 38);
        assert_eq!(g.player(P0).hand.len(), 2);
        assert_eq!(g.player(P0).library.len(), 18); // only the two draws, no dead-source shuffle
    }
}

#[test]
fn a_source_killed_in_first_strike_cannot_see_regular_damage() {
    let (mut g, f) = game();
    g.perm_mut(f).sick = false;
    let a = token(&mut g, P0, 2);
    g.perm_mut(a).fly = true;
    let b = token(&mut g, P1, 3);
    g.perm_mut(b).eot_kw.push("first strike".into());
    seat(&mut g, P0, vec![picks(&[0, 1]), pick(0)]);
    combat::combat(&mut g, P0).unwrap();
    assert!(!g.perm(f).on_bf);
    assert_eq!(g.player(P1).life, 38);
    assert!(g.player(P0).hand.is_empty());
}

#[test]
fn phasing_in_response_keeps_the_source_on_the_battlefield() {
    let (mut g, f) = game();
    let a = token(&mut g, P0, 2);
    hand(&mut g, P0, &["Teferi's Protection", "Demonic Consultation"]);
    pool(&mut g, P0, &[('W', 3)]);
    let cast = Mutex::new(false);
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                let mut cast = cast.lock().unwrap();
                if !*cast && r.prompt.contains("Fblthp") {
                    *cast = true;
                    return Answer::Action(json!({"do":"cast", "card":0}));
                }
                return Answer::Action(json!({"do":"pass"}));
            }
            Answer::Pick(0)
        })),
    );
    out::fblthp_damage(&mut g, P0, &[a]).unwrap();
    assert_eq!(g.player(P0).hand.len(), 3);
    assert!(g.perm(f).on_bf && g.perm(f).phased);
}

#[test]
fn a_copy_shuffles_its_real_card_into_its_owners_library() {
    let (mut g, f) = game();
    let copy = perm(&mut g, P0, "Spark Double");
    let physical = card(&g, "Spark Double");
    assert_eq!(g.perm(copy).phys, Some(physical));
    zones::exile_perm(&mut g, f).unwrap();
    let a = token(&mut g, P0, 2);
    out::fblthp_damage(&mut g, P0, &[a]).unwrap();
    assert!(!g.perm(copy).on_bf);
    assert!(g.player(P0).library.contains(&physical));
}

#[test]
fn reservation_expires_in_every_opponents_turn_window() {
    let (mut g, _) = game();
    token(&mut g, P0, 2);
    hand(&mut g, P0, &["Demonic Consultation"]);
    lands(&mut g, P0, "Swamp", 1, false);
    assert!(out::arm_fblthp(&mut g, P0).unwrap());
    assert!(out::fblthp_armed_now(&g, P0));
    for p in [P1, P2] {
        g.active = Some(p);
        for step in [Step::Main1, Step::Main2, Step::End] {
            g.step = step;
            assert!(!out::fblthp_armed_now(&g, P0));
        }
    }
}

#[test]
fn empty_library_arms_and_wins_without_an_emptier() {
    let (mut g, _) = game();
    token(&mut g, P0, 2);
    g.player_mut(P0).library.clear();
    assert!(out::fblthp_armable(&g, P0, true));
    assert!(out::arm_fblthp(&mut g, P0).unwrap());
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.winner, Some(P0));
    assert_eq!(g.wintype, Some("Fblthp"));
}

#[test]
fn first_strike_at_a_later_defender_still_precedes_regular_damage() {
    let (mut g, _) = game();
    token(&mut g, P0, 2);
    let a = token(&mut g, P0, 2);
    g.perm_mut(a).eot_kw.push("first strike".into());
    g.player_mut(P0).library.truncate(3);
    seat(&mut g, P0, vec![picks(&[0, 1]), pick(2), pick(0), pick(1)]);
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.player(P1).life, 38);
    assert_eq!(g.player(P2).life, 38);
    assert_eq!(g.player(P0).hand.len(), 2);
    assert_eq!(g.player(P0).library.len(), 2);
    assert!(!g.over);
}

#[test]
fn double_strike_carries_nonlethal_blocker_damage_to_the_regular_step() {
    let (mut g, _) = game();
    let a = token(&mut g, P0, 2);
    g.perm_mut(a).eot_kw.push("double strike".into());
    let flying = token(&mut g, P0, 2);
    g.perm_mut(flying).fly = true;
    let b = token(&mut g, P1, 3);
    seat(&mut g, P0, vec![picks(&[0, 1]), pick(0)]);
    combat::combat(&mut g, P0).unwrap();
    assert!(!g.perm(b).on_bf, "two hits of two kill the 3/3");
    assert!(!g.perm(a).on_bf, "the blocker deals its three in the regular step");
    assert_eq!(g.player(P1).life, 38);
    assert_eq!(g.player(P0).hand.len(), 2);
}

#[test]
fn empty_library_can_cast_the_source_without_reserving_an_emptier() {
    let (mut g, f) = game();
    zones::leave(&mut g, f).unwrap();
    hand(&mut g, P0, &[FB]);
    lands(&mut g, P0, "Island", 2, false);
    token(&mut g, P0, 2);
    g.player_mut(P0).library.clear();
    assert!(out::arm_fblthp(&mut g, P0).unwrap());
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.winner, Some(P0));
}
