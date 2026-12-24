//! Gleaming Splendor (T6b): "whenever an opponent draws their second card each turn, you create a Treasure" counts the
//! draw ordinal as the card was drawn, not `draw_n` read when the held triggers flush. On both stack paths.
use sim_core::engine::repl::resolving_with;
use sim_core::engine::zones::draw;
use sim_core::ids::PlayerId;
use sim_core::state::Game;
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn game(stack: bool) -> Game {
    let mut g = table(&["gix", "sheoldred", "emet_selch_retired"]);
    g.registry = Arc::new(sim_core::impls::registry(&g.db).unwrap());
    for p in &mut g.players {
        p.hand.clear();
    }
    g.force_stack_path = stack;
    g.active = Some(P1);
    g.probe_audit = Some(Default::default());
    perm(&mut g, P0, "Gleaming Splendor");
    let c = card(&g, "Island");
    for p in [P0, P1] {
        g.player_mut(p).library = vec![c; 30];
    }
    g
}

fn treasures(g: &Game) -> i32 {
    g.player(P0).tokens_there().treasures as i32
}

#[test]
fn two_cards_in_one_resolution_with_no_earlier_draw_give_one_treasure() {
    for stack in [true, false] {
        let mut g = game(stack);
        resolving_with(&mut g, |g| draw(g, P1, 2, false)).unwrap();
        assert_eq!(treasures(&g), 1, "stack={stack}");
    }
}

#[test]
fn draw_step_then_draw_two_in_a_resolution_gives_one_treasure() {
    for stack in [true, false] {
        let mut g = game(stack);
        draw(&mut g, P1, 1, true).unwrap();
        assert_eq!(treasures(&g), 0, "the first card: stack={stack}");
        resolving_with(&mut g, |g| draw(g, P1, 2, false)).unwrap();
        assert_eq!(g.player(P1).draw_n, 3);
        assert_eq!(treasures(&g), 1, "stack={stack}");
    }
}

#[test]
fn a_wheel_after_the_draw_step_gives_one_treasure() {
    for stack in [true, false] {
        let mut g = game(stack);
        draw(&mut g, P1, 1, true).unwrap();
        resolving_with(&mut g, |g| draw(g, P1, 7, false)).unwrap();
        assert_eq!(g.player(P1).draw_n, 8);
        assert_eq!(treasures(&g), 1, "stack={stack}");
    }
}

#[test]
fn a_single_draw_as_the_second_card_gives_one_treasure() {
    for stack in [true, false] {
        let mut g = game(stack);
        draw(&mut g, P1, 1, true).unwrap();
        draw(&mut g, P1, 1, false).unwrap();
        assert_eq!(treasures(&g), 1, "stack={stack}");
        draw(&mut g, P1, 1, false).unwrap();
        assert_eq!(treasures(&g), 1, "the third card adds none: stack={stack}");
    }
}

#[test]
fn the_first_card_only_gives_none() {
    for stack in [true, false] {
        let mut g = game(stack);
        resolving_with(&mut g, |g| draw(g, P1, 1, false)).unwrap();
        assert_eq!(treasures(&g), 0, "stack={stack}");
    }
}

#[test]
fn the_controllers_own_draws_never_trigger_it() {
    for stack in [true, false] {
        let mut g = game(stack);
        g.active = Some(P0);
        draw(&mut g, P0, 1, true).unwrap();
        resolving_with(&mut g, |g| draw(g, P0, 3, false)).unwrap();
        assert_eq!(treasures(&g), 0, "stack={stack}");
    }
}
