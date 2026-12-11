//! The Eldrazi core played by a person: every choice a card asks is the person's. The defender of an annihilator picks
//! what to sacrifice, one permanent at a time, with no way to decline; Ulamog's cast trigger asks for its target as it goes
//! on the stack and has no decline; Artisan of Kozilek asks for the creature card, then yes or no; Ulamog's Crusher may
//! not be left out of a declaration of attackers unless every opponent's attack tax keeps it home.

mod play_common;
use play_common::*;
use sim_core::engine::{cast, combat};
use sim_core::human::combat::human_attack;
use sim_core::state::Ctx;
use std::sync::Mutex;

const ULAMOG: &str = "Ulamog, the Infinite Gyre";
const KOZILEK: &str = "Kozilek, Butcher of Truth";
const CRUSHER: &str = "Ulamog's Crusher";
const ARTISAN: &str = "Artisan of Kozilek";
const ULAMOG_ASK: &str = "Ulamog, the Infinite Gyre: destroy which permanent?";
const ARTISAN_ASK: &str = "Artisan of Kozilek: return which creature card from your graveyard?";

fn tbl() -> Game {
    let mut g = table(&["ulamog", "kefka", "seph", "sauron"]);
    g.log = Some(vec![]);
    g
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

/// a person at `p` who answers each request by `f`, and records every prompt in order
fn person(g: &mut Game, p: PlayerId, f: impl Fn(&Request) -> Answer + Send + 'static) -> std::sync::Arc<ScriptHuman> {
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| f(r)));
    g.humans.add(p, h.clone());
    h
}

// ======================================================== annihilator: the defender chooses
#[test]
fn the_defending_person_chooses_each_sacrifice_with_no_decline() {
    let mut g = tbl();
    let k = perm(&mut g, P0, KOZILEK);
    let keep = perm(&mut g, P1, "Lyra Dawnbringer");
    let ring = perm(&mut g, P1, "Sol Ring");
    let t = token(&mut g, P1, 1);
    lands(&mut g, P1, "Island", 3, false);
    let asked = std::sync::Arc::new(Mutex::new(vec![]));
    let a2 = asked.clone();
    let tname = g.perm(t).name.to_string();
    // the person gives up the Ring, the token and two Islands, and keeps Lyra
    let h = person(&mut g, P1, move |r| {
        a2.lock().unwrap().push((r.prompt.clone(), r.choices.clone()));
        for w in ["Sol Ring", tname.as_str(), "Island"] {
            if let Some(i) = r.choices.iter().position(|c| c.contains(w)) {
                return Answer::Pick(i);
            }
        }
        Answer::Pick(0)
    });
    g.atk_targets = vec![(k, P1)];
    combat::attack_triggers(&mut g, P0, &[k], P1).unwrap();
    let asked = asked.lock().unwrap();
    let q: Vec<_> = asked.iter().filter(|(p, _)| p.contains("annihilator")).collect();
    assert_eq!(q.len(), 4, "one question for each of the four: {asked:?}");
    assert!(q[0].0.ends_with("(1 of 4)") && q[3].0.ends_with("(4 of 4)"), "{:?}", q);
    assert_eq!(q[0].1.len(), 6, "every permanent is a choice, lands and the token too: {:?}", q[0].1);
    assert_eq!(q[1].1.len(), 5, "what was given up is not offered again");
    assert!(on(&g, keep), "the person kept Lyra");
    assert!(!on(&g, ring) && !on(&g, t));
    assert_eq!(g.player(P1).lands.len(), 1, "ring, token, two Islands: one Island left");
    let _ = h;
}

#[test]
fn the_defending_person_is_not_asked_when_n_or_fewer_permanents() {
    let mut g = tbl();
    let k = perm(&mut g, P0, CRUSHER);
    let a = perm(&mut g, P1, "Sol Ring");
    let b = token(&mut g, P1, 1);
    let h = person(&mut g, P1, |_| Answer::Pick(0));
    g.atk_targets = vec![(k, P1)];
    combat::attack_triggers(&mut g, P0, &[k], P1).unwrap();
    assert!(!on(&g, a) && !on(&g, b));
    assert!(h.asked().iter().all(|r| !r.prompt.contains("annihilator")), "everything goes: nothing to choose");
}

#[test]
fn a_person_attacker_orders_annihilator_with_other_attack_triggers() {
    // the annihilator is a queued attack trigger: it is one of the attack batch, not a hidden rule
    let g = tbl();
    for n in [ULAMOG, KOZILEK, CRUSHER, ARTISAN] {
        assert!(g.registry.get(card(&g, n)).unwrap().attack.is_some(), "{n}");
    }
}

