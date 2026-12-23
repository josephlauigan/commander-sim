//! Tests for the third counterspell repair (adv_fix_counters2.rs): further cards of each class of defect.
mod play_common;
use play_common::*;
use serde_json::{Value, json};
use sim_core::engine::stack;
use sim_core::human::{human, modes};
use sim_core::ids::CardId;
use sim_core::state::Ctx;

fn game() -> Game {
    table(&["tymna_esior", "seph"])
}
fn push(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> (u32, CardId) {
    let c = take(g, p, name);
    let it = stack::spell_item(g, p, c, ctx, 10.0);
    let id = it.id;
    g.stack.push(it);
    (id, c)
}
fn passes(mut a: Vec<F>) -> Vec<F> {
    a.extend((0..40).map(|_| pass()));
    a
}
fn countered(g: &Game, id: u32) -> bool {
    g.stack.iter().find(|s| s.id == id).unwrap().countered
}

// ================================================================== identity: the stack item, never the card
#[test]
fn an_ais_entering_creature_counters_another_spell_of_its_own_card() {
    for name in ["Ertai Resurrected", "Mystic Snake", "Spellstutter Sprite"] {
        let mut g = game();
        perm(&mut g, P0, "Faerie Mastermind"); // (two Faeries for the Sprite, with itself)
        let (id, _) = push(&mut g, P1, name, Ctx::default());
        g.stack.last_mut().unwrap().aff = vec![(P0, 12.0)];
        perm(&mut g, P0, name);
        assert!(countered(&g, id), "{name}");
    }
}

// ================================================================== a price paid and a chosen X belong to one cast
/// P0's person counters P1's spell with `name`, P1's AI answers with Cancel: true if it paid for it
fn the_answer_is_paid_for(name: &str) -> bool {
    let mut g = game();
    g.active = Some(P1);
    let c = hand(&mut g, P0, &[name])[0];
    pool(&mut g, P0, &[('U', 7)]);
    let bear = perm(&mut g, P0, "Llanowar Elves");
    let theirs = hand(&mut g, P1, &["Cancel"])[0];
    let ls = lands(&mut g, P1, "Island", 3, false);
    push(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(bear), ..Ctx::default() });
    seat(&mut g, P0, passes(vec![]));
    let why = match name {
        "Not of This World" => sim_core::human::protect::not_of_this_world(&mut g, P0, c).unwrap(),
        _ => human::cast_counterspell(&mut g, P0, c).unwrap(),
    };
    assert_eq!(why, None, "{name}");
    !g.player(P1).hand.contains(&theirs) && ls.iter().all(|&l| g.perm(l).tapped)
}

#[test]
fn an_ai_answering_a_persons_paid_counter_pays() {
    for name in ["Not of This World", "Mana Drain", "Force of Will"] {
        assert!(the_answer_is_paid_for(name), "{name}");
    }
}

// ================================================================== cast triggers wait above their spell
#[test]
fn a_cards_cast_trigger_resolves_over_the_counterspell_that_caused_it() {
    for watcher in ["Talrand, Sky Summoner", "Young Pyromancer", "Third Path Iconoclast"] {
        let mut g = game();
        g.active = Some(P1);
        perm(&mut g, P0, watcher);
        let c = hand(&mut g, P0, &["Counterspell"])[0];
        lands(&mut g, P0, "Island", 2, false);
        let (id, _) = push(&mut g, P1, "Demonic Tutor", Ctx::default());
        let h = seat(&mut g, P1, passes(vec![]));
        h.set_autopass("all");
        assert!(stack::cast_counter_spell(&mut g, P0, c, id).unwrap());
        let stacks: Vec<Vec<Value>> = h.asked().iter().filter_map(|r| r.data["stack"].as_array().cloned()).collect();
        let triggers: Vec<&Vec<Value>> = stacks.iter().filter(|s| s[0]["kind"] == "trigger").collect();
        assert!(!triggers.is_empty(), "{watcher}: {stacks:?}");
        assert!(triggers.iter().all(|s| s.iter().any(|x| x["name"] == "Counterspell")), "{watcher}: {triggers:?}");
    }
}

// ================================================================== a changed spell carries its new targets
#[test]
fn a_swatted_tap_spell_taps_the_new_creature() {
    let mut g = game();
    g.active = Some(P1);
    let mine = perm(&mut g, P0, "Sun Titan");
    let theirs = perm(&mut g, P1, "Grave Titan");
    hand(&mut g, P0, &["Deflecting Swat"]);
    pool(&mut g, P0, &[('R', 3)]);
    let c = hand(&mut g, P1, &["Amazing Acrobatics"])[0];
    pool(&mut g, P1, &[('U', 3)]);
    seat(&mut g, P1, passes(vec![by_text("Sun Titan"), cancel()]));
    let h = seat(&mut g, P0, passes(vec![act(json!({"do": "cast", "card": 0})), by_text("Grave Titan")]));
    modes::play(&mut g, P1, c).unwrap();
    assert!(g.perm(theirs).tapped && !g.perm(mine).tapped, "{:?}", h.asked());
}
