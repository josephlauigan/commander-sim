//! Follow-up probes for skipped turns, departed players, ward and newly modelled cards.
use sim_core::control::Answer;
use sim_core::engine::{cast, life, stack, turn, ward};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::state::{Ctx, Game, LockEnd, LockKind, Step};
use sim_core::testkit::*;
use std::sync::Arc;
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
fn game() -> Game {
    let mut g = table(&["arzakon_retired", "krenko-mono-red-goblins", "captain_sisay"]);
    g.round = 6;
    g.turn_round = 6;
    g.active = Some(P);
    g.step = Step::Main1;
    for p in [P, Q, R] {
        g.player_mut(p).hand.clear();
    }
    g
}
#[test]
fn phased_permanents_do_not_charge_ward() {
    let mut g = game();
    let w = perm(&mut g, Q, "Kappa Cannoneer");
    g.perm_mut(w).phased = true;
    assert!(ward::pay_ward(&mut g, P, w).unwrap());
    assert!(!ward::has_ward(&g, w));
}
#[test]
fn a_multiplier_with_its_abilities_removed_does_not_modify_damage() {
    let mut g = game();
    let m = perm(&mut g, P, "Twinflame Tyrant");
    g.perm_mut(m).neutered = true;
    life::lose_life(&mut g, Q, 2, Some(P), "burn", None).unwrap();
    assert_eq!(g.player(Q).life, 38);
}
#[test]
fn loyalty_uses_in_an_opponents_turn_do_not_consume_the_next_own_turn() {
    let mut g = game();
    g.active = Some(Q);
    let w = perm(&mut g, P, "The Wandering Emperor");
    let options = sim_core::impls::common::walker_options(&mut g, w, P, Some(false)).unwrap();
    let a = options.into_iter().find(|o| o.label.contains("+1")).unwrap().act.unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P, &a).unwrap());
    turn::step_start(&mut g, P).unwrap();
    g.step = Step::Main1;
    assert!(!sim_core::impls::common::walker_options(&mut g, w, P, Some(false)).unwrap().is_empty());
}
#[test]
fn a_departed_players_until_next_turn_effect_ends_at_their_next_turn_position() {
    for end in [LockEnd::TurnOf(Q, 5), LockEnd::ThroughNextTurn(Q, 5)] {
        let mut g = game();
        g.player_mut(Q).turns = 5;
        g.player_mut(Q).begun_round = Some(5);
        cast::add_cast_lock(&mut g, P, LockKind::AllSpells, end);
        g.player_mut(Q).alive = false;
        let c = card(&g, "Sol Ring");
        assert!(!cast::castable(&g, P, c, "hand"), "holds before Q's position");
        g.active = Some(R);
        assert!(cast::castable(&g, P, c, "hand"), "expired after Q's position");
    }
}
#[test]
fn skipped_turns_do_not_expire_until_next_turn_pt() {
    let mut g = game();
    g.player_mut(P).turns = 5;
    let m = token(&mut g, Q, 4);
    sim_core::impls::lili_last_hope::pt_until_next_turn(&mut g, P, m, -2, -1);
    g.player_mut(P).skip_turns = 1;
    g.round = 7;
    g.turn_round = 7;
    g.active = Some(R);
    assert_eq!(sim_core::impls::lili_last_hope::until_pt(&g, m), (-2, -1));
    turn::step_start(&mut g, P).unwrap();
    assert_eq!(sim_core::impls::lili_last_hope::until_pt(&g, m), (0, 0));
}
#[test]
fn comet_resolver_pays_all_wards_before_any_share() {
    let mut g = game();
    let normal = token(&mut g, Q, 10);
    let warded = perm(&mut g, Q, "Kappa Cannoneer");
    let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Pick(0)));
    g.humans.add(P, h);
    let c = card(&g, "Comet Storm");
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(&mut g, P, c, &Ctx { x: 1, kicks: 1, perms: vec![normal, warded], ..Default::default() }).unwrap();
    assert_eq!(life::marked(&g, normal), 0);
    assert_eq!(life::marked(&g, warded), 0);
}
#[test]
fn defilers_annihilator_reads_current_counters_and_sacrifices_as_one_batch() {
    let mut g = game();
    let u = perm(&mut g, P, "Ulamog, the Defiler");
    g.perm_mut(u).plus = 2;
    lands(&mut g, Q, "Forest", 4, false);
    let n = g.player(Q).lands.len();
    sim_core::engine::hooks::fire_trigger(
        &mut g,
        sim_core::hooks::Event::Attack,
        sim_core::hooks::Call::Attack { p: P, atk: vec![u], d: Q },
    )
    .unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(Q).lands.len(), n - 2);
}
#[test]
fn intervention_settles_all_target_wards_before_destroying_anything() {
    let mut g = game();
    let a = perm(&mut g, Q, "Thran Dynamo");
    let b = perm(&mut g, Q, "Kappa Cannoneer");
    let c = card(&g, "Heliod's Intervention");
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(&mut g, P, c, &Ctx { x: 2, rem_kind: Some("destroy"), ..Default::default() }).unwrap();
    assert!(g.perm(a).on_bf && g.perm(b).on_bf);
}
#[test]
fn repel_unpaid_ward_prevents_both_taps_and_the_draw() {
    let mut g = game();
    let a = token(&mut g, Q, 10);
    let b = perm(&mut g, Q, "Kappa Cannoneer");
    let c = card(&g, "Repel the Darkness");
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    let n = g.player(P).hand.len();
    // the warded creature is the chosen target (left to choose, the AI names only what it can pay for)
    f(&mut g, P, c, &Ctx { target: Some(b), ..Default::default() }).unwrap();
    assert!(!g.perm(a).tapped && !g.perm(b).tapped);
    assert_eq!(g.player(P).hand.len(), n);
}
#[test]
fn strings_never_names_a_ward_it_cannot_pay() {
    let mut g = game();
    let a = token(&mut g, Q, 10);
    let b = perm(&mut g, Q, "Kappa Cannoneer");
    let c = card(&g, "Hidden Strings");
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(&mut g, P, c, &Ctx::default()).unwrap();
    assert!(g.perm(a).tapped && !g.perm(b).tapped);
}
#[test]
fn casualties_never_names_a_ward_it_cannot_pay() {
    let mut g = game();
    let a = perm(&mut g, Q, "Sol Ring");
    let b = perm(&mut g, Q, "Sauron, the Dark Lord");
    let c = card(&g, "Casualties of War");
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(&mut g, P, c, &Ctx::default()).unwrap();
    assert!(!g.perm(a).on_bf && g.perm(b).on_bf);
}
#[test]
fn casualties_selects_distinct_removals_when_one_permanent_has_two_types() {
    let mut g = game();
    let a = perm(&mut g, Q, "Platinum Angel");
    let b = perm(&mut g, Q, "Meren of Clan Nel Toth");
    let c = card(&g, "Casualties of War");
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    f(&mut g, P, c, &Ctx::default()).unwrap();
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf);
}
