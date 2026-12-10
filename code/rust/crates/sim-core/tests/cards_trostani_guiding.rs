//! Guiding Hydra (impls/guiding_hydra.rs): "This creature enters with X +1/+1 counters on it. At the beginning of combat on
//! your turn, you may remove a +1/+1 counter from this creature. If you do, put a +1/+1 counter on each other creature you
//! control." It is a 1/0. Each test names the Oracle text it checks and takes its numbers from it.

mod play_common;
use play_common::*;
use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::stack::{abilities_answered, flush_triggers};
use sim_core::engine::values::{epow, etgh};
use sim_core::engine::zones::{self, Enter};
use sim_core::hooks::{Call, Event};
use std::sync::Arc;

const HYDRA: &str = "Guiding Hydra";
const TROSTANI: &str = "Trostani, Selesnya's Voice";

fn tbl() -> Game {
    let mut g = table(&["trostani_retired", "seph"]);
    g.active = Some(P0);
    g
}

/// the table can respond to an ability (an opponent's Azorius Guildmage, with no mana to use it): triggers go on the stack
fn with_responses(g: &mut Game) {
    perm(g, P1, "Azorius Guildmage");
    assert!(abilities_answered(g, None), "the stack path is in use");
}

/// cast with X (it enters with X counters)
fn hydra(g: &mut Game, x: i32) -> PermId {
    let c = take(g, P0, HYDRA);
    zones::enter(g, P0, c, Enter { x, was_cast: true, sick: false, ..Default::default() }).unwrap()
}

fn combat(g: &mut Game, p: PlayerId) {
    fire_trigger(g, Event::EachCombat, Call::Player { p }).unwrap();
    flush_triggers(g).unwrap();
}

/// a person at P0 who answers a priority with a pass and the Hydra's question with `yes`
fn person(g: &mut Game, yes: bool) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if &*r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        Answer::Pick(if yes { 0 } else { 1 })
    }));
    g.humans.add(P0, h.clone());
    h
}

fn asked(h: &ScriptHuman) -> usize {
    h.asked().iter().filter(|r| r.prompt.contains(HYDRA)).count()
}

// ------------------------------------------------------------------ enters with X counters
/// "enters with X +1/+1 counters on it": cast with X = 3 it has three counters and is a 4/3 (1/0 base)
#[test]
fn it_enters_with_x_counters() {
    let mut g = tbl();
    let h = hydra(&mut g, 3);
    assert_eq!(g.perm(h).plus, 3);
    assert_eq!((epow(&g, h), etgh(&g, h)), (4, 3));
}

/// X = 0 (a copy, or put onto the battlefield, with no X): a 1/0 dies
#[test]
fn with_no_x_it_dies_as_a_one_zero() {
    let mut g = tbl();
    let h = hydra(&mut g, 0);
    assert!(!g.perm(h).on_bf, "a 1/0 is put into the graveyard");
}

/// the counters it enters with are put as it enters, so Doubling Season doubles them: X = 2 gives four
#[test]
fn doubling_season_doubles_the_counters_it_enters_with() {
    let mut g = tbl();
    perm(&mut g, P0, "Doubling Season");
    let h = hydra(&mut g, 2);
    assert_eq!(g.perm(h).plus, 4);
}

/// Trostani: "Whenever another creature you control enters, you gain life equal to that creature's toughness": its counters
/// are its toughness
#[test]
fn trostani_gains_life_equal_to_its_counters() {
    let mut g = tbl();
    perm(&mut g, P0, TROSTANI);
    let before = g.player(P0).life;
    hydra(&mut g, 3);
    assert_eq!(g.player(P0).life, before + 3);
}

