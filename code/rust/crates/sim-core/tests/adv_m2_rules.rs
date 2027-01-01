//! Independent Oracle-based counterexamples and controls for the M2 engine diff.
mod play_common;
use play_common::*;
use sim_core::engine::{mana as emana, stack, turn, ward, zones};
use sim_core::human::mana as hmana;
use sim_core::state::{CopyExc, DataKey, PermData, Step, Val};
use sim_core::testkit::parts;

const PRIEST: &str = "Priest of Yawgmoth";
const DREAD: &str = "Dread Presence";

fn tbl() -> Game {
    let mut g = table(&["mikaeus_retired", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn priest_sources(g: &Game) -> Vec<hmana::SourceInfo> {
    hmana::sources(g, P0).into_iter().filter(|s| s.sacrifice).collect()
}

fn servo(g: &mut Game) -> PermId {
    let mut data = PermData::default();
    data.set(DataKey::Artifact, Val::Bool(true));
    zones::make_tokens(g, P0, zones::Tokens { data, sick: false, ..zones::Tokens::new(1, 1) }).unwrap()[0]
}

fn play_land(g: &mut Game, name: &str) {
    let c = take(g, P0, name);
    turn::play_land_card(g, P0, c, "plays").unwrap();
    stack::settle_stack(g).unwrap();
}

#[test]
fn two_priests_cannot_sacrifice_one_artifact_twice_for_a_single_payment() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Lightning Greaves");
    let can = emana::can_pay(&g, P0, 4, "", false);
    let paid = parts::pay(&mut g, P0, 4, "", false).unwrap();
    assert!(!can && !paid, "only one artifact, worth two mana: can_pay={can}, paid={paid}");
}

#[test]
fn available_does_not_reuse_the_same_artifact_across_two_priests() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Lightning Greaves");
    assert_eq!(hmana::available(&g, P0), 2, "one artifact may be sacrificed only once");
}

#[test]
fn enduring_vitality_cannot_tap_the_priest_a_second_time() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Lightning Greaves");
    perm(&mut g, P0, "Enduring Vitality");
    // Priest makes two by sacrificing; Vitality itself makes one. Its grant is an alternative Priest ability.
    assert!(!emana::can_pay(&g, P0, 4, "", false), "the Priest has only one tap available");
}

#[test]
fn an_artifact_sacrificed_to_priest_cannot_also_convoke() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    let a = perm(&mut g, P0, "Solemn Simulacrum");
    assert!(g.is_creature(a));
    assert_eq!(sim_core::impls::mikaeus_cards::artifact_mv(&g, a), 4);
    // Ignore Solemn's enters ramp: all lands are unavailable for this payment.
    let ls = g.player(P0).lands.clone();
    for l in ls {
        g.perm_mut(l).tapped = true;
    }
    assert!(!emana::can_pay(&g, P0, 5, "", true), "four sacrifice mana OR convoke, not both");
}

#[test]
fn a_person_can_sacrifice_an_actual_treasure_food_or_clue_to_priest() {
    let mut missing = vec![];
    for kind in ["Treasure", "Food", "Clue"] {
        let mut g = tbl();
        perm(&mut g, P0, PRIEST);
        zones::make_artifact_tokens(&mut g, P0, kind, 1).unwrap();
        let s = priest_sources(&g);
        if !s.iter().any(|s| s.name.contains(kind)) {
            missing.push(kind);
        }
    }
    assert!(missing.is_empty(), "missing artifact sacrifice choices: {missing:?}");
}

#[test]
fn an_artifact_land_is_a_priest_sacrifice_choice() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    let c = card(&g, "Swamp");
    let land = turn::enter_token_land_copy(
        &mut g,
        P0,
        c,
        CopyExc { add_types: sim_core::cards::Types::ARTIFACT, ..Default::default() },
    )
    .unwrap()
    .unwrap();
    assert!(sim_core::engine::values::is_artifact_perm(&g, land));
    assert!(
        priest_sources(&g).iter().any(|s| s.name.contains("Swamp")),
        "artifact land may be sacrificed for zero mana"
    );
}

