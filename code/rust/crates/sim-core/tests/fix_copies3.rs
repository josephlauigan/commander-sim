//! Third repair of the copy cards: further cards of each class of defect the second review found (`adv_fix_copies2.rs`).
//! Seat 0 holds the copy card, seat 1 the other side.
#![allow(dead_code)]

use sim_core::control::{Answer, Request};
use sim_core::engine::cast;
use sim_core::engine::stack;
use sim_core::engine::zones;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const SAKASHIMA: &str = "Sakashima the Impostor";

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

/// a person at seat p who answers a question with the choice naming `word`, passes priority, and takes the first otherwise
fn person(g: &mut Game, word: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        r.choices.iter().position(|c| c.contains(word)).map_or(Answer::Pick(0), Answer::Pick)
    }));
    g.humans.add(P0, h.clone());
    h.set_autopass("all");
    h
}

fn cast_hand(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
    c
}

fn all_perms(g: &Game, p: PlayerId) -> Vec<PermId> {
    let mut v: Vec<PermId> = g.player(p).perms.clone();
    for &l in &g.player(p).lands {
        if !v.contains(&l) {
            v.push(l);
        }
    }
    v.retain(|&m| g.perm(m).on_bf);
    v
}

fn the(g: &Game, p: PlayerId, c: CardId) -> PermId {
    all_perms(g, p)
        .into_iter()
        .find(|&m| !g.perm(m).token && g.perm(m).phys.or(g.perm(m).cd) == Some(c))
        .expect("the card is on the battlefield")
}

fn face(g: &Game, m: PermId) -> String {
    g.perm(m).cd.map_or_else(String::new, |c| g.db.get(c).name.to_string())
}

/// seat 0's Sakashima as a copy of seat 1's `name`, which then leaves
fn sakashima_as(word: &'static str, set: impl FnOnce(&mut Game) -> PermId) -> (Game, PermId) {
    let mut g = game();
    let t = set(&mut g);
    person(&mut g, word);
    let c = cast_hand(&mut g, P0, SAKASHIMA);
    let m = the(&g, P0, c);
    assert_eq!(g.perm(m).name, SAKASHIMA);
    g.humans = sim_core::control::Humans::none();
    zones::leave(&mut g, t).unwrap();
    (g, m)
}

// ================================================================== abilities go by `ability_name`
#[test]
fn a_sakashima_trigger_doubler_still_doubles() {
    for name in ["Harmonic Prodigy", "Roaming Throne"] {
        let (g, _) = sakashima_as(name, |g| perm(g, P1, name));
        assert_eq!(stack::source_extra_ceiling(&g, P0), 1, "{name}");
    }
}

#[test]
fn sakashima_as_zilortha_keeps_the_unblocked_ability() {
    let ikoria = "Invasion of Ikoria // Zilortha, Apex of Ikoria";
    let (mut g, m) = sakashima_as("Zilortha", |g| {
        let z = perm(g, P1, ikoria);
        let x = g.perm_mut(z);
        x.data.set(DataKey::Anim, Val::Bool(true));
        x.name = "Zilortha, Apex of Ikoria";
        (x.pow, x.tgh) = (8, 8);
        z
    });
    assert_eq!(g.perm(m).name, SAKASHIMA);
    let b = perm(&mut g, P1, "Llanowar Elves");
    assert!(sim_core::impls::card_models3::zilortha_unblocked(&g, P0, m, b, false));
}

// ================================================================== a copy has no other face to transform to
#[test]
fn a_clone_of_infestation_expert_keeps_its_front_face_at_night() {
    let mut g = game();
    let expert = perm(&mut g, P1, "Infestation Expert");
    person(&mut g, "Infestation");
    let c = cast_hand(&mut g, P0, "Clone");
    let m = the(&g, P0, c);
    assert_eq!(face(&g, m), "Infestation Expert");
    g.day_night = 1;
    for p in &mut g.players {
        p.spells_this_turn = 0;
    }
    sim_core::impls::titania::day_night_tick(&mut g, P0).unwrap();
    sim_core::impls::titania::day_night_tick(&mut g, P1).unwrap();
    assert_eq!(g.day_night, 2, "it is night");
    assert_eq!((g.perm(expert).pow, g.perm(expert).tgh), (4, 5), "the card transforms");
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (3, 4), "the copy does not");
}

#[test]
fn a_copy_of_journey_to_eternity_does_not_take_the_card_from_the_graveyard() {
    let journey = "Journey to Eternity // Atzal, Cave of Eternity";
    let mut g = game();
    let elves = perm(&mut g, P0, "Llanowar Elves");
    perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, journey);
    let other = g.db.id(journey).unwrap();
    g.player_mut(P0).gy.push(other);
    person(&mut g, "Journey");
    let c = cast_hand(&mut g, P0, "Copy Enchantment");
    let m = the(&g, P0, c);
    assert_eq!(face(&g, m), journey);
    zones::die(&mut g, elves, "destroy").unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(g.player(P0).gy.contains(&other), "the Journey card stays in the graveyard: it was not the copy");
    assert!(g.player(P0).gy.contains(&c), "Copy Enchantment goes to the graveyard");
    assert!(!all_perms(&g, P0).iter().any(|&l| face(&g, l) == journey), "no Atzal");
}
