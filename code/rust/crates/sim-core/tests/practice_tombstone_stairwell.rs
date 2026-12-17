//! Practice mode: Tombstone Stairwell for a person (impls/marchesa.rs, human/mana.rs `pay_cost_ask`). The four practice
//! probes (choice, trigger, ability, opponent) scan only the cards in the deck lists and key on choice words in
//! triggered lines with the reminder text stripped, which the Stairwell's lines do not have (its one choice, the
//! cumulative upkeep payment, lives in the reminder text), so none of them would flag it: these tests are the
//! evidence (T-P1..T-P4).

mod play_common;
use play_common::*;
use sim_core::engine::{combat::combat, turn};
use sim_core::human::combat::attack_candidates;
use sim_core::state::DataKey;
use std::sync::{Arc, Mutex};

const STAIR: &str = "Tombstone Stairwell";

const CREATURES: [&str; 6] =
    ["Llanowar Elves", "Burglar Rat", "Stinkweed Imp", "Festering Goblin", "Guttersnipe", "Hellkite Tyrant"];

fn gy_creatures(g: &mut Game, p: PlayerId, from: usize, n: usize) {
    for name in &CREATURES[from..from + n] {
        let c = take(g, p, name);
        g.player_mut(p).gy.push(c);
    }
}

fn upkeep(g: &mut Game, p: PlayerId) {
    g.active = Some(p);
    turn::upkeep(g, p).unwrap();
}

fn tombspawn(g: &Game, q: PlayerId, st: PermId) -> Vec<PermId> {
    use sim_core::state::Val;
    g.player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && g.perm(m).data.get(DataKey::Tombspawn) == Some(&Val::Perm(st)))
        .collect()
}

fn asked(h: &ScriptHuman, text: &str) -> bool {
    h.asked().iter().any(|r| r.prompt.contains(text))
}

/// a person who passes at every priority and answers every yes/no with `yes`
fn person(yes: bool) -> Arc<ScriptHuman> {
    Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        Answer::Pick(if yes { 0 } else { 1 })
    }))
}

/// a table with a person at P0 who owns the Stairwell, with creature cards in their graveyard and these lands
fn board(land: &str, n: usize) -> (Game, PermId) {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    gy_creatures(&mut g, P0, 0, 3);
    lands(&mut g, P0, land, n, false);
    let st = perm(&mut g, P0, STAIR);
    (g, st)
}

fn tapped(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.iter().filter(|&&l| g.perm(l).tapped).count()
}

// ------------------------------------------------------------------ T-P1
#[test]
fn p1_the_person_is_asked_to_pay_one_black_and_pays() {
    let (mut g, st) = board("Swamp", 2);
    let h = person(true);
    g.humans.add(P0, h.clone());
    upkeep(&mut g, P0);
    assert!(asked(&h, "Tombstone Stairwell (cumulative upkeep, 1 age counters): pay {1}{B}?"), "{:?}", h.asked());
    assert!(g.perm(st).on_bf);
    assert_eq!(g.perm(st).data.int(DataKey::Age), 1);
    assert_eq!(tapped(&g, P0), 2, "paid from the Swamps");
    assert_eq!(tombspawn(&g, P0, st).len(), 3, "this upkeep's tokens exist");
}

#[test]
fn p1_saying_no_sacrifices_it_after_the_tokens_are_made() {
    let (mut g, st) = board("Swamp", 2);
    let h = person(false);
    g.humans.add(P0, h.clone());
    upkeep(&mut g, P0);
    assert!(asked(&h, "pay {1}{B}?"));
    assert!(!g.perm(st).on_bf);
    assert!(g.player(P0).gy.contains(&card(&g, STAIR)));
    assert_eq!(tapped(&g, P0), 0, "nothing was paid");
    assert!(tombspawn(&g, P0, st).is_empty(), "its leaving destroyed the tokens it had just made");
}

#[test]
fn p1_age_two_asks_for_two_generic_and_two_black() {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    gy_creatures(&mut g, P0, 0, 3);
    lands(&mut g, P0, "Swamp", 2, false);
    lands(&mut g, P0, "Wastes", 2, false);
    let st = perm(&mut g, P0, STAIR);
    g.perm_mut(st).data.set(DataKey::Age, sim_core::state::Val::Int(1));
    let h = person(true);
    g.humans.add(P0, h.clone());
    upkeep(&mut g, P0);
    assert!(asked(&h, "(cumulative upkeep, 2 age counters): pay {2}{B}{B}?"), "{:?}", h.asked());
    assert!(g.perm(st).on_bf);
    assert_eq!(g.perm(st).data.int(DataKey::Age), 2);
    assert_eq!(tapped(&g, P0), 4);
}

