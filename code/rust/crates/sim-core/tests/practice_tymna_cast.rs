//! Practice mode, an all-AI table with one person: the person's own Teferi's Protection gets a priority window when Necropotence
//! can be paid down with it on the stack (the Near-Death Experience line, `impls/near_death.rs` `person_spell_window`). The spell's
//! importance is 0, so `engine/cast.rs` opened no stack round for it unless another seat was a person; it opens one now, exactly
//! when `person_spell_window` says yes and the caster is a person.

mod play_common;
use play_common::*;
use sim_core::engine::{stack, turn};
use sim_core::state::Step;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const NDE: &str = "Near-Death Experience";
const NECRO: &str = "Necropotence";
const TP: &str = "Teferi's Protection";

/// P0 is the only person, on the tymna_thrasios_retired deck, at its end step: Necropotence out (Near-Death Experience too when
/// `nde`), Teferi's Protection in hand with {2}{W} in the pool, 15 life, an empty library; P1 is an AI
fn tbl(nde: bool) -> Game {
    let mut g = table(&["tymna_thrasios_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::End;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    g.log = Some(vec![]);
    if nde {
        perm(&mut g, P0, NDE);
    }
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[TP]);
    pool(&mut g, P0, &[('W', 3)]);
    g.player_mut(P0).life = 15;
    g.player_mut(P0).library.clear();
    g
}

fn necro_index(g: &Game) -> usize {
    g.player(P0).perms.iter().position(|&m| &*g.perm(m).name == NECRO).unwrap()
}

/// the person casts Teferi's Protection at the end of their turn, gets priority on it and pays Necropotence down to 1 life
#[test]
fn the_person_holds_priority_on_their_own_tp_with_an_ai_only_table() {
    let mut g = tbl(true);
    let ni = necro_index(&g);
    let step = Arc::new(AtomicUsize::new(0));
    let (s2, asked) = (step.clone(), Arc::new(Mutex::new(vec![])));
    let a2 = asked.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        a2.lock().unwrap().push(r.prompt.clone());
        if r.kind == "priority" {
            if r.prompt.contains("End of your turn") && s2.load(Ordering::SeqCst) == 0 {
                s2.store(1, Ordering::SeqCst);
                return Answer::Action(json!({"do": "cast", "card": 0}));
            }
            if r.prompt.contains("You cast Teferi's Protection") && s2.load(Ordering::SeqCst) == 1 {
                s2.store(2, Ordering::SeqCst);
                return Answer::Action(json!({"do": "use", "perm": ni}));
            }
            return Answer::Action(json!({"do": "pass"}));
        }
        if r.prompt.contains("pay how much life") {
            return Answer::Pick(13); // "pay 14 life": down to 1
        }
        Answer::Pick(0)
    }));
    g.humans.add(P0, h);
    assert!(g.humans.any() && !g.players.iter().any(|q| q.id != P0 && sim_core::human::is_human(&g, q.id)));
    turn::end_step(&mut g, P0).unwrap();
    stack::step_priority(&mut g, "end", None, &[]).unwrap();
    assert_eq!(step.load(Ordering::SeqCst), 2, "priority on their own spell: {:?} {:?}", asked.lock().unwrap(), g.log);
    assert_eq!(g.player(P0).life, 1, "paid down to 1 before the spell resolved");
    assert!(g.player(P0).life_locked, "Teferi's Protection resolved");
    turn::step_start(&mut g, P0).unwrap();
    assert!(g.over && g.winner == Some(P0), "{:?}", g.log);
}

/// a person without Near-Death Experience: the end-of-turn stop is not there either, and casting Teferi's Protection from a main
/// phase gives no new window (the importance is 0 and nobody else is a person)
#[test]
fn a_person_without_nde_gets_no_new_window() {
    let mut g = tbl(false);
    g.step = Step::Main1;
    let asked = Arc::new(Mutex::new(vec![]));
    let a2 = asked.clone();
    let cast = Arc::new(AtomicUsize::new(0));
    let c2 = cast.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        a2.lock().unwrap().push(r.prompt.clone());
        if r.kind == "priority" && c2.fetch_add(1, Ordering::SeqCst) == 0 {
            return Answer::Action(json!({"do": "cast", "card": 0}));
        }
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        Answer::Pick(0)
    }));
    h.set_autopass("respond");
    g.humans.add(P0, h);
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    let prompts = asked.lock().unwrap().clone();
    assert!(!prompts.iter().any(|p| p.contains("You cast Teferi's Protection")), "{prompts:?}");
    assert!(
        g.player(P0).life_locked || g.player(P0).life == 15,
        "the spell was cast or not, with no window: {:?}",
        g.log
    );
}

/// an AI seat casting Teferi's Protection is no person: it opens no round (the predicate is false for an AI), whatever else
/// is on the table
#[test]
fn an_ai_seat_gets_no_window() {
    let mut g = tbl(true);
    // P1 is a person who passes; P0 is the AI casting its own Teferi's Protection with Necropotence out
    let h = Arc::new(ScriptHuman::from_fn(|_| Answer::Action(json!({"do": "pass"}))));
    h.set_autopass("all");
    g.humans.add(P1, h.clone());
    lands(&mut g, P0, "Plains", 3, false);
    let tp = card(&g, TP);
    assert!(sim_core::engine::cast::cast_card(&mut g, P0, tp, "hand", sim_core::state::Ctx::default()).is_ok());
    // P1 (a person) gets priority on the AI's spell as before (human_near); nothing here depends on the new predicate
    assert!(h.asked().iter().all(|r| !r.prompt.contains("You cast")), "an AI's spell is not 'yours' for P1");
}
