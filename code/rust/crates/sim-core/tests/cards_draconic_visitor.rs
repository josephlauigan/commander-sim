//! Visitor replacement, iterative loop, and the deliberately bounded mandatory-loop fallback.
mod play_common;
use play_common::*;
use sim_core::engine::{
    life,
    zones::{self, Tokens},
};
use sim_core::impls::draconic_visitor::{GANAX, VISITOR};
use sim_core::state::{DataKey, Val};

fn tbl() -> Game {
    table(&["scion_dragons_retired", "miirym-temur-dragons", "urza-mono-blue-artifacts", "zur-esper-enchantment-control"])
}
fn dragons(g: &Game) -> Vec<PermId> {
    g.player(P0)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && g.perm(m).token && g.perm(m).ttypes.contains(&"dragon"))
        .collect()
}
fn clean(g: &Game) {
    assert!(!g.player(P0).visitor_busy);
    assert_eq!(g.player(P0).visitor_pending, 0);
}

#[test]
fn v1_treasure_food_clue_become_sick_red_flying_dragons() {
    let mut g = tbl();
    perm(&mut g, P0, VISITOR);
    for kind in ["Treasure", "Food", "Clue"] {
        zones::make_artifact_tokens(&mut g, P0, kind, 1).unwrap();
    }
    assert_eq!((g.player(P0).tokens_there().treasures, g.player(P0).tokens_there().foods, g.player(P0).tokens_there().clues), (0, 0, 0));
    assert_eq!(dragons(&g).len(), 3);
    for m in dragons(&g) {
        let x = g.perm(m);
        assert_eq!((x.pow, x.tgh), (5, 5));
        assert!(x.fly && x.sick);
        assert_eq!(x.colors, sim_core::cards::Colors::from_letters("R"));
    }
    clean(&g);
}
#[test]
fn v2_doubling_is_applied_once_even_with_two_visitors() {
    let mut g = tbl();
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, VISITOR);
    perm(&mut g, P0, VISITOR);
    zones::add_treasure(&mut g, P0, 1).unwrap();
    assert_eq!(dragons(&g).len(), 2);
}
#[test]
fn v3_only_the_controllers_creation_is_replaced() {
    let mut g = tbl();
    perm(&mut g, P1, VISITOR);
    zones::add_treasure(&mut g, P0, 1).unwrap();
    assert_eq!(g.player(P0).tokens_there().treasures, 1);
    perm(&mut g, P0, VISITOR);
    zones::add_treasure(&mut g, P2, 1).unwrap();
    assert_eq!(g.player(P2).tokens_there().treasures, 1);
}
#[test]
fn v4_neutered_and_phased_visitors_do_not_replace() {
    let mut g = tbl();
    let v = perm(&mut g, P0, VISITOR);
    g.perm_mut(v).neutered = true;
    zones::add_treasure(&mut g, P0, 1).unwrap();
    g.perm_mut(v).neutered = false;
    g.perm_mut(v).phased = true;
    zones::add_treasure(&mut g, P0, 1).unwrap();
    assert_eq!(g.player(P0).tokens_there().treasures, 2);
    assert!(dragons(&g).is_empty());
}
#[test]
fn v5_artifact_creatures_are_replaced_by_either_artifact_marker() {
    let mut g = tbl();
    perm(&mut g, P0, VISITOR);
    let mut s = Tokens { types: vec!["construct"], ..Tokens::new(1, 1) };
    s.data.set(DataKey::Artifact, Val::Bool(true));
    let a = zones::make_tokens(&mut g, P0, s).unwrap();
    let b = zones::make_tokens(&mut g, P0, Tokens { types: vec!["artifact", "wurm"], ..Tokens::new(1, 3) }).unwrap();
    assert_eq!((a.len(), b.len()), (1, 1));
    assert_eq!(dragons(&g).len(), 2);
    for m in a.into_iter().chain(b) {
        assert!(!sim_core::engine::values::is_artifact_perm(&g, m));
    }
}
#[test]
fn v6_v8_ganax_with_each_damage_outlet_is_lethal_beyond_dsl_depth() {
    for outlet in ["Terror of the Peaks", "Scourge of Valkas", "Dragon Tempest"] {
        let mut g = tbl();
        perm(&mut g, P0, GANAX);
        perm(&mut g, P0, outlet);
        perm(&mut g, P0, VISITOR);
        assert!(g.over, "{outlet}");
        assert_eq!(g.winner, Some(P0));
        assert!(g.player(P0).tok_made.1 > 7, "{outlet}");
        clean(&g);
    }
}
#[test]
fn v7_no_outlet_stops_after_first_batch_and_records_one_stat() {
    let mut g = tbl();
    perm(&mut g, P0, GANAX);
    perm(&mut g, P0, VISITOR);
    assert_eq!(dragons(&g).len(), 1);
    assert_eq!(g.player(P0).stats.get("visitor_loop_no_outlet"), Some(&1));
    clean(&g);
    zones::add_treasure(&mut g, P0, 1).unwrap();
    assert_eq!(dragons(&g).len(), 2);
    clean(&g);
}
#[test]
fn v9_prevented_damage_hits_the_token_cap_without_hanging() {
    let mut g = tbl();
    for i in 1..4 {
        g.player_mut(PlayerId(i)).ring_prot = true;
    }
    perm(&mut g, P0, GANAX);
    perm(&mut g, P0, "Terror of the Peaks");
    perm(&mut g, P0, VISITOR);
    assert!(!g.over);
    assert_eq!(dragons(&g).len(), 250);
    clean(&g);
}
#[test]
fn v10_opponents_norn_blanks_the_loop() {
    let mut g = tbl();
    perm(&mut g, P1, "Elesh Norn, Mother of Machines");
    perm(&mut g, P0, GANAX);
    perm(&mut g, P0, VISITOR);
    assert!(dragons(&g).is_empty());
    clean(&g);
}
#[test]
fn v11_tyrant_stealing_is_not_creation() {
    let mut g = tbl();
    perm(&mut g, P0, VISITOR);
    let t = perm(&mut g, P0, "Hellkite Tyrant");
    zones::add_treasure(&mut g, P0, 4).unwrap();
    assert_eq!(g.player(P0).tokens_there().treasures, 0);
    g.player_mut(P1).tokens.put("Treasure", 3);
    // Exercise the real combat path: Tyrant's artifact theft is inline there, not a CombatDamage hook.
    sim_core::engine::combat::resolve_combat(&mut g, P0, &[t], P1, &[t]).unwrap();
    assert_eq!(g.player(P0).tokens_there().treasures, 3);
    assert_eq!(g.player(P1).tokens_there().treasures, 0);
}
#[test]
fn v12_smaug_noncombat_damage_creates_dragons_and_terror_is_bounded() {
    let mut g = tbl();
    g.log = Some(vec![]);
    let s = perm(&mut g, P0, "Smaug the Impenetrable");
    perm(&mut g, P0, VISITOR);
    sim_core::human::choices::apply_damage(&mut g, P1, sim_core::human::Target::Perm(s), 3, "probe", "burn").unwrap();
    assert_eq!(dragons(&g).len(), 3);
    assert_eq!(g.player(P0).tokens_there().treasures, 0);
    perm(&mut g, P0, "Terror of the Peaks");
    sim_core::human::choices::apply_damage(&mut g, P1, sim_core::human::Target::Perm(s), 24, "probe", "burn").unwrap();
    assert!(
        g.over,
        "tokens={} lives={:?} log={:?}",
        dragons(&g).len(),
        g.players.iter().map(|p| p.life).collect::<Vec<_>>(),
        g.log
    );
    assert_eq!(g.winner, Some(P0));
    clean(&g);
}
#[test]
fn v13_miirym_visitors_and_ganax_copies_are_live_replacements_and_triggers() {
    let mut g = tbl();
    perm(&mut g, P0, "Miirym, Sentinel Wyrm");
    perm(&mut g, P0, VISITOR);
    zones::add_treasure(&mut g, P0, 1).unwrap();
    assert_eq!(dragons(&g).len(), 1, "Visitor copies do not multiply replacement");
    perm(&mut g, P0, "Terror of the Peaks");
    perm(&mut g, P0, GANAX);
    assert!(g.over);
    clean(&g);
}
#[test]
fn v14_hold_reaches_cast_and_free_drop_and_tutors_find_the_piece() {
    let mut g = tbl();
    perm(&mut g, P0, GANAX);
    let v = hand(&mut g, P0, &[VISITOR])[0];
    assert!(sim_core::ai::plan_data::held_back(&g, P0, v));
    let s = sim_core::ai::brain::Situation::new(&g, P0);
    assert!(sim_core::ai::brain::card_utility(&g, P0, &s, v).is_none());
    assert_eq!(sim_core::impls::t45_urdragon::ur_pick(&g, P0, &[v]), None);
    perm(&mut g, P0, "Terror of the Peaks");
    assert!(!sim_core::ai::plan_data::held_back(&g, P0, v));
    assert!(sim_core::ai::brain::card_utility(&g, P0, &sim_core::ai::brain::Situation::new(&g, P0), v).is_some());
    g.player_mut(P0).hand.clear();
    g.player_mut(P0).library.push(v);
    assert_eq!(sim_core::ai::plan_data::derived_wish(&g, P0).first(), Some(&v));
}
#[test]
fn v15_lookahead_clone_and_error_clear_driver_state() {
    let mut g = tbl();
    g.player_mut(P0).visitor_busy = true;
    g.player_mut(P0).visitor_pending = 17;
    let copy = sim_core::ai::search::clone(&mut g);
    clean(&copy);
    assert!(g.player(P0).visitor_busy);
    g.player_mut(P0).visitor_busy = false;
    g.player_mut(P0).visitor_pending = 0;
    perm(&mut g, P0, VISITOR);
    perm(&mut g, P0, "Terror of the Peaks");
    g.trig_probe = true;
    assert!(zones::add_treasure(&mut g, P0, 1).is_err());
    clean(&g);
    assert!(g.damage_batch.is_none());
    g.trig_probe = false;
    life::check_state(&mut g).unwrap();
}

