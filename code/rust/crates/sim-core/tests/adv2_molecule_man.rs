//! Independent Oracle/CR 702.94 probes; source code is deliberately unchanged.
//! CR 107.3b fixes X at zero for the granted alternative cost, which contains no X.

mod play_common;
use play_common::*;
use sim_core::ai::{act, brain, search, topdeck};
use sim_core::engine::{cast, life, zones};
use sim_core::hooks::Action;
use sim_core::ids::CardId;
use sim_core::impls::partials;
use sim_core::settings::Profile;
use sim_core::state::{Ctx, StackItem, StackKind};
use std::sync::Arc;

const MM: &str = "Molecule Man";

fn game() -> Game {
    let mut g = table(&["jin_gitaxias_retired", "seph", "cloud"]);
    Arc::make_mut(&mut g.settings).profile = Profile::Loose;
    g
}

fn top(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).library.push(c);
    c
}

fn on(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| g.perm(m).on_bf && g.perm(m).name == name)
}

fn human(g: &mut Game, choose_x: bool) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.choices == ["yes", "no"] {
            Answer::Pick(0)
        } else if choose_x && r.prompt.contains("choose X") {
            Answer::Pick(r.choices.len() - 1)
        } else if r.kind == "priority" {
            Answer::Action(json!({"do": "pass"}))
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h.clone());
    h
}

fn split_second(g: &mut Game) {
    let c = take(g, P1, "Krosan Grip");
    g.locks_used = true;
    g.stack_pushes = 1; // IDs must remain unique when the miracle trigger is pushed above this spell.
    g.stack.push(StackItem {
        id: 1,
        controller: P1,
        card: Some(c),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 5.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: "Krosan Grip".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
}

#[test]
fn abundance_puts_into_hand_without_consuming_the_first_draw() {
    let mut g = game();
    perm(&mut g, P0, MM);
    let ab = perm(&mut g, P0, "Abundance");
    lands(&mut g, P0, "Mountain", 8, false); // choose nonland
    let c = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(g.player(P0).hand.contains(&c));
    assert_eq!(g.player(P0).draw_n, 0);
    assert!(g.player(P0).miracle.is_none());
    zones::leave(&mut g, ab).unwrap();
    top(&mut g, P0, "Sol Ring");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(on(&g, P0, "Sol Ring"));
    assert_eq!(g.player(P0).draw_n, 1);
}

#[test]
fn uba_mask_replacement_on_each_players_turn_grants_no_miracle() {
    for active in [P0, P1] {
        let mut g = game();
        perm(&mut g, P0, MM);
        let mask = perm(&mut g, P1, "Uba Mask");
        g.active = Some(active);
        let c = top(&mut g, P0, "Basalt Monolith");
        zones::draw(&mut g, P0, 1, false).unwrap();
        assert!(!on(&g, P0, "Basalt Monolith"));
        assert_eq!(g.player(P0).draw_n, 0);
        assert!(g.player(P0).miracle.is_none());
        if active == P0 {
            assert!(g.player(P0).impulse.contains(&c));
        } else {
            assert!(g.player(P0).exile.contains(&c));
        }
        zones::leave(&mut g, mask).unwrap();
        top(&mut g, P0, "Sol Ring");
        zones::draw(&mut g, P0, 1, false).unwrap();
        assert!(on(&g, P0, "Sol Ring"));
    }
}

#[test]
fn losing_all_abilities_suppresses_grant_and_staging() {
    let mut g = game();
    let mm = perm(&mut g, P0, MM);
    g.perm_mut(mm).neutered = true;
    assert!(!topdeck::mv_mode(&g, P0));
    let c = top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&c));
    assert!(!partials::miracle_free(&g, P0, c));
}

#[test]
fn spark_double_is_a_real_nonlegendary_second_grant() {
    let mut g = game();
    let mm = perm(&mut g, P0, MM);
    let copy = perm(&mut g, P0, "Spark Double");
    assert_eq!(g.perm(copy).name, MM);
    assert!(g.perm(copy).exc.not_legendary);
    assert!(g.perm(mm).on_bf && g.perm(copy).on_bf);
    zones::leave(&mut g, mm).unwrap();
    top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on(&g, P0, "Basalt Monolith"));
    assert_eq!(g.player(P0).spells_this_turn, 1);
}