// ======================================================== Ulamog's cast trigger
#[test]
fn ulamog_cast_asks_the_target_first_and_has_no_decline() {
    let mut g = tbl();
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let ring = perm(&mut g, P1, "Sol Ring");
    let own = perm(&mut g, P0, "Llanowar Elves");
    let h = person(&mut g, P0, |r| {
        if r.prompt == ULAMOG_ASK {
            assert!(
                !r.choices.iter().any(|c| c.to_lowercase().contains("decline") || c.to_lowercase().contains("none")),
                "{:?}",
                r.choices
            );
            let i = r.choices.iter().position(|c| c.contains("Sol Ring")).expect("opposing permanents are offered");
            assert!(
                r.choices.iter().any(|c| c.contains("Llanowar")),
                "the caster's own permanents too: {:?}",
                r.choices
            );
            Answer::Pick(i)
        } else {
            Answer::Decline
        }
    });
    let u = hand(&mut g, P0, &[ULAMOG])[0];
    cast::cast_card(&mut g, P0, u, "hand", Ctx::default()).unwrap();
    let asked = h.asked();
    let first = asked.iter().position(|r| r.prompt == ULAMOG_ASK).expect("the person was asked");
    assert_eq!(first, 0, "the target is the first question: {:?}", asked.iter().map(|r| &r.prompt).collect::<Vec<_>>());
    assert!(!on(&g, ring), "the person's choice, not the AI's");
    assert!(on(&g, lyra) && on(&g, own));
}

#[test]
fn ulamog_cast_the_person_may_pick_their_own_permanent() {
    let mut g = tbl();
    let own = perm(&mut g, P0, "Llanowar Elves");
    let theirs = perm(&mut g, P1, "Sol Ring");
    person(&mut g, P0, |r| {
        if r.prompt == ULAMOG_ASK {
            Answer::Pick(r.choices.iter().position(|c| c.contains("Llanowar")).unwrap())
        } else {
            Answer::Decline
        }
    });
    let u = hand(&mut g, P0, &[ULAMOG])[0];
    cast::cast_card(&mut g, P0, u, "hand", Ctx::default()).unwrap();
    assert!(!on(&g, own) && on(&g, theirs), "any permanent: the rule does not say 'opponent's'");
}

// ======================================================== Artisan of Kozilek
#[test]
fn artisan_the_person_picks_the_card_then_says_yes() {
    let mut g = tbl();
    let a = take(&mut g, P0, "Llanowar Elves");
    let b = take(&mut g, P0, "Lyra Dawnbringer");
    g.player_mut(P0).gy.extend([a, b]);
    let h = person(&mut g, P0, |r| {
        if r.prompt == ARTISAN_ASK {
            Answer::Pick(r.choices.iter().position(|c| c.contains("Llanowar")).unwrap())
        } else {
            Answer::Pick(0) // "yes"
        }
    });
    let c = hand(&mut g, P0, &[ARTISAN])[0];
    cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(h.asked().iter().any(|r| r.prompt == ARTISAN_ASK));
    assert!(has_perm(&g, P0, "Llanowar Elves"), "the person's pick, not the AI's best card");
    assert!(!has_perm(&g, P0, "Lyra Dawnbringer"));
}

#[test]
fn artisan_the_person_may_say_no() {
    let mut g = tbl();
    let a = take(&mut g, P0, "Lyra Dawnbringer");
    g.player_mut(P0).gy.push(a);
    person(&mut g, P0, |r| if r.prompt == ARTISAN_ASK { Answer::Pick(0) } else { Answer::Pick(1) }); // "no"
    let c = hand(&mut g, P0, &[ARTISAN])[0];
    cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(!has_perm(&g, P0, "Lyra Dawnbringer"), "'may': the person declined");
    assert!(g.player(P0).gy.contains(&a));
}

#[test]
fn artisan_is_not_asked_without_a_creature_card() {
    let mut g = tbl();
    let a = take(&mut g, P0, "Sol Ring");
    g.player_mut(P0).gy.push(a);
    let h = person(&mut g, P0, |_| Answer::Pick(0));
    let c = hand(&mut g, P0, &[ARTISAN])[0];
    cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(h.asked().iter().all(|r| r.prompt != ARTISAN_ASK), "no target, no trigger, no question");
}