// Baseline prerequisite probe: no Visitor on the battlefield, so a failure cannot be caused by its replacement.
#[test]
fn prerequisite_smaug_makes_treasures_without_visitor() {
    let mut g = tbl();
    let s = perm(&mut g, P0, "Smaug the Impenetrable");
    sim_core::human::choices::apply_damage(&mut g, P1, sim_core::human::Target::Perm(s), 3, "probe", "burn").unwrap();
    assert_eq!(g.player(P0).tokens_there().treasures, 3);
}

#[test]
fn v14_cube_respects_the_visitor_hold() {
    let mut g = tbl();
    perm(&mut g, P0, GANAX);
    perm(&mut g, P0, "Cosmic Cube");
    let v = card(&g, VISITOR);
    let island = card(&g, "Island");
    g.player_mut(P0).library = vec![island; 12];
    g.player_mut(P0).library.push(v);
    let a = token(&mut g, P0, 5);
    sim_core::engine::combat::attack_triggers(&mut g, P0, &[a], P1).unwrap();
    assert!(!sim_core::impls::draconic_visitor::active(&g, P0));
    assert_eq!(g.player(P0).stats.get("jr_cube_cast"), None);
}
#[test]
fn visitor_practice_batches_targets_across_driver_iterations() {
    use std::sync::{Arc, Mutex};
    // Set up without triggering the loop, then give a person the Treasure event.
    let mut g = tbl();
    let ga = perm(&mut g, P0, GANAX);
    g.perm_mut(ga).phased = true;
    perm(&mut g, P0, "Terror of the Peaks");
    perm(&mut g, P0, VISITOR);
    g.perm_mut(ga).phased = false;
    let log = Arc::new(Mutex::new(Vec::new()));
    let log2 = log.clone();
    g.humans.add(
        P0,
        Arc::new(ScriptHuman::from_fn(move |r| {
            log2.lock().unwrap().push(r.prompt.clone());
            if r.kind == "priority" {
                Answer::Action(json!({"do":"pass"}))
            } else if r.kind == "target" {
                Answer::Pick(r.choices.len() - 1)
            } else {
                Answer::Pick(0)
            }
        })),
    );
    zones::add_treasure(&mut g, P0, 1).unwrap();
    assert!(g.over);
    clean(&g);
    assert!(g.damage_batch.is_none());
    let n = log.lock().unwrap().iter().filter(|p| p.contains("which target for all")).count();
    assert!(n <= 3 && n > 0, "one target selection per opponent, not per Dragon: {n}");
}

