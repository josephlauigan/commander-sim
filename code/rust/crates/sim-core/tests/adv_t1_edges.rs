//! Independent Oracle-based adversarial checks for T1's shared entry and payment changes.
mod play_common;
use play_common::*;
use sim_core::cards::{Colors, Types};
use sim_core::engine::zones::Enter;
use sim_core::engine::{mana, zones};
use sim_core::human::abilities;
use sim_core::state::{CopyExc, Ctx, Step};
use std::sync::{Arc, Mutex};

fn tbl() -> Game {
    table(&["emiel", "emet_selch"])
}

fn person(g: &mut Game, f: impl Fn(&Request) -> Answer + Send + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if &*r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { f(r) }
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    h
}

fn choose(r: &Request, text: &str) -> Answer {
    Answer::Pick(r.choices.iter().position(|c| c.contains(text)).unwrap_or_else(|| panic!("missing {text}: {r:?}")))
}

fn resolve(g: &mut Game, name: &str) {
    let c = card(g, name);
    let f = g.registry.get(c).unwrap().resolve.unwrap();
    g.resolving += 1;
    f(g, P0, c, &Ctx::default()).unwrap();
    g.resolving -= 1;
    sim_core::engine::stack::flush_triggers(g).unwrap();
}

#[test]
fn simultaneous_thalia_does_not_tap_other_entrant() {
    // CR 614.12: Thalia's general replacement is not active before this event.
    for reversed in [false, true] {
        let mut g = tbl();
        let thalia = take(&mut g, P0, "Thalia, Heretic Cathar");
        let elves = take(&mut g, P1, "Llanowar Elves");
        let mut items = vec![(P0, thalia, Enter::default()), (P1, elves, Enter::default())];
        if reversed {
            items.reverse();
        }
        let ids = zones::enter_together(&mut g, &items).unwrap();
        let elf = ids[if reversed { 0 } else { 1 }];
        assert!(!g.perm(elf).tapped, "simultaneous entry must not depend on placement order: reversed={reversed}");
    }
}

#[test]
fn living_death_replacement_choices_follow_active_player_first() {
    let mut g = tbl();
    g.active = Some(P1);
    perm(&mut g, P0, "Llanowar Elves");
    // An artifact survives Living Death, giving both Metamorphs something to copy.
    perm(&mut g, P0, "Sol Ring");
    for p in [P0, P1] {
        let c = take(&mut g, p, "Phyrexian Metamorph");
        g.player_mut(p).gy.push(c);
    }
    let order = Arc::new(Mutex::new(vec![]));
    for p in [P0, P1] {
        let seen = order.clone();
        let h = Arc::new(ScriptHuman::from_fn(move |r| {
            if &*r.kind == "priority" {
                return Answer::Action(json!({"do":"pass"}));
            }
            if r.prompt.contains("enter as a copy") {
                seen.lock().unwrap().push(p);
                return choose(r, "Sol Ring");
            }
            Answer::Pick(0)
        }));
        h.set_autopass("all");
        g.humans.add(p, h);
    }
    resolve(&mut g, "Living Death");
    assert_eq!(
        *order.lock().unwrap(),
        vec![P1, P0],
        "CR 101.4: simultaneous choices use APNAP, including replacements"
    );
}

#[test]
fn existing_thalia_still_taps_simultaneous_opposing_creatures() {
    let mut g = tbl();
    perm(&mut g, P0, "Thalia, Heretic Cathar");
    let elves = take(&mut g, P1, "Llanowar Elves");
    let ids = zones::enter_together(&mut g, &[(P1, elves, Enter::default())]).unwrap();
    assert!(g.perm(ids[0]).tapped);
}

#[test]
fn exhume_zero_zero_dies_before_crusade_trigger_can_save_it() {
    let mut g = tbl();
    perm(&mut g, P0, "Cathars' Crusade");
    let walker = take(&mut g, P0, "Hangarback Walker");
    g.player_mut(P0).gy.push(walker);
    resolve(&mut g, "Exhume");
    assert!(g.player(P0).gy.contains(&walker), "a 0/0 dies before its Crusade trigger resolves");
    assert!(!has_perm(&g, P0, "Hangarback Walker"));
}