// ------------------------------------------------------------------ the beginning-of-combat trigger (the AI)
/// "remove a +1/+1 counter from this creature. If you do, put a +1/+1 counter on each other creature you control"
#[test]
fn the_ai_moves_a_counter_to_each_other_creature() {
    for responses in [false, true] {
        let mut g = tbl();
        if responses {
            with_responses(&mut g);
        }
        let h = hydra(&mut g, 3);
        let a = token(&mut g, P0, 1);
        let b = token(&mut g, P0, 1);
        combat(&mut g, P0);
        assert_eq!(g.perm(h).plus, 2, "one counter off (responses: {responses})");
        assert_eq!((g.perm(a).plus, g.perm(b).plus), (1, 1), "one counter on each other creature");
    }
}

/// every creature gets a placement through every counter effect: Doubling Season doubles each (two creatures, four counters),
/// and with it one other creature is enough for the AI
#[test]
fn doubling_season_doubles_each_placement_and_one_creature_is_then_enough() {
    let mut g = tbl();
    perm(&mut g, P0, "Doubling Season");
    let h = hydra(&mut g, 2); // four counters
    let a = token(&mut g, P0, 1);
    combat(&mut g, P0);
    assert_eq!(g.perm(h).plus, 3);
    assert_eq!(g.perm(a).plus, 2);
}

/// a +1 effect adds to each placement: Conclave Mentor makes it two counters on each other creature
#[test]
fn conclave_mentor_adds_one_to_each_placement() {
    let mut g = tbl();
    let m = perm(&mut g, P0, "Conclave Mentor");
    let h = hydra(&mut g, 3); // (the Mentor adds one: four)
    let a = token(&mut g, P0, 1);
    let before = g.perm(m).plus;
    combat(&mut g, P0);
    assert_eq!(g.perm(h).plus, 3);
    assert_eq!(g.perm(a).plus, 2);
    assert_eq!(g.perm(m).plus, before + 2);
}

/// the AI does not trade one counter for one counter: a single other creature and no doubler is a wash
#[test]
fn the_ai_does_not_move_one_counter_for_one() {
    let mut g = tbl();
    let h = hydra(&mut g, 3);
    let a = token(&mut g, P0, 1);
    combat(&mut g, P0);
    assert_eq!((g.perm(h).plus, g.perm(a).plus), (3, 0));
}

/// a 1/0 with one counter is a 2/1: removing the counter would kill it, so the AI keeps it (with two counters it is a 2/2
/// and the AI may)
#[test]
fn the_ai_keeps_the_hydra_alive() {
    let mut g = tbl();
    let h = hydra(&mut g, 1);
    let a = token(&mut g, P0, 1);
    let b = token(&mut g, P0, 1);
    combat(&mut g, P0);
    assert_eq!((g.perm(h).plus, g.perm(a).plus, g.perm(b).plus), (1, 0, 0));
    let mut g2 = tbl();
    let h2 = hydra(&mut g2, 2);
    token(&mut g2, P0, 1);
    token(&mut g2, P0, 1);
    combat(&mut g2, P0);
    assert_eq!(g2.perm(h2).plus, 1, "toughness 2: the AI uses it");
}

/// "At the beginning of combat on your turn": each combat phase of the turn (an extra combat is another beginning of combat);
/// the AI uses it in each while the Hydra keeps a counter, and stops before the last one
#[test]
fn it_triggers_in_every_combat_and_the_ai_stops_before_the_hydra_would_die() {
    let mut g = tbl();
    let h = hydra(&mut g, 3);
    let a = token(&mut g, P0, 1);
    let b = token(&mut g, P0, 1);
    combat(&mut g, P0);
    combat(&mut g, P0);
    assert_eq!(g.perm(h).plus, 1, "3 counters, one off in each of two combats");
    assert_eq!((g.perm(a).plus, g.perm(b).plus), (2, 2), "two combats, one counter each");
    combat(&mut g, P0);
    assert_eq!(g.perm(h).plus, 1, "toughness 1: a third use would kill it");
    assert_eq!((g.perm(a).plus, g.perm(b).plus), (2, 2));
}

/// "on your turn": an opponent's beginning of combat does nothing
#[test]
fn it_does_nothing_in_an_opponents_combat() {
    let mut g = tbl();
    let h = hydra(&mut g, 3);
    token(&mut g, P0, 1);
    token(&mut g, P0, 1);
    g.active = Some(P1);
    combat(&mut g, P1);
    assert_eq!(g.perm(h).plus, 3);
}

