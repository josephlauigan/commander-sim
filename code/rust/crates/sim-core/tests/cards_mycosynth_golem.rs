//! Affinity counts, independent grant instances, locked spell prices and Karn integration.
use sim_core::{
    cards::Colors,
    engine::{
        mana::*,
        pool,
        values::{epow, etgh},
        zones::{self, Tokens},
    },
    ids::PlayerId,
    impls::mycosynth_golem::artifacts,
    state::{Ctx, DataKey, Game, Val},
    testkit::*,
};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const GOLEM: &str = "Mycosynth Golem";
fn tbl() -> Game {
    table(&["jin_gitaxias", "scion_dragons_retired", "miirym-temur-dragons"])
}
fn cost(g: &Game, name: &str) -> u32 {
    cost_of(g, P, card(g, name)).0
}
fn construct(g: &mut Game) {
    let mut spec = Tokens { types: vec!["construct"], color: Some(Colors::default()), ..Tokens::new(1, 2) };
    spec.data.set(DataKey::Artifact, Val::Bool(true));
    zones::make_tokens(g, P, spec).unwrap();
}
fn cast(g: &mut Game, name: &str) {
    let c = hand(g, P, &[name])[0];
    let (n, s) = cost_of(g, P, c);
    assert!(pay_spell(g, P, c, n, &s, false).unwrap());
    sim_core::engine::cast::cast_card(g, P, c, "hand", Ctx::default()).unwrap();
}
#[test]
fn g1_complete_counter_and_floor() {
    let mut g = tbl();
    assert_eq!(cost(&g, GOLEM), 11);
    perm(&mut g, P, "Ornithopter");
    construct(&mut g);
    lands(&mut g, P, "Darksteel Citadel", 1, false);
    {
        let p = g.player_mut(P);
        p.tokens.put("Treasure", 1);
        p.tokens.put("Food", 1);
        p.tokens.put("Clue", 1);
        p.tokens.put("Blood", 1);
    }
    assert_eq!(artifacts(&g, P), 7);
    assert_eq!(cost(&g, GOLEM), 4);
    let m = g.player(P).lands[0];
    g.player_mut(P).perms.push(m);
    assert_eq!(artifacts(&g, P), 7, "an artifact land in both lists counts once");
    g.perm_mut(m).phased = true;
    assert_eq!(artifacts(&g, P), 6);
    g.player_mut(P).tokens.put("Treasure", 100);
    assert_eq!(cost(&g, GOLEM), 0);
}
#[test]
fn g2_grant_only_to_your_artifact_creatures_and_only_from_live_sources() {
    let mut g = tbl();
    let go = perm(&mut g, P, GOLEM);
    g.player_mut(P).tokens.put("Treasure", 2);
    assert_eq!(cost(&g, "Wurmcoil Engine"), 3);
    assert_eq!(cost(&g, "Sculpting Steel"), 3);
    assert_eq!(cost(&g, "Batterskull"), 5);
    assert_eq!(cost(&g, "Terror of the Peaks"), 3);
    assert_eq!(cost_of(&g, Q, card(&g, "Wurmcoil Engine")).0, 6);
    g.perm_mut(go).neutered = true;
    assert_eq!(cost(&g, "Wurmcoil Engine"), 6);
    g.perm_mut(go).neutered = false;
    g.perm_mut(go).phased = true;
    assert_eq!(cost(&g, "Wurmcoil Engine"), 6);
}
#[test]
fn g3_affinity_instances_stack_including_the_spell_itself() {
    let mut g = tbl();
    perm(&mut g, P, GOLEM);
    assert_eq!(cost(&g, GOLEM), 9, "own and granted affinity, A=1");
    let steel = perm(&mut g, P, "Sculpting Steel");
    assert_eq!(g.perm(steel).name, GOLEM);
    assert_eq!(artifacts(&g, P), 2);
    assert_eq!(cost(&g, "Wurmcoil Engine"), 2);
    assert_eq!(cost(&g, GOLEM), 5);
}
#[test]
fn g4_commander_tax_is_in_the_same_reduced_generic_cost() {
    let mut g = tbl();
    set_commander(&mut g, P, "Karn, Legacy Reforged"); // the jin_gitaxias deck's commander is Jin-Gitaxias since 2026-12-20
    perm(&mut g, P, GOLEM);
    g.player_mut(P).tokens.put("Treasure", 2);
    g.player_mut(P).tax = 4;
    assert_eq!(cost(&g, "Karn, Legacy Reforged"), 6);
}
#[test]
fn g5_treasures_pay_the_price_locked_before_payment() {
    let mut g = tbl();
    g.player_mut(P).tokens.put("Treasure", 6);
    let c = card(&g, GOLEM);
    let (n, s) = cost_of(&g, P, c);
    assert_eq!(n, 5);
    assert!(can_pay_spell(&g, P, c, n, &s, false));
    cast(&mut g, GOLEM);
    assert_eq!(g.player(P).tokens_there().treasures, 1);
    assert_eq!(g.player(P).perms.len(), 1);
}
#[test]
fn g6_artifact_only_mana_can_pay_golem_not_a_nonartifact_spell() {
    let mut g = tbl();
    g.player_mut(P).mana.add_art(11);
    cast(&mut g, GOLEM);
    g.player_mut(P).mana.add_art(10);
    let c = card(&g, "All Is Dust");
    let (n, s) = cost_of(&g, P, c);
    assert!(!can_pay_spell(&g, P, c, n, &s, false));
}
#[test]
fn g7_x_cost_reductions_and_g8_trinisphere_floor() {
    let mut g = tbl();
    perm(&mut g, P, GOLEM);
    g.player_mut(P).tokens.put("Treasure", 2);
    assert_eq!(cost_of_x(&g, P, card(&g, "Hangarback Walker"), 6).0, 3);
    let sphere = perm(&mut g, Q, "Trinisphere");
    g.player_mut(P).tokens.put("Treasure", 20);
    assert_eq!(cost(&g, GOLEM), 3);
    assert_eq!(cost(&g, "Wurmcoil Engine"), 3);
    g.perm_mut(sphere).tapped = true;
    assert_eq!(cost(&g, GOLEM), 0);
}
#[test]
fn g9_karn_reads_mana_value_not_the_price_paid() {
    let mut g = tbl();
    let k = perm(&mut g, P, "Karn, Legacy Reforged");
    g.player_mut(P).tokens.put("Treasure", 6);
    cast(&mut g, GOLEM);
    assert_eq!((epow(&g, k), etgh(&g, k)), (11, 11));
}
#[test]
fn g10_ai_casts_golem_before_the_creature_that_only_its_grant_makes_payable() {
    let mut g = tbl();
    for _ in 0..7 {
        perm(&mut g, P, "Ornithopter");
    }
    let commander = g.player(P).cmd;
    g.player_mut(P).set_cmd_zone(commander, false);
    hand(&mut g, P, &[GOLEM, "Blightsteel Colossus"]);
    g.player_mut(P).mana.add(pool::Kind::C, 8);
    let opts = sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
    let go = opts.iter().find(|o| o.label.contains(GOLEM)).expect("Golem is offered");
    assert!(sim_core::ai::act::perform(&mut g, P, go.act.as_ref().unwrap()).unwrap());
    let opts = sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
    let b = opts.iter().find(|o| o.label.contains("Blightsteel Colossus")).expect("Golem made Blightsteel payable");
    assert!(sim_core::ai::act::perform(&mut g, P, b.act.as_ref().unwrap()).unwrap());
    assert!(g.player(P).hand.is_empty());
}
#[test]
#[ignore = "Documented pre-existing probe: Karn's upkeep artifact counter misses DataKey::Artifact Constructs; JD reserved this fix"]
fn karn_upkeep_counter_should_include_data_key_constructs() {
    let mut g = tbl();
    construct(&mut g);
    assert_eq!(sim_core::impls::karn::artifacts(&g, P), 1);
}

#[test]
#[ignore = "the 2026-12-20 Jin-Gitaxias rebuild removed Mycosynth Golem and its sequencing row (prio 84, set golem_followups) from the jin_gitaxias deck and plan; the Golem now lives in the noctis deck, whose plan file is deliberately row-free (no sim has run on it), so re-pin this test when JD or a Noctis sim asks for a Golem row there (open for JD)"]
fn g10_sequencing_row_covers_every_artifact_creature_in_the_current_deck() {
    let mut g = tbl();
    let golem = card(&g, GOLEM);
    for name in &deck("jin_gitaxias").cards {
        let c = card(&g, name);
        let d = g.db.get(c);
        if c != golem && d.creature && d.types.has(sim_core::cards::Types::ARTIFACT) {
            g.player_mut(P).hand = vec![golem, c];
            assert_eq!(sim_core::ai::plan_data::rule_prio(&g, P, golem), Some(84), "{name}");
        }
    }
}
