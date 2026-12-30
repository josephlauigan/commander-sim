//! Planar Bridge played by a person (human/karn.rs `planar_bridge`; the card code and the AI are in impls/kr_bridge.rs):
//! the option is listed with its cost, the {8} comes from the pool (Karn's artifact-only mana pays it), the whole
//! library is searched for a permanent card (an instant or a sorcery is not offered, "find nothing" is), and the card is
//! put onto the battlefield, not cast.

mod play_common;
use play_common::*;
use sim_core::engine::values::card_name;
use sim_core::human::human::{abilities_of, apply};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const BRIDGE: &str = "Planar Bridge";
const SEARCH: &str = "Planar Bridge: search for a permanent card";

fn tbl() -> Game {
    let mut g = table(&["jin_gitaxias_retired", "sauron", "seph", "kefka"]);
    g.log = Some(vec![]);
    g
}

fn index_of(g: &Game, m: PermId) -> usize {
    g.player(P0).perms.iter().position(|&x| x == m).unwrap()
}

fn labels(g: &mut Game, m: PermId) -> Vec<String> {
    abilities_of(g, P0, m).unwrap().into_iter().map(|a| a.0).collect()
}

fn on_bf(g: &Game, name: &str) -> bool {
    let pl = g.player(P0);
    pl.perms.iter().chain(pl.lands.iter()).any(|&m| g.perm(m).on_bf && card_name(g, m) == Some(name))
}

/// a person who uses the Bridge in the main phase and answers the search with `choose` (a function of the choices)
fn person(
    g: &mut Game,
    bridge: PermId,
    choose: impl Fn(&[String]) -> Option<usize> + Send + Sync + 'static,
) -> (Arc<ScriptHuman>, Arc<std::sync::Mutex<Vec<Vec<String>>>>) {
    let seen: Arc<std::sync::Mutex<Vec<Vec<String>>>> = Arc::default();
    let seen2 = seen.clone();
    let a = json!({"do": "use", "perm": index_of(g, bridge)});
    let n = AtomicUsize::new(0);
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            let i = n.fetch_add(1, Ordering::SeqCst);
            return Answer::Action(if i == 0 { a.clone() } else { json!({"do": "pass"}) });
        }
        if r.prompt.ends_with(": which ability?") {
            return Answer::Pick(r.choices.iter().position(|c| c.starts_with("{8}, {T}")).unwrap());
        }
        if r.prompt == SEARCH {
            seen2.lock().unwrap().push(r.choices.clone());
            return match choose(&r.choices) {
                Some(k) => Answer::Pick(k),
                None => Answer::Decline,
            };
        }
        Answer::Pick(0)
    }));
    g.humans.add(P0, h.clone());
    (h, seen)
}

fn main_phase(g: &mut Game) {
    sim_core::human::human::human_main(g, P0, false).unwrap();
}

