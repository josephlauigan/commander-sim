//! Repairs from the eleventh choices brief. Oracle source: code/data/scryfall_cache.json.
use sim_core::engine::reserve::{self, Later};
use sim_core::ids::PlayerId;
use sim_core::testkit::*;

const P: PlayerId = PlayerId(0);

#[test]
fn a_long_sequence_of_zero_costs_keeps_a_simple_payment_payable() {
    let mut g = table_with(&["sisay-legends-toolbox", "krenko-mono-red-goblins"], 1, 40);
    lands(&mut g, P, "Forest", 2, false);
    let mut plan = vec![Later::ability(0, ""); 2000];
    plan.push(Later::ability(0, "G"));
    assert!(reserve::payable(&g, P, &plan));
}