#[test]
fn metamorph_copies_token_copiable_power_color_and_types() {
    let mut g = tbl();
    let seeker = card(&g, "Glory Seeker");
    zones::enter_token_copy_with(
        &mut g,
        P1,
        seeker,
        Some(CopyExc {
            pt: Some((0, 1)),
            colors: Some(Colors::from_letters("U")),
            only_subtype: Some("illusion"),
            ..Default::default()
        }),
    )
    .unwrap()
    .unwrap();
    person(&mut g, |r| choose(r, "Glory Seeker"));
    let meta = take(&mut g, P0, "Phyrexian Metamorph");
    let m = zones::enter(&mut g, P0, meta, Enter::default()).unwrap();
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (0, 1), "CR 707.9: copy exceptions are copiable");
    assert_eq!(sim_core::engine::chars::colors(&g, m), Colors::from_letters("U"));
    assert!(sim_core::engine::values::ptypes(&g, m).has(Types::ARTIFACT));
    assert!(sim_core::engine::values::has_type(&g, m, "illusion"));
}

#[test]
fn metamorph_copy_of_metamorph_retains_artifact_type() {
    let mut g = tbl();
    let elf = perm(&mut g, P1, "Llanowar Elves");
    let meta = take(&mut g, P1, "Phyrexian Metamorph");
    let first = zones::enter(&mut g, P1, meta, Enter::default()).unwrap();
    assert!(sim_core::engine::values::ptypes(&g, first).has(Types::ARTIFACT));
    assert!(g.perm(elf).on_bf);
    zones::exile_perm(&mut g, elf).unwrap(); // the remaining Elf is the Metamorph copy
    person(&mut g, |r| choose(r, "Llanowar Elves"));
    let meta = take(&mut g, P0, "Phyrexian Metamorph");
    let second = zones::enter(&mut g, P0, meta, Enter::default()).unwrap();
    assert!(sim_core::engine::values::ptypes(&g, second).has(Types::ARTIFACT));
}

#[test]
fn pod_person_new_nontoken_artifact_activates_but_creature_pod_cannot() {
    for animated in [false, true] {
        let mut g = tbl();
        let c = take(&mut g, P0, "Birthing Pod");
        let pod = zones::enter(&mut g, P0, c, Enter::default()).unwrap();
        if animated {
            g.perm_mut(pod).exc.add_types = Types::CREATURE;
        }
        token(&mut g, P0, 1);
        pool(&mut g, P0, &[('C', 1), ('G', 1)]);
        person(&mut g, |r| {
            if r.prompt.contains("mana or life") {
                choose(r, "{G}")
            } else if r.prompt.contains("find which") {
                Answer::Decline
            } else {
                Answer::Pick(0)
            }
        });
        let why = abilities::birthing_pod(&mut g, P0, pod).unwrap();
        assert_eq!(why.is_some(), animated, "only an animated Pod has summoning sickness");
        assert_eq!(g.perm(pod).tapped, !animated);
    }
}

#[test]
fn pod_person_enforces_sorcery_timing() {
    for step in [Step::Start, Step::Combat, Step::End] {
        let mut g = tbl();
        let pod = perm(&mut g, P0, "Birthing Pod");
        token(&mut g, P0, 1);
        pool(&mut g, P0, &[('C', 1), ('G', 1)]);
        person(&mut g, |_| panic!("illegal activation should not ask"));
        g.step = step;
        assert!(abilities::birthing_pod(&mut g, P0, pod).unwrap().is_some());
        assert!(!g.perm(pod).tapped);
        assert_eq!(g.player(P0).pool.total(), 2);
    }
}