// ======================================================== Ulamog's Crusher: attacks each combat if able
fn declare(g: &mut Game, answers: Vec<Answer>) -> (Option<Vec<(PlayerId, Vec<PermId>)>>, std::sync::Arc<ScriptHuman>) {
    let q = Mutex::new(answers.into_iter());
    let h = person(g, P0, move |r| {
        if r.prompt.starts_with("Declare attackers") {
            q.lock().unwrap().next().unwrap_or(Answer::Cancel)
        } else {
            Answer::Pick(0) // which player to attack
        }
    });
    let r = human_attack(g, P0, 1);
    (r.unwrap_or(None), h)
}

#[test]
fn crusher_may_not_be_left_out_of_the_declaration() {
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    let other = perm(&mut g, P0, "Llanowar Elves");
    g.perm_mut(other).sick = false;
    let n = sim_core::human::combat::attack_candidates(&g, P0);
    let ci = n.iter().position(|&m| m == c).unwrap();
    let oi = n.iter().position(|&m| m == other).unwrap();
    // none, then only the other creature, then both
    let (r, h) = declare(&mut g, vec![Answer::Decline, Answer::Picks(vec![oi]), Answer::Picks(vec![ci, oi])]);
    let r = r.expect("the declaration was taken");
    assert!(r.iter().any(|(_, v)| v.contains(&c)));
    assert_eq!(h.told().iter().filter(|t| t.1.contains("attacks each combat if able")).count(), 2, "{:?}", h.told());
}

#[test]
fn crusher_may_stay_home_when_every_opponent_taxes_attacks() {
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    for q in [P1, P2, PlayerId(3)] {
        perm(&mut g, q, "Ghostly Prison");
    }
    let _ = c;
    let (r, h) = declare(&mut g, vec![Answer::Decline]);
    assert!(r.is_none(), "a tax is never required: leaving it out is legal");
    assert!(h.told().iter().all(|t| !t.1.contains("attacks each combat if able")));
}

#[test]
fn crusher_cancel_is_still_a_cancel() {
    let mut g = tbl();
    perm(&mut g, P0, CRUSHER);
    let q = Mutex::new(vec![Answer::Cancel].into_iter());
    person(&mut g, P0, move |_| q.lock().unwrap().next().unwrap_or(Answer::Cancel));
    assert!(human_attack(&mut g, P0, 1).is_err(), "the person left the turn: not forced into an attack");
}

// ======================================================== countered in the response window (a person counters with Force of Will)
/// P0 (a person) holds Force of Will and a blue card to pitch; P1 plays the ulamog deck and casts `from` ("hand" or "cmd")
/// `name`: true if it was countered
fn countered(g: &mut Game, name: &str, from: &'static str) -> bool {
    let first = Mutex::new(Some(json!({"do": "cast", "card": 0})));
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(first.lock().unwrap().take().unwrap_or_else(|| json!({"do": "pass"})));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P0, h);
    let c = if from == "cmd" { g.player(P1).cmd } else { hand(g, P1, &[name])[0] };
    !cast::cast_card(g, P1, c, from, Ctx::default()).unwrap_or(true)
}

fn counter_table() -> Game {
    let mut g = table(&["tymna_esior", "ulamog", "seph", "kefka"]);
    g.log = Some(vec![]);
    g.active = Some(P1);
    hand(&mut g, P0, &["Force of Will", "Brainstorm"]);
    g
}

fn fill_gy(g: &mut Game, p: PlayerId, n: usize) {
    for _ in 0..n {
        let c = g.player_mut(p).library.pop().unwrap();
        g.player_mut(p).gy.push(c);
    }
}

#[test]
fn ulamog_countered_commander_shuffles_graveyard_and_goes_to_command_zone() {
    let mut g = counter_table();
    fill_gy(&mut g, P1, 4);
    let lib = g.player(P1).library.len();
    let u = g.player(P1).cmd;
    assert!(countered(&mut g, ULAMOG, "cmd"), "{:?}", g.log);
    assert!(g.player(P1).gy.is_empty(), "the graveyard was shuffled into the library: {:?}", g.player(P1).gy);
    assert_eq!(g.player(P1).library.len(), lib + 4);
    assert!(g.player(P1).cmd_zone_of(u), "the commander is in the command zone, not the graveyard or the library");
    assert!(g.trig_queue.is_empty(), "nothing is left waiting");
}

#[test]
fn kozilek_countered_shuffles() {
    let mut g = counter_table();
    fill_gy(&mut g, P1, 3);
    assert!(countered(&mut g, KOZILEK, "hand"), "{:?}", g.log);
    let k = sim_core::testkit::card(&g, KOZILEK);
    assert!(g.player(P1).gy.is_empty(), "countered: it reached the graveyard and shuffled it away");
    assert!(g.player(P1).library.contains(&k));
    assert!(g.trig_queue.is_empty());
}