#[test]
fn legend_rule_leaves_a_live_grant() {
    let mut g = game();
    perm(&mut g, P0, MM);
    perm(&mut g, P0, MM);
    life::check_state(&mut g).unwrap();
    let alive = g.player(P0).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).name == MM).count();
    assert_eq!(alive, 1);
    top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on(&g, P0, "Basalt Monolith"));
    assert_eq!(g.player(P0).spells_this_turn, 1);
}

#[test]
fn lethal_draw_triggers_clear_window_without_casting() {
    let mut g = game();
    perm(&mut g, P0, MM);
    perm(&mut g, P1, "Sheoldred, the Apocalypse");
    g.player_mut(P0).life = 2;
    top(&mut g, P0, "Sol Ring");
    top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 2, false).unwrap();
    assert!(!g.player(P0).alive);
    assert!(!on(&g, P0, "Basalt Monolith"));
    assert_eq!(g.player(P0).draw_n, 2, "both draws finish before triggers resolve");
    assert!(g.player(P0).miracle.is_none());
}

#[test]
fn decking_during_multidraw_loses_before_miracle_can_resolve() {
    // CR 704.5b: the failed second draw loses at the SBA check before a trigger can resolve.
    let mut g = game();
    perm(&mut g, P0, MM);
    g.player_mut(P0).library.clear();
    top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 2, false).unwrap();
    assert!(g.player(P0).decked);
    assert!(!on(&g, P0, "Basalt Monolith"), "a decked player cannot resolve a miracle trigger");
    assert!(g.player(P0).miracle.is_none());
}

#[test]
#[ignore = "existing Aetherflux Reservoir defect, ticket: engine/cast.rs dispatches it for instants and sorceries only (fails for an ordinary paid cast too)"]
fn artifact_cast_triggers_reservoir_and_preserves_karns_artifact_mana() {
    let mut g = game();
    perm(&mut g, P0, MM);
    perm(&mut g, P0, "Aetherflux Reservoir");
    perm(&mut g, P0, "Karn, Legacy Reforged");
    g.player_mut(P0).mana.set_art(7);
    let before = g.player(P0).life;
    top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on(&g, P0, "Basalt Monolith"));
    assert_eq!(g.player(P0).mana.art(), 7);
    let mut paid = game();
    perm(&mut paid, P0, "Aetherflux Reservoir");
    lands(&mut paid, P0, "Mountain", 3, false);
    let c = hand(&mut paid, P0, &["Basalt Monolith"])[0];
    let paid_before = paid.player(P0).life;
    assert!(brain::do_cast(&mut paid, P0, c, None).unwrap());
    assert_eq!(
        (g.player(P0).life - before, paid.player(P0).life - paid_before),
        (1, 1),
        "Reservoir triggers on artifacts: (miracle, ordinary paid cast)"
    );
}

fn check_human_miracle_x(name: &str) {
    let mut g = game();
    perm(&mut g, P0, MM);
    pool(&mut g, P0, &[('C', 6)]);
    let c = top(&mut g, P0, name);
    let h = human(&mut g, true);
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(
        !h.asked().iter().any(|r| r.choices.iter().any(|x| x == "X = 1")),
        "CR 107.3b: {name} cannot choose positive X; on battlefield: {}, mana left: {}",
        on(&g, P0, name),
        pool_total(&g, P0)
    );
    assert!(!on(&g, P0, name), "{name} is 0/0 at X=0");
    assert!(g.player(P0).gy.contains(&c));
    assert_eq!(pool_total(&g, P0), 6);
    assert!(g.player(P0).miracle.is_none());
}

#[test]
fn human_ballista_miracle_x_is_zero_even_with_mana_available() {
    check_human_miracle_x("Walking Ballista");
}

#[test]
fn human_hangarback_miracle_x_is_zero_even_with_mana_available() {
    check_human_miracle_x("Hangarback Walker");
}

#[test]
fn human_miracle_respects_split_second() {
    let mut g = game();
    perm(&mut g, P0, MM);
    split_second(&mut g);
    let c = top(&mut g, P0, "Basalt Monolith");
    assert!(!cast::castable(&g, P0, c, "hand"));
    human(&mut g, false);
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(
        g.player(P0).hand.contains(&c),
        "human miracle must obey the same cast restrictions as AI; stack: {:?}, casts: {:?}",
        g.stack,
        g.player(P0).cast_names
    );
    assert_eq!(g.player(P0).spells_this_turn, 0);
    assert!(g.player(P0).miracle.is_none());
}