#[test]
fn p1_with_no_black_source_it_cannot_be_paid_and_is_sacrificed_without_a_question() {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    gy_creatures(&mut g, P0, 0, 3);
    lands(&mut g, P0, "Mountain", 4, false);
    let st = perm(&mut g, P0, STAIR);
    g.perm_mut(st).data.set(DataKey::Age, sim_core::state::Val::Int(1));
    let h = person(true);
    g.humans.add(P0, h.clone());
    upkeep(&mut g, P0);
    assert!(!asked(&h, "pay {2}{B}{B}"), "no question: it can't be paid");
    assert!(!g.perm(st).on_bf);
    assert!(g.player(P0).gy.contains(&card(&g, STAIR)));
}

// ------------------------------------------------------------------ T-P2
#[test]
fn p2_the_token_trigger_and_the_destroy_ask_nothing_but_give_a_window() {
    let (mut g, st) = board("Swamp", 2);
    let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
        assert_eq!(&*r.kind, "priority", "only priority windows, no questions: {r:?}");
        Answer::Action(json!({"do": "pass"}))
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    upkeep(&mut g, PlayerId(1)); // an opponent's upkeep: the token trigger and nothing else
    assert_eq!(tombspawn(&g, P0, st).len(), 3);
    assert!(asked(&h, "Tombstone Stairwell: each player creates Tombspawn tokens"), "the person sees the trigger");
    g.active = Some(PlayerId(1));
    turn::end_step(&mut g, PlayerId(1)).unwrap();
    assert!(tombspawn(&g, P0, st).is_empty());
    assert!(asked(&h, "Tombstone Stairwell: destroy all Tombspawn"), "and the end-step trigger");
}

// ------------------------------------------------------------------ T-P3
#[test]
fn p3_the_person_attacks_with_a_tombspawn_the_turn_it_is_made() {
    let (mut g, st) = board("Swamp", 2);
    g.humans.add(P0, person(true));
    upkeep(&mut g, P0);
    let toks = tombspawn(&g, P0, st);
    assert_eq!(toks.len(), 3);
    let cands = attack_candidates(&g, P0);
    for t in &toks {
        assert!(cands.contains(t), "a hasty Tombspawn may attack");
    }
    let i = cands.iter().position(|c| *c == toks[0]).unwrap();
    seat(&mut g, P0, vec![picks(&[i])]);
    let life = g.player(PlayerId(1)).life;
    combat(&mut g, P0).unwrap();
    assert_eq!(g.player(PlayerId(1)).life, life - 2);
    assert!(g.perm(toks[0]).tapped);
}

// ------------------------------------------------------------------ T-P4
#[test]
fn p4_the_person_sacrifices_a_tombspawn_to_viscera_seer_in_response_and_the_scry_comes_before_the_destroy() {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    g.log = Some(vec![]);
    gy_creatures(&mut g, P0, 0, 2);
    let seer = perm(&mut g, P0, "Viscera Seer");
    let st = perm(&mut g, P0, STAIR);
    let seer_i = g.player(P0).perms.iter().position(|&m| m == seer).unwrap();
    g.humans.add(P0, person(true));
    upkeep(&mut g, PlayerId(1));
    assert_eq!(tombspawn(&g, P0, st).len(), 2);
    // at the opponent's end step the person answers the destroy trigger by using Viscera Seer on a Tombspawn
    let used = Arc::new(Mutex::new(false));
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let (u, s) = (used.clone(), seen.clone());
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        s.lock().unwrap().push(format!("{}: {}", r.kind, r.prompt));
        if &*r.kind == "priority" {
            let mut used = u.lock().unwrap();
            if !*used && r.prompt.contains("destroy all Tombspawn") {
                *used = true;
                return Answer::Action(json!({"do": "use", "perm": seer_i}));
            }
            return Answer::Action(json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains("Tombspawn")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Pick(0),
        }
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    g.active = Some(PlayerId(1));
    turn::end_step(&mut g, PlayerId(1)).unwrap();
    assert!(*used.lock().unwrap(), "the person got priority on the end-step trigger and used the Seer");
    assert!(tombspawn(&g, P0, st).is_empty());
    let log = g.log.take().unwrap();
    let sac = log.iter().position(|l| l.contains("sacrifices Tombspawn to Viscera Seer")).expect("the sacrifice");
    let destroy = log.iter().position(|l| l.contains("Tombspawn are destroyed")).expect("the destroy");
    assert!(sac < destroy, "the sacrifice (and its scry) happened before the destroy");
    let scry = seen.lock().unwrap().iter().any(|p| p.to_lowercase().contains("scry"));
    assert!(scry, "the person was asked about the scry: {:?}", seen.lock().unwrap());
    assert_eq!(g.player(P0).stats.get("creatures_sacrificed").copied().unwrap_or(0), 1);
}
