//! A person's library-out trigger response and Doctor Doom activation.
mod play_common;
use play_common::*;
use sim_core::ai::act;
use sim_core::engine::combat;
use sim_core::human::human::{AbilityKind, abilities_of};
use sim_core::state::Step;
use std::sync::{Arc, Mutex};
const FB: &str = "Fblthp, Impossibly Lost";
const DOOM: &str = "Doctor Doom, Unrivaled";
fn tbl() -> Game {
    let mut g = table(&["tymna_thrasios", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    g.log = Some(vec![]);
    g
}
fn person(g: &mut Game, necro: bool) -> Arc<ScriptHuman> {
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "attack" {
            return Answer::Picks(vec![0]);
        }
        if r.kind == "priority" {
            let mut d = done.lock().unwrap();
            if !*d && r.prompt.contains("Fblthp") {
                *d = true;
                return if necro {
                    Answer::Action(json!({"do":"use","perm":1}))
                } else {
                    Answer::Action(json!({"do":"cast","card":0}))
                };
            }
            return Answer::Action(json!({"do":"pass"}));
        }
        if r.prompt.contains("pay how much life") {
            return Answer::Pick(11);
        }
        Answer::Pick(0)
    }));
    g.humans.add(P0, h.clone());
    h
}
#[test]
fn person_responds_to_fblthp_with_consultation_and_wins() {
    let mut g = tbl();
    let f = perm(&mut g, P0, FB);
    g.perm_mut(f).sick = true;
    token(&mut g, P0, 2);
    hand(&mut g, P0, &["Demonic Consultation"]);
    pool(&mut g, P0, &[('B', 1)]);
    let h = person(&mut g, false);
    combat::combat(&mut g, P0).unwrap();
    assert!(h.asked().iter().any(|r| r.kind == "priority" && r.prompt.contains("Fblthp")));
    assert!(h.asked().iter().any(|r| r.prompt.contains("name a card") && r.choices[0].contains("not in your library")));
    assert_eq!(g.winner, Some(P0), "{:?}", g.log);
    assert_eq!(g.wintype, Some("Fblthp"));
    assert_eq!(g.player(P0).lib_win_pending, 0);
}
#[test]
fn persons_ready_doom_lists_and_uses_the_ability() {
    let mut g = tbl();
    let d = perm(&mut g, P0, DOOM);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h);
    g.player_mut(P0).library.clear();
    let mut abilities = abilities_of(&mut g, P0, d).unwrap();
    let i =
        abilities.iter().position(|a| a.0.starts_with("{T}: draw a card and lose 1 life")).expect("Doom's tap ability");
    let (_, a) = abilities.remove(i);
    match a {
        AbilityKind::Hook(a) => {
            assert!(act::perform(&mut g, P0, &a).unwrap());
        }
        _ => panic!("Doom uses its options hook"),
    }
    assert_eq!(g.winner, Some(P0));
    assert_eq!(g.wintype, Some("Doctor Doom"));
}
#[test]
fn person_uses_necropotence_in_fblthp_window_and_wins() {
    let mut g = tbl();
    let f = perm(&mut g, P0, FB);
    g.perm_mut(f).sick = true;
    perm(&mut g, P0, "Necropotence");
    token(&mut g, P0, 2);
    g.player_mut(P0).library.truncate(12);
    g.player_mut(P0).life = 20;
    let h = person(&mut g, true);
    combat::combat(&mut g, P0).unwrap();
    assert!(h.asked().iter().any(|r| r.kind == "priority" && r.prompt.contains("Fblthp")));
    assert_eq!(g.player(P0).necro_wait.len(), 12);
    assert_eq!(g.player(P0).life, 8);
    assert_eq!(g.winner, Some(P0), "{:?}", g.log);
}

#[test]
fn persons_rings_copy_draws_and_loses_life_for_each_resolution() {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    perm(&mut g, P0, "Rings of Brighthearth");
    g.player_mut(P0).library.truncate(3);
    pool(&mut g, P0, &[('C', 2)]);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h.clone());
    sim_core::impls::library_out::doom_activate(&mut g, P0).unwrap();
    assert!(h.asked().iter().any(|r| r.prompt.starts_with("Rings of Brighthearth: pay")));
    assert_eq!(g.player(P0).hand.len(), 2);
    assert_eq!(g.player(P0).library.len(), 1);
    assert_eq!(g.player(P0).life, 38);
    assert!(!g.over);
}