/// "each other creature you control": noncreature permanents and an opponent's creatures get nothing
#[test]
fn only_other_creatures_of_its_controller_get_a_counter() {
    let mut g = tbl();
    let h = hydra(&mut g, 3);
    perm(&mut g, P0, "Sol Ring");
    let theirs = token(&mut g, P1, 1);
    combat(&mut g, P0);
    assert_eq!(g.perm(h).plus, 3, "no other creature of its own: nothing happens");
    assert_eq!(g.perm(theirs).plus, 0);
}

/// Wildwood Scourge: "Whenever one or more +1/+1 counters are put on another non-Hydra creature you control, put a +1/+1
/// counter on this creature": it grows once for each of the two other non-Hydra creatures, and the counter the Hydra puts
/// on it is a Hydra's (no trigger)
#[test]
fn wildwood_scourge_grows_once_for_each_other_non_hydra_creature() {
    let mut g = tbl();
    let sc = take(&mut g, P0, "Wildwood Scourge");
    let scourge =
        zones::enter(&mut g, P0, sc, Enter { x: 2, was_cast: true, sick: false, ..Default::default() }).unwrap();
    let h = hydra(&mut g, 3);
    token(&mut g, P0, 1);
    token(&mut g, P0, 1);
    flush_triggers(&mut g).unwrap();
    let before = g.perm(scourge).plus;
    combat(&mut g, P0);
    assert_eq!(g.perm(h).plus, 2);
    assert_eq!(g.perm(scourge).plus, before + 1 + 2, "its own counter from the Hydra, and two growths");
}

/// Solemnity: "counters can't be put on creatures": nothing would land, so the AI does not use it
#[test]
fn the_ai_does_not_use_it_under_solemnity() {
    let mut g = tbl();
    let h = hydra(&mut g, 3);
    token(&mut g, P0, 1);
    token(&mut g, P0, 1);
    perm(&mut g, P0, "Solemnity");
    combat(&mut g, P0);
    assert_eq!(g.perm(h).plus, 3);
}

// ------------------------------------------------------------------ the person
/// a person is asked at resolution, and says yes: the same result as the AI's, with a single question
#[test]
fn a_person_who_says_yes_moves_the_counters() {
    let mut g = tbl();
    let h = hydra(&mut g, 3);
    let a = token(&mut g, P0, 1);
    let hm = person(&mut g, true);
    combat(&mut g, P0);
    assert_eq!(asked(&hm), 1);
    assert_eq!((g.perm(h).plus, g.perm(a).plus), (2, 1), "a person may trade one counter for one");
}

/// "you may": a no keeps everything
#[test]
fn a_person_who_says_no_keeps_the_counter() {
    let mut g = tbl();
    let h = hydra(&mut g, 3);
    let a = token(&mut g, P0, 1);
    let hm = person(&mut g, false);
    combat(&mut g, P0);
    assert_eq!(asked(&hm), 1);
    assert_eq!((g.perm(h).plus, g.perm(a).plus), (3, 0));
}

/// with no other creature, or no counter to remove, there is nothing to choose: no question
#[test]
fn a_person_is_not_asked_with_nothing_to_do() {
    let mut g = tbl();
    hydra(&mut g, 3);
    let hm = person(&mut g, true);
    combat(&mut g, P0);
    assert_eq!(asked(&hm), 0, "no other creature");
}

/// Solemnity: the counter is removed (a cost-like step of "if you do" that the player can still take) and none can be put
/// on the others
#[test]
fn under_solemnity_a_person_removes_the_counter_and_nothing_lands() {
    let mut g = tbl();
    let h = hydra(&mut g, 3);
    let a = token(&mut g, P0, 1);
    perm(&mut g, P0, "Solemnity");
    person(&mut g, true);
    combat(&mut g, P0);
    assert_eq!((g.perm(h).plus, g.perm(a).plus), (2, 0));
}
