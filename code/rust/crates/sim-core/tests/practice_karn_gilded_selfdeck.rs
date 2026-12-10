//! Practice mode: the Karn, Gilded Guardian self-deck backup win played by a person. With Laboratory Maniac or Jace,
//! Wielder of Mysteries on the battlefield they cast Demonic Consultation (naming a card that is not in the library) or
//! Tainted Pact (declining every card), exiling the library, and the next draw wins; with the outlet removed in response
//! they choose again as the spell resolves. The person's resolution is `human::thanos::resolve_spell`; the AI's line is
//! in `cards_karn_gilded_selfdeck.rs`.

mod play_common;
use play_common::*;
use sim_core::human::human::{cast, human_main};
use sim_core::state::Step;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const MANIAC: &str = "Laboratory Maniac";
const JACE: &str = "Jace, Wielder of Mysteries";
const CONSULT: &str = "Demonic Consultation";
const PACT: &str = "Tainted Pact";
const BRAINSTORM: &str = "Brainstorm";

/// P0 is a person on the karn_gilded deck in its first main phase, hand empty
fn tbl() -> Game {
    let mut g = table(&["karn_gilded", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g.log = Some(vec![]);
    g
}

fn cast_a(i: usize) -> Answer {
    Answer::Action(json!({"do": "cast", "card": i}))
}

fn pass_a() -> Answer {
    Answer::Action(json!({"do": "pass"}))
}

fn is_priority(r: &Request) -> bool {
    r.kind == "priority"
}

/// a person who casts the first card of their hand each time `casts` says so (the n-th priority they get at the top of
/// the main phase is index n), answers Consultation's naming with "a card that is not in your library" and every Tainted
/// Pact question with `pact`
fn person(
    g: &mut Game,
    casts: usize,
    pact: impl Fn(&Request) -> Answer + Send + 'static,
) -> (Arc<ScriptHuman>, Arc<AtomicUsize>) {
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = n.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.prompt.contains("name a card") {
            Answer::Pick(0)
        } else if r.prompt.starts_with("Tainted Pact:") {
            pact(r)
        } else if is_priority(r) && r.prompt.ends_with("you have priority") {
            if n2.fetch_add(1, Ordering::SeqCst) < casts { cast_a(0) } else { pass_a() }
        } else if is_priority(r) {
            pass_a()
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h.clone());
    (h, n)
}

fn won(g: &Game) -> bool {
    g.over && g.winner == Some(P0)
}

#[test]
fn consultation_naming_nothing_then_brainstorm_wins_with_maniac() {
    let mut g = tbl();
    perm(&mut g, P0, MANIAC);
    hand(&mut g, P0, &[CONSULT, BRAINSTORM]);
    pool(&mut g, P0, &[('B', 1), ('U', 1)]);
    let (h, _) = person(&mut g, 2, |_| Answer::Pick(0));
    human_main(&mut g, P0, false).unwrap();
    assert!(h.asked().iter().any(|r| r.prompt.contains("Demonic Consultation: name a card")));
    assert!(won(&g), "Brainstorm drew from the empty library\n{:?}", g.log);
    assert!(g.player(P0).library.is_empty());
}

#[test]
fn pact_declining_every_card_then_brainstorm_wins_with_jace() {
    let mut g = tbl();
    perm(&mut g, P0, JACE);
    hand(&mut g, P0, &[PACT, BRAINSTORM]);
    pool(&mut g, P0, &[('B', 1), ('U', 1), ('C', 1)]);
    // A fixed library of distinct names: the live list now repeats basic lands.
    g.player_mut(P0).library =
        ["Command Tower", "City of Brass", "Arcane Signet", "Sol Ring", "Plains", "Island", "Swamp", "Mountain"]
            .map(|n| card(&g, n))
            .to_vec();
    // "leave it and every card after it exiled": asked once, then the Pact runs to the end of the library
    let (h, _) = person(&mut g, 2, |_| Answer::Pick(2));
    human_main(&mut g, P0, false).unwrap();
    assert_eq!(h.asked().iter().filter(|r| r.prompt.starts_with("Tainted Pact:")).count(), 1, "asked once");
    assert!(won(&g), "{:?}", g.log);
    assert!(g.player(P0).library.is_empty());
}

/// declining card by card (the second answer on each card) also exiles a library of distinct names
#[test]
fn pact_declining_card_by_card_runs_to_the_end_of_a_library_of_distinct_names() {
    let mut g = tbl();
    perm(&mut g, P0, MANIAC);
    hand(&mut g, P0, &[PACT]);
    pool(&mut g, P0, &[('B', 1), ('C', 1)]);
    g.player_mut(P0).library =
        ["Command Tower", "City of Brass", "Arcane Signet", "Sol Ring", "Plains", "Island", "Swamp", "Mountain"]
            .map(|n| card(&g, n))
            .to_vec();
    let len = g.player(P0).library.len();
    let (h, _) = person(&mut g, 1, |_| Answer::Pick(1));
    human_main(&mut g, P0, false).unwrap();
    assert_eq!(h.asked().iter().filter(|r| r.prompt.starts_with("Tainted Pact:")).count(), len, "one question each");
    assert!(g.player(P0).library.is_empty());
    assert!(g.player(P0).hand.is_empty() && g.player(P0).exile.len() == len);
}

/// the outlet is exiled in response to the Pact: the person is asked as it resolves and takes the first card, and has not
/// lost; the same Pact with the outlet still there has them decline
#[test]
fn outlet_removed_in_response_the_person_takes_a_card_instead() {
    let mut g = tbl();
    perm(&mut g, P0, MANIAC);
    hand(&mut g, P0, &[PACT, BRAINSTORM]);
    pool(&mut g, P0, &[('B', 1), ('U', 1), ('C', 1)]);
    let len = g.player(P0).library.len();
    // P1 holds Swords to Plowshares and answers the Pact
    g.player_mut(P1).hand.clear();
    hand(&mut g, P1, &["Swords to Plowshares"]);
    g.player_mut(P1).pool.add('W', 1);
    let done = Mutex::new(false);
    let h1 = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut d = done.lock().unwrap();
            if !*d && r.prompt.contains("Tainted Pact") {
                *d = true;
                return cast_a(0);
            }
            return pass_a();
        }
        match r.choices.iter().position(|c| c.contains("Laboratory Maniac")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Pick(0),
        }
    }));
    h1.set_autopass("all");
    g.humans.add(P1, h1);
    // the person casts the Pact, and when asked about the first card checks the Maniac is gone and takes it
    let seen = Arc::new(Mutex::new(vec![]));
    let s2 = seen.clone();
    let n = AtomicUsize::new(0);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.prompt.starts_with("Tainted Pact:") {
            s2.lock().unwrap().push(r.prompt.clone());
            Answer::Pick(0) // put it into your hand
        } else if is_priority(r) && r.prompt.ends_with("you have priority") {
            if n.fetch_add(1, Ordering::SeqCst) == 0 { cast_a(0) } else { pass_a() }
        } else if is_priority(r) {
            pass_a()
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h);
    human_main(&mut g, P0, false).unwrap();
    assert!(perms_named(&g, P0, MANIAC).is_empty(), "the Maniac was exiled in response");
    assert_eq!(seen.lock().unwrap().len(), 1, "asked once: the first card was taken");
    assert!(!g.over && g.player(P0).alive);
    assert_eq!(g.player(P0).library.len(), len - 1);
    assert_eq!(g.player(P0).hand.len(), 2, "Brainstorm and the card the Pact took");
}