#[test]
fn human_miracle_respects_teferis_sorcery_restriction() {
    let mut g = game();
    perm(&mut g, P0, MM);
    perm(&mut g, P1, "Teferi, Time Raveler");
    g.active = Some(P1);
    let c = top(&mut g, P0, "Basalt Monolith");
    assert!(!cast::castable(&g, P0, c, "hand"));
    human(&mut g, false);
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(g.player(P0).hand.contains(&c), "Teferi must forbid a human's off-turn miracle cast too");
    assert!(g.player(P0).miracle.is_none());
}

#[test]
fn human_is_asked_once_and_decline_does_not_reopen_in_main() {
    let mut g = game();
    perm(&mut g, P0, MM);
    let c = top(&mut g, P0, "Temporal Mastery");
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.choices == ["yes", "no"] { Answer::Pick(1) } else { Answer::Action(json!({"do":"pass"})) }
    }));
    g.humans.add(P0, h.clone());
    zones::draw(&mut g, P0, 1, true).unwrap();
    partials::miracle_window(&mut g, P0, c).unwrap();
    let prompts = h.asked().iter().filter(|r| r.prompt.contains("first card this turn")).count();
    assert_eq!(prompts, 1);
    assert!(g.player(P0).hand.contains(&c));
    assert!(g.player(P0).miracle.is_none());
    lands(&mut g, P0, "Island", 2, false);
    let opts = brain::main_options(&mut g, P0, false).unwrap();
    assert!(!opts.iter().any(|o| o.label == "Temporal Mastery (miracle)"));
}

#[test]
fn human_taxes_are_paid_from_pool_and_window_clears() {
    for (name, n) in [("Sphere of Resistance", 1), ("Trinisphere", 3)] {
        let mut g = game();
        perm(&mut g, P0, MM);
        perm(&mut g, P1, name);
        pool(&mut g, P0, &[('C', n)]);
        human(&mut g, false);
        top(&mut g, P0, "Basalt Monolith");
        zones::draw(&mut g, P0, 1, false).unwrap();
        assert!(on(&g, P0, "Basalt Monolith"), "{name}");
        assert_eq!(pool_total(&g, P0), 0);
        assert!(g.player(P0).miracle.is_none());
    }
}

#[test]
fn temporal_mastery_free_cast_exiles_and_schedules_extra_turn() {
    let mut g = game();
    perm(&mut g, P0, MM);
    g.active = Some(P1);
    let c = top(&mut g, P0, "Temporal Mastery");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(g.player(P0).exile.contains(&c));
    assert_eq!(g.extra_turns.iter().filter(|&&(p, _)| p == P0).count(), 1);
    assert!(g.player(P0).miracle.is_none());
}

#[test]
fn native_mastery_keeps_paid_miracle_and_clears_new_tuple() {
    let mut g = game();
    let c = top(&mut g, P0, "Temporal Mastery");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(matches!(g.player(P0).miracle, Some((_, card, None)) if card == c));
    lands(&mut g, P0, "Island", 2, false);
    let opts = brain::main_options(&mut g, P0, false).unwrap();
    let o = opts.iter().find(|o| o.label == "Temporal Mastery (miracle)").expect("native miracle option");
    assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert!(g.player(P0).exile.contains(&c));
    assert_eq!(g.player(P0).lands.iter().filter(|&&m| g.perm(m).tapped).count(), 2);
    assert!(g.player(P0).miracle.is_none());
}

#[test]
fn removal_with_no_target_is_declined_but_legal_target_is_exiled_free() {
    let mut g = game();
    perm(&mut g, P0, MM);
    // Our Molecule Man is a legal target, but the AI should not exile its own engine.
    let c = top(&mut g, P0, "Swords to Plowshares");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).hand.contains(&c));
    assert!(g.player(P0).miracle.is_none());
    g.active = Some(P1); // another player's turn supplies a distinct first draw
    let target = perm(&mut g, P1, "Sheoldred, the Apocalypse");
    g.player_mut(P0).hand.retain(|&x| x != c);
    top(&mut g, P0, "Swords to Plowshares");
    zones::draw(&mut g, P0, 1, false).unwrap();
    assert!(!g.perm(target).on_bf);
    assert!(g.player(P1).exile.contains(&g.perm(target).card()));
    assert!(g.player(P0).gy.contains(&c));
}

