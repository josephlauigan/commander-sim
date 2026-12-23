//! Tests for the third counterspell repair (adv_fix_counters2.rs): further cards of each class of defect.
mod play_common;
use play_common::*;
use sim_core::engine::stack;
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