#[test]
fn v15_clone_and_cancel_from_inside_the_running_driver() {
    fn cancel(g: &mut Game, _: PermId, _: PlayerId, _: &[PermId]) -> sim_core::flow::Res {
        assert!(g.player(P0).visitor_busy);
        clean(&sim_core::ai::search::clone(g));
        Err(sim_core::flow::Stop::Cancelled)
    }
    let mut g = tbl();
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    let h = r.card(&g.db, "Sol Ring").unwrap();
    h.tokens_enter = Some(cancel);
    *h = h.enter_trigger(sim_core::hooks::Event::TokensEnter);
    g.registry = std::sync::Arc::new(r);
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, VISITOR);
    assert_eq!(zones::add_treasure(&mut g, P0, 1), Err(sim_core::flow::Stop::Cancelled));
    clean(&g);
}

#[test]
fn v7_outlet_removed_mid_loop_uses_the_fallback() {
    fn remove_outlet(g: &mut Game, _: PermId, _: PlayerId, _: &[PermId]) -> sim_core::flow::Res {
        let t =
            g.player(P0).perms.iter().copied().find(|&m| g.perm(m).name == "Terror of the Peaks" && g.perm(m).on_bf);
        if let Some(t) = t {
            zones::die(g, t, "destroy")?;
        }
        Ok(())
    }
    let mut g = tbl();
    let mut r = sim_core::impls::registry(&g.db).unwrap();
    let h = r.card(&g.db, "Sol Ring").unwrap();
    h.tokens_enter = Some(remove_outlet);
    *h = h.enter_trigger(sim_core::hooks::Event::TokensEnter);
    g.registry = std::sync::Arc::new(r);
    perm(&mut g, P0, GANAX);
    perm(&mut g, P0, "Terror of the Peaks");
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, VISITOR);
    assert_eq!(dragons(&g).len(), 1);
    assert_eq!(g.player(P0).stats.get("visitor_loop_no_outlet"), Some(&1));
    clean(&g);
}