#[test]
fn pod_ai_cannot_spend_sacrifice_fodder_twice_via_priest() {
    let mut g = tbl();
    let pod = perm(&mut g, P0, "Birthing Pod");
    let sentinel = perm(&mut g, P0, "Esper Sentinel");
    perm(&mut g, P0, "Priest of Yawgmoth");
    let target = card(&g, "Thassa's Oracle");
    g.player_mut(P0).library = vec![target];
    let opts = (g.registry.get(g.perm(pod).card()).unwrap().options.unwrap())(&mut g, pod, P0, Some(true)).unwrap();
    assert_eq!(opts.len(), 1, "fixture offers Sentinel -> Oracle");
    assert!(sim_core::ai::act::perform(&mut g, P0, opts[0].act.as_ref().unwrap()).unwrap());
    // No mana initially: a legal activation must sacrifice the Pod to Priest for the mana,
    // then still sacrifice Sentinel to Pod. It cannot use Sentinel for both costs.
    assert!(!g.perm(sentinel).on_bf);
    assert!(!g.perm(pod).on_bf, "the only artifact available for Priest besides the committed fodder is the Pod");
}

#[test]
fn pod_ai_reserves_mv_two_artifact_fodder_from_priest_payment() {
    let mut g = tbl();
    let pod = perm(&mut g, P0, "Birthing Pod");
    let fodder = perm(&mut g, P0, "Baleful Strix");
    perm(&mut g, P0, "Priest of Yawgmoth");
    let target = card(&g, "Wood Elves");
    g.player_mut(P0).library = vec![target];
    let opts = (g.registry.get(g.perm(pod).card()).unwrap().options.unwrap())(&mut g, pod, P0, Some(true)).unwrap();
    assert_eq!(opts.len(), 1);
    assert!(opts[0].label.contains("Baleful Strix"), "fixture: {}", opts[0].label);
    assert!(sim_core::ai::act::perform(&mut g, P0, opts[0].act.as_ref().unwrap()).unwrap());
    assert!(!g.perm(fodder).on_bf);
    assert!(has_perm(&g, P0, "Wood Elves"), "the unpaid activation actually fetched its creature");
    assert_eq!(g.player(P0).life, 38);
    assert!(!g.perm(pod).on_bf, "Priest must not spend the Strix already committed to Pod's sacrifice cost");
}

#[test]
fn phyrexian_payment_counts_treasure_before_life() {
    let mut g = tbl();
    g.player_mut(P0).life = 20;
    zones::add_treasure(&mut g, P0, 2).unwrap();
    assert!(mana::can_pay_phyrexian(&g, P0, 1, "G", "G"));
    assert_eq!(mana::pay_phyrexian(&mut g, P0, 1, "G", "G", "probe").unwrap(), Some(0));
    assert_eq!(g.player(P0).life, 20);
}

#[test]
fn locked_life_with_mana_is_payable_for_ai_and_person() {
    for human in [false, true] {
        let mut g = tbl();
        g.player_mut(P0).life_locked = true;
        if human {
            person(&mut g, |_| panic!("only mana is legal"));
            pool(&mut g, P0, &[('G', 2)]);
        } else {
            lands(&mut g, P0, "Forest", 2, false);
        }
        assert_eq!(mana::pay_phyrexian(&mut g, P0, 1, "G", "G", "probe").unwrap(), Some(0));
        assert_eq!(g.player(P0).life, 40);
    }
}

#[test]
fn person_can_pay_exactly_two_life() {
    let mut g = tbl();
    g.player_mut(P0).life = 2;
    pool(&mut g, P0, &[('C', 1)]);
    person(&mut g, |_| panic!("one payment way"));
    assert_eq!(mana::pay_phyrexian(&mut g, P0, 1, "G", "G", "probe").unwrap(), Some(2));
    assert_eq!(g.player(P0).life, 0);
}

#[test]
fn exhume_empty_graveyards_under_rest_in_peace_does_nothing() {
    let mut g = tbl();
    perm(&mut g, P0, "Rest in Peace");
    let before = g.perms.len();
    resolve(&mut g, "Exhume");
    assert_eq!(g.perms.len(), before);
    assert!(g.players.iter().all(|p| p.gy.is_empty()));
}
