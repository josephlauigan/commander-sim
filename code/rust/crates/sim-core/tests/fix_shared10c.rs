//! Follow-ups requested after the round-eight coordinator review.
use sim_core::control::Answer;
use sim_core::engine::damage;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::PlayerId;
use sim_core::testkit::*;
use std::sync::Arc;
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
fn game() -> sim_core::state::Game {
    table(&["arzakon", "krenko-mono-red-goblins", "captain_sisay"])
}
#[test]
fn thor_before_gisela_can_minimize_damage() {
    let mut g = game();
    perm(&mut g, Q, "Gisela, Blade of Goldnight");
    perm(&mut g, P, "Thor, Asgard's Avenger");
    assert_eq!(damage::amount(&g, Some(P), None, Q, 2), 1);
    assert_eq!(damage::chosen_amount(&g, Some(P), None, Q, 2).unwrap(), 1);
}
#[test]
fn human_is_asked_when_equal_sorted_orders_hide_a_better_order() {
    let mut g = game();
    perm(&mut g, Q, "Gisela, Blade of Goldnight");
    perm(&mut g, P, "Thor, Asgard's Avenger");
    perm(&mut g, P, "Twinflame Tyrant");
    let h =
        Arc::new(ScriptHuman::from_fn(|r| Answer::Pick(r.choices.iter().position(|s| s.contains("add")).unwrap_or(0))));
    g.humans.add(Q, h.clone());
    assert_eq!(damage::chosen_amount(&g, Some(P), None, Q, 4).unwrap(), 4);
    assert_eq!(h.asked_kind("replacement").len(), 2);
}
