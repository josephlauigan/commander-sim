//! Practice mode (--- gycast, P2a): a person casts from the graveyard under Lurrus of the Dream-Den, Noctis, Prince of Lucis
//! and Rona, Sheoldred's Faithful, paying each way's extra cost, and is told why a cast is refused. Each is checked against the
//! Oracle text: the cost paid, the zone the card ends in, and what the page says.

mod play_common;
use play_common::*;
use sim_core::engine::zones;
use sim_core::human::legal;
use sim_core::ids::CardId;
use sim_core::state::Step;
use std::sync::Arc;

const LURRUS: &str = "Lurrus of the Dream-Den";
const NOCTIS: &str = "Noctis, Prince of Lucis";
const RONA: &str = "Rona, Sheoldred's Faithful";

fn game() -> Game {
    let mut g = table(&["kefka", "seph"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g
}

fn grave(g: &mut Game, name: &str) -> CardId {
    let c = take(g, P0, name);
    zones::put_in_gy(g, P0, c);
    c
}

/// the action that casts the graveyard card at index `i`
fn gy_cast(i: usize) -> F {
    act(json!({"do": "cast", "zone": "gy", "card": i}))
}

fn told(h: &Arc<ScriptHuman>) -> Vec<String> {
    h.told().into_iter().map(|t| t.1).collect()
}

// ------------------------------------------------------------------ Lurrus of the Dream-Den

#[test]
fn a_person_casts_a_cheap_permanent_with_lurrus_and_the_second_is_refused() {
    let mut g = game();
    perm(&mut g, P0, LURRUS);
    let sol = grave(&mut g, "Sol Ring");
    let sig = grave(&mut g, "Arcane Signet");
    pool(&mut g, P0, &[('C', 1)]);
    assert_eq!(legal::check_cast_gy(&g, P0, sol), None, "offered");
    let h = main(&mut g, P0, vec![gy_cast(0)]);
    assert!(has_perm(&g, P0, "Sol Ring"), "cast and resolved; told {:?}", told(&h));
    assert!(!g.player(P0).gy.contains(&sol), "left the graveyard");
    assert_eq!(pool_total(&g, P0), 0, "{{1}} paid");
    let why = legal::check_cast_gy(&g, P0, sig).expect("refused");
    assert!(why.contains("already been used"), "{why}");
}

#[test]
fn lurrus_is_refused_on_an_opponents_turn_with_the_reason() {
    let mut g = game();
    perm(&mut g, P0, LURRUS);
    let sol = grave(&mut g, "Sol Ring");
    g.active = Some(P1);
    let why = legal::check_cast_gy(&g, P0, sol).expect("refused");
    assert!(why.contains("only during your turn"), "{why}");
}

// ------------------------------------------------------------------ Noctis, Prince of Lucis

#[test]
fn a_person_casts_an_artifact_with_noctis_for_three_life_and_it_enters_with_finality() {
    let mut g = game();
    perm(&mut g, P0, NOCTIS);
    let sol = grave(&mut g, "Sol Ring");
    pool(&mut g, P0, &[('C', 1)]);
    let life = g.player(P0).life;
    let h = main(&mut g, P0, vec![gy_cast(0)]);
    assert_eq!(g.player(P0).life, life - 3, "3 life; told {:?}", told(&h));
    let m = perms_named(&g, P0, "Sol Ring");
    assert_eq!(m.len(), 1, "cast; told {:?}", told(&h));
    assert!(zones::finality(&g, m[0]), "a finality counter");
    zones::die(&mut g, m[0], "destroy").unwrap();
    assert!(g.player(P0).exile.contains(&sol), "destroyed: exiled instead");
    assert!(!g.player(P0).gy.contains(&sol));
}

#[test]
fn noctis_is_refused_at_two_life() {
    let mut g = game();
    perm(&mut g, P0, NOCTIS);
    let sol = grave(&mut g, "Sol Ring");
    pool(&mut g, P0, &[('C', 1)]);
    g.player_mut(P0).life = 2;
    let why = legal::check_cast_gy(&g, P0, sol).expect("refused");
    assert!(why.contains("3 life"), "{why}");
}

// ------------------------------------------------------------------ Rona, Sheoldred's Faithful

#[test]
fn a_person_casts_rona_by_discarding_two_cards_they_choose() {
    let mut g = game();
    let rona = grave(&mut g, RONA);
    hand(&mut g, P0, &["Brainstorm", "Island", "Swamp"]);
    pool(&mut g, P0, &[('C', 1), ('U', 1), ('B', 2)]);
    assert_eq!(legal::check_cast_gy(&g, P0, rona), None, "offered at sorcery timing in the main phase");
    // the discards: Brainstorm first, then the Island (the first card left in the list)
    let h = main(&mut g, P0, vec![gy_cast(0), by_text("Brainstorm"), by_text("Island")]);
    assert!(has_perm(&g, P0, RONA), "cast and resolved; told {:?}", told(&h));
    assert_eq!(g.player(P0).hand.len(), 1, "two discarded");
    assert_eq!(&*g.db.get(g.player(P0).hand[0]).name, "Swamp", "the one not chosen");
    assert_eq!(g.player(P0).gy.len(), 2, "the two discarded cards (Rona left the graveyard)");
    assert_eq!(pool_total(&g, P0), 0, "{{1}}{{U}}{{B}}{{B}} paid");
}

#[test]
fn rona_is_refused_with_fewer_than_two_cards_and_at_instant_speed() {
    let mut g = game();
    let rona = grave(&mut g, RONA);
    hand(&mut g, P0, &["Island"]);
    pool(&mut g, P0, &[('C', 1), ('U', 1), ('B', 2)]);
    let why = legal::check_cast_gy(&g, P0, rona).expect("refused: one card");
    assert!(why.contains("two other cards"), "{why}");
    hand(&mut g, P0, &["Swamp"]);
    g.active = Some(P1);
    let why = legal::check_cast_gy(&g, P0, rona).expect("refused: sorcery timing, not your turn");
    assert!(why.contains("turn"), "{why}");
}