/// what practice mode does with the two cards: both are castable instants in the main phase with no Oracle in sight, with or
/// without an outlet (the person decides whether the cast is wise): the mana is spent, the card leaves the hand and ends in the
/// graveyard, and the person is asked what the card asks (the name; each card of the Pact). The table answers it: P1, a person
/// too, is asked for a response to the spell
#[test]
fn the_person_can_cast_either_card_in_the_main_phase_with_or_without_an_outlet() {
    for outlet in [None, Some(MANIAC), Some(JACE)] {
        for (name, cost, asks) in [(CONSULT, 1, "name a card"), (PACT, 2, "Tainted Pact:")] {
            let mut g = tbl();
            if let Some(o) = outlet {
                perm(&mut g, P0, o);
            }
            let c = hand(&mut g, P0, &[name])[0];
            pool(&mut g, P0, &[('B', 1), ('C', 1)]);
            let before = pool_total(&g, P0);
            let gy = g.player(P0).gy.len();
            let h = Arc::new(ScriptHuman::from_fn(|r| {
                if r.prompt.contains("name a card") {
                    Answer::Pick(1)
                } else if is_priority(r) {
                    pass_a()
                } else {
                    Answer::Pick(0)
                }
            }));
            h.set_autopass("all");
            g.humans.add(P0, h.clone());
            let seen = Arc::new(Mutex::new(vec![]));
            let s2 = seen.clone();
            let h1 = Arc::new(ScriptHuman::from_fn(move |r| {
                if r.kind == "priority" {
                    s2.lock().unwrap().push(r.prompt.clone());
                    return pass_a();
                }
                Answer::Pick(0)
            }));
            h1.set_autopass("stack");
            g.humans.add(P1, h1);
            assert_eq!(cast(&mut g, P0, c, "hand").unwrap(), None, "{name} with {outlet:?}: nothing refuses the cast");
            assert_eq!(before - pool_total(&g, P0), cost, "{name}: its mana was spent");
            assert!(!g.player(P0).hand.contains(&c), "{name} left the hand");
            assert_eq!(g.player(P0).gy.len(), gy + 1, "{name} resolved into the graveyard");
            assert!(h.asked().iter().any(|r| r.prompt.contains(asks)), "{name}: the person was asked: {asks}");
            assert!(
                seen.lock().unwrap().iter().any(|p| p.contains(name)),
                "{name}: the table was asked for a response: {:?}",
                seen.lock().unwrap()
            );
        }
    }
}

/// T8 (N3): the AI's plan menu is not offered to a person: with an outlet and a draw spell the cast of Consultation is the plain
/// cast, with no "which?" between it and the AI's line
#[test]
fn a_person_is_not_offered_the_ais_self_deck_line() {
    let mut g = tbl();
    perm(&mut g, P0, MANIAC);
    let c = hand(&mut g, P0, &[CONSULT, BRAINSTORM])[0];
    lands(&mut g, P0, "Island", 1, false); // (the AI's plan would be payable from the lands)
    lands(&mut g, P0, "Swamp", 1, false);
    pool(&mut g, P0, &[('B', 1), ('U', 1)]);
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.prompt.contains("name a card") {
            Answer::Pick(0)
        } else if is_priority(r) {
            pass_a()
        } else {
            Answer::Pick(0)
        }
    }));
    h.set_autopass("all");
    g.humans.add(P0, h.clone());
    let alts = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    assert!(alts.is_empty(), "no alternative cast for a person: {alts:?}");
    assert_eq!(cast(&mut g, P0, c, "hand").unwrap(), None);
    assert!(!h.asked().iter().any(|r| r.prompt.contains("which")), "no menu: {:?}", h.asked());
}
