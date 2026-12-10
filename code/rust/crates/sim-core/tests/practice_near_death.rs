//! Practice mode: Near-Death Experience and Necropotence played by a person (`impls/near_death.rs`, `human::cards::necro`). The
//! person gets priority in the end step of their own turn and on their own Teferi's Protection when the line is open, pays
//! Necropotence's life there (up to their whole life total, with an empty library too), and wins at the next upkeep. The AI's side
//! is in `cards_near_death.rs`. The expected results come from the Oracle text and the engine design (unit U2).

mod play_common;
use play_common::*;
use sim_core::engine::{stack, turn};
use sim_core::state::Step;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const NDE: &str = "Near-Death Experience";
const NECRO: &str = "Necropotence";
const TP: &str = "Teferi's Protection";

/// P0 is a person on the tymna_thrasios_retired deck, its end step: Near-Death Experience and Necropotence out, Teferi's Protection in
/// hand with {2}{W} in the pool, 15 life, an empty library
fn tbl() -> Game {
    let mut g = table(&["tymna_thrasios_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::End;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    g.log = Some(vec![]);
    perm(&mut g, P0, NDE);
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

#[test]
fn the_person_pays_necropotence_with_their_own_tp_on_the_stack_and_wins_next_upkeep() {
    let mut g = tbl();
    let ni = necro_index(&g);
    let step = Arc::new(AtomicUsize::new(0));
    let asked_labels: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec![]));
    let (s2, l2) = (step.clone(), asked_labels.clone());
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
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
            *l2.lock().unwrap() = r.choices.iter().filter(|c| c.starts_with("pay ")).cloned().collect();
            return Answer::Pick(13); // "pay 14 life"
        }
        Answer::Pick(0)
    }));
    g.humans.add(P0, h.clone());
    // a second person who only passes: with an AI-only table `cast::cast_card` opens no priority round for a spell whose
    // importance is 0 (`human_near`), so a person's own Teferi's Protection would get no window (see the handoff, open questions)
    let p1 = Arc::new(ScriptHuman::from_fn(|_| Answer::Action(json!({"do": "pass"}))));
    p1.set_autopass("all");
    g.humans.add(P1, p1);
    // the end step, then the priority of the end of the turn
    turn::end_step(&mut g, P0).unwrap();
    stack::step_priority(&mut g, "end", None, &[]).unwrap();
    assert_eq!(
        step.load(Ordering::SeqCst),
        2,
        "End of your turn priority, then priority on their own spell: {:?} {:?}",
        h.asked().iter().map(|r| r.prompt.clone()).collect::<Vec<_>>(),
        g.log
    );
    let labels = asked_labels.lock().unwrap().clone();
    assert_eq!(labels.len(), 15, "labels up to the life total, with an empty library: {labels:?}");
    assert_eq!(labels.last().unwrap(), "pay 15 life");
    assert_eq!(g.player(P0).life, 1, "14 life paid");
    assert!(g.player(P0).life_locked, "Teferi's Protection resolved");
    assert!(g.player(P0).necro_wait.is_empty(), "the library was empty: only the life was paid");
    turn::step_start(&mut g, P0).unwrap();
    assert!(g.over && g.winner == Some(P0), "{:?}", g.log);
    assert_eq!(g.wintype, Some("Near-Death Experience"));
}

/// without the line (no Teferi's Protection in hand) the person gets no end-of-turn stop of their own, as before
#[test]
fn no_end_stop_without_the_line() {
    let mut g = tbl();
    g.player_mut(P0).hand.clear();
    let h = seat(&mut g, P0, vec![pass()]);
    turn::end_step(&mut g, P0).unwrap();
    stack::step_priority(&mut g, "end", None, &[]).unwrap();
    assert!(
        h.asked().iter().all(|r| !r.prompt.contains("End of your turn")),
        "no priority at the end of their own turn"
    );
}

/// under Teferi's Protection a person's life total can't change: Necropotence refuses the payment, with a reason
#[test]
fn a_persons_necropotence_is_refused_under_the_lock() {
    let mut g = tbl();
    g.player_mut(P0).hand.clear();
    g.player_mut(P0).life_locked = true;
    g.step = Step::Main1;
    let ni = necro_index(&g);
    let used = Arc::new(AtomicUsize::new(0));
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return if used.fetch_add(1, Ordering::SeqCst) == 0 {
                Answer::Action(json!({"do": "use", "perm": ni}))
            } else {
                Answer::Action(json!({"do": "pass"}))
            };
        }
        Answer::Pick(0)
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert_eq!(g.player(P0).life, 15, "nothing paid");
    assert!(told_last(&h).contains("can't change"), "{:?}", h.told());
    assert!(g.player(P0).necro_wait.is_empty());
}

/// the payment is no longer capped at the library or at 30: with 40 life and 50 cards the person may pay up to 40 (the labels)
#[test]
fn the_payment_goes_up_to_the_life_total() {
    let mut g = tbl();
    g.player_mut(P0).hand.clear();
    g.step = Step::Main1;
    g.player_mut(P0).life = 40;
    let ni = necro_index(&g);
    let labels: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec![]));
    let l2 = labels.clone();
    let used = Arc::new(AtomicUsize::new(0));
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return if used.fetch_add(1, Ordering::SeqCst) == 0 {
                Answer::Action(json!({"do": "use", "perm": ni}))
            } else {
                Answer::Action(json!({"do": "pass"}))
            };
        }
        if r.prompt.contains("pay how much life") {
            *l2.lock().unwrap() = r.choices.iter().filter(|c| c.starts_with("pay ")).cloned().collect();
            return Answer::Pick(38); // pay 39
        }
        Answer::Pick(0)
    }));
    h.set_autopass("all");
    g.humans.add(P0, h);
    // 50 cards in the library
    for _ in 0..50 {
        let c = card(&g, "Island");
        g.player_mut(P0).library.push(c);
    }
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert_eq!(labels.lock().unwrap().len(), 40, "up to the life total, not 30");
    assert_eq!(g.player(P0).life, 1, "39 paid");
    assert_eq!(g.player(P0).necro_wait.len(), 39, "more than the old cap of 30");
}