#[test]
fn portal_etb_really_makes_each_opponent_sacrifice_three() {
    let mut g = game();
    perm(&mut g, P0, MM);
    let victims: Vec<_> =
        [P1, P2].into_iter().flat_map(|p| (0..3).map(move |_| p)).map(|p| token(&mut g, p, 4)).collect();
    top(&mut g, P0, "Portal to Phyrexia");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(on(&g, P0, "Portal to Phyrexia"));
    assert!(victims.iter().all(|&m| !g.perm(m).on_bf));
}

#[test]
fn mox_opal_becomes_a_mana_source_after_miracle_third_artifact() {
    let mut g = game();
    perm(&mut g, P0, MM);
    let opal = perm(&mut g, P0, "Mox Opal");
    perm(&mut g, P0, "Darksteel Forge");
    assert_eq!(sim_core::cardcode::dyn_mana_perm(&g, P0, opal), Some(0));
    top(&mut g, P0, "Basalt Monolith");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert_eq!(sim_core::cardcode::dyn_mana_perm(&g, P0, opal), Some(1));
}

#[test]
fn search_clone_preserves_pending_cost_but_consumes_only_its_own_window() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Basalt Monolith"])[0];
    let stamp = g.turn_stamp();
    g.player_mut(P0).miracle = Some((stamp, c, Some(0)));
    human(&mut g, false);
    let mut copy = search::clone(&mut g);
    assert_eq!(copy.player(P0).miracle, g.player(P0).miracle);
    assert!(!sim_core::human::is_human(&copy, P0));
    partials::miracle_window(&mut copy, P0, c).unwrap();
    assert!(on(&copy, P0, "Basalt Monolith"));
    assert!(copy.player(P0).miracle.is_none());
    assert!(g.player(P0).hand.contains(&c));
    assert_eq!(g.player(P0).miracle, Some((stamp, c, Some(0))));
}

#[test]
fn missed_window_clears_even_if_revealed_card_left_hand() {
    let mut g = game();
    let c = take(&mut g, P0, "Basalt Monolith");
    g.player_mut(P0).miracle = Some((g.turn_stamp(), c, Some(0)));
    g.player_mut(P0).exile.push(c);
    partials::miracle_window(&mut g, P0, c).unwrap();
    assert!(g.player(P0).miracle.is_none());
    assert!(!on(&g, P0, "Basalt Monolith"));
}

#[test]
fn ordinary_topdeck_order_and_yuriko_high_mv_mode_are_preserved() {
    for (key, highest) in [("jin_gitaxias_retired", false), ("yuriko-dimir-ninjas", true)] {
        let mut g = table(&[key, "seph"]);
        let land = take(&mut g, P0, "Island");
        let bomb = take(&mut g, P0, "Blightsteel Colossus");
        assert_eq!(topdeck::mv_mode(&g, P0), highest);
        topdeck::arrange(&mut g, P0, &[bomb, land]);
        assert_eq!(g.player(P0).library.last(), Some(if highest { &bomb } else { &land }));
    }
}

#[test]
fn karn_is_cast_before_forge_when_both_are_affordable() {
    let mut g = game();
    set_commander(&mut g, P0, "Karn, Legacy Reforged"); // 2026-12-20: the Jin deck's commander became Jin-Gitaxias
    Arc::make_mut(&mut g.settings).temp_scale = 0.0;
    g.player_mut(P0).turns = 4; // the generic commander policy intentionally waits until turn two
    g.round = 4;
    lands(&mut g, P0, "Mountain", 9, false);
    let forge = hand(&mut g, P0, &["Darksteel Forge"])[0];
    let options = brain::main_options(&mut g, P0, false).unwrap();
    assert!(options.iter().any(|o| matches!(o.act, Some(Action::Cast { card, .. }) if card == g.player(P0).cmd)));
    assert!(options.iter().any(|o| matches!(o.act, Some(Action::Cast { card, .. }) if card == forge)));
    brain::main(&mut g, P0, false).unwrap();
    assert!(
        on(&g, P0, "Karn, Legacy Reforged"),
        "casts: {:?}, commander: {:?}, zone: {}",
        g.player(P0).cast_names,
        g.db.get(g.player(P0).cmd).name,
        g.player(P0).cmd_in_zone
    );
    assert!(g.player(P0).hand.contains(&forge), "nine mana: Karn first leaves too little for Forge");
}