#[test]
fn kinnan_cannot_add_a_mana_type_that_a_zero_mana_sacrifice_did_not_produce() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    servo(&mut g);
    let s = priest_sources(&g);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].amount, 0, "no mana was produced, so Kinnan has no type to add");
}

#[test]
fn nyxbloom_and_kinnan_make_seven_from_a_two_mana_artifact() {
    let mut g = tbl();
    let pr = perm(&mut g, P0, PRIEST);
    let a = perm(&mut g, P0, "Lightning Greaves");
    perm(&mut g, P0, "Nyxbloom Ancient");
    perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    let s = priest_sources(&g);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].amount, 7);
    assert_eq!(hmana::tap(&mut g, P0, s[0].id as i64, None).unwrap(), None);
    assert!(g.perm(pr).tapped && !g.perm(a).on_bf);
    assert_eq!(pool_total(&g, P0), 7);
}

#[test]
fn cursed_totem_blocks_manual_priest_sources() {
    let mut g = tbl();
    perm(&mut g, P0, PRIEST);
    perm(&mut g, P0, "Lightning Greaves");
    perm(&mut g, P1, "Cursed Totem");
    assert!(priest_sources(&g).is_empty());
}

#[test]
fn a_person_must_be_able_to_activate_priest_when_paying_ward() {
    let mut g = tbl();
    let pr = perm(&mut g, P0, PRIEST);
    let a = perm(&mut g, P0, "Lightning Greaves");
    let target = perm(&mut g, P1, "Roaming Throne");
    assert_eq!(g.db.get(g.perm(target).card()).ward, 2);
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h.clone());
    assert!(
        ward::pay_ward(&mut g, P0, target).unwrap(),
        "a person can choose to sacrifice the two-mana artifact during ward payment"
    );
    assert!(g.perm(pr).tapped && !g.perm(a).on_bf);
}

#[test]
fn two_dread_presences_produce_exactly_two_draws() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    perm(&mut g, P0, DREAD);
    let h = g.player(P0).hand.len();
    play_land(&mut g, "Swamp");
    assert_eq!(g.player(P0).hand.len(), h + 2);
    assert_eq!(g.player(P0).life, 38);
}

#[test]
fn elesh_suppresses_or_doubles_dread_while_panharmonicon_ignores_plain_lands() {
    for (who, name, draws) in
        [(P1, "Elesh Norn, Mother of Machines", 0), (P0, "Elesh Norn, Mother of Machines", 2), (P0, "Panharmonicon", 1)]
    {
        let mut g = tbl();
        perm(&mut g, P0, DREAD);
        perm(&mut g, who, name);
        let h = g.player(P0).hand.len();
        play_land(&mut g, "Swamp");
        assert_eq!(g.player(P0).hand.len(), h + draws, "{name} at {who:?}");
    }
}

#[test]
fn dread_still_triggers_if_its_source_leaves_before_the_resolving_effect_finishes() {
    let mut g = tbl();
    let d = perm(&mut g, P0, DREAD);
    let h = g.player(P0).hand.len();
    // Model an effect putting a Swamp in, then removing Dread before its pending triggers go on the stack.
    g.resolving += 1;
    let c = take(&mut g, P0, "Swamp");
    turn::play_land_card(&mut g, P0, c, "puts onto the battlefield").unwrap();
    assert!(!g.trig_queue.is_empty(), "the land event queued the trigger");
    zones::exile_perm(&mut g, d).unwrap();
    g.resolving -= 1;
    stack::flush_triggers(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), h + 1, "a triggered ability exists independently of its source");
}

#[test]
fn urborg_swamp_trigger_survives_urborg_leaving_before_stack_flush() {
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    let u = lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, false)[0];
    let h = g.player(P0).hand.len();
    g.resolving += 1;
    let c = take(&mut g, P0, "Mountain");
    turn::play_land_card(&mut g, P0, c, "puts onto the battlefield").unwrap();
    assert!(!g.trig_queue.is_empty());
    sim_core::impls::lands::sac_land(&mut g, P1, u).unwrap();
    g.resolving -= 1;
    stack::flush_triggers(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), h + 1, "it was a Swamp as it entered; this is not an intervening-if condition");
}

