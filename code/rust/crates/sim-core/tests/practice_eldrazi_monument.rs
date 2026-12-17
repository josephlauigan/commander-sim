//! Practice mode: Eldrazi Monument for a person (impls/marchesa.rs, human/choices.rs `sacrifice_creature`). The static asks
//! nothing; the upkeep asks which creature to sacrifice (every legal creature listed), or sacrifices the Monument with no
//! question when there is none; the person orders their own simultaneous upkeep triggers (P1-P4 of the design).

mod play_common;
use play_common::*;
use sim_core::engine::turn;
use sim_core::human::combat::attack_candidates;
use std::sync::{Arc, Mutex};

const MONUMENT: &str = "Eldrazi Monument";
const STAIR: &str = "Tombstone Stairwell";
const ORDER: &str = "Your triggers: which resolves first?";
const SAC: &str = "Eldrazi Monument: sacrifice a creature";

fn upkeep(g: &mut Game, p: PlayerId) {
    g.active = Some(p);
    turn::upkeep(g, p).unwrap();
}

/// a person who passes at every priority and answers by `pick(request)`: the index of the choice
fn person(pick: impl Fn(&Request) -> usize + Send + Sync + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        Answer::Pick(pick(r))
    }));
    h.set_autopass("all");
    h
}

fn prompts(h: &ScriptHuman) -> Vec<String> {
    h.asked().iter().filter(|r| &*r.kind != "priority").map(|r| r.prompt.to_string()).collect()
}

// ------------------------------------------------------------------ P1
#[test]
fn p1_the_person_picks_the_fodder() {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    perm(&mut g, P0, MONUMENT);
    let t = token(&mut g, P0, 2);
    let gs = perm(&mut g, P0, "Guttersnipe");
    let h = person(|r| {
        assert_eq!(r.choices.len(), 2, "both creatures are listed: {:?}", r.choices);
        r.choices.iter().position(|c| c.contains("Guttersnipe")).expect("Guttersnipe is listed")
    });
    g.humans.add(P0, h.clone());
    upkeep(&mut g, P0);
    assert!(prompts(&h).iter().any(|p| p == SAC), "{:?}", prompts(&h));
    assert!(!g.perm(gs).on_bf, "the person's pick, not the AI's (the token), went");
    assert!(g.perm(t).on_bf);
}

#[test]
fn p1b_one_creature_is_still_asked_about() {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    perm(&mut g, P0, MONUMENT);
    let t = token(&mut g, P0, 2);
    let h = person(|_| 0);
    g.humans.add(P0, h.clone());
    upkeep(&mut g, P0);
    assert!(prompts(&h).iter().any(|p| p == SAC), "{:?}", prompts(&h));
    assert!(!g.perm(t).on_bf);
}

// ------------------------------------------------------------------ P2
#[test]
fn p2_no_creature_the_monument_goes_with_no_question() {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    let m = perm(&mut g, P0, MONUMENT);
    let h = person(|_| 0);
    g.humans.add(P0, h.clone());
    upkeep(&mut g, P0);
    assert!(!g.perm(m).on_bf);
    assert!(g.player(P0).gy.contains(&card(&g, MONUMENT)));
    assert!(!prompts(&h).iter().any(|p| p.contains("Monument")), "{:?}", prompts(&h));
}

// ------------------------------------------------------------------ P3
#[test]
fn p3_the_person_orders_the_stairwell_and_the_monument_and_then_chooses() {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    for n in ["Llanowar Elves", "Burglar Rat"] {
        let c = take(&mut g, P0, n);
        g.player_mut(P0).gy.push(c);
    }
    lands(&mut g, P0, "Swamp", 2, false);
    let seer = perm(&mut g, P0, "Viscera Seer");
    let m = perm(&mut g, P0, MONUMENT);
    let st = perm(&mut g, P0, STAIR);
    let seen: Arc<Mutex<Vec<(String, Vec<String>)>>> = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    let h = person(move |r| {
        s.lock().unwrap().push((r.prompt.to_string(), r.choices.iter().map(|c| c.to_string()).collect()));
        if r.prompt == ORDER {
            return r.choices.iter().position(|c| c.contains("Tombstone Stairwell")).expect("both are listed");
        }
        if r.prompt.contains("pay") {
            return 1; // no: let the Stairwell go
        }
        0
    });
    g.humans.add(P0, h.clone());
    upkeep(&mut g, P0);
    let seen = seen.lock().unwrap().clone();
    let order = seen.iter().find(|x| x.0 == ORDER).expect("an order prompt");
    assert!(
        order.1.iter().any(|c| c.contains("Tombstone Stairwell"))
            && order.1.iter().any(|c| c.contains("Eldrazi Monument"))
    );
    let pay = seen.iter().position(|x| x.0.contains("cumulative upkeep")).expect("the payment prompt");
    let sac = seen.iter().position(|x| x.0 == SAC).expect("the sacrifice prompt");
    assert!(seen.iter().position(|x| x.0 == ORDER).unwrap() < pay && pay < sac, "{seen:?}");
    let list = &seen[sac].1;
    assert!(list.iter().any(|c| c.contains("Tombspawn") || c.contains("Zombie") || c.contains("Token")), "{list:?}");
    assert!(list.iter().any(|c| c.contains("Viscera Seer")), "{list:?}");
    assert!(!g.perm(st).on_bf, "the Stairwell was let go");
    assert!(g.perm(m).on_bf);
    let _ = seer;
}

// ------------------------------------------------------------------ P4
#[test]
fn p4_the_static_asks_nothing() {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    // seated first, so that anything the Monument asks as it enters or in the main phase is seen
    let h = seat(&mut g, P0, vec![pass()]);
    perm(&mut g, P0, MONUMENT);
    let c = perm(&mut g, P0, "Llanowar Elves");
    hand(&mut g, P0, &["Swamp"]);
    sim_core::human::human::human_main(&mut g, P0, false).unwrap();
    assert!(!prompts(&h).iter().any(|p| p.contains("Monument")), "{:?}", prompts(&h));
    assert_eq!(h.asked().len(), 1, "only the main phase's own priority: {:?}", h.asked());
    let cands = attack_candidates(&g, P0);
    assert!(cands.contains(&c), "a non-sick creature may attack");
}