#[test]
fn human_modal_wipe_can_choose_its_modes_when_cast_free() {
    let mut g = game();
    let target = perm(&mut g, P1, "Portal to Phyrexia");
    perm(&mut g, P0, MM); // after Portal's ETB, so the grant survives to the draw
    human(&mut g, false); // first two modes: artifacts and enchantments
    let c = top(&mut g, P0, "Austere Command");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).gy.contains(&c));
    assert!(!g.perm(target).on_bf);
    assert!(on(&g, P0, MM), "neither creature mode was chosen");
}

#[test]
fn spell_front_land_back_card_receives_miracle() {
    let mut g = game();
    perm(&mut g, P0, MM);
    let c = top(&mut g, P0, "Sea Gate Restoration // Sea Gate, Reborn");
    assert_eq!(partials::miracle_cost(&g, P0, c), Some(0), "CR 712: characteristics of the front face in hand");
    zones::draw(&mut g, P0, 1, true).unwrap();
    assert!(g.player(P0).gy.contains(&c), "the sorcery front was cast");
    assert!(g.player(P0).miracle.is_none());
}

fn top_draw_action(g: &mut Game, src: PermId) -> Action {
    let f = g.registry.get(g.perm(src).card()).unwrap().options.unwrap();
    f(g, src, P0, Some(false)).unwrap().into_iter().next().expect("Citadel makes the Top draw worthwhile").act.unwrap()
}

#[test]
fn top_tap_draw_on_opponents_turn_casts_and_returns_top() {
    let mut g = game();
    perm(&mut g, P0, MM);
    perm(&mut g, P0, "Bolas's Citadel");
    let t = perm(&mut g, P0, "Sensei's Divining Top");
    g.active = Some(P1);
    top(&mut g, P0, "Basalt Monolith");
    let a = top_draw_action(&mut g, t);
    assert!(act::perform(&mut g, P0, &a).unwrap());
    assert!(on(&g, P0, "Basalt Monolith"));
    assert!(!g.perm(t).on_bf);
    assert_eq!(g.player(P0).library.last(), Some(&g.perm(t).card()));
    assert!(g.player(P0).miracle.is_none());
}

struct TopTimingObserver(PermId);

impl Human for TopTimingObserver {
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}

    fn ask(&self, g: &Game, _: PlayerId, req: Request) -> Answer {
        if req.prompt.contains("first card this turn") {
            assert!(!g.perm(self.0).on_bf, "CR 603.3 / L2: Top must finish resolving before the miracle cast");
            assert_eq!(g.player(P0).library.last(), Some(&g.perm(self.0).card()));
        }
        if req.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    }
}

#[test]
#[ignore = "BUG: L2, the miracle prompt occurs inside Top's resolution before Top is put on the library (CR 603.3)"]
fn top_finishes_resolving_before_the_human_miracle_prompt() {
    let mut g = game();
    perm(&mut g, P0, MM);
    perm(&mut g, P0, "Bolas's Citadel");
    let t = perm(&mut g, P0, "Sensei's Divining Top");
    top(&mut g, P0, "Basalt Monolith");
    let a = top_draw_action(&mut g, t);
    g.humans.add(P0, Arc::new(TopTimingObserver(t)));
    assert!(act::perform(&mut g, P0, &a).unwrap());
}

#[test]
fn yuriko_scroll_rack_still_stages_biggest_without_molecule_man() {
    let mut g = table(&["yuriko-dimir-ninjas", "seph"]);
    let rack = perm(&mut g, P0, "Scroll Rack");
    lands(&mut g, P0, "Island", 1, false);
    let bomb = hand(&mut g, P0, &["Blightsteel Colossus"])[0];
    let replacement = top(&mut g, P0, "Sol Ring");
    let upkeep = g.registry.get(g.perm(rack).card()).unwrap().upkeep.unwrap();
    upkeep(&mut g, rack, P0).unwrap();
    assert_eq!(g.player(P0).library.last(), Some(&bomb));
    assert!(g.player(P0).hand.contains(&replacement));
    assert!(g.perm(rack).tapped);
    assert_eq!(g.player(P0).draw_n, 0, "Rack puts cards into hand; it never draws");
}

#[test]
fn forge_bonus_does_not_preempt_a_castable_finisher() {
    let mut g = game();
    perm(&mut g, P0, "Karn, Legacy Reforged");
    lands(&mut g, P0, "Mountain", 12, false);
    let forge = hand(&mut g, P0, &["Darksteel Forge", "Blightsteel Colossus"])[0];
    brain::main(&mut g, P0, false).unwrap();
    assert!(on(&g, P0, "Blightsteel Colossus"));
    assert!(g.player(P0).hand.contains(&forge));
}