#[test]
fn a_summoning_sick_creature_stronghold_cannot_activate_for_the_ai() {
    let mut g = tbl();
    let c = card(&g, "Volrath's Stronghold");
    let l = turn::enter_token_land_copy(
        &mut g,
        P0,
        c,
        CopyExc { add_types: sim_core::cards::Types::CREATURE, pt: Some((3, 3)), ..Default::default() },
    )
    .unwrap()
    .unwrap();
    lands(&mut g, P0, "Swamp", 2, false);
    let target = take(&mut g, P0, "Sheoldred, the Apocalypse");
    g.player_mut(P0).gy.push(target);
    assert!(g.is_creature(l) && sim_core::engine::combat::tap_sick(&g, l));
    let f = g.registry.get(c).unwrap().land_options.unwrap();
    assert!(f(&mut g, l, P0, None).unwrap().is_empty(), "a creature's tap ability is subject to summoning sickness");
}

#[test]
fn an_actual_response_removing_dreads_target_prevents_the_lifegain() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let mut g = tbl();
    perm(&mut g, P0, DREAD);
    let elves = perm(&mut g, P1, "Llanowar Elves");
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &["Swords to Plowshares"]);
    pool(&mut g, P1, &[('W', 1)]);
    let owner = Arc::new(ScriptHuman::from_fn(|r| match &*r.kind {
        "priority" => Answer::Action(json!({"do":"pass"})),
        "mode" => Answer::Pick(r.choices.iter().position(|c| c.contains("2 damage")).unwrap()),
        "target" => Answer::Pick(r.choices.iter().position(|c| c.contains("Llanowar")).unwrap()),
        _ => Answer::Decline,
    }));
    g.humans.add(P0, owner);
    let responded = Arc::new(AtomicBool::new(false));
    let flag = responded.clone();
    let opponent = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            if r.prompt.contains("Dread Presence") && !flag.swap(true, Ordering::SeqCst) {
                return Answer::Action(json!({"do":"cast", "card":0}));
            }
            return Answer::Action(json!({"do":"pass"}));
        }
        if r.kind == "target" {
            return Answer::Pick(r.choices.iter().position(|c| c.contains("Llanowar")).unwrap());
        }
        Answer::Decline
    }));
    g.humans.add(P1, opponent.clone());
    play_land(&mut g, "Swamp");
    assert!(responded.load(Ordering::SeqCst), "the response window was reached");
    assert!(!g.perm(elves).on_bf, "Swords actually removed the target: {:?}", opponent.told());
    assert_eq!(g.player(P0).life, 40, "the sole target became illegal, so gain no life");
}

#[test]
fn rings_copy_target_is_chosen_before_players_receive_priority_on_the_copy() {
    let mut g = tbl();
    let l = lands(&mut g, P0, "Volrath's Stronghold", 1, false)[0];
    for name in ["Sheoldred, the Apocalypse", "Llanowar Elves"] {
        let c = take(&mut g, P0, name);
        g.player_mut(P0).gy.push(c);
    }
    perm(&mut g, P0, "Rings of Brighthearth");
    pool(&mut g, P0, &[('B', 1), ('C', 3)]);
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do":"pass"}));
        }
        if r.prompt.starts_with("Rings of Brighthearth: pay") {
            return Answer::Pick(0);
        }
        if r.kind == "target" {
            let name = if r.prompt.contains("(copy)") { "Llanowar" } else { "Sheoldred" };
            return Answer::Pick(r.choices.iter().position(|c| c.contains(name)).unwrap());
        }
        Answer::Decline
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    let a = sim_core::human::abilities::land_abilities(&g, P0, l)
        .into_iter()
        .find(|a| a.label.contains("top of your library"))
        .unwrap();
    assert_eq!((a.act)(&mut g, P0, l).unwrap(), None);
    let asked = h.asked();
    let target = asked.iter().position(|r| r.kind == "target" && r.prompt.contains("(copy)")).unwrap();
    let priority = asked
        .iter()
        .position(|r| r.kind == "priority" && r.prompt.contains("copy of "))
        .expect("players received priority on the actual copy");
    assert!(target < priority, "copy target selected at question {target}, after copy priority at {priority}");
}
