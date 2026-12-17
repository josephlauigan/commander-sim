//! D01b: Liliana, the Last Hope's +1 shrink for a caster who has left the game lasts until the place in the turn order
//! where its next turn would have begun (CR 800.4m), with no flicker at the round boundary. `Game::turn_round` is the
//! round the active turn began in; `Game::round` moves on first, before the end-of-turn window ahead of seat 0.
mod play_common;
use play_common::*;
use sim_core::ai::{planner, search};
use sim_core::engine::{
    life, turn,
    values::{epow, etgh},
};
use sim_core::impls::lili_last_hope as lh;
use sim_core::state::Step;

fn board() -> (Game, PermId) {
    let mut g = table(&["emet_selch_retired", "sheoldred", "gix"]);
    g.step = Step::Main1;
    let t = perm(&mut g, P0, "Grave Titan"); // 6/6, P0's, so the caster never matters to who owns it
    (g, t)
}

fn pt(g: &Game, t: PermId) -> (i32, i32) {
    (epow(g, t), etgh(g, t))
}

const SHRUNK: (i32, i32) = (4, 5);
const FULL: (i32, i32) = (6, 6);

/// the state the turn loop has when `a`'s turn has begun in round `r`
fn turn_begins(g: &mut Game, r: u32, a: PlayerId) {
    g.round = r;
    g.turn_round = r;
    g.active = Some(a);
}

/// the state the loop has in the end-of-turn window ahead of the first seat of round `r`: `round` has moved on,
/// `active` and `turn_round` still belong to the last turn that began
fn window_at_boundary(g: &mut Game, r: u32) {
    g.round = r;
}

fn shrink_then_eliminate(g: &mut Game, t: PermId, caster: PlayerId) {
    turn_begins(g, 1, caster);
    lh::pt_until_next_turn(g, caster, t, -2, -1);
    assert_eq!(pt(g, t), SHRUNK);
    life::eliminate(g, caster);
    assert!(!g.player(caster).alive);
}

#[test]
fn seat_zero_caster_holds_through_the_boundary_window_and_ends_when_its_turn_would_begin() {
    let (mut g, t) = board();
    shrink_then_eliminate(&mut g, t, P0);
    for (r, a) in [(1, P1), (1, P2)] {
        turn_begins(&mut g, r, a);
        assert_eq!(pt(&g, t), SHRUNK, "round {r}, {a:?}'s turn: P0's next turn has not begun");
    }
    // round 2: P0 is gone, so the first window is the one ahead of P1; it is still P2's turn that began last
    window_at_boundary(&mut g, 2);
    assert_eq!(pt(&g, t), SHRUNK, "the window at the round boundary: P0's would-be turn has not begun");
    // P0's turn would have begun here; the next turn that does begin is P1's
    turn_begins(&mut g, 2, P1);
    assert_eq!(pt(&g, t), FULL, "P0's next turn would have begun: the effect is over");
}

#[test]
fn seat_one_caster_holds_through_the_boundary_window_and_ends_at_its_seat() {
    let (mut g, t) = board();
    shrink_then_eliminate(&mut g, t, P1);
    turn_begins(&mut g, 1, P2);
    assert_eq!(pt(&g, t), SHRUNK, "round 1, P2's turn");
    window_at_boundary(&mut g, 2);
    assert_eq!(pt(&g, t), SHRUNK, "the window ahead of seat 0: no flicker");
    turn_begins(&mut g, 2, P0);
    assert_eq!(pt(&g, t), SHRUNK, "round 2, P0's turn comes before P1's seat");
    turn_begins(&mut g, 2, P2); // P1's would-be turn has come and gone
    assert_eq!(pt(&g, t), FULL, "P1's next turn would have begun: the effect is over");
}

#[test]
fn last_seat_caster_holds_through_the_boundary_window_and_ends_after_the_round() {
    let (mut g, t) = board();
    shrink_then_eliminate(&mut g, t, P2);
    window_at_boundary(&mut g, 2);
    assert_eq!(pt(&g, t), SHRUNK, "the window ahead of seat 0");
    for a in [P0, P1] {
        turn_begins(&mut g, 2, a);
        assert_eq!(pt(&g, t), SHRUNK, "round 2, {a:?}'s turn comes before P2's seat");
    }
    // round 3: P0's turn is the first that begins after P2's would-be turn
    window_at_boundary(&mut g, 3);
    assert_eq!(pt(&g, t), SHRUNK, "the window ahead of seat 0 in round 3 is still P1's end of turn");
    turn_begins(&mut g, 3, P0);
    assert_eq!(pt(&g, t), FULL, "P2's next turn would have begun: the effect is over");
}

#[test]
fn a_living_caster_ends_the_shrink_with_its_turn_count_whatever_the_rounds_do() {
    let (mut g, t) = board();
    turn_begins(&mut g, 1, P1);
    lh::pt_until_next_turn(&mut g, P1, t, -2, -1);
    for (r, a) in [(1, P2), (2, P0)] {
        turn_begins(&mut g, r, a);
        assert_eq!(pt(&g, t), SHRUNK, "round {r}, {a:?}'s turn");
    }
    window_at_boundary(&mut g, 3);
    assert_eq!(pt(&g, t), SHRUNK, "a window at a round boundary");
    g.player_mut(P1).turns += 1; // P1's next turn begins
    turn_begins(&mut g, 3, P1);
    assert_eq!(pt(&g, t), FULL);
}

#[test]
fn step_start_sets_the_round_of_the_turn_with_the_active_player() {
    let (mut g, _) = board();
    turn_begins(&mut g, 1, P2);
    g.round = 2; // the loop moves `round` on ahead of the window
    assert_eq!(g.turn_round, 1);
    turn::step_start(&mut g, P0).unwrap();
    assert_eq!((g.active, g.turn_round), (Some(P0), 2));
}

#[test]
fn a_planner_copy_carried_to_a_next_turn_carries_its_turn_round() {
    let (mut g, t) = board();
    shrink_then_eliminate(&mut g, t, P1);
    // the forecast of P0's next turn (round 2): P1's would-be turn has not begun
    let mut w = search::clone(&mut g);
    planner::next_turn(&mut w, P0).unwrap();
    assert_eq!((w.round, w.turn_round, w.active), (2, 2, Some(P0)));
    assert_eq!(pt(&w, t), SHRUNK);
    // the forecast of P2's next turn: P1's seat has been passed
    let mut w = search::clone(&mut g);
    planner::next_turn(&mut w, P2).unwrap();
    assert_eq!((w.round, w.turn_round, w.active), (2, 2, Some(P2)));
    assert_eq!(pt(&w, t), FULL);
}

#[test]
fn a_search_copy_taken_in_the_boundary_window_sees_the_same_shrink() {
    for caster in [P0, P1, P2] {
        let (mut g, t) = board();
        shrink_then_eliminate(&mut g, t, caster);
        turn_begins(&mut g, 1, P2);
        window_at_boundary(&mut g, 2);
        let seen = pt(&g, t);
        assert_eq!(seen, SHRUNK, "{caster:?}");
        let g2 = search::clone(&mut g);
        assert_eq!((g2.round, g2.turn_round, g2.active), (g.round, g.turn_round, g.active));
        assert_eq!(pt(&g2, t), seen, "{caster:?}: the copy reads the same turn");
    }
}