#[test]
fn v14_ganax_waits_for_an_outlet_and_is_then_offered_as_the_missing_piece() {
    let mut g = tbl();
    perm(&mut g, P0, VISITOR);
    let c = hand(&mut g, P0, &[GANAX])[0];
    assert!(sim_core::ai::plan_data::held_back(&g, P0, c));
    assert!(sim_core::ai::brain::card_utility(&g, P0, &sim_core::ai::brain::Situation::new(&g, P0), c).is_none());
    assert_eq!(sim_core::impls::t45_urdragon::ur_pick(&g, P0, &[c]), None);
    perm(&mut g, P0, "Terror of the Peaks");
    assert!(!sim_core::ai::plan_data::held_back(&g, P0, c));
    g.player_mut(P0).mana.add(sim_core::engine::pool::Kind::R, 1);
    // Ganax costs {4}{R}: the deck's commander is Scion of the Ur-Dragon now, so no Eminence makes a Dragon cheaper
    g.player_mut(P0).mana.add(sim_core::engine::pool::Kind::C, 4);
    let opts = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
    let go = opts.iter().find(|o| o.label.contains(GANAX)).expect("the missing piece is offered");
    assert!(sim_core::ai::act::perform(&mut g, P0, go.act.as_ref().unwrap()).unwrap());
    assert!(g.over);
    clean(&g);
}