fn choice(name: &'static str) -> impl Fn(&[String]) -> Option<usize> + Send + Sync + 'static {
    move |cs: &[String]| Some(cs.iter().position(|c| c.contains(name)).unwrap_or_else(|| panic!("{name} in {cs:?}")))
}

#[test]
fn it_is_listed_with_its_cost() {
    let mut g = tbl();
    let b = perm(&mut g, P0, BRIDGE);
    let ls = labels(&mut g, b);
    assert!(
        ls.iter()
            .any(|x| x.starts_with("{8}, {T}: search your library for a permanent card, put it onto the battlefield")),
        "{ls:?}"
    );
    assert_eq!(ls.len(), 1, "listed once (the compiled and the hook paths are not both offered): {ls:?}");
}

#[test]
fn karns_artifact_only_mana_pays_the_eight_and_the_card_goes_onto_the_battlefield_not_cast() {
    let mut g = tbl();
    let b = perm(&mut g, P0, BRIDGE);
    g.player_mut(P0).hand.clear();
    let victim = token(&mut g, P1, 3);
    let lev = card(&g, "Cityscape Leveler"); // not in the deck: put it in the library for the search to find
    g.player_mut(P0).library.push(lev);
    // the Eldrazi left the deck in the 2026-12-11 reshuffle: put a Titan (a permanent card) and an instant in the library
    // Wasteland left in the 2026-12-20 Jin-Gitaxias rebuild: put it in the library too
    for n in ["Kozilek, Butcher of Truth", "Kozilek's Command", "Wasteland"] {
        let c = card(&g, n);
        g.player_mut(P0).library.push(c);
    }
    // Karn's upkeep mana only: {8} that pays no nonartifact spell
    g.player_mut(P0).pool.art = 8;
    let lib0 = g.player(P0).library.len();
    let (_h, seen) = person(&mut g, b, choice("Cityscape Leveler"));
    main_phase(&mut g);
    assert!(g.perm(b).tapped, "{{T}} paid");
    assert_eq!(pool_total(&g, P0), 0, "the {{8}} came out of Karn's mana");
    assert!(on_bf(&g, "Cityscape Leveler"), "it entered");
    assert!(
        g.perm(victim).on_bf,
        "its cast trigger (destroy a nonland permanent) did not run: it was put in, not cast"
    );
    assert_eq!(g.player(P0).library.len(), lib0 - 1);
    let first = &seen.lock().unwrap()[0];
    assert!(first.iter().any(|c| c.contains("Wasteland")), "a land is offered: {first:?}");
    assert!(first.iter().any(|c| c.contains("Kozilek, Butcher of Truth")), "{first:?}");
    assert!(!first.iter().any(|c| c.contains("Kozilek's Command")), "an instant is not a permanent card: {first:?}");
}

#[test]
fn a_land_comes_in_as_a_land_and_a_creature_summoning_sick() {
    let mut g = tbl();
    let b = perm(&mut g, P0, BRIDGE);
    pool(&mut g, P0, &[('C', 8)]);
    let waste = card(&g, "Wasteland"); // not in the deck since the 2026-12-20 Jin-Gitaxias rebuild: put it in the library
    g.player_mut(P0).library.push(waste);
    person(&mut g, b, choice("Wasteland"));
    main_phase(&mut g);
    assert!(g.player(P0).lands.iter().any(|&l| card_name(&g, l) == Some("Wasteland")), "a land");
    let mut g = tbl();
    let b = perm(&mut g, P0, BRIDGE);
    pool(&mut g, P0, &[('C', 8)]);
    person(&mut g, b, choice("Wurmcoil Engine"));
    main_phase(&mut g);
    let w = g.player(P0).perms.iter().copied().find(|&m| card_name(&g, m) == Some("Wurmcoil Engine")).unwrap();
    assert!(g.perm(w).sick, "summoning sick");
}

#[test]
fn a_person_may_find_nothing_and_the_mana_and_the_tap_are_still_spent() {
    let mut g = tbl();
    let b = perm(&mut g, P0, BRIDGE);
    pool(&mut g, P0, &[('C', 9)]);
    let nbf = g.player(P0).perms.len();
    person(&mut g, b, |_| None);
    main_phase(&mut g);
    assert!(g.perm(b).tapped);
    assert_eq!(pool_total(&g, P0), 1, "{{8}} paid");
    assert_eq!(g.player(P0).perms.len(), nbf, "nothing entered");
}

#[test]
fn refusals_spend_nothing() {
    // seven mana
    let mut g = tbl();
    let b = perm(&mut g, P0, BRIDGE);
    pool(&mut g, P0, &[('C', 7)]);
    let (h, seen) = person(&mut g, b, choice("Wurmcoil Engine"));
    main_phase(&mut g);
    assert!(!g.perm(b).tapped);
    assert_eq!(pool_total(&g, P0), 7);
    assert!(seen.lock().unwrap().is_empty(), "no search");
    assert!(!h.told_kind("invalid").is_empty(), "{:?}", h.told());
    // tapped
    let mut g = tbl();
    let b = perm(&mut g, P0, BRIDGE);
    g.perm_mut(b).tapped = true;
    pool(&mut g, P0, &[('C', 8)]);
    let (_h, seen) = person(&mut g, b, choice("Wurmcoil Engine"));
    main_phase(&mut g);
    assert_eq!(pool_total(&g, P0), 8);
    assert!(seen.lock().unwrap().is_empty());
    // lost its abilities: not listed
    let mut g = tbl();
    let b = perm(&mut g, P0, BRIDGE);
    g.perm_mut(b).neutered = true;
    assert!(labels(&mut g, b).iter().all(|x| !x.contains("search your library")));
    let _ = apply;
}
