//! Repairs of the third adversarial round on copies (`adv_fix_copies3.rs`): the places the review proved only by
//! reading, and the further sites of each cause. Seat 0 acts, seat 1 has the other side.

use sim_core::control::{Answer, Request};
use sim_core::engine::life::check_state;
use sim_core::engine::pool::Kind;
use sim_core::engine::values::etgh;
use sim_core::engine::{cast, stack};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const ANGEL: &str = "Serra Angel";
const WARDED: &str = "Greenbelt Radical"; // 4/4, ward {2}
const RINGS: &str = "Rings of Brighthearth";

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

/// a person at seat p: the first rule whose key is in the prompt and whose word is in a choice answers it, a pass for
/// every priority, "yes" or the first choice otherwise
fn person_with(g: &mut Game, p: PlayerId, rules: &'static [(&'static str, &'static str)]) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        for (key, word) in rules {
            if r.prompt.contains(key) {
                if *word == "no" && r.choices.is_empty() {
                    return Answer::No;
                }
                if let Some(i) = r.choices.iter().position(|c| c.contains(word)) {
                    return Answer::Pick(i);
                }
            }
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(p, h.clone());
    h.set_autopass("all");
    h
}

fn ward_questions(h: &ScriptHuman) -> usize {
    h.asked().iter().filter(|r| r.prompt.contains("ward {")).count()
}

fn asked(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().map(|r| r.prompt.clone()).collect()
}

fn cast_at(g: &mut Game, p: PlayerId, name: &str, t: PermId) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx { target: Some(t), ..Ctx::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    c
}

// ================================================================== D1: a copy of an ability is an object of its own
/// the Rings copy and the ability each target the warded creature: ward is asked twice and, declined twice, both are
/// countered
fn declined_twice(g: &Game, h: &ScriptHuman, t: PermId) {
    assert!(asked(h).iter().any(|x| x.contains(RINGS)), "{:?}", asked(h));
    assert_eq!(ward_questions(h), 2, "{:?}", asked(h));
    assert!(g.perm(t).on_bf && etgh(g, t) == 4, "both are countered");
}

/// `dsl::activate`
#[test]
fn a_copied_compiled_ability_is_asked_for_ward_itself() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let k = perm(&mut g, P0, "Lieutenant Kirtar");
    g.perm_mut(k).sick = false;
    perm(&mut g, P0, RINGS);
    g.player_mut(P0).mana.add(Kind::W, 12);
    let h = person_with(&mut g, P0, &[("ward {", "no")]);
    assert!(sim_core::dsl::activate(&mut g, P0, k, 0).unwrap());
    stack::settle_stack(&mut g).unwrap();
    declined_twice(&g, &h, t);
}

/// `dsl::use_loyalty`
#[test]
fn a_copied_loyalty_ability_is_asked_for_ward_itself() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let w = perm(&mut g, P0, "Ob Nixilis, the Hate-Twisted");
    g.perm_mut(w).loyalty = Some(5);
    perm(&mut g, P0, RINGS);
    lands(&mut g, P0, "Swamp", 12, false);
    let h = person_with(&mut g, P0, &[("ward {", "no")]);
    assert!(sim_core::dsl::use_loyalty(&mut g, P0, w, 0).unwrap());
    stack::settle_stack(&mut g).unwrap();
    declined_twice(&g, &h, t);
}

/// `human::marvin_hooks`: the original no longer takes the copy's object
#[test]
fn a_copied_hand_written_ability_is_asked_for_ward_itself() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    let w = perm(&mut g, P0, "Chittering Witch");
    g.perm_mut(w).sick = false;
    perm(&mut g, P0, ANGEL);
    perm(&mut g, P0, RINGS);
    g.player_mut(P0).mana.add(Kind::B, 12);
    let h = person_with(
        &mut g,
        P0,
        &[("-2/-2 on which", WARDED), ("sacrifice which", ANGEL), ("which target?", WARDED), ("ward {", "no")],
    );
    let a = sim_core::human::marvin_hooks::abilities("Chittering Witch").unwrap().remove(0);
    assert_eq!((a.act)(&mut g, P0, w).unwrap(), None);
    stack::settle_stack(&mut g).unwrap();
    check_state(&mut g).unwrap();
    declined_twice(&g, &h, t);
}

/// each storm copy of Grapeshot is a spell of its own: a warded creature it kills is asked for each that reaches it
#[test]
fn each_copy_of_grapeshot_is_asked_for_ward() {
    let mut g = game();
    let t = perm(&mut g, P1, WARDED);
    g.perm_mut(t).plus = -3; // a 1/1: each Grapeshot alone would kill it
    g.player_mut(P0).mana.add(Kind::R, 6);
    let h = person_with(&mut g, P0, &[("ward {", "no"), ("choose a target (", WARDED), ("Storm made", "same")]);
    let first = hand(&mut g, P0, &["Sol Ring"])[0];
    cast::cast_card(&mut g, P0, first, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    hand(&mut g, P0, &["Grapeshot"]);
    sim_core::human::human::apply(&mut g, P0, &serde_json::json!({"do": "cast", "card": 0})).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(ward_questions(&h), 2, "{:?}", asked(&h));
    assert!(g.perm(t).on_bf);
}

// ================================================================== D10: a trigger outlives its source
/// Wan Shi Tong, Librarian: "put a +1/+1 counter on Wan Shi Tong and draw a card": the card is drawn though the Tong
/// has left with its search still unanswered
#[test]
fn wan_shi_tong_draws_when_it_has_left() {
    let mut g = game();
    let w = perm(&mut g, P0, "Wan Shi Tong, Librarian");
    g.perm_mut(w).data.set(DataKey::T45Search, Val::Int(1));
    let f = g.registry.get(g.perm(w).cd.unwrap()).and_then(|i| i.sba).unwrap();
    sim_core::engine::zones::leave(&mut g, w).unwrap();
    let before = g.player(P0).hand.len();
    f(&mut g, w).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).hand.len(), before + 1);
}
